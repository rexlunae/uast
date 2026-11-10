#[allow(unused_imports)]
use super::*;

pub(crate) struct Lowering<'f, 'u> {
    pub(crate) file: &'f SourceFile<'f>,
    pub(crate) file_index: usize,
    pub(crate) base: u64,
    pub(crate) unit: &'u mut Unit,
    pub(crate) scopes: Vec<HashMap<String, CType>>,
    pub(crate) targets: Vec<Target>,
    pub(crate) labels: usize,
    pub(crate) temporaries: usize,
    pub(crate) return_type: CType,
}

impl<'f, 'u> Lowering<'f, 'u> {
    pub(crate) fn new(file: &'f SourceFile<'f>, base: u64, unit: &'u mut Unit) -> Self {
        let file_index = unit.next_file;
        Self {
            file,
            file_index,
            base,
            unit,
            scopes: vec![],
            targets: vec![],
            labels: 0,
            temporaries: 0,
            return_type: CType::Void,
        }
    }

    // ---- syntax access ----

    fn kind(&self, n: NodeId) -> &str {
        self.file
            .tree
            .node(n)
            .attribute("syntax_kind")
            .and_then(AttributeValue::as_text)
            .unwrap_or("")
    }
    fn text(&self, n: NodeId) -> &'f str {
        let s = self.file.tree.node(n).span;
        &self.file.source[s.start as usize..s.end as usize]
    }
    fn span(&self, n: NodeId) -> Span {
        let s = self.file.tree.node(n).span;
        Span::new(s.start + self.base, s.end + self.base).unwrap_or(s)
    }
    /// Named children, without comments.
    fn children(&self, n: NodeId) -> Vec<NodeId> {
        let tree = self.file.tree;
        tree.node(n)
            .children
            .iter()
            .copied()
            .filter(|&c| {
                tree.node(c).attribute("syntax_named") == Some(&AttributeValue::Flag(true))
                    && self.kind(c) != "comment"
            })
            .collect()
    }
    /// All syntax children, anonymous tokens included.
    fn tokens(&self, n: NodeId) -> Vec<NodeId> {
        let tree = self.file.tree;
        tree.node(n)
            .children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).attribute("syntax_kind").is_some())
            .collect()
    }
    fn field(&self, n: NodeId, field: &str) -> Option<NodeId> {
        let tree = self.file.tree;
        tree.node(n).children.iter().copied().find(|&c| {
            tree.node(c)
                .attribute("syntax_field")
                .and_then(AttributeValue::as_text)
                == Some(field)
        })
    }
    fn required(&self, n: NodeId, field: &str) -> Result<NodeId> {
        self.field(n, field)
            .ok_or_else(|| self.error_at(n, &format!("{} without {field}", self.kind(n))))
    }
    fn operator(&self, n: NodeId) -> Result<&'f str> {
        let op = self.required(n, "operator")?;
        Ok(self.text(op))
    }
    fn error_at(&self, n: NodeId, message: &str) -> Error {
        let (line, column) = position(self.file.source, self.file.tree.node(n).span.start);
        Error::Located {
            path: self.file.path.to_string(),
            line,
            column,
            message: message.to_string(),
        }
    }
    /// The error for a construct outside the supported subset.
    fn unsupported<T>(&self, n: NodeId, what: &str) -> Result<T> {
        let snippet: String = self
            .text(n)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(60)
            .collect();
        Err(self.error_at(
            n,
            &format!(
                "cannot translate {what} (`{snippet}`, a C `{}`): not supported yet",
                self.kind(n)
            ),
        ))
    }

    // ---- top level ----

    fn top_level(&self) -> Result<Vec<NodeId>> {
        let root = self.file.tree.body().context("C syntax tree has no body")?;
        let unit = if self.kind(root) == "translation_unit" {
            root
        } else {
            self.children(root)
                .into_iter()
                .find(|&c| self.kind(c) == "translation_unit")
                .context("C syntax tree has no translation unit")?
        };
        let mut items = vec![];
        self.flatten_guards(unit, &mut items)?;
        Ok(items)
    }

    /// Top-level items, looking through include guards. Any other
    /// preprocessor conditional is an error.
    fn flatten_guards(&self, n: NodeId, out: &mut Vec<NodeId>) -> Result<()> {
        for item in self.children(n) {
            if self.kind(item) == "preproc_ifdef" {
                let guard = self.required(item, "name")?;
                let is_ifndef = self.tokens(item).first().map(|&t| self.kind(t)) == Some("#ifndef");
                let body: Vec<_> = self
                    .children(item)
                    .into_iter()
                    .filter(|&c| c != guard)
                    .collect();
                let defines_guard = body.first().is_some_and(|&d| {
                    self.kind(d) == "preproc_def"
                        && self.field(d, "value").is_none()
                        && self.field(d, "name").map(|x| self.text(x)) == Some(self.text(guard))
                });
                if !is_ifndef
                    || !defines_guard
                    || body
                        .iter()
                        .any(|&c| self.kind(c) == "preproc_else" || self.kind(c) == "preproc_elif")
                {
                    return self.unsupported(
                        item,
                        "a preprocessor conditional other than an include guard",
                    );
                }
                for &child in &body[1..] {
                    out.push(child);
                }
                continue;
            }
            out.push(item);
        }
        Ok(())
    }

    pub(crate) fn declarations(&mut self) -> Result<()> {
        for item in self.top_level()? {
            match self.kind(item) {
                "preproc_include" => {
                    let path = self.required(item, "path")?;
                    if self.kind(path) == "system_lib_string" {
                        let header = self.text(path);
                        if !matches!(header, "<stdint.h>" | "<stddef.h>" | "<stdbool.h>") {
                            return self.unsupported(
                                item,
                                "an include of a system header other than stdint.h, stddef.h or stdbool.h",
                            );
                        }
                    }
                    // A quoted include names a file that must be part of the
                    // input; its declarations are read from that file.
                }
                "type_definition" => self.typedef(item)?,
                "declaration" => self.prototype(item)?,
                "function_definition" => {
                    let (name, signature, is_static) = self.function_signature(item)?;
                    self.declare(item, &name, signature, is_static)?;
                }
                "comment" => {}
                "preproc_def" | "preproc_function_def" => {
                    return self.unsupported(item, "a macro definition");
                }
                "struct_specifier" | "union_specifier" | "enum_specifier" => {
                    return self.unsupported(item, "a struct, union or enum type");
                }
                _ => return self.unsupported(item, "this top-level item"),
            }
        }
        self.unit.next_file += 1;
        Ok(())
    }

    pub(crate) fn definitions(&mut self) -> Result<()> {
        for item in self.top_level()? {
            if self.kind(item) == "function_definition" {
                let function = self.function(item)?;
                self.unit.functions.push(function);
            }
        }
        self.unit.next_file += 1;
        Ok(())
    }

    fn declare(
        &mut self,
        n: NodeId,
        name: &str,
        signature: Signature,
        is_static: bool,
    ) -> Result<()> {
        if let Some(existing) = self.unit.signatures.get(name) {
            if *existing != signature {
                return Err(self.error_at(
                    n,
                    &format!("`{name}` is declared again with a different type"),
                ));
            }
        } else {
            self.unit.signatures.insert(name.into(), signature);
            self.unit
                .declared_at
                .insert(name.into(), (self.file_index, self.span(n)));
        }
        if self.kind(n) == "function_definition" {
            if !self.unit.defined.insert(name.into()) {
                return Err(self.error_at(
                    n,
                    &format!(
                        "`{name}` is defined more than once in the input; files are compiled as one crate, \
                         so `static` functions in different files must have different names"
                    ),
                ));
            }
            if !is_static {
                self.unit.exported.insert(name.into());
            }
        }
        Ok(())
    }

    fn storage(&self, n: NodeId) -> Result<bool> {
        let mut is_static = false;
        for child in self.children(n) {
            match self.kind(child) {
                "storage_class_specifier" => match self.text(child) {
                    "static" => is_static = true,
                    "inline" | "extern" => {}
                    _ => return self.unsupported(child, "this storage class"),
                },
                "attribute_specifier" | "attribute_declaration" | "ms_declspec_modifier" => {
                    return self.unsupported(child, "an attribute");
                }
                _ => {}
            }
        }
        Ok(is_static)
    }

    fn typedef(&mut self, n: NodeId) -> Result<()> {
        let base = self.base_type(n)?;
        for declarator in self.children(n) {
            if self.field(n, "declarator").is_none() {
                break;
            }
            if self
                .file
                .tree
                .node(declarator)
                .attribute("syntax_field")
                .and_then(AttributeValue::as_text)
                != Some("declarator")
            {
                continue;
            }
            let (name, ty) = self.declarator(declarator, base.clone())?;
            let name = name.ok_or_else(|| self.error_at(declarator, "typedef without a name"))?;
            if let Some(existing) = self.unit.typedefs.get(&name)
                && *existing != ty
            {
                return Err(self.error_at(
                    n,
                    &format!("typedef `{name}` is defined twice with different types"),
                ));
            }
            self.unit.typedefs.insert(name, ty);
        }
        Ok(())
    }

    fn prototype(&mut self, n: NodeId) -> Result<()> {
        let is_static = self.storage(n)?;
        let base = self.base_type(n)?;
        let declarators: Vec<_> = self
            .children(n)
            .into_iter()
            .filter(|&c| {
                self.file
                    .tree
                    .node(c)
                    .attribute("syntax_field")
                    .and_then(AttributeValue::as_text)
                    == Some("declarator")
            })
            .collect();
        for declarator in declarators {
            let Some(function) = self.function_declarator(declarator) else {
                return self.unsupported(declarator, "a global variable");
            };
            let ret = self.wrap_pointers(declarator, function, base.clone())?;
            let name = self
                .text(self.required(function, "declarator")?)
                .to_string();
            let parameters = self.parameter_types(self.required(function, "parameters")?)?;
            self.declare(n, &name, Signature { parameters, ret }, is_static)?;
        }
        Ok(())
    }

    /// The function declarator inside pointer declarators, if this declares a function.
    fn function_declarator(&self, mut n: NodeId) -> Option<NodeId> {
        loop {
            match self.kind(n) {
                "function_declarator" => return Some(n),
                "pointer_declarator" | "parenthesized_declarator" => {
                    n = self
                        .field(n, "declarator")
                        .or_else(|| self.children(n).last().copied())?;
                }
                _ => return None,
            }
        }
    }

    /// The return type: `base` under each pointer declarator above the function declarator.
    fn wrap_pointers(&self, mut n: NodeId, function: NodeId, mut ty: CType) -> Result<CType> {
        while n != function {
            match self.kind(n) {
                "pointer_declarator" => {
                    self.pointer_qualifiers(n)?;
                    ty = CType::Pointer(Box::new(ty));
                }
                "parenthesized_declarator" => {}
                _ => return self.unsupported(n, "this declarator"),
            }
            n = self
                .field(n, "declarator")
                .or_else(|| self.children(n).last().copied())
                .context("declarator")?;
        }
        Ok(ty)
    }

    fn pointer_qualifiers(&self, n: NodeId) -> Result<()> {
        for child in self.children(n) {
            if self.kind(child) == "type_qualifier" && self.text(child) == "volatile" {
                return self.unsupported(child, "a volatile pointer");
            }
        }
        Ok(())
    }

    fn function_signature(&mut self, n: NodeId) -> Result<(String, Signature, bool)> {
        let is_static = self.storage(n)?;
        let base = self.base_type(n)?;
        let declarator = self.required(n, "declarator")?;
        let function = self.function_declarator(declarator).ok_or_else(|| {
            self.error_at(
                declarator,
                "function definition without a function declarator",
            )
        })?;
        let ret = self.wrap_pointers(declarator, function, base)?;
        let name_node = self.required(function, "declarator")?;
        if self.kind(name_node) != "identifier" {
            return self.unsupported(name_node, "this function name");
        }
        let name = self.text(name_node).to_string();
        let parameters = self.parameter_types(self.required(function, "parameters")?)?;
        if name == "main" {
            if !parameters.is_empty() {
                return self.unsupported(n, "`main` with arguments");
            }
            if ret != CType::INT {
                return self.unsupported(n, "`main` that does not return int");
            }
        }
        Ok((name, Signature { parameters, ret }, is_static))
    }

    fn parameter_list(&mut self, n: NodeId) -> Result<Vec<(Option<String>, CType, NodeId)>> {
        let mut out = vec![];
        let items = self.children(n);
        for &p in &items {
            match self.kind(p) {
                "parameter_declaration" => {
                    self.storage(p)?;
                    let base = self.base_type(p)?;
                    match self.field(p, "declarator") {
                        Some(d) => {
                            let (name, ty) = self.declarator(d, base)?;
                            out.push((name, ty, p));
                        }
                        None => out.push((None, base, p)),
                    }
                }
                "variadic_parameter" => return self.unsupported(p, "a variadic function"),
                _ => return self.unsupported(p, "this parameter"),
            }
        }
        if out.len() == 1 && out[0].0.is_none() && out[0].1 == CType::Void {
            return Ok(vec![]);
        }
        if items.is_empty() {
            return self.unsupported(n, "an unprototyped parameter list `()`; write `(void)`");
        }
        for (_, ty, p) in &out {
            if *ty == CType::Void {
                return self.unsupported(*p, "a void parameter");
            }
        }
        Ok(out)
    }

    fn parameter_types(&mut self, n: NodeId) -> Result<Vec<CType>> {
        Ok(self
            .parameter_list(n)?
            .into_iter()
            .map(|(_, t, _)| t)
            .collect())
    }

    // ---- types ----

    /// The type named by a declaration's specifiers (`type` field and qualifiers).
    fn base_type(&self, n: NodeId) -> Result<CType> {
        for child in self.children(n) {
            if self.kind(child) == "type_qualifier" && self.text(child) == "volatile" {
                return self.unsupported(child, "a volatile type");
            }
        }
        let ty = self.required(n, "type")?;
        self.type_specifier(ty)
    }

    fn type_specifier(&self, n: NodeId) -> Result<CType> {
        let int = |bits, signed| CType::Int { bits, signed };
        match self.kind(n) {
            "primitive_type" => Ok(match self.text(n) {
                "void" => CType::Void,
                "char" | "int8_t" => int(8, true),
                "short" | "int16_t" => int(16, true),
                "int" | "int32_t" => int(32, true),
                "long" | "int64_t" | "ssize_t" | "ptrdiff_t" | "intptr_t" | "intmax_t" => {
                    int(64, true)
                }
                "uint8_t" => int(8, false),
                "uint16_t" => int(16, false),
                "uint32_t" => int(32, false),
                "uint64_t" | "size_t" | "uintptr_t" | "uintmax_t" => int(64, false),
                "bool" | "_Bool" => CType::Bool,
                _ => return self.unsupported(n, "this type"),
            }),
            "sized_type_specifier" => {
                let mut signed = None;
                let mut longs = 0;
                let mut short = false;
                let mut base = None;
                for token in self.tokens(n) {
                    match self.text(token) {
                        "signed" => signed = Some(true),
                        "unsigned" => signed = Some(false),
                        "long" => longs += 1,
                        "short" => short = true,
                        "int" => base = Some("int"),
                        "char" => base = Some("char"),
                        _ => return self.unsupported(n, "this type"),
                    }
                }
                let bits = match (base, short, longs) {
                    (Some("char"), false, 0) => 8,
                    (_, true, 0) => 16,
                    (Some("int") | None, false, 0) => 32,
                    (Some("int") | None, false, 1 | 2) => 64,
                    _ => return self.unsupported(n, "this type"),
                };
                Ok(int(bits, signed.unwrap_or(true)))
            }
            "type_identifier" => match self.unit.typedefs.get(self.text(n)) {
                Some(t) => Ok(t.clone()),
                None => self.unsupported(
                    n,
                    "a type that is neither built in nor a typedef in the input",
                ),
            },
            "struct_specifier" | "union_specifier" | "enum_specifier" => {
                self.unsupported(n, "a struct, union or enum type")
            }
            _ => self.unsupported(n, "this type"),
        }
    }

    /// Name and type of a declarator applied to `base`.
    fn declarator(&self, n: NodeId, base: CType) -> Result<(Option<String>, CType)> {
        match self.kind(n) {
            "identifier" | "type_identifier" => Ok((Some(self.text(n).into()), base)),
            "pointer_declarator" | "abstract_pointer_declarator" => {
                self.pointer_qualifiers(n)?;
                let ty = CType::Pointer(Box::new(base));
                match self.field(n, "declarator") {
                    Some(inner) => self.declarator(inner, ty),
                    None => Ok((None, ty)),
                }
            }
            "parenthesized_declarator" => {
                let inner = self.children(n).last().copied().context("declarator")?;
                self.declarator(inner, base)
            }
            "array_declarator" | "abstract_array_declarator" => self.unsupported(n, "an array"),
            "function_declarator" | "abstract_function_declarator" => {
                self.unsupported(n, "a function pointer")
            }
            _ => self.unsupported(n, "this declarator"),
        }
    }

    fn type_descriptor(&self, n: NodeId) -> Result<CType> {
        let base = self.base_type(n)?;
        match self.field(n, "declarator") {
            Some(d) => Ok(self.declarator(d, base)?.1),
            None => Ok(base),
        }
    }

    // ---- functions and statements ----

    fn lookup(&self, name: &str) -> Option<&CType> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    fn bind(&mut self, n: NodeId, name: &str, ty: CType) -> Result<()> {
        if name.starts_with("__t") || name.starts_with("__a") {
            return self.unsupported(
                n,
                "a name starting with `__t` or `__a`, which the translation reserves",
            );
        }
        let scope = self.scopes.last_mut().context("no scope")?;
        if scope.insert(name.into(), ty).is_some() {
            return Err(self.error_at(n, &format!("`{name}` is declared twice in one scope")));
        }
        Ok(())
    }

    fn function(&mut self, n: NodeId) -> Result<Function> {
        let (name, signature, _) = self.function_signature(n)?;
        let declarator = self.required(n, "declarator")?;
        let function = self
            .function_declarator(declarator)
            .context("function declarator")?;
        let list = self.parameter_list(self.required(function, "parameters")?)?;
        self.scopes = vec![HashMap::new()];
        self.return_type = signature.ret.clone();
        self.labels = 0;
        self.temporaries = 0;
        let mut parameters = vec![];
        for (param_name, ty, p) in list {
            let param_name =
                param_name.ok_or_else(|| self.error_at(p, "parameter without a name"))?;
            self.bind(p, &param_name, ty.clone())?;
            parameters.push(Parameter {
                name: param_name,
                value_type: ty.value_type(),
                span: self.span(p),
            });
        }
        let body_node = self.required(n, "body")?;
        let mut body = vec![];
        for statement in self.children(body_node) {
            self.statement(statement, &mut body)?;
        }
        let name = if name == "main" {
            // C's `main` returns 0 when it reaches its end.
            if !matches!(body.last(), Some(Statement::Return { .. })) {
                body.push(Statement::Return {
                    value: fixed_literal(0, 32, true, self.span(body_node)),
                });
            }
            self.unit.entry = Some(ENTRY.into());
            ENTRY.to_string()
        } else {
            if name == ENTRY {
                return self.unsupported(
                    n,
                    "a function named `c_main`, which the translation reserves for `main`",
                );
            }
            name
        };
        Ok(Function {
            name,
            parameters,
            return_type: signature.ret.value_type(),
            body,
            span: self.span(n),
        })
    }

    fn label(&mut self) -> String {
        self.labels += 1;
        format!("l{}", self.labels)
    }

    fn block(&mut self, n: NodeId) -> Result<Vec<Statement>> {
        let mut out = vec![];
        self.scopes.push(HashMap::new());
        let result = if self.kind(n) == "compound_statement" {
            self.children(n)
                .into_iter()
                .try_for_each(|s| self.statement(s, &mut out))
        } else {
            self.statement(n, &mut out)
        };
        self.scopes.pop();
        result.map(|()| out)
    }

    fn statement(&mut self, n: NodeId, out: &mut Vec<Statement>) -> Result<()> {
        match self.kind(n) {
            "compound_statement" => {
                let body = self.block(n)?;
                if body.iter().any(|s| matches!(s, Statement::Let { .. })) {
                    // Keep the C scope: a nested block's declarations end with it.
                    out.push(Statement::If {
                        condition: Expression::new(
                            K::Literal(Literal::Boolean(true)),
                            self.span(n),
                        ),
                        then_body: body,
                        else_body: vec![],
                    });
                } else {
                    out.extend(body);
                }
            }
            "declaration" => self.local(n, out)?,
            "expression_statement" => {
                if let Some(e) = self.children(n).first().copied() {
                    self.effect(e, out)?;
                }
            }
            "if_statement" => {
                let condition = self.required(n, "condition")?;
                let condition = self.condition(condition, out)?;
                let then_body = self.block(self.required(n, "consequence")?)?;
                let else_body = match self.field(n, "alternative") {
                    Some(alternative) => {
                        let inner = self
                            .children(alternative)
                            .first()
                            .copied()
                            .context("else")?;
                        self.block(inner)?
                    }
                    None => vec![],
                };
                out.push(Statement::If {
                    condition,
                    then_body,
                    else_body,
                });
            }
            "while_statement" => {
                let condition = self.required(n, "condition")?;
                let body = self.required(n, "body")?;
                self.lower_loop(n, None, Some(condition), body, None, false, out)?;
            }
            "do_statement" => {
                let condition = self.required(n, "condition")?;
                let body = self.required(n, "body")?;
                self.lower_loop(n, None, Some(condition), body, None, true, out)?;
            }
            "for_statement" => {
                self.scopes.push(HashMap::new());
                let mut prelude = vec![];
                let result = (|| {
                    if let Some(init) = self.field(n, "initializer") {
                        if self.kind(init) == "declaration" {
                            self.local(init, &mut prelude)?;
                        } else {
                            self.effect(init, &mut prelude)?;
                        }
                    }
                    let condition = self.field(n, "condition");
                    let update = self.field(n, "update");
                    let body = self.required(n, "body")?;
                    self.lower_loop(n, None, condition, body, update, false, &mut prelude)
                })();
                self.scopes.pop();
                result?;
                if prelude.iter().any(|s| matches!(s, Statement::Let { .. })) {
                    out.push(Statement::If {
                        condition: Expression::new(
                            K::Literal(Literal::Boolean(true)),
                            self.span(n),
                        ),
                        then_body: prelude,
                        else_body: vec![],
                    });
                } else {
                    out.extend(prelude);
                }
            }
            "switch_statement" => self.switch(n, out)?,
            "return_statement" => {
                let value = match self.children(n).first().copied() {
                    Some(value) => {
                        if self.return_type == CType::Void {
                            return Err(self.error_at(n, "returns a value from a void function"));
                        }
                        let (e, t) = self.expression(value, out, true)?;
                        let ret = self.return_type.clone();
                        self.convert(value, e, &t, &ret, false)?
                    }
                    None => {
                        if self.return_type != CType::Void {
                            return Err(self
                                .error_at(n, "returns no value from a function that returns one"));
                        }
                        Expression::new(K::Literal(Literal::Unit), self.span(n))
                    }
                };
                out.push(Statement::Return { value });
            }
            "break_statement" => {
                let target = self
                    .targets
                    .last()
                    .ok_or_else(|| self.error_at(n, "`break` outside a loop or switch"))?;
                out.push(Statement::Break {
                    label: Some(target.break_label.clone()),
                });
            }
            "continue_statement" => {
                let target = self
                    .targets
                    .iter_mut()
                    .rev()
                    .find(|t| t.continue_label.is_some());
                let Some(target) = target else {
                    return Err(self.error_at(n, "`continue` outside a loop"));
                };
                target.continued = true;
                // The loop's continue wrapper is broken out of, which runs
                // the update and the condition next.
                out.push(Statement::Break {
                    label: target.continue_label.clone(),
                });
            }
            "comment" => {}
            "labeled_statement" | "goto_statement" => {
                return self.unsupported(n, "goto and statement labels");
            }
            _ => return self.unsupported(n, "this statement"),
        }
        Ok(())
    }

    /// Lowers a C loop. Every loop gets a label; the body sits in a second,
    /// inner loop that runs once, so `continue` breaks out of the inner loop
    /// and still reaches the update and condition, as in C. The inner loop is
    /// left out when the body never continues.
    #[allow(clippy::too_many_arguments)]
    fn lower_loop(
        &mut self,
        n: NodeId,
        _label: Option<String>,
        condition: Option<NodeId>,
        body: NodeId,
        update: Option<NodeId>,
        test_after: bool,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let span = self.span(n);
        let outer = self.label();
        let inner = self.label();
        self.targets.push(Target {
            break_label: outer.clone(),
            continue_label: Some(inner.clone()),
            continued: false,
        });
        let lowered = self.block(body);
        let target = self.targets.pop().context("loop target")?;
        let mut body = lowered?;
        let truth = |span| Expression::new(K::Literal(Literal::Boolean(true)), span);
        if target.continued {
            body.push(Statement::Break {
                label: Some(inner.clone()),
            });
            body = vec![Statement::While {
                condition: truth(span),
                body,
                label: Some(inner),
            }];
        }
        if let Some(update) = update {
            self.effect(update, &mut body)?;
        }
        // The condition, evaluated where C evaluates it: before each
        // iteration, or after it for `do`.
        let mut test = vec![];
        let check = match condition {
            Some(c) => {
                let e = self.condition(c, &mut test)?;
                Some(e)
            }
            None => None,
        };
        let mut loop_body = vec![];
        let condition = match check {
            Some(e) if test.is_empty() && !test_after => e,
            Some(e) => {
                test.push(Statement::If {
                    condition: Expression::new(
                        K::Unary {
                            op: UnaryOp::Not,
                            operand: Box::new(e),
                        },
                        span,
                    ),
                    then_body: vec![Statement::Break {
                        label: Some(outer.clone()),
                    }],
                    else_body: vec![],
                });
                if test_after {
                    loop_body.extend(body);
                    loop_body.extend(test);
                } else {
                    loop_body.extend(test);
                    loop_body.extend(body);
                }
                body = vec![];
                truth(span)
            }
            None => truth(span),
        };
        loop_body.extend(body);
        out.push(Statement::While {
            condition,
            body: loop_body,
            label: Some(outer),
        });
        Ok(())
    }

    /// A switch becomes a labeled loop that runs once around a chain of
    /// `if`s; `break` leaves the loop. Cases that share a body are merged;
    /// a nonempty case that falls through into the next is an error.
    fn switch(&mut self, n: NodeId, out: &mut Vec<Statement>) -> Result<()> {
        let span = self.span(n);
        let condition = self.required(n, "condition")?;
        let inner = self
            .children(condition)
            .first()
            .copied()
            .unwrap_or(condition);
        let (value, ty) = self.expression(inner, out, true)?;
        if !ty.is_integer() {
            return Err(self.error_at(condition, "switch on a value that is not an integer"));
        }
        let ty = promote(&ty);
        let value = self.convert(inner, value, &ty.clone(), &ty, false)?;
        let label = self.label();
        let temporary = self.temporary();
        out.push(Statement::Let {
            name: temporary.clone(),
            value_type: Some(ty.value_type()),
            value,
            span,
        });
        let body = self.required(n, "body")?;
        // Groups of (case values, is default, statements).
        let mut groups: Vec<(Vec<NodeId>, bool, Vec<NodeId>)> = vec![];
        let mut open = false;
        for case in self.children(body) {
            if self.kind(case) != "case_statement" {
                return self.unsupported(case, "a statement in a switch outside any case");
            }
            let value = self.field(case, "value");
            let statements: Vec<_> = self
                .children(case)
                .into_iter()
                .filter(|&c| Some(c) != value)
                .collect();
            if !open {
                groups.push((vec![], false, vec![]));
            }
            let group = groups.last_mut().context("case group")?;
            match value {
                Some(v) => group.0.push(v),
                None => group.1 = true,
            }
            group.2.extend(statements.iter().copied());
            // A case ends when its last statement cannot fall through.
            open = match statements.last() {
                None => true,
                Some(&last) => !matches!(
                    self.kind(last),
                    "break_statement" | "return_statement" | "continue_statement"
                ),
            };
            if open && !statements.is_empty() {
                // Only the last group may fall off the end of the switch.
                open = false;
                groups.last_mut().context("case group")?.2.push(case);
            }
        }
        let last = groups.len().saturating_sub(1);
        for (index, group) in groups.iter().enumerate() {
            if let Some(&marker) = group.2.last()
                && self.kind(marker) == "case_statement"
                && index != last
            {
                return self.unsupported(
                    marker,
                    "a switch case that falls through into the next case",
                );
            }
        }
        self.targets.push(Target {
            break_label: label.clone(),
            continue_label: None,
            continued: false,
        });
        let result = (|| {
            let mut chain: Vec<Statement> = vec![];
            let mut default = None;
            let mut arms = vec![];
            for (values, is_default, statements) in &groups {
                let mut body = vec![];
                self.scopes.push(HashMap::new());
                let statements: Vec<_> = statements
                    .iter()
                    .copied()
                    .filter(|&s| self.kind(s) != "case_statement")
                    .collect();
                let lowered = statements
                    .into_iter()
                    .try_for_each(|s| self.statement(s, &mut body));
                self.scopes.pop();
                lowered?;
                if !matches!(
                    body.last(),
                    Some(Statement::Break { .. } | Statement::Return { .. })
                ) {
                    body.push(Statement::Break {
                        label: Some(label.clone()),
                    });
                }
                let mut test: Option<Expression> = None;
                for &v in values {
                    let (e, t) = self.expression(v, &mut vec![], false)?;
                    let Some(constant) = literal_value(&e) else {
                        return Err(self.error_at(v, "case label is not an integer constant"));
                    };
                    let _ = t;
                    let CType::Int { bits, signed } = ty else {
                        unreachable!()
                    };
                    let case =
                        fixed_literal(wrap(constant, bits, signed), bits, signed, self.span(v));
                    let equal = binary(
                        BinaryOp::Equal,
                        Expression::new(K::Name(temporary.clone()), self.span(v)),
                        case,
                        self.span(v),
                    );
                    test = Some(match test {
                        None => equal,
                        Some(previous) => binary(BinaryOp::Or, previous, equal, self.span(v)),
                    });
                }
                if *is_default {
                    if values.is_empty() {
                        default = Some(body);
                        continue;
                    }
                    // `case 1: default:` shares the default's body.
                    default = Some(body.clone());
                }
                if let Some(test) = test {
                    arms.push((test, body));
                }
            }
            let mut otherwise = default.unwrap_or_default();
            for (test, body) in arms.into_iter().rev() {
                otherwise = vec![Statement::If {
                    condition: test,
                    then_body: body,
                    else_body: otherwise,
                }];
            }
            chain.extend(otherwise);
            chain.push(Statement::Break {
                label: Some(label.clone()),
            });
            Ok(chain)
        })();
        self.targets.pop();
        out.push(Statement::While {
            condition: Expression::new(K::Literal(Literal::Boolean(true)), span),
            body: result?,
            label: Some(label),
        });
        Ok(())
    }

    fn temporary(&mut self) -> String {
        self.temporaries += 1;
        format!("__t{}", self.temporaries)
    }

    fn local(&mut self, n: NodeId, out: &mut Vec<Statement>) -> Result<()> {
        if self.storage(n)? {
            return self.unsupported(n, "a static local variable");
        }
        let base = self.base_type(n)?;
        for d in self.children(n) {
            if self
                .file
                .tree
                .node(d)
                .attribute("syntax_field")
                .and_then(AttributeValue::as_text)
                != Some("declarator")
            {
                continue;
            }
            let (declarator, value) = if self.kind(d) == "init_declarator" {
                (
                    self.required(d, "declarator")?,
                    Some(self.required(d, "value")?),
                )
            } else {
                (d, None)
            };
            let (name, ty) = self.declarator(declarator, base.clone())?;
            let name = name.ok_or_else(|| self.error_at(d, "declaration without a name"))?;
            if ty == CType::Void {
                return Err(self.error_at(d, "a variable cannot have type void"));
            }
            let value = match value {
                Some(v) => {
                    if self.kind(v) == "initializer_list" {
                        return self.unsupported(v, "an initializer list");
                    }
                    let (e, t) = self.expression(v, out, true)?;
                    self.convert(v, e, &t, &ty, false)?
                }
                None => zero(&ty, self.span(d))?,
            };
            // Bound after the initializer, which cannot see the new name.
            self.bind(d, &name, ty.clone())?;
            out.push(Statement::Let {
                name,
                value_type: Some(ty.value_type()),
                value,
                span: self.span(d),
            });
        }
        Ok(())
    }

    /// A C expression evaluated for its effect: assignments, increments,
    /// calls and comma lists. A value computed and discarded is evaluated too.
    fn effect(&mut self, n: NodeId, out: &mut Vec<Statement>) -> Result<()> {
        let hoist = true;
        match self.kind(n) {
            "parenthesized_expression" => {
                let inner = self.children(n).first().copied().context("expression")?;
                self.effect(inner, out)
            }
            "comma_expression" => {
                self.effect(self.required(n, "left")?, out)?;
                self.effect(self.required(n, "right")?, out)
            }
            "assignment_expression" => {
                let op = self.operator(n)?;
                let left = self.required(n, "left")?;
                let right = self.required(n, "right")?;
                let compound = match op {
                    "=" => None,
                    _ => Some(
                        c_binary(op.trim_end_matches('='))
                            .ok_or_else(|| self.error_at(n, &format!("unknown operator {op}")))?,
                    ),
                };
                let (value, value_type) = self.expression(right, out, hoist)?;
                self.assign(n, left, compound, value, value_type, out)
            }
            "update_expression" => {
                let op = self.operator(n)?;
                let target = self.required(n, "argument")?;
                let one = fixed_literal(1, 32, true, self.span(n));
                let op = if op == "++" {
                    BinaryOp::Add
                } else {
                    BinaryOp::Subtract
                };
                self.assign(n, target, Some(op), one, CType::INT, out)
            }
            "cast_expression"
                if self
                    .field(n, "type")
                    .is_some_and(|t| self.type_descriptor(t).ok() == Some(CType::Void)) =>
            {
                let value = self.required(n, "value")?;
                self.effect(value, out)
            }
            _ => {
                let (value, _) = self.expression(n, out, hoist)?;
                if !matches!(value.kind, K::Name(_) | K::Literal(_)) {
                    out.push(Statement::Evaluate { value });
                }
                Ok(())
            }
        }
    }

    /// `target op= value` (or `target = value` when `op` is `None`).
    fn assign(
        &mut self,
        n: NodeId,
        target: NodeId,
        op: Option<BinaryOp>,
        value: Expression,
        value_type: CType,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let span = self.span(n);
        match self.kind(target) {
            "parenthesized_expression" => {
                let inner = self
                    .children(target)
                    .first()
                    .copied()
                    .context("expression")?;
                self.assign(n, inner, op, value, value_type, out)
            }
            "identifier" => {
                let name = self.text(target).to_string();
                let ty = self.lookup(&name).cloned().ok_or_else(|| {
                    self.error_at(target, &format!("`{name}` is not a variable in scope"))
                })?;
                let value = match op {
                    None => self.convert(n, value, &value_type, &ty, false)?,
                    Some(op) => {
                        let current = Expression::new(K::Name(name.clone()), span);
                        let (result, result_type) =
                            self.arithmetic(n, op, current, ty.clone(), value, value_type)?;
                        self.convert(n, result, &result_type, &ty, true)?
                    }
                };
                out.push(Statement::Assign { name, value, span });
                Ok(())
            }
            "pointer_expression" | "subscript_expression" => {
                let (address, element) = self.address(target, out, true)?;
                let address = if op.is_some() {
                    // Evaluated once, as C evaluates the target once.
                    let temporary = self.temporary().replacen("__t", "__a", 1);
                    out.push(Statement::Let {
                        name: temporary.clone(),
                        value_type: Some(ValueType::Pointer),
                        value: address,
                        span,
                    });
                    Expression::new(K::Name(temporary), span)
                } else {
                    address
                };
                let value = match op {
                    None => self.convert(n, value, &value_type, &element, false)?,
                    Some(op) => {
                        let current = self.load(address.clone(), &element, span)?;
                        let (result, result_type) =
                            self.arithmetic(n, op, current, element.clone(), value, value_type)?;
                        self.convert(n, result, &result_type, &element, true)?
                    }
                };
                self.store(n, address, &element, value, out)
            }
            _ => self.unsupported(target, "assignment to this kind of target"),
        }
    }

    fn storable(&self, n: NodeId, element: &CType) -> Result<ValueType> {
        Ok(match element {
            CType::Int { .. } | CType::Pointer(_) => element.value_type(),
            CType::Bool => ValueType::Fixed {
                bits: 8,
                signedness: Signedness::Unsigned,
            },
            _ => return Err(self.error_at(n, "dereferences a pointer to void")),
        })
    }

    fn order(value_type: ValueType) -> Option<ByteOrder> {
        match value_type {
            ValueType::Fixed { bits, .. } if bits <= 8 => None,
            _ => Some(ORDER),
        }
    }

    fn load(&self, address: Expression, element: &CType, span: Span) -> Result<Expression> {
        let value_type = match element {
            CType::Int { .. } | CType::Pointer(_) => element.value_type(),
            CType::Bool => ValueType::Fixed {
                bits: 8,
                signedness: Signedness::Unsigned,
            },
            _ => bail!("dereferences a pointer to void"),
        };
        let load = Expression::new(
            K::Load {
                value_type,
                address: Box::new(address),
                order: Self::order(value_type),
            },
            span,
        );
        Ok(if *element == CType::Bool {
            Expression::new(
                K::Convert {
                    to: ValueType::Boolean,
                    value: Box::new(load),
                },
                span,
            )
        } else {
            load
        })
    }

    fn store(
        &self,
        n: NodeId,
        address: Expression,
        element: &CType,
        value: Expression,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let value_type = self.storable(n, element)?;
        let value = if *element == CType::Bool {
            Expression::new(
                K::Convert {
                    to: value_type,
                    value: Box::new(value),
                },
                self.span(n),
            )
        } else {
            value
        };
        out.push(Statement::Store {
            address,
            value,
            order: Self::order(value_type),
        });
        Ok(())
    }

    /// The address a `*p` or `p[i]` designates, and the type stored there.
    fn address(
        &mut self,
        n: NodeId,
        out: &mut Vec<Statement>,
        hoist: bool,
    ) -> Result<(Expression, CType)> {
        match self.kind(n) {
            "parenthesized_expression" => {
                let inner = self.children(n).first().copied().context("expression")?;
                self.address(inner, out, hoist)
            }
            "pointer_expression" if self.operator(n)? == "*" => {
                let argument = self.required(n, "argument")?;
                let (pointer, ty) = self.expression(argument, out, hoist)?;
                let CType::Pointer(element) = ty else {
                    return Err(self.error_at(n, "dereferences a value that is not a pointer"));
                };
                Ok((pointer, *element))
            }
            "subscript_expression" => {
                let array = self.required(n, "argument")?;
                let index = self.required(n, "index")?;
                let (a, at) = self.expression(array, out, hoist)?;
                let (i, it) = self.expression(index, out, hoist)?;
                let (pointer, element, index, index_type) = match (at, it) {
                    (CType::Pointer(e), it) if it.is_integer() => (a, *e, i, it),
                    (at, CType::Pointer(e)) if at.is_integer() => (i, *e, a, at),
                    _ => return Err(self.error_at(n, "subscript needs a pointer and an integer")),
                };
                let address =
                    self.offset(n, pointer, &element, index, &index_type, BinaryOp::Add)?;
                Ok((address, element))
            }
            _ => self.unsupported(n, "this kind of memory access"),
        }
    }

    /// `pointer ± index` in units of `element`.
    fn offset(
        &self,
        n: NodeId,
        pointer: Expression,
        element: &CType,
        index: Expression,
        index_type: &CType,
        op: BinaryOp,
    ) -> Result<Expression> {
        let span = self.span(n);
        let size = element
            .size()
            .ok_or_else(|| self.error_at(n, "pointer arithmetic on a pointer to void"))?;
        let index = self.convert(n, index, index_type, &CType::PTRDIFF_T, false)?;
        let bytes = if size == 1 {
            index
        } else if let Some(v) = literal_value(&index) {
            fixed_literal(wrap(v * i128::from(size), 64, true), 64, true, span)
        } else {
            binary(
                BinaryOp::Multiply,
                index,
                fixed_literal(i128::from(size), 64, true, span),
                span,
            )
        };
        if literal_value(&bytes) == Some(0) {
            return Ok(pointer);
        }
        Ok(binary(op, pointer, bytes, span))
    }

    fn condition(&mut self, n: NodeId, out: &mut Vec<Statement>) -> Result<Expression> {
        let n = if self.kind(n) == "parenthesized_expression" {
            self.children(n).first().copied().context("condition")?
        } else {
            n
        };
        if self.kind(n) == "comma_expression" {
            return self.unsupported(n, "a comma operator inside a condition");
        }
        let hoist = true;
        let (e, t) = self.expression(n, out, hoist)?;
        self.truth(n, e, &t)
    }

    /// An expression as a semantic Boolean, as C tests a scalar against zero.
    fn truth(&self, n: NodeId, e: Expression, t: &CType) -> Result<Expression> {
        let span = self.span(n);
        Ok(match t {
            CType::Bool | CType::Truth => e,
            CType::Int { bits, signed } => binary(
                BinaryOp::NotEqual,
                e,
                fixed_literal(0, *bits, *signed, span),
                span,
            ),
            CType::Pointer(_) => binary(BinaryOp::NotEqual, e, null(span), span),
            CType::Void => return Err(self.error_at(n, "a void value used as a condition")),
        })
    }

    /// Converts `e` of C type `from` to `to`. `explicit` is a cast (or the
    /// conversion back after a compound assignment), which may turn integers
    /// into pointers and back.
    fn convert(
        &self,
        n: NodeId,
        e: Expression,
        from: &CType,
        to: &CType,
        explicit: bool,
    ) -> Result<Expression> {
        let span = e.span;
        if from == to {
            return Ok(e);
        }
        Ok(match (from, to) {
            (CType::Int { .. } | CType::Bool | CType::Truth, CType::Int { bits, signed }) => {
                if let Some(v) = literal_value(&e) {
                    fixed_literal(wrap(v, *bits, *signed), *bits, *signed, span)
                } else {
                    Expression::new(
                        K::Convert {
                            to: to.value_type(),
                            value: Box::new(e),
                        },
                        span,
                    )
                }
            }
            (CType::Int { .. }, CType::Bool) => {
                if let Some(v) = literal_value(&e) {
                    Expression::new(K::Literal(Literal::Boolean(v != 0)), span)
                } else {
                    Expression::new(
                        K::Convert {
                            to: ValueType::Boolean,
                            value: Box::new(e),
                        },
                        span,
                    )
                }
            }
            (CType::Truth, CType::Bool) | (CType::Bool, CType::Truth) => e,
            (CType::Pointer(_), CType::Bool) => self.truth(n, e, from)?,
            (CType::Pointer(_), CType::Pointer(_)) => e,
            (CType::Int { .. }, CType::Pointer(_)) if literal_value(&e) == Some(0) => null(span),
            (CType::Int { .. }, CType::Pointer(_)) if explicit => Expression::new(
                K::Convert {
                    to: ValueType::Pointer,
                    value: Box::new(e),
                },
                span,
            ),
            (CType::Pointer(_), CType::Int { .. }) if explicit => Expression::new(
                K::Convert {
                    to: to.value_type(),
                    value: Box::new(e),
                },
                span,
            ),
            (_, CType::Void) if explicit => e,
            _ => {
                return Err(self.error_at(
                    n,
                    &format!(
                        "cannot convert {} to {} implicitly",
                        describe(from),
                        describe(to)
                    ),
                ));
            }
        })
    }

    /// `left op right` for arithmetic and bitwise operators, with C's conversions.
    fn arithmetic(
        &self,
        n: NodeId,
        op: BinaryOp,
        left: Expression,
        lt: CType,
        right: Expression,
        rt: CType,
    ) -> Result<(Expression, CType)> {
        let span = self.span(n);
        match (op, &lt, &rt) {
            (BinaryOp::Add | BinaryOp::Subtract, CType::Pointer(e), it) if it.is_integer() => {
                let e = (**e).clone();
                Ok((self.offset(n, left, &e, right, it, op)?, lt))
            }
            (BinaryOp::Add, it, CType::Pointer(e)) if it.is_integer() => {
                let e = (**e).clone();
                Ok((self.offset(n, right, &e, left, it, op)?, rt))
            }
            (BinaryOp::Subtract, CType::Pointer(a), CType::Pointer(b)) => {
                if a != b {
                    return Err(self.error_at(n, "subtracts pointers to different types"));
                }
                let size = a
                    .size()
                    .ok_or_else(|| self.error_at(n, "pointer arithmetic on a pointer to void"))?;
                let difference = binary(
                    BinaryOp::Subtract,
                    self.convert(n, left, &lt, &CType::PTRDIFF_T, true)?,
                    self.convert(n, right, &rt, &CType::PTRDIFF_T, true)?,
                    span,
                );
                let elements = if size == 1 {
                    difference
                } else {
                    binary(
                        BinaryOp::Divide,
                        difference,
                        fixed_literal(i128::from(size), 64, true, span),
                        span,
                    )
                };
                Ok((elements, CType::PTRDIFF_T))
            }
            (BinaryOp::ShiftLeft | BinaryOp::ShiftRight, a, b)
                if a.is_integer() && b.is_integer() =>
            {
                let (pa, pb) = (promote(a), promote(b));
                let left = self.convert(n, left, a, &pa, false)?;
                let right = self.convert(n, right, b, &pb, false)?;
                Ok((binary(op, left, right, span), pa))
            }
            (_, a, b) if a.is_integer() && b.is_integer() => {
                let ty = common(a, b);
                let left = self.convert(n, left, a, &ty, false)?;
                let right = self.convert(n, right, b, &ty, false)?;
                if let (BinaryOp::Divide | BinaryOp::Remainder, Some(0)) =
                    (op, literal_value(&right))
                {
                    return Err(self.error_at(n, "divides by zero"));
                }
                Ok((binary(op, left, right, span), ty))
            }
            _ => Err(self.error_at(
                n,
                &format!(
                    "operator is not defined for {} and {}",
                    describe(&lt),
                    describe(&rt)
                ),
            )),
        }
    }

    /// Lowers an expression to a value, putting any statements it needs first
    /// (a `?:`, an assignment or an increment) into `out`. `hoist` is false
    /// where the expression runs only conditionally (the right of `&&` or
    /// `||`, a branch of `?:`, the operand of `sizeof`): there such parts
    /// cannot run first, and are errors. Elsewhere running them first is
    /// exact, since C leaves their order against the rest of the expression
    /// unspecified and no local variable's address can be taken.
    fn expression(
        &mut self,
        n: NodeId,
        out: &mut Vec<Statement>,
        hoist: bool,
    ) -> Result<(Expression, CType)> {
        let span = self.span(n);
        match self.kind(n) {
            "parenthesized_expression" => {
                let inner = self.children(n).first().copied().context("expression")?;
                self.expression(inner, out, hoist)
            }
            "number_literal" => self.number(n),
            "char_literal" => self.character(n),
            "true" | "false" => Ok((
                Expression::new(K::Literal(Literal::Boolean(self.kind(n) == "true")), span),
                CType::Bool,
            )),
            "null" => Ok((null(span), CType::Pointer(Box::new(CType::Void)))),
            "identifier" => {
                let name = self.text(n);
                match self.lookup(name) {
                    Some(t) => Ok((Expression::new(K::Name(name.into()), span), t.clone())),
                    None if self.unit.signatures.contains_key(name) => {
                        self.unsupported(n, "a function used as a value")
                    }
                    None => Err(self.error_at(n, &format!("`{name}` is not declared"))),
                }
            }
            "binary_expression" => {
                let op_text = self.operator(n)?;
                let op = c_binary(op_text)
                    .ok_or_else(|| self.error_at(n, &format!("unknown operator {op_text}")))?;
                let left = self.required(n, "left")?;
                let right = self.required(n, "right")?;
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    let (l, lt) = self.expression(left, out, hoist)?;
                    let l = self.truth(left, l, &lt)?;
                    // The right side runs only sometimes: nothing in it may be hoisted.
                    let (r, rt) = self.expression(right, out, false)?;
                    let r = self.truth(right, r, &rt)?;
                    return Ok((binary(op, l, r, span), CType::Truth));
                }
                let (l, lt) = self.expression(left, out, hoist)?;
                let (r, rt) = self.expression(right, out, hoist)?;
                match op {
                    BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual => {
                        let (l, r) = match (&lt, &rt) {
                            (a, b) if a.is_integer() && b.is_integer() => {
                                let ty = common(a, b);
                                (
                                    self.convert(left, l, a, &ty, false)?,
                                    self.convert(right, r, b, &ty, false)?,
                                )
                            }
                            (CType::Pointer(_), CType::Pointer(_)) => (l, r),
                            (CType::Pointer(_), b)
                                if literal_value(&r) == Some(0) && b.is_integer() =>
                            {
                                (l, null(span))
                            }
                            (a, CType::Pointer(_))
                                if literal_value(&l) == Some(0) && a.is_integer() =>
                            {
                                (null(span), r)
                            }
                            _ => {
                                return Err(self.error_at(
                                    n,
                                    &format!("compares {} with {}", describe(&lt), describe(&rt)),
                                ));
                            }
                        };
                        Ok((binary(op, l, r, span), CType::Truth))
                    }
                    _ => self.arithmetic(n, op, l, lt, r, rt),
                }
            }
            "unary_expression" => {
                let op = self.operator(n)?;
                let argument = self.required(n, "argument")?;
                let (e, t) = self.expression(argument, out, hoist)?;
                match op {
                    "!" => {
                        let e = self.truth(argument, e, &t)?;
                        Ok((
                            Expression::new(
                                K::Unary {
                                    op: UnaryOp::Not,
                                    operand: Box::new(e),
                                },
                                span,
                            ),
                            CType::Truth,
                        ))
                    }
                    "-" | "~" | "+" if t.is_integer() => {
                        let p = promote(&t);
                        let e = self.convert(argument, e, &t, &p, false)?;
                        if op == "+" {
                            return Ok((e, p));
                        }
                        if op == "-"
                            && let Some(v) = literal_value(&e)
                            && let CType::Int { bits, signed } = p
                        {
                            return Ok((
                                fixed_literal(wrap(-v, bits, signed), bits, signed, span),
                                p,
                            ));
                        }
                        Ok((
                            Expression::new(
                                K::Unary {
                                    op: if op == "-" {
                                        UnaryOp::Negate
                                    } else {
                                        UnaryOp::BitNot
                                    },
                                    operand: Box::new(e),
                                },
                                span,
                            ),
                            p,
                        ))
                    }
                    _ => Err(self.error_at(
                        n,
                        &format!("operator {op} is not defined for {}", describe(&t)),
                    )),
                }
            }
            "pointer_expression" => {
                if self.operator(n)? == "&" {
                    let argument = self.required(n, "argument")?;
                    let inner = if self.kind(argument) == "parenthesized_expression" {
                        self.children(argument).first().copied().unwrap_or(argument)
                    } else {
                        argument
                    };
                    if matches!(
                        self.kind(inner),
                        "subscript_expression" | "pointer_expression"
                    ) {
                        let (address, element) = self.address(inner, out, hoist)?;
                        return Ok((address, CType::Pointer(Box::new(element))));
                    }
                    return self.unsupported(n, "taking the address of a variable");
                }
                let (address, element) = self.address(n, out, hoist)?;
                let value = self
                    .load(address, &element, span)
                    .map_err(|e| self.error_at(n, &e.to_string()))?;
                Ok((value, element))
            }
            "subscript_expression" => {
                let (address, element) = self.address(n, out, hoist)?;
                let value = self
                    .load(address, &element, span)
                    .map_err(|e| self.error_at(n, &e.to_string()))?;
                Ok((value, element))
            }
            "cast_expression" => {
                let to = self.type_descriptor(self.required(n, "type")?)?;
                let value = self.required(n, "value")?;
                let (e, from) = self.expression(value, out, hoist)?;
                if to == CType::Void {
                    return self.unsupported(n, "a cast to void inside an expression");
                }
                if to == CType::Bool {
                    let e = self.convert(value, e, &from, &CType::Bool, true)?;
                    return Ok((e, CType::Bool));
                }
                Ok((self.convert(value, e, &from, &to, true)?, to))
            }
            "sizeof_expression" => {
                let ty = match self.field(n, "type") {
                    Some(t) => self.type_descriptor(t)?,
                    None => {
                        let value = self.required(n, "value")?;
                        // Typed only: sizeof does not evaluate its operand.
                        self.expression(value, &mut vec![], false)?.1
                    }
                };
                let size = ty
                    .size()
                    .ok_or_else(|| self.error_at(n, "sizeof an incomplete type"))?;
                Ok((
                    fixed_literal(i128::from(size), 64, false, span),
                    CType::SIZE_T,
                ))
            }
            "call_expression" => {
                let function = self.required(n, "function")?;
                if self.kind(function) != "identifier" {
                    return self
                        .unsupported(function, "a call through anything but a function name");
                }
                let name = self.text(function).to_string();
                if self.lookup(&name).is_some() {
                    return self.unsupported(function, "a call through a variable");
                }
                let signature = self.unit.signatures.get(&name).cloned().ok_or_else(|| {
                    self.error_at(
                        function,
                        &format!("calls `{name}`, which is not declared in the input (C library functions are not available)"),
                    )
                })?;
                if name == "main" {
                    return self.unsupported(n, "calling `main`");
                }
                let arguments_node = self.required(n, "arguments")?;
                let arguments = self.children(arguments_node);
                if arguments.len() != signature.parameters.len() {
                    return Err(self.error_at(
                        n,
                        &format!(
                            "calls `{name}` with {} arguments; it takes {}",
                            arguments.len(),
                            signature.parameters.len()
                        ),
                    ));
                }
                let mut lowered = vec![];
                for (argument, parameter) in arguments.iter().zip(&signature.parameters) {
                    let (e, t) = self.expression(*argument, out, hoist)?;
                    lowered.push(self.convert(*argument, e, &t, parameter, false)?);
                }
                self.unit
                    .called
                    .entry(name.clone())
                    .or_insert((self.file_index, self.file.tree.node(n).span));
                Ok((
                    Expression::new(
                        K::Call {
                            function: name,
                            arguments: lowered,
                        },
                        span,
                    ),
                    signature.ret,
                ))
            }
            "conditional_expression" => {
                if !hoist {
                    return self.unsupported(
                        n,
                        "`?:` where other parts of the expression have effects or only run conditionally",
                    );
                }
                let condition = self.required(n, "condition")?;
                let (c, ct) = self.expression(condition, out, true)?;
                let c = self.truth(condition, c, &ct)?;
                let mut then_body = vec![];
                let mut else_body = vec![];
                let consequence = self.required(n, "consequence")?;
                let alternative = self.required(n, "alternative")?;
                let (a, at) = self.expression(consequence, &mut then_body, false)?;
                let (b, bt) = self.expression(alternative, &mut else_body, false)?;
                let ty = match (&at, &bt) {
                    (x, y) if x.is_integer() && y.is_integer() => common(x, y),
                    (CType::Pointer(_), CType::Pointer(_)) => at.clone(),
                    (CType::Pointer(_), y) if y.is_integer() && literal_value(&b) == Some(0) => {
                        at.clone()
                    }
                    (x, CType::Pointer(_)) if x.is_integer() && literal_value(&a) == Some(0) => {
                        bt.clone()
                    }
                    (CType::Void, CType::Void) => {
                        return self.unsupported(n, "a `?:` of void values");
                    }
                    _ => return Err(self.error_at(n, "`?:` branches have incompatible types")),
                };
                let a = self.convert(consequence, a, &at, &ty, false)?;
                let b = self.convert(alternative, b, &bt, &ty, false)?;
                let temporary = self.temporary();
                out.push(Statement::Let {
                    name: temporary.clone(),
                    value_type: Some(ty.value_type()),
                    value: zero(&ty, span)?,
                    span,
                });
                then_body.push(Statement::Assign {
                    name: temporary.clone(),
                    value: a,
                    span,
                });
                else_body.push(Statement::Assign {
                    name: temporary.clone(),
                    value: b,
                    span,
                });
                out.push(Statement::If {
                    condition: c,
                    then_body,
                    else_body,
                });
                Ok((Expression::new(K::Name(temporary), span), ty))
            }
            "update_expression" | "assignment_expression" if !hoist => self.unsupported(
                n,
                "an assignment or increment inside an operand that only runs conditionally",
            ),
            "update_expression" => {
                let op = self.operator(n)?;
                let target = self.required(n, "argument")?;
                let postfix = self.tokens(n).first() == Some(&target);
                let target = if self.kind(target) == "parenthesized_expression" {
                    self.children(target)
                        .first()
                        .copied()
                        .context("expression")?
                } else {
                    target
                };
                if self.kind(target) != "identifier" {
                    return self.unsupported(n, "an increment of memory used as a value");
                }
                let name = self.text(target).to_string();
                let ty = self.lookup(&name).cloned().ok_or_else(|| {
                    self.error_at(target, &format!("`{name}` is not a variable in scope"))
                })?;
                // C leaves the order of this write against other reads of the
                // variable in the expression undefined, so writing it first is exact.
                let old = if postfix {
                    let temporary = self.temporary();
                    out.push(Statement::Let {
                        name: temporary.clone(),
                        value_type: Some(ty.value_type()),
                        value: Expression::new(K::Name(name.clone()), span),
                        span,
                    });
                    Some(temporary)
                } else {
                    None
                };
                let one = fixed_literal(1, 32, true, span);
                let op = if op == "++" {
                    BinaryOp::Add
                } else {
                    BinaryOp::Subtract
                };
                self.assign(n, target, Some(op), one, CType::INT, out)?;
                Ok((Expression::new(K::Name(old.unwrap_or(name)), span), ty))
            }
            "assignment_expression" => {
                let target = self.required(n, "left")?;
                let target = if self.kind(target) == "parenthesized_expression" {
                    self.children(target)
                        .first()
                        .copied()
                        .context("expression")?
                } else {
                    target
                };
                if self.kind(target) != "identifier" {
                    return self.unsupported(n, "an assignment to memory used as a value");
                }
                self.effect(n, out)?;
                let name = self.text(target).to_string();
                let ty = self.lookup(&name).cloned().context("assigned variable")?;
                Ok((Expression::new(K::Name(name), span), ty))
            }
            "comma_expression" => self.unsupported(n, "a comma operator used as a value"),
            "string_literal" | "concatenated_string" => self.unsupported(n, "a string literal"),
            "field_expression" => self.unsupported(n, "a struct member access"),
            "compound_literal_expression" => self.unsupported(n, "a compound literal"),
            _ => self.unsupported(n, "this expression"),
        }
    }

    fn number(&self, n: NodeId) -> Result<(Expression, CType)> {
        let text = self.text(n).replace('\'', "");
        // The grammar folds a leading minus into the literal: `-7` is unary
        // minus applied to the literal 7.
        if let Some(magnitude) = text.strip_prefix('-') {
            let (e, t) = self.number_text(n, magnitude.trim_start())?;
            let p = promote(&t);
            let CType::Int { bits, signed } = p else {
                unreachable!()
            };
            let v = literal_value(&e).context("literal")?;
            return Ok((
                fixed_literal(wrap(-v, bits, signed), bits, signed, self.span(n)),
                p,
            ));
        }
        self.number_text(n, &text)
    }

    fn number_text(&self, n: NodeId, text: &str) -> Result<(Expression, CType)> {
        let lower = text.to_ascii_lowercase();
        let digits_end = lower
            .char_indices()
            .rev()
            .take_while(|(_, c)| matches!(c, 'u' | 'l'))
            .last()
            .map_or(lower.len(), |(i, _)| i);
        let (digits, suffix) = lower.split_at(digits_end);
        if lower.contains(['.', 'p']) || (lower.contains('e') && !lower.starts_with("0x")) {
            return self.unsupported(n, "a floating-point number");
        }
        let (radix, body) = if let Some(hex) = digits.strip_prefix("0x") {
            (16, hex)
        } else if let Some(bin) = digits.strip_prefix("0b") {
            (2, bin)
        } else if digits.len() > 1 && digits.starts_with('0') {
            (8, &digits[1..])
        } else {
            (10, digits)
        };
        let value = u128::from_str_radix(body, radix)
            .map_err(|_| self.error_at(n, &format!("invalid integer literal `{text}`")))?;
        let unsigned_suffix = suffix.contains('u');
        let longs = suffix.matches('l').count();
        let decimal = radix == 10;
        // C11 6.4.4.1: the first type in the list that holds the value.
        let mut candidates: Vec<CType> = vec![];
        let int = |bits, signed| CType::Int { bits, signed };
        if longs == 0 {
            if !unsigned_suffix {
                candidates.push(int(32, true));
            }
            if unsigned_suffix || !decimal {
                candidates.push(int(32, false));
            }
        }
        if !unsigned_suffix {
            candidates.push(int(64, true));
        }
        if unsigned_suffix || !decimal {
            candidates.push(int(64, false));
        }
        for candidate in candidates {
            let CType::Int { bits, signed } = candidate else {
                unreachable!()
            };
            let max = if signed {
                (1u128 << (bits - 1)) - 1
            } else {
                (1u128 << bits) - 1
            };
            if value <= max {
                return Ok((
                    fixed_literal(value as i128, bits, signed, self.span(n)),
                    candidate,
                ));
            }
        }
        Err(self.error_at(
            n,
            &format!("integer literal `{text}` is too large for any C integer type"),
        ))
    }

    fn character(&self, n: NodeId) -> Result<(Expression, CType)> {
        let text = self.text(n);
        if !text.starts_with('\'') {
            return self.unsupported(n, "a wide or Unicode character literal");
        }
        let inner = &text[1..text.len() - 1];
        let value: i128 = if let Some(escape) = inner.strip_prefix('\\') {
            match escape {
                "n" => 10,
                "t" => 9,
                "r" => 13,
                "0" => 0,
                "\\" => 92,
                "'" => 39,
                "\"" => 34,
                "?" => 63,
                "a" => 7,
                "b" => 8,
                "f" => 12,
                "v" => 11,
                _ if escape.starts_with('x') => i128::from_str_radix(&escape[1..], 16)
                    .map_err(|_| self.error_at(n, "invalid character escape"))?,
                _ if escape.chars().all(|c| c.is_digit(8)) && escape.len() <= 3 => {
                    i128::from_str_radix(escape, 8)
                        .map_err(|_| self.error_at(n, "invalid character escape"))?
                }
                _ => return self.unsupported(n, "this character escape"),
            }
        } else {
            let mut chars = inner.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii() => c as i128,
                _ => return self.unsupported(n, "a multi-byte character literal"),
            }
        };
        if value > 255 {
            return Err(self.error_at(n, "character escape out of range"));
        }
        // A char literal has type int and the value of a (signed) char.
        Ok((
            fixed_literal(wrap(value, 8, true), 32, true, self.span(n)),
            CType::INT,
        ))
    }
}
