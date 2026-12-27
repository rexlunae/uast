use super::*;
#[allow(unused_imports)]
use uast_core::AttributeKey;

/// A parameter's optional name, type, declaration node, and how its type
/// binds when an included header expands inside a namespace.
type ParameterInfo = (Option<String>, CType, NodeId, TypeBinding);

pub(crate) struct Lowering<'f, 'u> {
    pub(crate) file: &'f SourceFile<'f>,
    pub(crate) file_index: usize,
    pub(crate) base: u64,
    pub(crate) unit: &'u mut Unit,
    pub(crate) scopes: Vec<HashMap<String, Variable>>,
    pub(crate) targets: Vec<Target>,
    pub(crate) labels: usize,
    pub(crate) temporaries: usize,
    pub(crate) return_type: CType,
    /// Locals and parameters of the function being lowered whose address is
    /// taken, by declaration: they live in memory and are reached through a
    /// pointer.
    pub(crate) memory_locals: HashSet<NodeId>,
    /// Pointer bindings and static locals made so far in this function.
    pub(crate) pointers: usize,
    pub(crate) statics: usize,
    pub(crate) function_name: String,
    /// The C++ namespaces the item being lowered is in, outermost first.
    pub(crate) namespace: Vec<String>,
    /// Whether the item is in an unnamed namespace, private to its file.
    pub(crate) internal: bool,
    /// Whether the struct or union being read is a declaration of its tag
    /// alone (`struct T;`).
    pub(crate) forward: bool,
    /// The type the value of the expression at a node is used as, when the
    /// statement or expression around it says: what a call to a function
    /// declared nowhere returns ([`ExternUse::ret`]). `None` for a value
    /// discarded.
    pub(crate) demand: Option<(NodeId, Option<CType>)>,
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
            memory_locals: HashSet::new(),
            pointers: 0,
            statics: 0,
            function_name: String::new(),
            namespace: vec![],
            internal: false,
            forward: false,
            demand: None,
        }
    }

    // ---- syntax access ----

    pub(crate) fn kind(&self, n: NodeId) -> &str {
        self.file
            .tree
            .node(n)
            .attribute(AttributeKey::SyntaxKind)
            .and_then(AttributeValue::as_text)
            .unwrap_or("")
    }
    pub(crate) fn text(&self, n: NodeId) -> &'f str {
        let s = self.file.tree.node(n).span;
        &self.file.source[s.start as usize..s.end as usize]
    }
    pub(crate) fn span(&self, n: NodeId) -> Span {
        let s = self.file.tree.node(n).span;
        Span::new(s.start + self.base, s.end + self.base).unwrap_or(s)
    }
    /// Named children, without comments.
    pub(crate) fn children(&self, n: NodeId) -> Vec<NodeId> {
        let tree = self.file.tree;
        tree.node(n)
            .children
            .iter()
            .copied()
            .filter(|&c| {
                tree.node(c).attribute(AttributeKey::SyntaxNamed)
                    == Some(&AttributeValue::Flag(true))
                    && self.kind(c) != "comment"
            })
            .collect()
    }
    /// All syntax children, anonymous tokens included.
    pub(crate) fn tokens(&self, n: NodeId) -> Vec<NodeId> {
        let tree = self.file.tree;
        tree.node(n)
            .children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).attribute(AttributeKey::SyntaxKind).is_some())
            .collect()
    }
    pub(crate) fn field(&self, n: NodeId, field: &str) -> Option<NodeId> {
        let tree = self.file.tree;
        tree.node(n).children.iter().copied().find(|&c| {
            tree.node(c)
                .attribute(AttributeKey::SyntaxField)
                .and_then(AttributeValue::as_text)
                == Some(field)
        })
    }
    pub(crate) fn required(&self, n: NodeId, field: &str) -> Result<NodeId> {
        self.field(n, field)
            .ok_or_else(|| self.error_at(n, &format!("{} without {field}", self.kind(n))))
    }
    pub(crate) fn operator(&self, n: NodeId) -> Result<&'f str> {
        let op = self.required(n, "operator")?;
        Ok(self.text(op))
    }
    pub(crate) fn error_at(&self, n: NodeId, message: &str) -> Error {
        let (line, column) = position(self.file.source, self.file.tree.node(n).span.start);
        Error::Located {
            path: self.file.path.to_string(),
            line,
            column,
            message: message.to_string(),
        }
    }
    /// The error for a construct outside the supported subset.
    pub(crate) fn unsupported<T>(&self, n: NodeId, what: &str) -> Result<T> {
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

    pub(crate) fn top_level(&self) -> Result<(Vec<NodeId>, Vec<String>)> {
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
        let mut guards = vec![];
        self.flatten_guards(unit, &mut items, &mut guards)?;
        Ok((items, guards))
    }

    /// Top-level items, looking through include guards and recording the
    /// guard macros. Any other preprocessor conditional is an error.
    fn flatten_guards(
        &self,
        n: NodeId,
        out: &mut Vec<NodeId>,
        guards: &mut Vec<String>,
    ) -> Result<()> {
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
                guards.push(self.text(guard).trim().to_string());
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
        let (items, guards) = self.top_level()?;
        self.unit.file_paths.push(self.file.path.to_string());
        if !guards.is_empty() {
            self.unit.file_guards.insert(self.file_index, guards);
        }
        self.declare_items(&items)?;
        self.unit.next_file += 1;
        Ok(())
    }

    fn declare_items(&mut self, items: &[NodeId]) -> Result<()> {
        for &item in items {
            match self.kind(item) {
                "namespace_definition" => {
                    let (body, opened) = self.enter(item)?;
                    let declared = self.declare_items(&body);
                    self.leave(opened);
                    declared?;
                }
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
                    } else if self.kind(path) == "string_literal" {
                        // A quoted include names a file that must be part of
                        // the input; its declarations are read from that file,
                        // and its `static` declarations reach the units that
                        // include it.
                        let text = self.text(path);
                        let name = text
                            .strip_prefix('"')
                            .and_then(|rest| rest.strip_suffix('"'))
                            .unwrap_or(text);
                        let namespace = self.namespace.clone();
                        let order = self.unit.next_declaration_order();
                        self.unit
                            .quoted_includes
                            .entry(self.file_index)
                            .or_default()
                            .push(QuotedInclude {
                                name: name.to_string(),
                                namespace,
                                order,
                            });
                    }
                }
                "type_definition" => self.typedef(item)?,
                "declaration" => self.prototype(item)?,
                "function_definition" => {
                    let outer = match self.definition_namespace(item)? {
                        Some(inner) => Some(std::mem::replace(&mut self.namespace, inner)),
                        None => None,
                    };
                    let declaration_namespace = self.namespace.clone();
                    let signature = self.function_signature(item);
                    if let Some(outer) = outer {
                        self.namespace = outer;
                    }
                    let (name, signature, is_static, absolute) = signature?;
                    if self.repeats_earlier_file(item) {
                        // Its signature still has to agree, and its linkage
                        // still has to count: an identical body can be
                        // private in one file and public in another.
                        self.declare_signature(item, &name, &signature)?;
                        self.unit.definitions.push(Definition {
                            file: self.file_index,
                            name,
                            signature,
                            is_static,
                        });
                        continue;
                    }
                    self.declare(
                        item,
                        &name,
                        signature,
                        is_static,
                        declaration_namespace,
                        absolute,
                    )?;
                }
                "comment" => {}
                "preproc_def" | "preproc_function_def" => {
                    return self.unsupported(item, "a macro definition");
                }
                "struct_specifier" | "union_specifier" => {
                    // `struct T;` alone declares `T` in this namespace,
                    // even when an enclosing one has a `T`.
                    self.forward = self.field(item, "body").is_none();
                    let declared = self.type_specifier(item);
                    self.forward = false;
                    declared?;
                }
                "enum_specifier" => return self.unsupported(item, "an enum type"),
                ";" => {}
                _ => return self.unsupported(item, "this top-level item"),
            }
        }
        Ok(())
    }

    pub(crate) fn definitions(&mut self) -> Result<()> {
        let (items, _) = self.top_level()?;
        self.define_items(&items)?;
        self.unit.next_file += 1;
        Ok(())
    }

    fn define_items(&mut self, items: &[NodeId]) -> Result<()> {
        for &item in items {
            match self.kind(item) {
                "function_definition"
                    if self
                        .unit
                        .repeated
                        .contains(&(self.file_index, self.span(item).start)) => {}
                "function_definition" => {
                    // Names in an out-of-line definition's body are looked
                    // up in the namespace of the function it defines.
                    let outer = match self.definition_namespace(item)? {
                        Some(inner) => Some(std::mem::replace(&mut self.namespace, inner)),
                        None => None,
                    };
                    let function = self.function(item);
                    if let Some(outer) = outer {
                        self.namespace = outer;
                    }
                    self.unit.functions.push(function?);
                }
                "namespace_definition" => {
                    let (body, opened) = self.enter(item)?;
                    let defined = self.define_items(&body);
                    self.leave(opened);
                    defined?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Whether `n` repeats, word for word, a definition first seen in an
    /// earlier file: the same header read into another translation unit.
    /// Such a repeat is noted, to be skipped when definitions are lowered.
    fn repeats_earlier_file(&mut self, n: NodeId) -> bool {
        // Keyed by the enclosing namespace and the leaves' text, so spaces
        // between tokens do not count but spaces inside a literal do.
        let mut text = self.namespace.join("::");
        // A literal is kept whole, as its source text.
        let mut pending = vec![n];
        while let Some(node) = pending.pop() {
            let children = &self.file.tree.node(node).children;
            let kind = self
                .file
                .tree
                .node(node)
                .attribute(AttributeKey::SyntaxKind)
                .and_then(AttributeValue::as_text);
            let literal = kind.is_some_and(|k| {
                matches!(
                    k,
                    "string_literal" | "char_literal" | "raw_string_literal" | "system_lib_string"
                )
            });
            // Whitespace between tokens (a leaf with no syntax kind) and
            // comments do not count.
            let between = match kind {
                None => self.text(node).trim().is_empty(),
                Some(kind) => kind == "comment",
            };
            if literal || (children.is_empty() && !between) {
                text.push('\u{1}');
                let leaf = self.text(node);
                text.push_str(leaf);
                // A kept constant's name is its value in this file: the same
                // words with another value are another definition.
                if let Some(constant) = self.file.constants.iter().find(|c| c.name == leaf) {
                    text.push('=');
                    text.push_str(&constant.value);
                }
            }
            if !literal {
                pending.extend(children.iter().rev().copied());
            }
        }
        match self.unit.definition_texts.get(&text) {
            Some(&file) if file != self.file_index => {
                self.unit
                    .repeated
                    .insert((self.file_index, self.span(n).start));
                true
            }
            Some(_) => false,
            None => {
                self.unit.definition_texts.insert(text, self.file_index);
                false
            }
        }
    }

    fn declare(
        &mut self,
        n: NodeId,
        name: &str,
        signature: Signature,
        is_static: bool,
        namespace: Vec<String>,
        bindings: TypeBindings,
    ) -> Result<()> {
        self.declare_signature(n, name, &signature)?;
        if is_static {
            let functions = self
                .unit
                .static_functions
                .entry(self.file_index)
                .or_default();
            if !functions.iter().any(|function| {
                function.name.as_str() == name
                    && function.signature == signature
                    && function.namespace == namespace
                    && function.bindings == bindings
            }) {
                functions.push(StaticFunction {
                    name: name.into(),
                    signature: signature.clone(),
                    namespace,
                    bindings,
                });
            }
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
            self.unit.definitions.push(Definition {
                file: self.file_index,
                name: name.to_string(),
                signature,
                is_static,
            });
        }
        Ok(())
    }

    fn declare_signature(&mut self, n: NodeId, name: &str, signature: &Signature) -> Result<()> {
        if let Some(existing) = self.unit.signatures.get(name) {
            if existing != signature {
                return Err(self.error_at(
                    n,
                    &format!("`{name}` is declared again with a different type"),
                ));
            }
        } else {
            self.displace_constant(name);
            self.unit.signatures.insert(name.into(), signature.clone());
            self.unit
                .declared_at
                .insert(name.into(), (self.file_index, self.span(n)));
        }
        Ok(())
    }

    fn storage(&self, n: NodeId) -> Result<bool> {
        Ok(self.storage_class(n)?.0)
    }

    /// Whether a declaration is `static`, and whether it is `extern`.
    pub(crate) fn storage_class(&self, n: NodeId) -> Result<(bool, bool)> {
        let mut is_static = false;
        let mut is_extern = false;
        for child in self.children(n) {
            match self.kind(child) {
                "storage_class_specifier" => match self.text(child) {
                    "static" => is_static = true,
                    "extern" => is_extern = true,
                    "inline" => {}
                    _ => return self.unsupported(child, "this storage class"),
                },
                "attribute_specifier" | "attribute_declaration" | "ms_declspec_modifier" => {
                    return self.unsupported(child, "an attribute");
                }
                _ => {}
            }
        }
        Ok((is_static, is_extern))
    }

    fn typedef(&mut self, n: NodeId) -> Result<()> {
        let fixed = self.type_absolute(n)? || self.type_is_fixed_typedef(n)?;
        // A typedef keeps the tag scope its underlying type resolved in: an
        // alias of another movable typedef inherits that typedef's tag scope
        // instead of adopting this declaration's namespace, so a tag
        // shadowing only this namespace cannot capture the alias later.
        let namespace = match self.written_typedef(n)? {
            Some(typedef) => typedef.namespace.clone(),
            None => self.namespace.clone(),
        };
        let base = self.base_type(n)?;
        for declarator in self.children(n) {
            if self.field(n, "declarator").is_none() {
                break;
            }
            if self
                .file
                .tree
                .node(declarator)
                .attribute(AttributeKey::SyntaxField)
                .and_then(AttributeValue::as_text)
                != Some("declarator")
            {
                continue;
            }
            let (name, ty) = self.declarator(declarator, base.clone())?;
            let name = name.ok_or_else(|| self.error_at(declarator, "typedef without a name"))?;
            let name = self.qualified(&name);
            self.name_anonymous(&ty, &name);
            match self.unit.typedefs.get(&name) {
                Some(existing) if existing.ty != ty => {
                    return Err(self.error_at(
                        n,
                        &format!("typedef `{name}` is defined twice with different types"),
                    ));
                }
                Some(_) => {}
                None => {
                    self.unit.typedefs.insert(
                        name,
                        Typedef {
                            ty,
                            file: self.file_index,
                            namespace: namespace.clone(),
                            fixed,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    fn prototype(&mut self, n: NodeId) -> Result<()> {
        let (is_static, is_extern) = self.storage_class(n)?;
        // A constant a header defines is defined again in every unit that
        // reads it; the same text in a later file is the same constant.
        let constant = self.children(n).into_iter().any(|c| {
            self.kind(c) == "type_qualifier" && matches!(self.text(c), "const" | "constexpr")
        });
        // `const T *p` is a variable pointing at constants, not a constant.
        let pointer = self.children(n).into_iter().any(|c| {
            let declarator = match self.kind(c) {
                "init_declarator" => self.field(c, "declarator"),
                _ => Some(c),
            };
            declarator.is_some_and(|d| self.kind(d) == "pointer_declarator")
        });
        if constant && !pointer && !is_extern && self.repeats_earlier_file(n) {
            return Ok(());
        }
        let is_static = is_static || self.internal;
        let base = self.base_type(n)?;
        let ret_binding = self.type_binding(n)?;
        let declarators: Vec<_> = self
            .children(n)
            .into_iter()
            .filter(|&c| {
                self.file
                    .tree
                    .node(c)
                    .attribute(AttributeKey::SyntaxField)
                    .and_then(AttributeValue::as_text)
                    == Some("declarator")
            })
            .collect();
        for declarator in declarators {
            let Some(function) = self.function_declarator(declarator) else {
                if self
                    .children(n)
                    .into_iter()
                    .any(|c| self.kind(c) == "storage_class_specifier" && self.text(c) == "inline")
                {
                    return self.unsupported(n, "an inline variable");
                }
                self.global(declarator, base.clone(), is_extern, is_static)?;
                continue;
            };
            let ret = self.wrap_pointers(declarator, function, base.clone())?;
            let name_node = self.required(function, "declarator")?;
            if self.kind(name_node) != "identifier" {
                return self.unsupported(name_node, "this function name");
            }
            let name = self.qualified(self.text(name_node));
            let (parameters, pinned_parameters) =
                self.parameter_types(self.required(function, "parameters")?)?;
            let signature = Signature { parameters, ret };
            let is_static = is_static
                || self
                    .unit
                    .is_static_declaration(self.file_index, &name, &signature);
            let namespace = self.namespace.clone();
            self.declare(
                n,
                &name,
                signature,
                is_static,
                namespace,
                TypeBindings {
                    ret: ret_binding.clone(),
                    parameters: pinned_parameters,
                },
            )?;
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

    fn function_signature(&mut self, n: NodeId) -> Result<(String, Signature, bool, TypeBindings)> {
        let base = self.base_type(n)?;
        let ret_binding = self.type_binding(n)?;
        let declarator = self.required(n, "declarator")?;
        let function = self.function_declarator(declarator).ok_or_else(|| {
            self.error_at(
                declarator,
                "function definition without a function declarator",
            )
        })?;
        let ret = self.wrap_pointers(declarator, function, base)?;
        let name = self.function_name(function)?;
        let declared_static = self.storage(n)? || self.internal;
        let (parameters, pinned_parameters) =
            self.parameter_types(self.required(function, "parameters")?)?;
        let signature = Signature { parameters, ret };
        let is_static = declared_static
            || self
                .unit
                .is_static_declaration(self.file_index, &name, &signature);
        if name == "main" {
            if !signature.parameters.is_empty() {
                return self.unsupported(n, "`main` with arguments");
            }
            if signature.ret != CType::INT {
                return self.unsupported(n, "`main` that does not return int");
            }
        }
        Ok((
            name,
            signature,
            is_static,
            TypeBindings {
                ret: ret_binding,
                parameters: pinned_parameters,
            },
        ))
    }

    fn parameter_list(&mut self, n: NodeId) -> Result<Vec<ParameterInfo>> {
        let mut out = vec![];
        let items = self.children(n);
        for &p in &items {
            match self.kind(p) {
                "parameter_declaration" => {
                    self.storage(p)?;
                    let binding = self.type_binding(p)?;
                    let base = self.base_type(p)?;
                    match self.field(p, "declarator") {
                        Some(d) => {
                            let (name, ty) = self.declarator(d, base)?;
                            // A parameter declared as an array is a pointer.
                            let ty = match ty {
                                CType::Array { element, .. } | CType::Unsized(element) => {
                                    CType::Pointer(element)
                                }
                                ty => ty,
                            };
                            out.push((name, ty, p, binding));
                        }
                        None => out.push((None, base, p, binding)),
                    }
                }
                "variadic_parameter" => return self.unsupported(p, "a variadic function"),
                _ => return self.unsupported(p, "this parameter"),
            }
        }
        if out.len() == 1 && out[0].0.is_none() && out[0].1 == CType::Void {
            return Ok(vec![]);
        }
        // `()` takes no arguments, as in C++ and C23. (Before C23 it left the
        // parameters unstated; a call that passes any is then refused, since
        // its argument count does not match.)
        if items.is_empty() {
            return Ok(vec![]);
        }
        for (_, ty, p, _) in &out {
            if *ty == CType::Void {
                return self.unsupported(*p, "a void parameter");
            }
            if let CType::Record(_) = ty
                && self.unit.layout(ty).is_none()
            {
                return Err(
                    self.error_at(*p, "a parameter of a struct or union type not yet defined")
                );
            }
        }
        Ok(out)
    }

    fn parameter_types(&mut self, n: NodeId) -> Result<(Vec<CType>, Vec<TypeBinding>)> {
        let mut types = vec![];
        let mut bindings = vec![];
        for (_, ty, _, binding) in self.parameter_list(n)? {
            types.push(ty);
            bindings.push(binding);
        }
        Ok((types, bindings))
    }

    // ---- types ----

    /// Whether a declaration's type is written with a leading `::`, naming a
    /// global tag rather than one looked up in an including namespace. A
    /// struct or union specifier carries the written name inside it, as in
    /// `struct ::T`.
    fn type_absolute(&self, n: NodeId) -> Result<bool> {
        let ty = self.required(n, "type")?;
        let name = match self.kind(ty) {
            "type_identifier" | "qualified_identifier" => ty,
            "struct_specifier" | "union_specifier" => match self.field(ty, "name") {
                Some(name)
                    if matches!(self.kind(name), "type_identifier" | "qualified_identifier") =>
                {
                    name
                }
                _ => return Ok(false),
            },
            _ => return Ok(false),
        };
        self.is_absolute(name)
    }

    /// The typedef a declaration's type is written through, if it names one.
    fn written_typedef(&self, n: NodeId) -> Result<Option<&Typedef>> {
        let ty = self.required(n, "type")?;
        if !matches!(self.kind(ty), "type_identifier" | "qualified_identifier") {
            return Ok(None);
        }
        let Some(name) = self.resolve(ty, |unit, name| {
            unit.typedefs.contains_key(name) || unit.tags.contains_key(name)
        })?
        else {
            return Ok(None);
        };
        Ok(self.unit.typedefs.get(&name))
    }

    /// Whether a declaration's type is written through a typedef whose
    /// binding stays where it was declared instead of moving with the file
    /// when an included header expands inside a namespace: a typedef the
    /// current file did not declare, or one whose underlying type is itself
    /// fixed. A typedef a header declares itself moves with the header, so
    /// the record it aliases rebinds in the including namespace.
    fn type_is_fixed_typedef(&self, n: NodeId) -> Result<bool> {
        Ok(self
            .written_typedef(n)?
            .is_some_and(|typedef| typedef.file != self.file_index || typedef.fixed))
    }

    /// How a declaration's type binds when an included header expands inside
    /// a namespace: pinned where written, or rebound from the namespace its
    /// written name binds in — the declaration's own namespace for a tag, or
    /// the declaration namespace of a movable typedef written there.
    fn type_binding(&self, n: NodeId) -> Result<TypeBinding> {
        if self.type_absolute(n)? {
            return Ok(TypeBinding::Pinned);
        }
        match self.written_typedef(n)? {
            Some(typedef) if typedef.file != self.file_index || typedef.fixed => {
                Ok(TypeBinding::Pinned)
            }
            Some(typedef) => Ok(TypeBinding::Rebind {
                namespace: typedef.namespace.clone(),
            }),
            None => Ok(TypeBinding::Rebind {
                namespace: self.namespace.clone(),
            }),
        }
    }

    /// The type named by a declaration's specifiers (`type` field and qualifiers).
    pub(crate) fn base_type(&mut self, n: NodeId) -> Result<CType> {
        for child in self.children(n) {
            if self.kind(child) == "type_qualifier" && self.text(child) == "volatile" {
                return self.unsupported(child, "a volatile type");
            }
        }
        let ty = self.required(n, "type")?;
        self.type_specifier(ty)
    }

    pub(crate) fn type_specifier(&mut self, n: NodeId) -> Result<CType> {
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
            // A C++ struct's tag names its type, as a typedef does.
            "type_identifier" | "qualified_identifier" => {
                match self.resolve(n, |unit, name| {
                    unit.typedefs.contains_key(name) || unit.tags.contains_key(name)
                })? {
                    Some(name) => Ok(match self.unit.typedefs.get(&name) {
                        Some(t) => t.ty.clone(),
                        None => CType::Record(self.unit.tags[&name]),
                    }),
                    None => self.unsupported(
                        n,
                        "a type that is neither built in nor a typedef in the input",
                    ),
                }
            }
            "struct_specifier" | "union_specifier" => self.record_specifier(n),
            "enum_specifier" => self.unsupported(n, "an enum type"),
            _ => self.unsupported(n, "this type"),
        }
    }

    /// Name and type of a declarator applied to `base`.
    pub(crate) fn declarator(&mut self, n: NodeId, base: CType) -> Result<(Option<String>, CType)> {
        match self.kind(n) {
            "identifier" | "type_identifier" | "field_identifier" => {
                Ok((Some(self.text(n).into()), base))
            }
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
            "array_declarator" | "abstract_array_declarator" => {
                let ty = self.array_declarator(n, base)?;
                match self.field(n, "declarator") {
                    Some(inner) => self.declarator(inner, ty),
                    None => Ok((None, ty)),
                }
            }
            "function_declarator" | "abstract_function_declarator" => {
                self.unsupported(n, "a function pointer")
            }
            _ => self.unsupported(n, "this declarator"),
        }
    }

    pub(crate) fn type_descriptor(&mut self, n: NodeId) -> Result<CType> {
        let base = self.base_type(n)?;
        match self.field(n, "declarator") {
            Some(d) => Ok(self.declarator(d, base)?.1),
            None => Ok(base),
        }
    }

    // ---- functions and statements ----

    pub(crate) fn lookup(&self, name: &str) -> Option<&Variable> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    /// Rejects a name the translation makes up for itself.
    pub(crate) fn reserved(&self, n: NodeId, name: &str) -> Result<()> {
        if ["__t", "__a", "__p", "__s", "__v", "__anon"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            return self.unsupported(
                n,
                "a name starting with `__t`, `__a`, `__p`, `__s`, `__v` or `__anon`, which the translation reserves",
            );
        }
        Ok(())
    }

    fn bind(&mut self, n: NodeId, name: &str, variable: Variable) -> Result<()> {
        self.reserved(n, name)?;
        let scope = self.scopes.last_mut().context("no scope")?;
        if scope.insert(name.into(), variable).is_some() {
            return Err(self.error_at(n, &format!("`{name}` is declared twice in one scope")));
        }
        Ok(())
    }

    /// Lowers a function definition, again while it takes the address of a
    /// local not yet known to need one, so every access to such a local goes
    /// through memory.
    fn function(&mut self, n: NodeId) -> Result<Function> {
        self.memory_locals.clear();
        loop {
            let known = self.memory_locals.len();
            let function = self.function_once(n)?;
            if self.memory_locals.len() == known {
                return Ok(function);
            }
        }
    }

    fn function_once(&mut self, n: NodeId) -> Result<Function> {
        let (name, signature, _, _) = self.function_signature(n)?;
        if let CType::Record(_) = signature.ret
            && self.unit.layout(&signature.ret).is_none()
        {
            return Err(self.error_at(n, "returns a struct or union type not yet defined"));
        }
        let declarator = self.required(n, "declarator")?;
        let function = self
            .function_declarator(declarator)
            .context("function declarator")?;
        let list = self.parameter_list(self.required(function, "parameters")?)?;
        self.scopes = vec![HashMap::new()];
        self.return_type = signature.ret.clone();
        self.labels = 0;
        self.temporaries = 0;
        self.pointers = 0;
        self.statics = 0;
        self.function_name = name.clone();
        let mut parameters = vec![];
        let mut body = vec![];
        for (param_name, ty, p, _) in list {
            let param_name =
                param_name.ok_or_else(|| self.error_at(p, "parameter without a name"))?;
            let storage = self.storage_for(p, &param_name, &mut body);
            self.bind(
                p,
                &param_name,
                Variable {
                    ty: ty.clone(),
                    storage,
                },
            )?;
            parameters.push(Parameter::new(param_name, ty.value_type(), self.span(p)));
        }
        let body_node = self.required(n, "body")?;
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
                        self.demand_at(value, Some(self.return_type.clone()));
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
                    loop_body.extend(std::mem::take(&mut body));
                    loop_body.extend(test);
                } else {
                    loop_body.extend(test);
                    loop_body.extend(std::mem::take(&mut body));
                }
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
                    let CType::Int { bits, signed } = ty else {
                        unreachable!()
                    };
                    let case = match literal_value(&e) {
                        Some(constant) => {
                            fixed_literal(wrap(constant, bits, signed), bits, signed, self.span(v))
                        }
                        // One written with a named constant keeps its name,
                        // read as the controlling value's type.
                        None if self.fold_named(&e).is_some() => {
                            self.convert(v, e, &t, &ty, false)?
                        }
                        None => {
                            return Err(self.error_at(v, "case label is not an integer constant"));
                        }
                    };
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

    pub(crate) fn temporary(&mut self) -> String {
        self.temporaries += 1;
        format!("__t{}", self.temporaries)
    }

    fn local(&mut self, n: NodeId, out: &mut Vec<Statement>) -> Result<()> {
        let (is_static, is_extern) = self.storage_class(n)?;
        if is_extern {
            return self.unsupported(n, "an `extern` declaration inside a function");
        }
        let base = self.base_type(n)?;
        for d in self.children(n) {
            if self
                .file
                .tree
                .node(d)
                .attribute(AttributeKey::SyntaxField)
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
            if self.function_declarator(declarator).is_some() {
                return self.unsupported(d, "a function declared inside a function");
            }
            let (name, ty) = self.declarator(declarator, base.clone())?;
            let name = name.ok_or_else(|| self.error_at(d, "declaration without a name"))?;
            if ty == CType::Void {
                return Err(self.error_at(d, "a variable cannot have type void"));
            }
            let ty = self.complete(d, ty, value)?;
            if self.unit.layout(&ty).is_none() && ty.is_aggregate() {
                return Err(
                    self.error_at(d, "a variable of a struct or union type not yet defined")
                );
            }
            if is_static {
                self.static_local(d, &name, ty, value)?;
                continue;
            }
            let value = match value {
                Some(v) => {
                    self.demand_at(v, Some(ty.clone()));
                    self.initializer(v, &ty, out, true)?
                }
                None => zero(&ty, self.span(d))?,
            };
            if let Some(target) = pointee(&ty) {
                self.unit
                    .local_targets
                    .entry(self.function_name.clone())
                    .or_default()
                    .insert(name.clone(), target);
            }
            out.push(Statement::Let {
                name: name.clone(),
                value_type: Some(ty.value_type()),
                value,
                span: self.span(d),
            });
            // Bound after the initializer, which cannot see the new name.
            let storage = self.storage_for(d, &name, out);
            self.bind(d, &name, Variable { ty, storage })?;
        }
        Ok(())
    }

    /// A C expression evaluated for its effect: assignments, increments,
    /// calls and comma lists. A value computed and discarded is evaluated too.
    fn effect(&mut self, n: NodeId, out: &mut Vec<Statement>) -> Result<()> {
        let hoist = true;
        let void_cast = self.kind(n) == "cast_expression" && self.casts_to_void(n);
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
                if compound.is_none() {
                    let target = self.declared_type(left);
                    if target.is_some() {
                        self.demand_at(right, target);
                    }
                }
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
            "cast_expression" if void_cast => {
                let value = self.required(n, "value")?;
                self.effect(value, out)
            }
            _ => {
                self.demand_at(n, None);
                let (value, _) = self.expression(n, out, hoist)?;
                if !matches!(
                    value.kind,
                    K::Name(_) | K::Literal(_) | K::Field { .. } | K::Address(_) | K::Zero(_)
                ) {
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
        let target = self.lvalue(target, out, true)?;
        self.assign_to(n, target, op, value, value_type, out)
    }

    fn storable(&self, n: NodeId, element: &CType) -> Result<ValueType> {
        self.memory_type(element)
            .map_err(|message| self.error_at(n, &message.to_string()))
    }

    /// The type a load or store of `element` moves.
    fn memory_type(&self, element: &CType) -> Result<ValueType> {
        Ok(match element {
            CType::Int { .. } | CType::Pointer(_) => element.value_type(),
            CType::Bool => ValueType::Fixed {
                bits: 8,
                signedness: Signedness::Unsigned,
            },
            CType::Record(_) | CType::Array { .. } if self.unit.layout(element).is_some() => {
                element.value_type()
            }
            CType::Record(_) => bail!("uses a struct or union type not yet defined"),
            _ => bail!("dereferences a pointer to void"),
        })
    }

    fn order(value_type: ValueType) -> Option<ByteOrder> {
        match value_type {
            ValueType::Fixed { bits, .. } if bits <= 8 => None,
            _ => Some(ORDER),
        }
    }

    pub(crate) fn load(
        &self,
        address: Expression,
        element: &CType,
        span: Span,
    ) -> Result<Expression> {
        let value_type = self.memory_type(element)?;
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

    pub(crate) fn store(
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

    /// `pointer ± index` in units of `element`.
    pub(crate) fn offset(
        &self,
        n: NodeId,
        pointer: Expression,
        element: &CType,
        index: Expression,
        index_type: &CType,
        op: BinaryOp,
    ) -> Result<Expression> {
        let span = self.span(n);
        let size = self.size_of(n, element)?;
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

    pub(crate) fn condition(&mut self, n: NodeId, out: &mut Vec<Statement>) -> Result<Expression> {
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
    pub(crate) fn truth(&self, n: NodeId, e: Expression, t: &CType) -> Result<Expression> {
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
            CType::Record(_) | CType::Array { .. } | CType::Unsized(_) => {
                return Err(self.error_at(n, "a struct, union or array used as a condition"));
            }
        })
    }

    /// Converts `e` of C type `from` to `to`. `explicit` is a cast (or the
    /// conversion back after a compound assignment), which may turn integers
    /// into pointers and back.
    pub(crate) fn convert(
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
            (CType::Int { .. }, CType::Pointer(_)) if self.is_null_constant(&e) => null(span),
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
    pub(crate) fn arithmetic(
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
                let size = self.size_of(n, a)?;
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
    pub(crate) fn expression(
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
            // C++'s `if`, `while` and `switch` condition.
            "condition_clause" => {
                let value = self.required(n, "value")?;
                if self.field(n, "initializer").is_some() || self.kind(value) == "declaration" {
                    return self.unsupported(n, "a condition that declares a variable");
                }
                self.expression(value, out, hoist)
            }
            "number_literal" => self.number(n),
            "char_literal" => self.character(n),
            "true" | "false" => Ok((
                Expression::new(K::Literal(Literal::Boolean(self.kind(n) == "true")), span),
                CType::Bool,
            )),
            "null" => Ok((null(span), CType::Pointer(Box::new(CType::Void)))),
            "identifier" if self.is_named_constant(n) => self.named_constant(n),
            "identifier" if self.unit.externs_from_use && self.undeclared(n)? => {
                self.extern_constant(n)
            }
            "identifier"
            | "qualified_identifier"
            | "field_expression"
            | "subscript_expression"
            | "string_literal"
            | "concatenated_string" => {
                let place = self.lvalue(n, out, hoist)?;
                self.value_of(n, place)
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
                                if self.is_null_constant(&r) && b.is_integer() =>
                            {
                                (l, null(span))
                            }
                            (a, CType::Pointer(_))
                                if self.is_null_constant(&l) && a.is_integer() =>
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
                let argument = self.required(n, "argument")?;
                if self.operator(n)? == "&" {
                    let place = self.lvalue(argument, out, hoist)?;
                    let ty = place.ty().clone();
                    let address = self.address_of(argument, place)?;
                    return Ok((address, CType::Pointer(Box::new(ty))));
                }
                let place = self.lvalue(n, out, hoist)?;
                self.value_of(n, place)
            }
            "cast_expression" => {
                let to = self.type_descriptor(self.required(n, "type")?)?;
                let value = self.required(n, "value")?;
                // A cast converts whatever it is given: a cast to a pointer
                // says the value is a pointer, not what it points to.
                let wanted = match &to {
                    CType::Pointer(_) => CType::Pointer(Box::new(CType::Void)),
                    other => other.clone(),
                };
                self.demand_at(value, Some(wanted));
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
                let ty = self.sizeof_type(n)?;
                let size = self.size_of(n, &ty)?;
                Ok((
                    fixed_literal(i128::from(size), 64, false, span),
                    CType::SIZE_T,
                ))
            }
            "call_expression" => {
                let function = self.required(n, "function")?;
                if !matches!(self.kind(function), "identifier" | "qualified_identifier") {
                    return self
                        .unsupported(function, "a call through anything but a function name");
                }
                let written = self.text(function).to_string();
                if self.kind(function) == "identifier" && self.lookup(&written).is_some() {
                    return self.unsupported(function, "a call through a variable");
                }
                let resolved = self.resolve(function, |unit, name| {
                    unit.signatures.contains_key(name) || unit.global_types.contains_key(name)
                })?;
                if resolved.is_none()
                    && self.unit.externs_from_use
                    && self.kind(function) == "identifier"
                {
                    return self.extern_call(n, written, out, hoist);
                }
                let name = resolved
                    .ok_or_else(|| {
                        self.error_at(
                            function,
                            &format!("calls `{written}`, which is not declared in the input (C library functions are not available)"),
                        )
                    })?;
                if self.unit.global_types.contains_key(&name) {
                    return self.unsupported(function, "a call through a variable");
                }
                let signature = self.unit.signatures[&name].clone();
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
                    self.demand_at(*argument, Some(parameter.clone()));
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
                    (CType::Record(x), CType::Record(y)) if x == y => at.clone(),
                    (CType::Pointer(_), y) if y.is_integer() && self.is_null_constant(&b) => {
                        at.clone()
                    }
                    (x, CType::Pointer(_)) if x.is_integer() && self.is_null_constant(&a) => {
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
                let op = if op == "++" {
                    BinaryOp::Add
                } else {
                    BinaryOp::Subtract
                };
                // C leaves the order of this write against other reads of the
                // target in the expression undefined, so writing it first is exact.
                let place = self.lvalue(target, out, true)?;
                let place = self.stabilize(place, out);
                let ty = place.ty().clone();
                let old = if postfix {
                    let value = self.read(n, &place)?;
                    let temporary = self.temporary();
                    out.push(Statement::Let {
                        name: temporary.clone(),
                        value_type: Some(ty.value_type()),
                        value,
                        span,
                    });
                    Some(Expression::new(K::Name(temporary), span))
                } else {
                    None
                };
                let one = fixed_literal(1, 32, true, span);
                self.assign_to(n, place.clone(), Some(op), one, CType::INT, out)?;
                let value = match old {
                    Some(old) => old,
                    None => self.read(n, &place)?,
                };
                Ok((value, ty))
            }
            "assignment_expression" => {
                let op = self.operator(n)?;
                let target = self.required(n, "left")?;
                let right = self.required(n, "right")?;
                let compound = match op {
                    "=" => None,
                    _ => Some(
                        c_binary(op.trim_end_matches('='))
                            .ok_or_else(|| self.error_at(n, &format!("unknown operator {op}")))?,
                    ),
                };
                let (value, value_type) = self.expression(right, out, true)?;
                let place = self.lvalue(target, out, true)?;
                let place = self.stabilize(place, out);
                let ty = place.ty().clone();
                self.assign_to(n, place.clone(), compound, value, value_type, out)?;
                Ok((self.read(n, &place)?, ty))
            }
            "comma_expression" => self.unsupported(n, "a comma operator used as a value"),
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
