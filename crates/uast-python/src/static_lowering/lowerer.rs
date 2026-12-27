use super::binding::Binding;
use super::class::Class;
use super::imported::ImportedFunction;
use super::names::{Names, module_key};
use super::scope_entry::ScopeEntry;
use crate::source_tree::SourceTree;
use crate::strings;
use crate::{Error, ModuleInfo};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use uast_core::{NodeId, Span, Tree};
use uast_semantic::{
    BinaryOp, Declaration, DeclarationKind, Expression, ExpressionKind as K, Field, Function,
    Global, Literal, Parameter, Place, Program, Projection, Statement, TypeDefinition, TypeId,
    TypedHandler, UnaryOp, ValueType,
};

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: uast_semantic::Signedness::Signed,
};

type Exports = HashMap<String, ImportedFunction>;
type ImportBindings<T> = Vec<(usize, T)>;
type LocalFunction = (String, Vec<ValueType>, ValueType);

pub(crate) struct StaticLowerer<'a> {
    pub(crate) t: SourceTree<'a>,
    pub(crate) info: &'a ModuleInfo,
    pub(crate) names: Names,
    pub(crate) module_path: PathBuf,
    pub(crate) python_module_name: String,
    pub(crate) is_entry: bool,
    pub(crate) types: Vec<TypeDefinition>,
    pub(crate) declarations: Vec<Declaration>,
    pub(crate) classes: Vec<Class>,
    pub(crate) scopes: Vec<HashMap<String, ScopeEntry>>,
    pub(crate) signatures: HashMap<String, (Vec<ValueType>, ValueType)>,
    pub(crate) function_imports: HashMap<String, ImportBindings<ImportedFunction>>,
    pub(crate) module_imports: HashMap<String, ImportBindings<Exports>>,
    pub(crate) local_functions: HashMap<String, LocalFunction>,
    pub(crate) function_positions: HashMap<String, usize>,
    pub(crate) class_positions: HashMap<String, usize>,
    pub(crate) variable_positions: HashMap<String, Vec<usize>>,
    pub(crate) position: Option<usize>,
    pub(crate) body_position: Option<usize>,
    pub(crate) exception_classes: HashMap<String, TypeId>,
    pub(crate) exception_types: HashSet<TypeId>,
    pub(crate) returns: Option<ValueType>,
    pub(crate) counter: usize,
}

impl<'a> StaticLowerer<'a> {
    pub(crate) fn new(
        tree: &'a Tree,
        source: &'a str,
        info: &'a ModuleInfo,
        module: String,
        is_entry: bool,
        module_path: PathBuf,
    ) -> Self {
        let python_module_name = default_python_module_name(info, &module, &module_path, is_entry);
        Self {
            t: SourceTree { tree, source },
            info,
            names: Names::new(module),
            module_path,
            python_module_name,
            is_entry,
            types: vec![],
            declarations: vec![],
            classes: vec![],
            scopes: vec![],
            signatures: HashMap::new(),
            function_imports: HashMap::new(),
            module_imports: HashMap::new(),
            local_functions: HashMap::new(),
            function_positions: HashMap::new(),
            class_positions: HashMap::new(),
            variable_positions: HashMap::new(),
            position: None,
            body_position: None,
            exception_classes: HashMap::new(),
            exception_types: HashSet::new(),
            returns: None,
            counter: 0,
        }
    }

    fn kind(&self, n: NodeId) -> &'a str {
        self.t.kind(n)
    }

    fn children(&self, n: NodeId) -> Vec<NodeId> {
        self.t.children(n)
    }

    fn field(&self, n: NodeId, field: &str) -> Option<NodeId> {
        self.t.field(n, field)
    }

    fn fields(&self, n: NodeId, field: &str) -> Vec<NodeId> {
        self.t.fields(n, field)
    }

    fn required(&self, n: NodeId, field: &str) -> Result<NodeId, Error> {
        self.t.required(n, field)
    }

    fn text(&self, n: NodeId) -> &'a str {
        self.t.text(n)
    }

    fn span(&self, n: NodeId) -> Span {
        self.t.span(n)
    }

    fn at(&self, n: NodeId, message: &str) -> Error {
        self.t.error(n, message)
    }

    fn error_at_span(&self, span: Span, message: &str) -> Error {
        let start = (span.start as usize).min(self.t.source.len());
        let before = &self.t.source[..start];
        let line = before.matches('\n').count() + 1;
        let column = before.len() - before.rfind('\n').map_or(0, |index| index + 1) + 1;
        Error {
            line,
            column,
            message: message.to_string(),
        }
    }

    fn e(&self, kind: K, n: NodeId) -> Expression {
        Expression::new(kind, self.span(n))
    }

    fn identifier_text(&self, n: NodeId) -> Result<String, Error> {
        if self.kind(n) == "identifier" {
            Ok(self.text(n).to_string())
        } else {
            Err(self.at(
                n,
                &format!(
                    "only simple identifiers are supported, found {}",
                    self.kind(n)
                ),
            ))
        }
    }

    fn fresh(&mut self, prefix: &str) -> String {
        self.counter += 1;
        format!("__uast_{prefix}_{}", self.counter)
    }
}

impl<'a> StaticLowerer<'a> {
    pub(crate) fn program(
        mut self,
        seen: &mut HashSet<PathBuf>,
    ) -> Result<(Program, Exports, Option<String>), Error> {
        let module = self.t.tree.body().unwrap_or_else(|| self.t.tree.root());
        let mut definitions = vec![];
        let mut statements = vec![];
        let mut import_nodes = vec![];
        for node in self.children(module) {
            match self.kind(node) {
                "function_definition" | "class_definition" => definitions.push(node),
                "import_statement" | "import_from_statement" | "future_import_statement" => {
                    if self.kind(node) != "future_import_statement" {
                        import_nodes.push(node);
                        statements.push(node);
                    }
                }
                _ => statements.push(node),
            }
        }
        let mut import_inits: HashMap<NodeId, Vec<String>> = HashMap::new();
        for node in import_nodes {
            let inits = self.process_import(node, seen)?;
            if !inits.is_empty() {
                import_inits.insert(node, inits);
            }
        }
        self.collect_top_level_variable_bindings(&statements);
        self.declare_classes(&definitions)?;
        self.collect_signatures(&definitions)?;
        let mut lowered = vec![];
        for index in 0..self.classes.len() {
            lowered.push(self.constructor(index)?);
        }
        for &node in &definitions {
            match self.kind(node) {
                "function_definition" => {
                    let name = self.identifier_text(self.required(node, "name")?)?;
                    let qualified = self.names.function(&name);
                    lowered.push(self.function(node, &qualified, None)?);
                }
                "class_definition" => {
                    let class_name = self.identifier_text(self.required(node, "name")?)?;
                    let class_id = self.class(&class_name).map(|class| class.type_id);
                    let body = self.required(node, "body")?;
                    for member in self.children(body) {
                        if self.kind(member) != "function_definition" {
                            continue;
                        }
                        let method = self.identifier_text(self.required(member, "name")?)?;
                        if method == "__init__" {
                            continue;
                        }
                        let qualified = self.names.method(&class_name, &method);
                        lowered.push(self.function(member, &qualified, class_id)?);
                    }
                }
                _ => {}
            }
        }
        let has_code = statements.iter().enumerate().any(|(index, &statement)| {
            let kind = self.kind(statement);
            if index == 0 && self.is_docstring_statement(statement) {
                return false;
            }
            if kind == "pass_statement" {
                return false;
            }
            if matches!(kind, "import_statement" | "import_from_statement") {
                return import_inits
                    .get(&statement)
                    .is_some_and(|inits| !inits.is_empty());
            }
            true
        });
        let mut init = None;
        let mut globals = vec![];
        if self.is_entry {
            let mut body = self.module_body(&statements, &import_inits)?;
            body.push(Statement::Return {
                value: Expression::new(
                    K::Literal(Literal::Fixed {
                        value: "0".into(),
                        bits: 32,
                        signedness: uast_semantic::Signedness::Signed,
                    }),
                    self.span(module),
                ),
            });
            lowered.push(Function {
                name: "__uast_entry".into(),
                parameters: vec![],
                return_type: I32,
                body,
                span: self.span(module),
            });
        } else if has_code {
            let name = self.names.init();
            let body = self.module_body(&statements, &import_inits)?;
            let span = self.span(module);
            let guard = self.names.init_guard();
            let condition = Expression::new(
                K::Unary {
                    op: UnaryOp::Not,
                    operand: Box::new(Expression::new(K::Name(guard.clone()), span)),
                },
                span,
            );
            let mut then_body = body;
            then_body.push(Statement::Assign {
                name: guard.clone(),
                value: Expression::new(K::Literal(Literal::Boolean(true)), span),
                span,
            });
            lowered.push(Function {
                name: name.clone(),
                parameters: vec![],
                return_type: ValueType::Unit,
                body: vec![Statement::If {
                    condition,
                    then_body,
                    else_body: vec![],
                }],
                span,
            });
            init = Some(name);
            globals.push(Global {
                name: guard,
                value_type: ValueType::Boolean,
                value: Expression::new(K::Literal(Literal::Boolean(false)), span),
                span,
                constant: false,
            });
        }
        let exports = self.exports();
        let program = Program {
            functions: lowered,
            globals,
            body: vec![],
            types: std::mem::take(&mut self.types),
            declarations: std::mem::take(&mut self.declarations),
            ..Program::default()
        };
        if let Err(errors) = program.check()
            && let Some(first) = errors.into_iter().next()
        {
            return Err(self.error_at_span(first.span, &first.message));
        }
        Ok((program, exports, init))
    }

    /// Record the positions of names bound by top-level assignments before
    /// function bodies are lowered, so a function can see which bindings may
    /// change while the module initializes.
    fn collect_top_level_variable_bindings(&mut self, statements: &[NodeId]) {
        for &statement in statements {
            self.collect_statement_variable_bindings(statement);
        }
    }

    /// Record bindings both at this statement and inside compound statements
    /// that can run at module top level (`if`, `while`, `for`, `try`).
    fn collect_statement_variable_bindings(&mut self, statement: NodeId) {
        let kind = self.kind(statement);
        let target = if kind == "expression_statement" {
            self.children(statement)
                .into_iter()
                .filter(|&child| matches!(self.kind(child), "assignment" | "augmented_assignment"))
                .filter_map(|assignment| self.field(assignment, "left"))
                .find(|&left| self.kind(left) == "identifier")
        } else if kind == "for_statement" {
            self.field(statement, "left")
                .filter(|&left| self.kind(left) == "identifier")
        } else {
            None
        };
        if let Some(target) = target {
            let name = self.text(target).to_string();
            let position = self.span(statement).start as usize;
            self.variable_positions
                .entry(name)
                .or_default()
                .push(position);
        }
        let compound = matches!(
            kind,
            "if_statement"
                | "elif_clause"
                | "else_clause"
                | "while_statement"
                | "for_statement"
                | "try_statement"
                | "except_clause"
                | "finally_clause"
                | "block"
        );
        if compound {
            for child in self.children(statement) {
                self.collect_statement_variable_bindings(child);
            }
        }
    }

    /// The top-level statements of this module, with each local import's
    /// initializer that has not run yet placed where the import occurs.
    fn module_body(
        &mut self,
        statements: &[NodeId],
        import_inits: &HashMap<NodeId, Vec<String>>,
    ) -> Result<Vec<Statement>, Error> {
        self.scopes = vec![HashMap::new()];
        let mut body = vec![];
        let mut called = HashSet::new();
        for (index, &statement) in statements.iter().enumerate() {
            if index == 0 && self.is_docstring_statement(statement) {
                continue;
            }
            if matches!(
                self.kind(statement),
                "import_statement" | "import_from_statement"
            ) {
                for alias in self.import_aliases(statement)? {
                    let encoded = self.names.variable(&alias);
                    if let Some(scope) = self.scopes.first_mut() {
                        scope.remove(&encoded);
                    }
                }
                if let Some(inits) = import_inits.get(&statement) {
                    for init in inits {
                        if called.insert(init.clone()) {
                            body.push(self.module_init_call(init, statement)?);
                        }
                    }
                }
                continue;
            }
            if self.kind(statement) == "pass_statement" {
                continue;
            }
            let at = self.span(statement).start as usize;
            self.position = Some(at);
            self.drop_shadowed_module_bindings(at);
            body.extend(self.statement(statement)?);
        }
        self.position = None;
        self.scopes = vec![];
        Ok(body)
    }

    /// A module-level definition, import or assignment after a module variable
    /// rebinds its name, so the variable's scope entry must not keep shadowing
    /// the newer binding.
    fn drop_shadowed_module_bindings(&mut self, at: usize) {
        let Some(scope) = self.scopes.first() else {
            return;
        };
        let mut stale = vec![];
        for name in self.variable_positions.keys() {
            let encoded = self.names.variable(name);
            let Some(entry) = scope.get(&encoded) else {
                continue;
            };
            let Some(position) = entry.position else {
                continue;
            };
            let rebound = self
                .class_positions
                .get(name)
                .copied()
                .into_iter()
                .chain(self.function_positions.get(name).copied())
                .chain(
                    self.function_imports
                        .get(name)
                        .into_iter()
                        .flat_map(|imports| imports.iter().map(|(at, _)| *at)),
                )
                .chain(
                    self.module_imports
                        .get(name)
                        .into_iter()
                        .flat_map(|imports| imports.iter().map(|(at, _)| *at)),
                )
                .any(|binding| binding > position && binding < at);
            if rebound {
                stale.push(encoded);
            }
        }
        if let Some(scope) = self.scopes.first_mut() {
            for encoded in stale {
                scope.remove(&encoded);
            }
        }
    }

    fn import_aliases(&self, n: NodeId) -> Result<Vec<String>, Error> {
        let mut aliases = vec![];
        match self.kind(n) {
            "import_statement" => {
                for item in self.fields(n, "name") {
                    let alias = if self.kind(item) == "aliased_import" {
                        self.identifier_text(self.required(item, "alias")?)?
                    } else {
                        let module = self.text(item);
                        module.rsplit('.').next().unwrap_or(module).to_string()
                    };
                    aliases.push(alias);
                }
            }
            "import_from_statement" => {
                for item in self.fields(n, "name") {
                    let alias = if self.kind(item) == "aliased_import" {
                        self.identifier_text(self.required(item, "alias")?)?
                    } else {
                        self.text(item).to_string()
                    };
                    aliases.push(alias);
                }
            }
            _ => {}
        }
        Ok(aliases)
    }

    fn module_init_call(&mut self, init: &str, node: NodeId) -> Result<Statement, Error> {
        let imported = ImportedFunction {
            qualified: init.to_string(),
            parameters: vec![],
            return_type: ValueType::Unit,
        };
        let qualified = self.use_imported(&imported);
        let span = self.span(node);
        Ok(Statement::Evaluate {
            value: Expression::new(
                K::Call {
                    function: qualified,
                    arguments: vec![],
                },
                span,
            ),
        })
    }

    fn exports(&self) -> HashMap<String, ImportedFunction> {
        let scalar = |ty: &ValueType| {
            matches!(
                ty,
                ValueType::Integer
                    | ValueType::Float
                    | ValueType::Boolean
                    | ValueType::String
                    | ValueType::Unit
            )
        };
        self.local_functions
            .iter()
            .filter(|(_, (_, parameters, returns))| {
                parameters.iter().all(scalar) && scalar(returns)
            })
            .map(|(name, (qualified, parameters, returns))| {
                (
                    name.clone(),
                    ImportedFunction {
                        qualified: qualified.clone(),
                        parameters: parameters.clone(),
                        return_type: *returns,
                    },
                )
            })
            .collect()
    }

    fn is_docstring_statement(&self, node: NodeId) -> bool {
        if self.kind(node) != "expression_statement" {
            return false;
        }
        let children = self.children(node);
        if children.len() != 1 || self.kind(children[0]) != "string" {
            return false;
        }
        self.t
            .all_children(children[0])
            .into_iter()
            .all(|child| match self.kind(child) {
                "string_start" => {
                    let prefix = strings::prefix(self.text(child));
                    !prefix.contains('f') && !prefix.contains('b')
                }
                "interpolation" => false,
                _ => true,
            })
    }
}

impl<'a> StaticLowerer<'a> {
    fn process_import(
        &mut self,
        n: NodeId,
        seen: &mut HashSet<PathBuf>,
    ) -> Result<Vec<String>, Error> {
        let mut inits = vec![];
        match self.kind(n) {
            "import_statement" => {
                for item in self.fields(n, "name") {
                    let (module, alias) = if self.kind(item) == "aliased_import" {
                        (
                            self.text(self.required(item, "name")?).to_string(),
                            self.identifier_text(self.required(item, "alias")?)?,
                        )
                    } else {
                        let module = self.text(item).to_string();
                        let alias = module.rsplit('.').next().unwrap_or(&module).to_string();
                        (module, alias)
                    };
                    let base = self.import_base();
                    let position = self.span(n).start as usize;
                    let (exports, init) = self.load_local_module(&module, n, seen, &base)?;
                    if let Some(init) = init {
                        inits.push(init);
                    }
                    self.module_imports
                        .entry(alias)
                        .or_default()
                        .push((position, exports));
                }
            }
            "import_from_statement" => {
                let module_node = self.required(n, "module_name")?;
                let module = self.module_name(module_node)?;
                if self
                    .children(n)
                    .iter()
                    .any(|&child| self.kind(child) == "wildcard_import")
                {
                    return Err(self.at(n, "wildcard imports are not in the static subset"));
                }
                let base = if self.kind(module_node) == "relative_import" {
                    self.package_root()
                } else {
                    self.import_base()
                };
                let (exports, init) = self.load_local_module(&module, n, seen, &base)?;
                if let Some(init) = init {
                    inits.push(init);
                }
                let position = self.span(n).start as usize;
                for item in self.fields(n, "name") {
                    let (member, alias) = if self.kind(item) == "aliased_import" {
                        (
                            self.text(self.required(item, "name")?).to_string(),
                            self.identifier_text(self.required(item, "alias")?)?,
                        )
                    } else {
                        let member = self.text(item).to_string();
                        (member.clone(), member)
                    };
                    let Some(imported) = exports.get(&member).cloned() else {
                        return Err(self.at(
                            item,
                            &format!(
                                "module {module:?} has no statically typed function {member:?}"
                            ),
                        ));
                    };
                    self.function_imports
                        .entry(alias)
                        .or_default()
                        .push((position, imported));
                }
            }
            _ => {}
        }
        Ok(inits)
    }

    fn module_name(&self, n: NodeId) -> Result<String, Error> {
        if self.kind(n) != "relative_import" {
            return Ok(self
                .text(n)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect());
        }
        let text = self.text(n);
        let dots = text.chars().take_while(|&c| c == '.').count();
        let rest = &text[dots..];
        let mut base: Vec<&str> = if self.info.package.is_empty() {
            vec![]
        } else {
            self.info.package.split('.').collect()
        };
        for _ in 1..dots {
            if base.pop().is_none() {
                return Err(self.at(n, "a relative import beyond the top package"));
            }
        }
        if !rest.is_empty() {
            base.push(rest);
        }
        Ok(base.join("."))
    }

    fn package_root(&self) -> PathBuf {
        let mut root = self
            .module_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let depth = if self.info.package.is_empty() {
            0
        } else {
            self.info.package.split('.').count()
        };
        for _ in 0..depth {
            match root.parent() {
                Some(parent) => root = parent.to_path_buf(),
                None => break,
            }
        }
        root
    }

    /// Where absolute imports of this module resolve from. A script run as
    /// `__main__` has its own directory first on `sys.path`, not the root of
    /// the tree that contains it.
    fn import_base(&self) -> PathBuf {
        if self.info.name == "__main__" {
            return self
                .module_path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf();
        }
        self.package_root()
    }

    fn resolve_module_path(&self, module: &str, base: &Path) -> Option<PathBuf> {
        let relative = module.replace('.', "/");
        let direct = base.join(format!("{relative}.py"));
        if direct.is_file() {
            return Some(direct);
        }
        let package = base.join(&relative).join("__init__.py");
        package.is_file().then_some(package)
    }

    /// The package part of `path`'s module key, as the frontends derive it
    /// from the tree root.
    fn path_package(&self, path: &Path) -> String {
        let root = self.package_root();
        let relative = if root == Path::new(".") {
            path.to_path_buf()
        } else {
            path.strip_prefix(&root).unwrap_or(path).to_path_buf()
        };
        relative
            .parent()
            .into_iter()
            .flat_map(|parent| parent.components())
            .filter_map(|component| match component {
                Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(".")
    }
}

impl<'a> StaticLowerer<'a> {
    fn load_local_module(
        &mut self,
        module: &str,
        node: NodeId,
        seen: &mut HashSet<PathBuf>,
        base: &Path,
    ) -> Result<(Exports, Option<String>), Error> {
        let path = self.resolve_module_path(module, base).ok_or_else(|| {
            self.at(
                node,
                &format!(
                    "module {module:?} is not a local Python module in the static subset; \
                     dynamic lowering is required for imports outside the component"
                ),
            )
        })?;
        if seen.contains(&path) {
            return Err(self.at(node, &format!("circular local import of {module:?}")));
        }
        let source = std::fs::read_to_string(&path)
            .map_err(|error| self.at(node, &format!("cannot read module {module:?}: {error}")))?;
        let tree = crate::parse(&source)
            .map_err(|error| self.at(node, &format!("cannot parse module {module:?}: {error}")))?;
        let package = self.path_package(&path);
        let info = ModuleInfo {
            name: module.to_string(),
            file: path.to_string_lossy().into_owned(),
            package,
            in_place: false,
        };
        let key = module_key(&info.file, &info.package, &info.name);
        seen.insert(path.clone());
        let mut lowerer = StaticLowerer::new(&tree, &source, &info, key, false, path.clone());
        lowerer.python_module_name = module.to_string();
        let result = lowerer.program(seen);
        seen.remove(&path);
        let (_, exports, init) = result?;
        Ok((exports, init))
    }

    fn use_imported(&mut self, imported: &ImportedFunction) -> String {
        if !self
            .declarations
            .iter()
            .any(|declaration| declaration.name == imported.qualified)
        {
            self.declarations.push(Declaration {
                name: imported.qualified.clone(),
                parameters: imported
                    .parameters
                    .iter()
                    .enumerate()
                    .map(|(index, ty)| Parameter::new(format!("arg{index}"), *ty, Span::EMPTY))
                    .collect(),
                return_type: imported.return_type,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            });
        }
        self.signatures
            .entry(imported.qualified.clone())
            .or_insert_with(|| (imported.parameters.clone(), imported.return_type));
        imported.qualified.clone()
    }
}

impl<'a> StaticLowerer<'a> {
    fn ty(&mut self, n: NodeId) -> Result<ValueType, Error> {
        let text: String = self
            .text(n)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        self.parse_type(&text)
            .map_err(|reason| self.at(n, &format!("unsupported type {text:?}: {reason}")))
    }

    fn parse_type(&mut self, text: &str) -> Result<ValueType, String> {
        Ok(match text {
            "int" => ValueType::Integer,
            "float" => ValueType::Float,
            "bool" => ValueType::Boolean,
            "str" => ValueType::String,
            "None" => ValueType::Unit,
            _ => {
                if let Some(inner) = strip_generic(text, "list") {
                    let element = self.parse_type(inner)?;
                    if element == ValueType::Unit {
                        return Err("a list of None".into());
                    }
                    self.list_of(element)
                } else if let Some(inner) = strip_generic(text, "set") {
                    let element = self.parse_type(inner)?;
                    if element == ValueType::Unit {
                        return Err("a set of None".into());
                    }
                    self.set_of(element)
                } else if let Some(inner) = strip_generic(text, "dict") {
                    let parts = split_generic(inner);
                    if parts.len() != 2 {
                        return Err("a dict type takes a key and a value type".into());
                    }
                    let key = self.parse_type(parts[0])?;
                    let value = self.parse_type(parts[1])?;
                    self.mapping_of(key, value)
                } else if let Some(inner) = strip_generic(text, "tuple") {
                    let parts = split_generic(inner);
                    if parts.is_empty() {
                        return Err("an empty tuple type".into());
                    }
                    let mut elements = vec![];
                    for part in parts {
                        elements.push(self.parse_type(part)?);
                    }
                    self.tuple_of(elements)
                } else if let Some(class) = self.class(text) {
                    ValueType::Reference(class.type_id)
                } else {
                    return Err(format!("unknown type {text:?}"));
                }
            }
        })
    }

    fn intern_type(&mut self, definition: TypeDefinition) -> TypeId {
        if let Some(index) = self
            .types
            .iter()
            .position(|existing| *existing == definition)
        {
            return TypeId(index as u32);
        }
        let id = TypeId(self.types.len() as u32);
        self.types.push(definition);
        id
    }

    fn list_of(&mut self, element: ValueType) -> ValueType {
        let id = self.intern_type(TypeDefinition::List { element });
        ValueType::Reference(id)
    }

    fn mapping_of(&mut self, key: ValueType, value: ValueType) -> ValueType {
        let id = self.intern_type(TypeDefinition::Mapping {
            key,
            value,
            ordered: false,
        });
        ValueType::Aggregate(id)
    }

    fn set_of(&mut self, element: ValueType) -> ValueType {
        let id = self.intern_type(TypeDefinition::Set {
            element,
            ordered: false,
        });
        ValueType::Aggregate(id)
    }

    fn tuple_of(&mut self, elements: Vec<ValueType>) -> ValueType {
        let id = self.intern_type(TypeDefinition::Tuple { elements });
        ValueType::Aggregate(id)
    }

    fn class(&self, name: &str) -> Option<&Class> {
        self.classes.iter().find(|class| class.name == name)
    }

    fn class_by_type(&self, id: TypeId) -> Option<&Class> {
        self.classes.iter().find(|class| class.type_id == id)
    }

    fn list_element(&self, ty: ValueType) -> Option<ValueType> {
        match ty {
            ValueType::Reference(id) => match self.types.get(id.0 as usize) {
                Some(TypeDefinition::List { element }) => Some(*element),
                _ => None,
            },
            _ => None,
        }
    }
}

impl<'a> StaticLowerer<'a> {
    fn declare_classes(&mut self, definitions: &[NodeId]) -> Result<(), Error> {
        for &node in definitions {
            if self.kind(node) != "class_definition" {
                continue;
            }
            if self.field(node, "superclasses").is_some() {
                return Err(self.at(node, "class inheritance is not in the static subset"));
            }
            let name = self.identifier_text(self.required(node, "name")?)?;
            if self.class(&name).is_some() {
                return Err(self.at(node, &format!("class {name} is defined twice")));
            }
            let type_name = self.names.type_name(&name);
            let id = TypeId(self.types.len() as u32);
            self.types.push(TypeDefinition::Object {
                name: type_name,
                fields: vec![],
                span: self.span(node),
            });
            self.class_positions
                .insert(name.clone(), self.span(node).start as usize);
            self.classes.push(Class {
                name,
                type_id: id,
                node,
            });
        }
        Ok(())
    }

    fn collect_signatures(&mut self, definitions: &[NodeId]) -> Result<(), Error> {
        for &node in definitions {
            if self.kind(node) == "function_definition" {
                let name = self.identifier_text(self.required(node, "name")?)?;
                if self.local_functions.contains_key(&name) {
                    return Err(self.at(node, &format!("function {name} is defined twice")));
                }
                let (parameters, returns) = self.signature(node, None)?;
                let qualified = self.names.function(&name);
                self.signatures
                    .insert(qualified.clone(), (parameters.clone(), returns));
                self.function_positions
                    .insert(name.clone(), self.span(node).start as usize);
                self.local_functions
                    .insert(name, (qualified, parameters, returns));
                continue;
            }
            let class_name = self.identifier_text(self.required(node, "name")?)?;
            let class_id = self
                .class(&class_name)
                .map(|class| class.type_id)
                .ok_or_else(|| self.at(node, "class was not collected"))?;
            let mut constructor = (vec![], ValueType::Reference(class_id));
            for (index, member) in self
                .children(self.required(node, "body")?)
                .into_iter()
                .enumerate()
            {
                match self.kind(member) {
                    "function_definition" => {
                        let method = self.identifier_text(self.required(member, "name")?)?;
                        let (mut parameters, returns) = self.signature(member, Some(class_id))?;
                        if method == "__init__" {
                            parameters.remove(0);
                            constructor.0 = parameters;
                        } else {
                            if method.starts_with("__") {
                                return Err(self.at(
                                    member,
                                    &format!("special method {method} is not in the static subset"),
                                ));
                            }
                            let qualified = self.names.method(&class_name, &method);
                            if self.signatures.contains_key(&qualified) {
                                return Err(self.at(
                                    member,
                                    &format!("method {class_name}.{method} is defined twice"),
                                ));
                            }
                            self.signatures.insert(qualified, (parameters, returns));
                        }
                    }
                    "pass_statement" => {}
                    "expression_statement" if index == 0 && self.is_docstring_statement(member) => {
                    }
                    _ => {
                        return Err(self.at(
                            member,
                            "a class body may hold only methods; fields are assigned in __init__",
                        ));
                    }
                }
            }
            self.signatures
                .insert(self.names.constructor(&class_name), constructor);
        }
        Ok(())
    }
}

impl<'a> StaticLowerer<'a> {
    fn signature(
        &mut self,
        n: NodeId,
        class: Option<TypeId>,
    ) -> Result<(Vec<ValueType>, ValueType), Error> {
        if self.text(n).trim_start().starts_with("async ") {
            return Err(self.at(n, "async functions are not in the static subset"));
        }
        let mut types = vec![];
        for (index, parameter) in self
            .children(self.required(n, "parameters")?)
            .into_iter()
            .enumerate()
        {
            if index == 0
                && let Some(id) = class
            {
                if self.kind(parameter) != "identifier" {
                    return Err(self.at(
                        parameter,
                        "a method's first parameter is the object, without annotation",
                    ));
                }
                types.push(ValueType::Reference(id));
                continue;
            }
            if self.kind(parameter) != "typed_parameter" {
                return Err(self.at(
                    parameter,
                    "static function parameters require type annotations and no defaults",
                ));
            }
            types.push(self.ty(self.required(parameter, "type")?)?);
        }
        if class.is_some() && types.is_empty() {
            return Err(self.at(n, "a method takes the object as its first parameter"));
        }
        let returns = match self.field(n, "return_type") {
            Some(return_type) => self.ty(return_type)?,
            None if class.is_some() && self.text(self.required(n, "name")?) == "__init__" => {
                ValueType::Unit
            }
            None => return Err(self.at(n, "functions need a return annotation")),
        };
        Ok((types, returns))
    }

    fn parameters(&mut self, n: NodeId, types: &[ValueType]) -> Result<Vec<Parameter>, Error> {
        let nodes = self.children(self.required(n, "parameters")?);
        let mut parameters = vec![];
        for (parameter, ty) in nodes.into_iter().zip(types) {
            let id = if self.kind(parameter) == "identifier" {
                parameter
            } else {
                self.children(parameter)
                    .into_iter()
                    .find(|&child| self.kind(child) == "identifier")
                    .ok_or_else(|| self.at(parameter, "parameter name missing"))?
            };
            let name = self.names.variable(&self.identifier_text(id)?);
            parameters.push(Parameter::new(name, *ty, self.span(id)));
        }
        Ok(parameters)
    }

    fn function(
        &mut self,
        n: NodeId,
        qualified: &str,
        _class: Option<TypeId>,
    ) -> Result<Function, Error> {
        let (types, return_type) = self
            .signatures
            .get(qualified)
            .cloned()
            .ok_or_else(|| self.at(n, &format!("{qualified} has no signature")))?;
        let parameters = self.parameters(n, &types)?;
        self.scopes = vec![
            parameters
                .iter()
                .map(|parameter| {
                    (
                        parameter.name.clone(),
                        ScopeEntry {
                            value_type: parameter.value_type,
                            position: None,
                        },
                    )
                })
                .collect(),
        ];
        self.returns = Some(return_type);
        self.body_position = Some(self.span(n).end as usize);
        let body = self.function_body(self.required(n, "body")?)?;
        self.body_position = None;
        self.returns = None;
        self.scopes = vec![];
        Ok(Function {
            name: qualified.to_string(),
            parameters,
            return_type,
            body,
            span: self.span(n),
        })
    }

    fn function_body(&mut self, n: NodeId) -> Result<Vec<Statement>, Error> {
        let children = self.children(n);
        let skip_first = children
            .first()
            .is_some_and(|&child| self.is_docstring_statement(child));
        let mut body = vec![];
        for (index, child) in children.into_iter().enumerate() {
            if index == 0 && skip_first {
                continue;
            }
            body.extend(self.statement(child)?);
        }
        Ok(body)
    }
}

impl<'a> StaticLowerer<'a> {
    fn constructor(&mut self, index: usize) -> Result<Function, Error> {
        let (class_name, class_id, class_node) = {
            let class = &self.classes[index];
            (class.name.clone(), class.type_id, class.node)
        };
        let init = self
            .children(self.required(class_node, "body")?)
            .into_iter()
            .find(|&member| {
                self.kind(member) == "function_definition"
                    && self
                        .field(member, "name")
                        .is_some_and(|name| self.text(name) == "__init__")
            });
        let qualified = self.names.constructor(&class_name);
        let (types, _) = self
            .signatures
            .get(&qualified)
            .cloned()
            .ok_or_else(|| self.at(class_node, "constructor signature missing"))?;
        let mut parameters = vec![];
        let mut body_node = None;
        let mut object_name = String::new();
        let body_position = init.map(|init| self.span(init).end as usize);
        if let Some(init) = init {
            let all = self.children(self.required(init, "parameters")?);
            let Some(&first) = all.first() else {
                return Err(self.at(init, "__init__ takes self as its first parameter"));
            };
            object_name = self.identifier_text(first)?;
            for (parameter, ty) in all.into_iter().skip(1).zip(&types) {
                let id = self
                    .children(parameter)
                    .into_iter()
                    .find(|&child| self.kind(child) == "identifier")
                    .ok_or_else(|| self.at(parameter, "parameter name missing"))?;
                let name = self.names.variable(&self.identifier_text(id)?);
                parameters.push(Parameter::new(name, *ty, self.span(id)));
            }
            body_node = Some(self.required(init, "body")?);
        }
        self.scopes = vec![
            parameters
                .iter()
                .map(|parameter| {
                    (
                        parameter.name.clone(),
                        ScopeEntry {
                            value_type: parameter.value_type,
                            position: None,
                        },
                    )
                })
                .collect(),
        ];
        let mut fields: Vec<(String, Expression)> = vec![];
        let mut declared: Vec<Field> = vec![];
        if let Some(body) = body_node {
            self.body_position = body_position;
            for (index, statement) in self.children(body).into_iter().enumerate() {
                if self.kind(statement) == "pass_statement"
                    || (index == 0 && self.is_docstring_statement(statement))
                {
                    continue;
                }
                let assignment = self
                    .children(statement)
                    .into_iter()
                    .next()
                    .filter(|&child| {
                        self.kind(statement) == "expression_statement"
                            && self.kind(child) == "assignment"
                    })
                    .ok_or_else(|| {
                        self.at(
                            statement,
                            "__init__ may only assign fields: `self.name = value`",
                        )
                    })?;
                let left = self.required(assignment, "left")?;
                let on_object = self.kind(left) == "attribute"
                    && self.text(self.required(left, "object")?) == object_name;
                if !on_object {
                    return Err(
                        self.at(left, "__init__ may only assign fields: `self.name = value`")
                    );
                }
                let field = self.identifier_text(self.required(left, "attribute")?)?;
                let encoded = self.names.field(&field);
                if declared.iter().any(|existing| existing.name == encoded) {
                    return Err(self.at(
                        left,
                        &format!("field {field} is assigned twice in __init__"),
                    ));
                }
                let annotated = self
                    .field(assignment, "type")
                    .map(|annotation| self.ty(annotation))
                    .transpose()?;
                let value = self.value(self.required(assignment, "right")?, annotated)?;
                let value_type = match annotated {
                    Some(ty) => ty,
                    None => self.type_of(&value)?,
                };
                declared.push(Field {
                    name: encoded.clone(),
                    value_type,
                });
                fields.push((encoded, value));
            }
            self.body_position = None;
        }
        if let Some(TypeDefinition::Object {
            fields: definition, ..
        }) = self.types.get_mut(class_id.0 as usize)
        {
            *definition = declared;
        }
        self.scopes = vec![];
        Ok(Function {
            name: qualified,
            parameters,
            return_type: ValueType::Reference(class_id),
            body: vec![Statement::Return {
                value: Expression::new(
                    K::New {
                        value_type: ValueType::Reference(class_id),
                        fields,
                    },
                    self.span(class_node),
                ),
            }],
            span: self.span(class_node),
        })
    }

    fn block(&mut self, n: NodeId, scope: bool) -> Result<Vec<Statement>, Error> {
        if scope {
            self.scopes.push(HashMap::new());
        }
        let mut body = vec![];
        for child in self.children(n) {
            body.extend(self.statement(child)?);
        }
        if scope {
            self.scopes.pop();
        }
        Ok(body)
    }

    fn lookup(&self, encoded: &str) -> Option<ValueType> {
        self.lookup_entry(encoded).map(|entry| entry.value_type)
    }

    fn lookup_entry(&self, encoded: &str) -> Option<ScopeEntry> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(encoded).copied())
    }
}

impl<'a> StaticLowerer<'a> {
    fn statement(&mut self, n: NodeId) -> Result<Vec<Statement>, Error> {
        Ok(match self.kind(n) {
            "expression_statement" => {
                let children = self.children(n);
                if children.is_empty() {
                    return Ok(vec![]);
                }
                if children.len() != 1 {
                    return Err(
                        self.at(n, "multiple expressions in one statement are not supported")
                    );
                }
                let child = children[0];
                match self.kind(child) {
                    "assignment" | "augmented_assignment" => vec![self.assignment(child)?],
                    "call" if self.is_named_call(child, "print") => {
                        if self.user_bound("print") {
                            vec![Statement::Evaluate {
                                value: self.expression(child)?,
                            }]
                        } else {
                            vec![self.print_statement(child)?]
                        }
                    }
                    "call" if self.is_append(child)? => self.append_statements(child)?,
                    _ => vec![Statement::Evaluate {
                        value: self.expression(child)?,
                    }],
                }
            }
            "return_statement" => {
                let children = self.children(n);
                if children.len() > 1 {
                    return Err(self.at(n, "multiple return values are not supported"));
                }
                let value = match children.first() {
                    Some(&value) => self.value(value, self.returns)?,
                    None => self.e(K::Literal(Literal::Unit), n),
                };
                vec![Statement::Return { value }]
            }
            "if_statement" | "elif_clause" => self.if_statement(n)?,
            "while_statement" => {
                if self.field(n, "alternative").is_some() {
                    return Err(self.at(n, "while-else is not in the static subset"));
                }
                let condition = self.condition(self.required(n, "condition")?)?;
                let body = self.block(self.required(n, "body")?, true)?;
                vec![Statement::While {
                    condition,
                    body,
                    label: None,
                }]
            }
            "for_statement" => self.for_loop(n)?,
            "assert_statement" => {
                let children = self.children(n);
                if children.len() != 1 {
                    return Err(self.at(n, "assert messages are not in the static subset"));
                }
                let condition = self.condition(children[0])?;
                vec![Statement::Assert { condition }]
            }
            "pass_statement" => vec![],
            "break_statement" => vec![Statement::Break { label: None }],
            "continue_statement" => vec![Statement::Continue { label: None }],
            "try_statement" => vec![self.try_statement(n)?],
            "raise_statement" => vec![self.raise_statement(n)?],
            "import_statement" | "import_from_statement" | "future_import_statement" => {
                return Err(self.at(
                    n,
                    "imports are only supported at module top level in the static subset",
                ));
            }
            "function_definition" | "class_definition" => {
                return Err(self.at(n, "nested definitions are not in the static subset"));
            }
            "global_statement" | "nonlocal_statement" => {
                return Err(self.at(n, "global and nonlocal are not in the static subset"));
            }
            other => {
                return Err(self.at(
                    n,
                    &format!("{other} is not in the static subset; dynamic lowering is required"),
                ));
            }
        })
    }
}

impl<'a> StaticLowerer<'a> {
    fn if_statement(&mut self, n: NodeId) -> Result<Vec<Statement>, Error> {
        let condition = self.condition(self.required(n, "condition")?)?;
        let then_body = self.block(self.required(n, "consequence")?, true)?;
        let alternatives = self.fields(n, "alternative");
        if alternatives.len() > 1 {
            return Err(self.at(n, "multiple alternatives are not supported"));
        }
        let else_body = if let Some(&other) = alternatives.first() {
            if self.kind(other) == "elif_clause" {
                self.statement(other)?
            } else {
                self.block(self.required(other, "body")?, true)?
            }
        } else {
            vec![]
        };
        Ok(vec![Statement::If {
            condition,
            then_body,
            else_body,
        }])
    }

    fn condition(&mut self, n: NodeId) -> Result<Expression, Error> {
        let value = self.expression(n)?;
        let ty = self.type_of(&value)?;
        match ty {
            ValueType::Boolean => Ok(value),
            ValueType::Integer => Ok(Expression::new(
                K::Convert {
                    to: ValueType::Boolean,
                    value: Box::new(value),
                },
                self.span(n),
            )),
            other => Err(self.at(
                n,
                &format!("a condition of type {other:?} is not in the static subset"),
            )),
        }
    }

    fn is_named_call(&self, call: NodeId, name: &str) -> bool {
        self.field(call, "function").is_some_and(|function| {
            self.kind(function) == "identifier" && self.text(function) == name
        })
    }

    fn visible_at(&self, at: Option<usize>) -> bool {
        match self.position {
            Some(current) => at.is_some_and(|at| at < current),
            None => at.is_some(),
        }
    }

    fn module_bindings(&self, name: &str) -> Vec<Binding> {
        let mut bindings = vec![];
        if let Some(&at) = self.function_positions.get(name) {
            bindings.push(Binding::Function(at));
        }
        if let Some(&at) = self.class_positions.get(name) {
            bindings.push(Binding::Class(at));
        }
        if let Some(imports) = self.function_imports.get(name) {
            bindings.extend(imports.iter().map(|(at, _)| Binding::FunctionImport(*at)));
        }
        if let Some(imports) = self.module_imports.get(name) {
            bindings.extend(imports.iter().map(|(at, _)| Binding::ModuleImport(*at)));
        }
        if let Some(positions) = self.variable_positions.get(name) {
            bindings.extend(positions.iter().map(|at| Binding::Variable(*at)));
        }
        bindings
    }

    fn latest_binding_at(&self, name: &str) -> Option<Binding> {
        let scoped = self
            .lookup_entry(&self.names.variable(name))
            .map(|entry| Binding::Variable(entry.position.unwrap_or(usize::MAX)));
        self.module_bindings(name)
            .into_iter()
            .filter(|binding| self.visible_at(Some(binding.position())))
            .chain(scoped)
            .max_by_key(|binding| binding.position())
    }

    /// A function body can run at any point after its definition. If a module
    /// name has different bindings across that range, the static call cannot
    /// tell which one the function sees, so the static subset declines it.
    fn ensure_stable_function_global(&self, name: &str, n: NodeId) -> Result<(), Error> {
        let Some(anchor) = self.body_position else {
            return Ok(());
        };
        let bindings = self.module_bindings(name);
        if bindings.iter().any(|binding| binding.position() >= anchor) {
            return Err(self.at(
                n,
                &format!(
                    "module name {name:?} is bound after this function is defined; a call \
                     could observe a different binding at runtime, which is not in the static subset"
                ),
            ));
        }
        Ok(())
    }

    fn binding_before(&self, name: &str, position: usize) -> bool {
        self.module_bindings(name)
            .iter()
            .any(|binding| binding.position() < position)
    }

    fn active_function_import_at(&self, name: &str) -> Option<(usize, &ImportedFunction)> {
        let Binding::FunctionImport(position) = self.latest_binding_at(name)? else {
            return None;
        };
        self.function_imports
            .get(name)?
            .iter()
            .rev()
            .find(|(at, _)| *at == position)
            .map(|(at, imported)| (*at, imported))
    }

    fn active_module_import(&self, name: &str) -> Option<&Exports> {
        let Binding::ModuleImport(position) = self.latest_binding_at(name)? else {
            return None;
        };
        self.module_imports
            .get(name)?
            .iter()
            .rev()
            .find(|(at, _)| *at == position)
            .map(|(_, exports)| exports)
    }

    fn active_local_function_at(&self, name: &str) -> Option<(usize, &LocalFunction)> {
        let Binding::Function(position) = self.latest_binding_at(name)? else {
            return None;
        };
        let function = self.local_functions.get(name)?;
        Some((position, function))
    }

    fn active_class_at(&self, name: &str) -> Option<(usize, &Class)> {
        let Binding::Class(position) = self.latest_binding_at(name)? else {
            return None;
        };
        let class = self.class(name)?;
        Some((position, class))
    }

    /// Whether `name` names something the program binds itself, so a builtin
    /// of the same spelling must not take its place. At module level only
    /// bindings reached before the use count; inside a function body the
    /// module's own bindings are in scope after the module runs.
    fn user_bound(&self, name: &str) -> bool {
        if self.lookup(&self.names.variable(name)).is_some() {
            return true;
        }
        let bound = self.local_functions.contains_key(name)
            || self.function_imports.contains_key(name)
            || self.module_imports.contains_key(name)
            || self.variable_positions.contains_key(name)
            || self.class(name).is_some();
        if !bound {
            return false;
        }
        self.position
            .is_none_or(|position| self.binding_before(name, position))
    }

    fn is_append(&self, call: NodeId) -> Result<bool, Error> {
        let function = self.required(call, "function")?;
        Ok(self.kind(function) == "attribute"
            && self.text(self.required(function, "attribute")?) == "append")
    }

    fn append_statements(&mut self, call: NodeId) -> Result<Vec<Statement>, Error> {
        let function = self.required(call, "function")?;
        let list = self.expression(self.required(function, "object")?)?;
        let element = self
            .list_element(self.type_of(&list)?)
            .ok_or_else(|| self.at(call, "append is only supported on lists"))?;
        let args = self.children(self.required(call, "arguments")?);
        if args.len() != 1 {
            return Err(self.at(call, "append takes one value"));
        }
        let value = self.value(args[0], Some(element))?;
        Ok(vec![Statement::Push { list, value }])
    }

    fn print_statement(&mut self, call: NodeId) -> Result<Statement, Error> {
        let arguments = self.children(self.required(call, "arguments")?);
        let mut values = vec![];
        for argument in arguments {
            if matches!(
                self.kind(argument),
                "keyword_argument" | "list_splat" | "dictionary_splat"
            ) {
                return Err(self.at(
                    argument,
                    "print only takes positional values in the static subset",
                ));
            }
            let value = self.expression(argument)?;
            let ty = self.type_of(&value)?;
            if let ValueType::Reference(id) = ty
                && self.exception_types.contains(&id)
            {
                values.push(Expression::new(
                    K::Field {
                        value: Box::new(value),
                        field: "message".into(),
                    },
                    self.span(argument),
                ));
                continue;
            }
            if !matches!(
                ty,
                ValueType::Integer
                    | ValueType::Float
                    | ValueType::Float32
                    | ValueType::Boolean
                    | ValueType::String
                    | ValueType::Unit
                    | ValueType::Char
            ) {
                return Err(self.at(
                    argument,
                    "printing a container or object is not in the static subset",
                ));
            }
            values.push(value);
        }
        Ok(Statement::Print { values })
    }
}

impl<'a> StaticLowerer<'a> {
    fn assignment(&mut self, n: NodeId) -> Result<Statement, Error> {
        let left = self.required(n, "left")?;
        if self.kind(left) != "identifier" {
            return self.store(n, left);
        }
        let original = self.identifier_text(left)?;
        let name = self.names.variable(&original);
        let annotated = self
            .field(n, "type")
            .map(|annotation| self.ty(annotation))
            .transpose()?;
        let existing = self.lookup(&name);
        let expected = annotated.or(existing);
        let mut value = self.value(self.required(n, "right")?, expected)?;
        if self.kind(n) == "augmented_assignment" {
            value = self.augmented(n, self.e(K::Name(name.clone()), left), value)?;
        }
        if existing.is_some() {
            if annotated.is_some() {
                return Err(self.at(left, "re-annotation is not supported"));
            }
            Ok(Statement::Assign {
                name,
                value,
                span: self.span(left),
            })
        } else {
            let ty = match annotated {
                Some(ty) => ty,
                None => self.type_of(&value)?,
            };
            if let Some(scope) = self.scopes.last_mut() {
                scope.insert(
                    name.clone(),
                    ScopeEntry {
                        value_type: ty,
                        position: self.position,
                    },
                );
            }
            Ok(Statement::Let {
                name,
                value_type: annotated,
                value,
                span: self.span(left),
            })
        }
    }

    fn augmented(
        &mut self,
        n: NodeId,
        current: Expression,
        value: Expression,
    ) -> Result<Expression, Error> {
        let operator = self
            .text(self.required(n, "operator")?)
            .trim_end_matches('=');
        let op = self.binary_operator(n, operator)?;
        Ok(self.e(
            K::Binary {
                op,
                left: Box::new(current),
                right: Box::new(value),
            },
            n,
        ))
    }

    fn store(&mut self, n: NodeId, left: NodeId) -> Result<Statement, Error> {
        if self.field(n, "type").is_some() {
            return Err(self.at(n, "only variables take annotations"));
        }
        let mut path = vec![];
        let mut node = left;
        loop {
            match self.kind(node) {
                "attribute" => {
                    let field = self.identifier_text(self.required(node, "attribute")?)?;
                    path.push(Projection::Field(self.names.field(&field)));
                    node = self.required(node, "object")?;
                }
                "subscript" => {
                    path.push(Projection::Index(self.index(node)?));
                    node = self.required(node, "value")?;
                }
                "identifier" => break,
                _ => return Err(self.at(node, "assignments are to variables, fields or elements")),
            }
        }
        path.reverse();
        let original = self.identifier_text(node)?;
        let root = self.names.variable(&original);
        let root_type = self
            .lookup(&root)
            .ok_or_else(|| self.at(node, &format!("{original} is not defined here")))?;
        if let ValueType::Aggregate(id) = root_type
            && let Some(TypeDefinition::Mapping {
                value: value_type, ..
            }) = self.types.get(id.0 as usize)
            && path.len() == 1
            && let Some(Projection::Index(key)) = path.first().cloned()
        {
            if self.kind(n) == "augmented_assignment" {
                return Err(self.at(n, "augmented assignment to a dict entry is not supported"));
            }
            let value = self.value(self.required(n, "right")?, Some(*value_type))?;
            return Ok(Statement::MapInsert {
                map: self.e(K::Name(root), left),
                key,
                value,
            });
        }
        let target = self.expression(left)?;
        let target_type = self.type_of(&target)?;
        let mut value = self.value(self.required(n, "right")?, Some(target_type))?;
        if self.kind(n) == "augmented_assignment" {
            value = self.augmented(n, target, value)?;
        }
        Ok(Statement::Set {
            place: Place { root, path },
            value,
            span: self.span(left),
        })
    }
}

impl<'a> StaticLowerer<'a> {
    fn index(&mut self, subscript: NodeId) -> Result<Expression, Error> {
        let indices = self.fields(subscript, "subscript");
        if indices.len() != 1 || self.kind(indices[0]) == "slice" {
            return Err(self.at(
                subscript,
                "only single-element indexing is in the static subset",
            ));
        }
        self.expression(indices[0])
    }

    fn value(&mut self, n: NodeId, expected: Option<ValueType>) -> Result<Expression, Error> {
        match self.kind(n) {
            "list" => self.list_literal(n, expected),
            "dictionary" => self.dictionary_literal(n, expected),
            "set" => self.set_literal(n, expected),
            "tuple" | "expression_list" => self.tuple_literal(n, expected),
            _ => self.expression(n),
        }
    }

    fn binary_operator(&self, n: NodeId, op: &str) -> Result<BinaryOp, Error> {
        let operator = match op {
            "+" => BinaryOp::Add,
            "-" => BinaryOp::Subtract,
            "*" => BinaryOp::Multiply,
            "/" => BinaryOp::Divide,
            "//" => BinaryOp::FloorDivide,
            "%" => BinaryOp::Modulo,
            "==" => BinaryOp::Equal,
            "!=" => BinaryOp::NotEqual,
            "<" => BinaryOp::Less,
            "<=" => BinaryOp::LessEqual,
            ">" => BinaryOp::Greater,
            ">=" => BinaryOp::GreaterEqual,
            "and" => BinaryOp::And,
            "or" => BinaryOp::Or,
            other => {
                return Err(self.at(
                    n,
                    &format!("operator {other:?} is not in the static subset"),
                ));
            }
        };
        Ok(operator)
    }
}

impl<'a> StaticLowerer<'a> {
    fn list_literal(
        &mut self,
        n: NodeId,
        expected: Option<ValueType>,
    ) -> Result<Expression, Error> {
        let expected_element = expected.and_then(|ty| self.list_element(ty));
        let mut elements = vec![];
        for child in self.children(n) {
            elements.push(self.value(child, expected_element)?);
        }
        let element = match (expected_element, elements.first()) {
            (Some(element), _) => element,
            (None, Some(first)) => self.type_of(first)?,
            (None, None) => {
                return Err(self.at(n, "an empty list needs an annotation such as list[int]"));
            }
        };
        let value_type = self.list_of(element);
        Ok(self.e(
            K::Sequence {
                value_type,
                elements,
            },
            n,
        ))
    }

    fn dictionary_literal(
        &mut self,
        n: NodeId,
        expected: Option<ValueType>,
    ) -> Result<Expression, Error> {
        let expected_types = expected.and_then(|ty| match ty {
            ValueType::Aggregate(id) => match self.types.get(id.0 as usize) {
                Some(TypeDefinition::Mapping { key, value, .. }) => Some((*key, *value)),
                _ => None,
            },
            _ => None,
        });
        let mut entries = vec![];
        let mut key_type: Option<ValueType> = expected_types.map(|types| types.0);
        let mut value_type: Option<ValueType> = expected_types.map(|types| types.1);
        for pair in self.children(n) {
            if self.kind(pair) != "pair" {
                return Err(self.at(pair, "a dictionary literal holds key: value pairs"));
            }
            let key_node = self.required(pair, "key")?;
            let value_node = self.required(pair, "value")?;
            let key = self.value(key_node, key_type)?;
            let found_key = match key_type {
                Some(ty) => ty,
                None => self.type_of(&key)?,
            };
            if let Some(existing) = key_type
                && existing != found_key
            {
                return Err(self.at(key_node, "heterogeneous dictionary keys are dynamic"));
            }
            key_type = Some(found_key);
            let value = self.value(value_node, value_type)?;
            let found_value = match value_type {
                Some(ty) => ty,
                None => self.type_of(&value)?,
            };
            if let Some(existing) = value_type
                && existing != found_value
            {
                return Err(self.at(value_node, "heterogeneous dictionary values are dynamic"));
            }
            value_type = Some(found_value);
            entries.push((key, value));
        }
        let (Some(key_type), Some(value_type)) = (key_type, value_type) else {
            return Err(self.at(
                n,
                "an empty dictionary needs an annotation such as dict[str, int]",
            ));
        };
        let value_type = self.mapping_of(key_type, value_type);
        Ok(self.e(
            K::TypedMap {
                value_type,
                entries,
            },
            n,
        ))
    }

    fn set_literal(&mut self, n: NodeId, expected: Option<ValueType>) -> Result<Expression, Error> {
        let mut expected_element = expected.and_then(|ty| match ty {
            ValueType::Aggregate(id) => match self.types.get(id.0 as usize) {
                Some(TypeDefinition::Set { element, .. }) => Some(*element),
                _ => None,
            },
            _ => None,
        });
        let mut elements = vec![];
        for child in self.children(n) {
            let element = self.value(child, expected_element)?;
            let found = match expected_element {
                Some(ty) => ty,
                None => self.type_of(&element)?,
            };
            if let Some(existing) = expected_element
                && existing != found
            {
                return Err(self.at(child, "heterogeneous set elements are dynamic"));
            }
            expected_element = Some(found);
            elements.push(element);
        }
        let Some(element) = expected_element else {
            return Err(self.at(n, "an empty set needs an annotation such as set[int]"));
        };
        let value_type = self.set_of(element);
        Ok(self.e(
            K::SetLiteral {
                value_type,
                elements,
            },
            n,
        ))
    }

    fn tuple_literal(
        &mut self,
        n: NodeId,
        expected: Option<ValueType>,
    ) -> Result<Expression, Error> {
        let expected_elements = expected.and_then(|ty| match ty {
            ValueType::Aggregate(id) => match self.types.get(id.0 as usize) {
                Some(TypeDefinition::Tuple { elements }) => Some(elements.clone()),
                _ => None,
            },
            _ => None,
        });
        let children = self.children(n);
        let mut elements = vec![];
        let mut types = vec![];
        for (index, child) in children.into_iter().enumerate() {
            let expected = expected_elements
                .as_ref()
                .and_then(|elements| elements.get(index).copied());
            let element = self.value(child, expected)?;
            let ty = match expected {
                Some(ty) => ty,
                None => self.type_of(&element)?,
            };
            types.push(ty);
            elements.push(element);
        }
        if let Some(expected) = expected_elements
            && expected.len() != types.len()
        {
            return Err(self.at(n, "the tuple's length does not match its annotation"));
        }
        let value_type = self.tuple_of(types);
        Ok(self.e(
            K::TypedTuple {
                value_type,
                elements,
            },
            n,
        ))
    }
}

impl<'a> StaticLowerer<'a> {
    fn expression(&mut self, n: NodeId) -> Result<Expression, Error> {
        let kind = match self.kind(n) {
            "integer" => {
                let text = self.text(n).replace('_', "");
                if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(
                        self.at(n, "only decimal integer literals are in the static subset")
                    );
                }
                K::Literal(Literal::Integer(text))
            }
            "float" => {
                let text = self.text(n).replace('_', "");
                if !text.parse::<f64>().is_ok_and(f64::is_finite) {
                    return Err(self.at(n, "the float literal is not finite"));
                }
                K::Literal(Literal::Float(text))
            }
            "true" => K::Literal(Literal::Boolean(true)),
            "false" => K::Literal(Literal::Boolean(false)),
            "none" => K::Literal(Literal::Unit),
            "string" => {
                let text = self.decode_string(n)?;
                K::Literal(Literal::String(text))
            }
            "identifier" if self.text(n) == "__name__" => {
                let name = if self.is_entry {
                    "__main__"
                } else if self.python_module_name.is_empty() {
                    self.names.module()
                } else {
                    &self.python_module_name
                };
                K::Literal(Literal::String(name.to_string()))
            }
            "identifier" => {
                let original = self.identifier_text(n)?;
                K::Name(self.names.variable(&original))
            }
            "parenthesized_expression" => {
                let children = self.children(n);
                if children.len() != 1 {
                    return Err(self.at(n, "invalid parentheses"));
                }
                return self.expression(children[0]);
            }
            "attribute" => {
                let object = self.required(n, "object")?;
                if self.kind(object) == "identifier" {
                    let object_name = self.text(object);
                    self.ensure_stable_function_global(object_name, n)?;
                    if self.active_module_import(object_name).is_some() {
                        return Err(self.at(
                            n,
                            "a module attribute is only supported as a call in the static subset",
                        ));
                    }
                }
                let field = self.identifier_text(self.required(n, "attribute")?)?;
                K::Field {
                    value: Box::new(self.expression(object)?),
                    field: self.names.field(&field),
                }
            }
            "subscript" => {
                let value_node = self.required(n, "value")?;
                let value = self.expression(value_node)?;
                let value_type = self.type_of(&value)?;
                if let ValueType::Aggregate(id) = value_type
                    && let Some(TypeDefinition::Mapping { .. }) = self.types.get(id.0 as usize)
                {
                    return Err(self.at(
                        n,
                        "dictionary subscript is dynamic (KeyError); use `in` or `.get` in the static subset",
                    ));
                }
                let index = if let ValueType::Aggregate(id) = value_type
                    && matches!(
                        self.types.get(id.0 as usize),
                        Some(TypeDefinition::Tuple { .. })
                    ) {
                    let indices = self.fields(n, "subscript");
                    let index_node = indices
                        .first()
                        .copied()
                        .ok_or_else(|| self.at(n, "a tuple index is missing"))?;
                    let text = self.text(index_node).replace('_', "");
                    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                        return Err(
                            self.at(n, "a tuple index must be a non-negative integer literal")
                        );
                    }
                    Expression::new(
                        K::Literal(Literal::Fixed {
                            value: text,
                            bits: 32,
                            signedness: uast_semantic::Signedness::Unsigned,
                        }),
                        self.span(index_node),
                    )
                } else {
                    self.index(n)?
                };
                K::Index {
                    value: Box::new(value),
                    index: Box::new(index),
                }
            }
            "binary_operator" => {
                let operator = self.text(self.required(n, "operator")?).to_string();
                let op = self.binary_operator(n, operator.trim())?;
                let left = self.expression(self.required(n, "left")?)?;
                let right = self.expression(self.required(n, "right")?)?;
                let left_type = self.type_of(&left)?;
                let right_type = self.type_of(&right)?;
                if op == BinaryOp::Divide && left_type == ValueType::Integer {
                    return Err(self.at(n, "true division of integers is not in the static subset"));
                }
                if matches!(op, BinaryOp::FloorDivide | BinaryOp::Modulo)
                    && (left_type != ValueType::Integer || right_type != ValueType::Integer)
                {
                    return Err(self.at(
                        n,
                        "floor division and remainder are only supported on ints in the static subset",
                    ));
                }
                K::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                }
            }
            "boolean_operator" => {
                let operator = self.text(self.required(n, "operator")?).trim();
                let op = match operator {
                    "and" => BinaryOp::And,
                    "or" => BinaryOp::Or,
                    other => {
                        return Err(self.at(n, &format!("unknown boolean operator {other:?}")));
                    }
                };
                let left = self.condition(self.required(n, "left")?)?;
                let right = self.condition(self.required(n, "right")?)?;
                K::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                }
            }
            "comparison_operator" => self.comparison(n)?,
            "unary_operator" | "not_operator" => {
                let operand_node = self.required(n, "argument")?;
                let operator = self
                    .field(n, "operator")
                    .map(|operator| self.text(operator).trim().to_string())
                    .unwrap_or_else(|| "not".to_string());
                match operator.as_str() {
                    "-" => {
                        let operand = self.expression(operand_node)?;
                        let ty = self.type_of(&operand)?;
                        if !matches!(
                            ty,
                            ValueType::Integer | ValueType::Float | ValueType::Float32
                        ) {
                            return Err(self.at(n, "unary minus needs a number"));
                        }
                        K::Unary {
                            op: UnaryOp::Negate,
                            operand: Box::new(operand),
                        }
                    }
                    "+" => return self.expression(operand_node),
                    "not" => {
                        let operand = self.condition(operand_node)?;
                        K::Unary {
                            op: UnaryOp::Not,
                            operand: Box::new(operand),
                        }
                    }
                    other => {
                        return Err(
                            self.at(n, &format!("unary operator {other:?} is not supported"))
                        );
                    }
                }
            }
            "call" => return self.call(n),
            "list" => return self.list_literal(n, None),
            "dictionary" => return self.dictionary_literal(n, None),
            "set" => return self.set_literal(n, None),
            "tuple" | "expression_list" => return self.tuple_literal(n, None),
            other => {
                return Err(self.at(
                    n,
                    &format!(
                        "expression {other} is not in the static subset; dynamic lowering is required"
                    ),
                ));
            }
        };
        Ok(self.e(kind, n))
    }
}

impl<'a> StaticLowerer<'a> {
    fn decode_string(&self, n: NodeId) -> Result<String, Error> {
        let mut raw = false;
        let mut formatted = false;
        let mut bytes = false;
        let mut text = String::new();
        for child in self.t.all_children(n) {
            match self.kind(child) {
                "string_start" => {
                    let prefix = strings::prefix(self.text(child));
                    raw = prefix.contains('r');
                    formatted = prefix.contains('f');
                    bytes = prefix.contains('b');
                }
                "string_content" | "escape_sequence" => {
                    if formatted {
                        return Err(
                            self.at(n, "f-strings are dynamic and not in the static subset")
                        );
                    }
                    if bytes {
                        return Err(self.at(n, "bytes literals are not in the static subset"));
                    }
                    if raw {
                        text.push_str(self.text(child));
                    } else {
                        text.push_str(
                            &strings::unescape(self.text(child))
                                .map_err(|message| self.at(child, &message))?,
                        );
                    }
                }
                "interpolation" => {
                    return Err(self.at(n, "f-strings are dynamic and not in the static subset"));
                }
                _ => {}
            }
        }
        if formatted {
            return Err(self.at(n, "f-strings are dynamic and not in the static subset"));
        }
        Ok(text)
    }

    fn comparison(&mut self, n: NodeId) -> Result<K, Error> {
        let operands = self.t.unfielded(n);
        let operators = self.fields(n, "operators");
        if operands.len() != operators.len() + 1 {
            return Err(self.at(n, "a malformed comparison"));
        }
        if operators.len() != 1 {
            return Err(self.at(n, "chained comparisons are not in the static subset"));
        }
        let left = self.expression(operands[0])?;
        let right = self.expression(operands[1])?;
        let left_type = self.type_of(&left)?;
        let right_type = self.type_of(&right)?;
        if matches!(left_type, ValueType::Reference(_))
            || matches!(right_type, ValueType::Reference(_))
        {
            return Err(self.at(n, "comparing objects or lists is not in the static subset"));
        }
        let spelled = self
            .text(operators[0])
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if spelled == "in" || spelled == "not in" {
            let key = left;
            let container = right;
            let contains = match right_type {
                ValueType::Aggregate(id)
                    if matches!(
                        self.types.get(id.0 as usize),
                        Some(TypeDefinition::Mapping { .. } | TypeDefinition::Set { .. })
                    ) =>
                {
                    K::MapContains {
                        container: Box::new(container),
                        key: Box::new(key),
                    }
                }
                _ => {
                    return Err(self.at(
                        n,
                        "membership is supported on dicts and sets in the static subset",
                    ));
                }
            };
            if spelled == "not in" {
                return Ok(K::Unary {
                    op: UnaryOp::Not,
                    operand: Box::new(Expression::new(contains, self.span(n))),
                });
            }
            return Ok(contains);
        }
        let op = self.binary_operator(n, &spelled)?;
        Ok(K::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }
}

impl<'a> StaticLowerer<'a> {
    fn call(&mut self, n: NodeId) -> Result<Expression, Error> {
        let function = self.required(n, "function")?;
        let arguments = self.children(self.required(n, "arguments")?);
        for &argument in &arguments {
            if matches!(
                self.kind(argument),
                "keyword_argument" | "list_splat" | "dictionary_splat"
            ) {
                return Err(self.at(
                    argument,
                    "only positional arguments are in the static subset",
                ));
            }
        }
        match self.kind(function) {
            "identifier" => {
                let name = self.text(function).to_string();
                self.ensure_stable_function_global(&name, function)?;
                let user_bound = self.user_bound(&name);
                let imported = self
                    .active_function_import_at(&name)
                    .map(|(position, imported)| (position, imported.clone()));
                let local = self
                    .active_local_function_at(&name)
                    .map(|(position, function)| (position, function.clone()));
                let class_binding = self
                    .active_class_at(&name)
                    .map(|(position, class)| (position, class.name.clone()));
                let latest = [
                    imported.as_ref().map(|(position, _)| *position),
                    local.as_ref().map(|(position, _)| *position),
                    class_binding.as_ref().map(|(position, _)| *position),
                ]
                .into_iter()
                .flatten()
                .max();
                if let Some((position, imported)) = imported
                    && Some(position) == latest
                {
                    return self.call_imported(n, &imported, &arguments);
                }
                if let Some((position, (qualified, parameters, _returns))) = local
                    && Some(position) == latest
                {
                    return self.call_known(n, &qualified, &parameters, &arguments);
                }
                if let Some((position, class_name)) = class_binding
                    && Some(position) == latest
                {
                    let constructor = self.names.constructor(&class_name);
                    if let Some((parameters, _returns)) = self.signatures.get(&constructor).cloned()
                    {
                        return self.call_known(n, &constructor, &parameters, &arguments);
                    }
                }
                if !user_bound {
                    if name == "len" {
                        return self.len_call(n, &arguments);
                    }
                    if name == "str" {
                        return self.str_call(n, &arguments);
                    }
                    if is_exception_name(&name) {
                        return self.exception_value(n, &name, &arguments);
                    }
                }
                Err(self.at(
                    function,
                    &format!("{name} is not defined in the static subset"),
                ))
            }
            "attribute" => {
                let object_node = self.required(function, "object")?;
                let method = self.identifier_text(self.required(function, "attribute")?)?;
                if self.kind(object_node) == "identifier" {
                    let object_name = self.text(object_node);
                    self.ensure_stable_function_global(object_name, function)?;
                    if let Some(imports) = self.active_module_import(object_name) {
                        let module = object_name.to_string();
                        let imported = imports.get(&method).cloned().ok_or_else(|| {
                            self.at(
                                function,
                                &format!(
                                    "module {module:?} has no statically typed function {method:?}"
                                ),
                            )
                        })?;
                        return self.call_imported(n, &imported, &arguments);
                    }
                }
                let object = self.expression(object_node)?;
                let ty = self.type_of(&object)?;
                let Some(class) = self.class_of_type(ty) else {
                    return Err(self.at(
                        function,
                        "methods are called on objects of a class in the static subset",
                    ));
                };
                let class_name = class.name.clone();
                let qualified = self.names.method(&class_name, &method);
                let Some((parameters, _returns)) = self.signatures.get(&qualified).cloned() else {
                    return Err(self.at(
                        function,
                        &format!("class {class_name} has no method {method}"),
                    ));
                };
                let mut lowered = vec![object];
                let expected = parameters.get(1..).unwrap_or(&[]);
                for (index, argument) in arguments.into_iter().enumerate() {
                    let expected = expected.get(index).copied();
                    lowered.push(self.value(argument, expected)?);
                }
                Ok(self.e(
                    K::Call {
                        function: qualified,
                        arguments: lowered,
                    },
                    n,
                ))
            }
            _ => Err(self.at(function, "only named functions and methods are called")),
        }
    }

    fn class_of_type(&self, ty: ValueType) -> Option<&Class> {
        match ty {
            ValueType::Reference(id) => self.class_by_type(id),
            _ => None,
        }
    }
}

impl<'a> StaticLowerer<'a> {
    fn len_call(&mut self, n: NodeId, arguments: &[NodeId]) -> Result<Expression, Error> {
        if arguments.len() != 1 {
            return Err(self.at(n, "len takes one value"));
        }
        let value = self.expression(arguments[0])?;
        let ty = self.type_of(&value)?;
        if self.list_element(ty).is_some() {
            return Ok(self.e(
                K::Length {
                    value: Box::new(value),
                    value_type: ValueType::Integer,
                },
                n,
            ));
        }
        if let ValueType::Aggregate(id) = ty
            && matches!(
                self.types.get(id.0 as usize),
                Some(
                    TypeDefinition::Mapping { .. }
                        | TypeDefinition::Set { .. }
                        | TypeDefinition::Tuple { .. }
                )
            )
        {
            return Ok(self.e(
                K::ContainerLen {
                    container: Box::new(value),
                    value_type: ValueType::Integer,
                },
                n,
            ));
        }
        Err(self.at(
            n,
            "len is supported on lists, dicts, sets and tuples in the static subset",
        ))
    }

    fn str_call(&mut self, n: NodeId, arguments: &[NodeId]) -> Result<Expression, Error> {
        if arguments.len() != 1 {
            return Err(self.at(n, "str takes one value"));
        }
        let value = self.expression(arguments[0])?;
        let ty = self.type_of(&value)?;
        if ty == ValueType::String {
            return Ok(value);
        }
        if let ValueType::Reference(id) = ty
            && self.exception_types.contains(&id)
        {
            return Ok(self.e(
                K::Field {
                    value: Box::new(value),
                    field: "message".into(),
                },
                n,
            ));
        }
        Err(self.at(n, "str conversion is not in the static subset"))
    }

    fn call_known(
        &mut self,
        n: NodeId,
        qualified: &str,
        parameters: &[ValueType],
        arguments: &[NodeId],
    ) -> Result<Expression, Error> {
        if arguments.len() != parameters.len() {
            return Err(self.at(
                n,
                &format!("{qualified} takes {} arguments", parameters.len()),
            ));
        }
        let mut lowered = Vec::with_capacity(arguments.len());
        for (argument, expected) in arguments.iter().zip(parameters) {
            lowered.push(self.value(*argument, Some(*expected))?);
        }
        Ok(self.e(
            K::Call {
                function: qualified.to_string(),
                arguments: lowered,
            },
            n,
        ))
    }

    fn call_imported(
        &mut self,
        n: NodeId,
        imported: &ImportedFunction,
        arguments: &[NodeId],
    ) -> Result<Expression, Error> {
        let qualified = self.use_imported(imported);
        self.call_known(n, &qualified, &imported.parameters, arguments)
    }

    fn exception_type(&mut self, class: &str) -> TypeId {
        if let Some(existing) = self.exception_classes.get(class) {
            return *existing;
        }
        let name = self.names.exception_type(class);
        let id = self.intern_type(TypeDefinition::Object {
            name,
            fields: vec![Field {
                name: "message".into(),
                value_type: ValueType::String,
            }],
            span: Span::EMPTY,
        });
        self.exception_classes.insert(class.to_string(), id);
        self.exception_types.insert(id);
        id
    }

    fn exception_value(
        &mut self,
        n: NodeId,
        class: &str,
        arguments: &[NodeId],
    ) -> Result<Expression, Error> {
        if arguments.len() > 1 {
            return Err(self.at(n, "exception construction takes at most one message"));
        }
        let message = match arguments.first() {
            Some(&argument) => {
                let value = self.expression(argument)?;
                if self.type_of(&value)? != ValueType::String {
                    return Err(self.at(argument, "an exception message must be a string"));
                }
                value
            }
            None => self.e(K::Literal(Literal::String(String::new())), n),
        };
        let id = self.exception_type(class);
        Ok(self.e(
            K::New {
                value_type: ValueType::Reference(id),
                fields: vec![("message".into(), message)],
            },
            n,
        ))
    }
}

fn is_exception_name(name: &str) -> bool {
    matches!(
        name,
        "ArithmeticError"
            | "AssertionError"
            | "AttributeError"
            | "BaseException"
            | "BaseExceptionGroup"
            | "BlockingIOError"
            | "BrokenPipeError"
            | "BufferError"
            | "BytesWarning"
            | "ChildProcessError"
            | "ConnectionAbortedError"
            | "ConnectionError"
            | "ConnectionRefusedError"
            | "ConnectionResetError"
            | "DeprecationWarning"
            | "EOFError"
            | "EncodingWarning"
            | "EnvironmentError"
            | "Exception"
            | "ExceptionGroup"
            | "FileExistsError"
            | "FileNotFoundError"
            | "FloatingPointError"
            | "FutureWarning"
            | "GeneratorExit"
            | "IOError"
            | "ImportError"
            | "ImportWarning"
            | "IndentationError"
            | "IndexError"
            | "InterruptedError"
            | "IsADirectoryError"
            | "KeyError"
            | "KeyboardInterrupt"
            | "LookupError"
            | "MemoryError"
            | "ModuleNotFoundError"
            | "NameError"
            | "NotADirectoryError"
            | "NotImplementedError"
            | "OSError"
            | "OverflowError"
            | "PendingDeprecationWarning"
            | "PermissionError"
            | "ProcessLookupError"
            | "PythonFinalizationError"
            | "RecursionError"
            | "ReferenceError"
            | "ResourceWarning"
            | "RuntimeError"
            | "RuntimeWarning"
            | "StopAsyncIteration"
            | "StopIteration"
            | "SyntaxError"
            | "SyntaxWarning"
            | "SystemError"
            | "TabError"
            | "TimeoutError"
            | "TypeError"
            | "UnboundLocalError"
            | "UnicodeDecodeError"
            | "UnicodeEncodeError"
            | "UnicodeError"
            | "UnicodeTranslateError"
            | "UnicodeWarning"
            | "UserWarning"
            | "ValueError"
            | "Warning"
            | "ZeroDivisionError"
    )
}

fn default_python_module_name(
    info: &ModuleInfo,
    key: &str,
    module_path: &Path,
    is_entry: bool,
) -> String {
    if is_entry {
        return "__main__".to_string();
    }
    let stem = || {
        module_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| info.name.clone())
    };
    if info.package.is_empty() {
        return stem();
    }
    let parts: Vec<&str> = info.package.split('.').collect();
    let mut root = module_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    for _ in 0..parts.len() {
        match root.parent() {
            Some(parent) => root = parent.to_path_buf(),
            None => break,
        }
    }
    let mut directory = root;
    let is_package = parts.iter().all(|part| {
        directory.push(part);
        directory.join("__init__.py").is_file()
    });
    if is_package { key.to_string() } else { stem() }
}

/// Whether `name` is a Python exception base class with subclasses. The
/// static subset gives each exception class its own payload type and matches
/// handlers exactly, so catching a base class would miss its subclasses.
fn exception_base_class(name: &str) -> bool {
    matches!(
        name,
        "BaseException"
            | "Exception"
            | "LookupError"
            | "ArithmeticError"
            | "OSError"
            | "EnvironmentError"
            | "IOError"
            | "RuntimeError"
            | "SyntaxError"
            | "IndentationError"
            | "ImportError"
            | "UnicodeError"
            | "NameError"
            | "Warning"
            | "ConnectionError"
    )
}

impl<'a> StaticLowerer<'a> {
    fn try_statement(&mut self, n: NodeId) -> Result<Statement, Error> {
        let body = self.block(self.required(n, "body")?, true)?;
        let mut handlers = vec![];
        let mut finally_body = vec![];
        for child in self.children(n) {
            match self.kind(child) {
                "except_clause" => handlers.push(self.except_handler(child)?),
                "else_clause" => {
                    return Err(self.at(child, "try-else is not in the static subset"));
                }
                "finally_clause" => {
                    let block = self
                        .children(child)
                        .into_iter()
                        .next()
                        .ok_or_else(|| self.at(child, "finally without a body"))?;
                    finally_body = self.block(block, true)?;
                }
                _ => {}
            }
        }
        Ok(Statement::TypedTry {
            body,
            handlers,
            finally_body,
        })
    }

    fn except_handler(&mut self, n: NodeId) -> Result<TypedHandler, Error> {
        let (class_node, alias) = match self.field(n, "value") {
            None => (None, None),
            Some(value) if self.kind(value) == "as_pattern" => {
                let children = self.children(value);
                let class = children.first().copied();
                let alias = self.field(value, "alias").map(|alias| {
                    if self.children(alias).is_empty() {
                        self.text(alias).to_string()
                    } else {
                        self.children(alias)
                            .into_iter()
                            .map(|child| self.text(child))
                            .collect::<Vec<_>>()
                            .join("")
                    }
                });
                (class, alias)
            }
            Some(value) => (Some(value), None),
        };
        let block = self
            .children(n)
            .into_iter()
            .rfind(|&child| self.kind(child) == "block")
            .ok_or_else(|| self.at(n, "except without a body"))?;
        let (exception_type, binding) = match class_node {
            Some(class) => {
                let class_name = self.exception_class_name(class)?;
                if exception_base_class(&class_name) {
                    return Err(self.at(
                        n,
                        &format!(
                            "catching {class_name} is not in the static subset: the Python \
                             exception hierarchy is not modeled, so a subtype could be missed"
                        ),
                    ));
                }
                let id = self.exception_type(&class_name);
                let binding = alias.map(|alias| self.names.variable(&alias));
                (Some(ValueType::Reference(id)), binding)
            }
            None => {
                if alias.is_some() {
                    return Err(self.at(n, "a bare except cannot bind a name"));
                }
                (None, None)
            }
        };
        if let Some(name) = &binding
            && let Some(ty) = exception_type
            && let Some(scope) = self.scopes.last_mut()
        {
            scope.insert(
                name.clone(),
                ScopeEntry {
                    value_type: ty,
                    position: self.position,
                },
            );
        }
        let body = self.block(block, false)?;
        if let Some(name) = &binding
            && let Some(scope) = self.scopes.last_mut()
        {
            scope.remove(name);
        }
        Ok(TypedHandler {
            exception_type,
            name: binding,
            body,
        })
    }

    fn exception_class_name(&self, n: NodeId) -> Result<String, Error> {
        match self.kind(n) {
            "identifier" => Ok(self.text(n).to_string()),
            "attribute" => self.identifier_text(self.required(n, "attribute")?),
            other => Err(self.at(n, &format!("exception class {other} is not supported"))),
        }
    }

    fn raise_statement(&mut self, n: NodeId) -> Result<Statement, Error> {
        let value_node = self
            .t
            .unfielded(n)
            .into_iter()
            .find(|&child| self.kind(child) != "raise_statement")
            .ok_or_else(|| self.at(n, "bare raise is not in the static subset"))?;
        let value = self.expression(value_node)?;
        let ty = self.type_of(&value)?;
        let ValueType::Reference(id) = ty else {
            return Err(self.at(value_node, "raise needs a typed exception value"));
        };
        if !self.exception_types.contains(&id) {
            return Err(self.at(value_node, "raise needs a typed exception value"));
        }
        Ok(Statement::TypedRaise { value })
    }
}

impl<'a> StaticLowerer<'a> {
    fn for_loop(&mut self, n: NodeId) -> Result<Vec<Statement>, Error> {
        if self.field(n, "alternative").is_some() {
            return Err(self.at(n, "for-else is not in the static subset"));
        }
        let target = self.required(n, "left")?;
        let original = self.identifier_text(target)?;
        let name = self.names.variable(&original);
        let iterable = self.required(n, "right")?;
        let span = self.span(n);
        let counter = self.fresh("for");
        let limit = self.fresh("for_end");
        let named = |value: &str| Expression::new(K::Name(value.to_string()), span);
        let integer =
            |value: &str| Expression::new(K::Literal(Literal::Integer(value.to_string())), span);
        let let_statement = |name: &str, ty: ValueType, value: Expression| Statement::Let {
            name: name.to_string(),
            value_type: Some(ty),
            value,
            span,
        };
        let mut before = vec![];
        let next_counter = || {
            Expression::new(
                K::Binary {
                    op: BinaryOp::Add,
                    left: Box::new(named(&counter)),
                    right: Box::new(integer("1")),
                },
                span,
            )
        };
        let is_range = self.kind(iterable) == "call"
            && self.is_named_call(iterable, "range")
            && !self.user_bound("range");
        let (condition, element, element_type) = if is_range {
            let args = self.children(self.required(iterable, "arguments")?);
            let (start, stop) = match args.as_slice() {
                [stop] => (integer("0"), self.expression(*stop)?),
                [start, stop] => (self.expression(*start)?, self.expression(*stop)?),
                _ => {
                    return Err(self.at(iterable, "range takes a stop, or a start and a stop"));
                }
            };
            if self.type_of(&start)? != ValueType::Integer
                || self.type_of(&stop)? != ValueType::Integer
            {
                return Err(self.at(iterable, "range bounds must be ints"));
            }
            let initial = Expression::new(
                K::Binary {
                    op: BinaryOp::Subtract,
                    left: Box::new(start),
                    right: Box::new(integer("1")),
                },
                span,
            );
            before.push(let_statement(&counter, ValueType::Integer, initial));
            before.push(let_statement(&limit, ValueType::Integer, stop));
            (
                Expression::new(
                    K::Binary {
                        op: BinaryOp::Less,
                        left: Box::new(next_counter()),
                        right: Box::new(named(&limit)),
                    },
                    span,
                ),
                named(&counter),
                ValueType::Integer,
            )
        } else {
            let list = self.expression(iterable)?;
            let list_type = self.type_of(&list)?;
            let element_type = self
                .list_element(list_type)
                .ok_or_else(|| self.at(iterable, "for loops run over range(..) or a list"))?;
            before.push(let_statement(&limit, list_type, list));
            before.push(let_statement(&counter, ValueType::Integer, integer("-1")));
            (
                Expression::new(
                    K::Binary {
                        op: BinaryOp::Less,
                        left: Box::new(next_counter()),
                        right: Box::new(Expression::new(
                            K::Length {
                                value: Box::new(named(&limit)),
                                value_type: ValueType::Integer,
                            },
                            span,
                        )),
                    },
                    span,
                ),
                Expression::new(
                    K::Index {
                        value: Box::new(named(&limit)),
                        index: Box::new(named(&counter)),
                    },
                    span,
                ),
                element_type,
            )
        };
        self.scopes.push(HashMap::new());
        let mut body = vec![Statement::Assign {
            name: counter.clone(),
            value: next_counter(),
            span,
        }];
        match self.lookup(&name) {
            Some(existing) => {
                if existing != element_type {
                    return Err(self.at(target, "the loop variable changes type"));
                }
                body.push(Statement::Assign {
                    name: name.clone(),
                    value: element,
                    span,
                });
            }
            None => {
                body.push(Statement::Let {
                    name: name.clone(),
                    value_type: Some(element_type),
                    value: element,
                    span,
                });
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(
                        name,
                        ScopeEntry {
                            value_type: element_type,
                            position: self.position,
                        },
                    );
                }
            }
        }
        for child in self.children(self.required(n, "body")?) {
            body.extend(self.statement(child)?);
        }
        self.scopes.pop();
        before.push(Statement::While {
            condition,
            body,
            label: None,
        });
        Ok(before)
    }
}

impl<'a> StaticLowerer<'a> {
    fn type_of(&self, expression: &Expression) -> Result<ValueType, Error> {
        let unknown = |message: String| self.error_at_span(expression.span, &message);
        Ok(match &expression.kind {
            K::Literal(literal) => match literal {
                Literal::Integer(_) => ValueType::Integer,
                Literal::Float(_) => ValueType::Float,
                Literal::Boolean(_) => ValueType::Boolean,
                Literal::String(_) => ValueType::String,
                Literal::Unit => ValueType::Unit,
                Literal::Fixed {
                    bits, signedness, ..
                } => ValueType::Fixed {
                    bits: *bits,
                    signedness: *signedness,
                },
                other => return Err(unknown(format!("literal {other:?} is not static"))),
            },
            K::Name(name) => self
                .lookup(name)
                .ok_or_else(|| unknown(format!("{name} is not defined here")))?,
            K::Call { function, .. } => self
                .signatures
                .get(function)
                .map(|(_, returns)| *returns)
                .ok_or_else(|| unknown(format!("{function} is not defined")))?,
            K::Unary { op, operand } => match op {
                UnaryOp::Not => ValueType::Boolean,
                _ => self.type_of(operand)?,
            },
            K::Binary { op, left, .. } => match op {
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                | BinaryOp::And
                | BinaryOp::Or => ValueType::Boolean,
                _ => self.type_of(left)?,
            },
            K::Convert { to, .. } => *to,
            K::Field { value, field } => {
                let ty = self.type_of(value)?;
                match ty {
                    ValueType::Reference(id) => {
                        let Some(TypeDefinition::Object { name, fields, .. }) =
                            self.types.get(id.0 as usize)
                        else {
                            return Err(unknown("only objects have fields".into()));
                        };
                        fields
                            .iter()
                            .find(|candidate| candidate.name == *field)
                            .map(|candidate| candidate.value_type)
                            .ok_or_else(|| unknown(format!("{name} has no field {field}")))?
                    }
                    ValueType::Aggregate(id) => {
                        let Some(TypeDefinition::Record { fields, .. }) =
                            self.types.get(id.0 as usize)
                        else {
                            return Err(unknown("only records have fields".into()));
                        };
                        fields
                            .iter()
                            .find(|candidate| candidate.name == *field)
                            .map(|candidate| candidate.value_type)
                            .ok_or_else(|| unknown(format!("the record has no field {field}")))?
                    }
                    _ => return Err(unknown("only objects and records have fields".into())),
                }
            }
            K::Index { value, index } => {
                let ty = self.type_of(value)?;
                if let Some(element) = self.list_element(ty) {
                    element
                } else if let ValueType::Aggregate(id) = ty
                    && let Some(TypeDefinition::Tuple { elements }) = self.types.get(id.0 as usize)
                {
                    let text = match &index.kind {
                        K::Literal(Literal::Integer(text)) => text,
                        K::Literal(Literal::Fixed { value, .. }) => value,
                        _ => {
                            return Err(unknown("a tuple index must be an integer literal".into()));
                        }
                    };
                    let at = text
                        .parse::<usize>()
                        .map_err(|_| unknown("a tuple index must be non-negative".into()))?;
                    *elements
                        .get(at)
                        .ok_or_else(|| unknown("tuple index out of range".into()))?
                } else {
                    return Err(unknown("only lists and tuples are indexed".into()));
                }
            }
            K::Length { value_type, .. }
            | K::ContainerLen { value_type, .. }
            | K::New { value_type, .. }
            | K::Sequence { value_type, .. }
            | K::Record { value_type, .. }
            | K::TypedMap { value_type, .. }
            | K::SetLiteral { value_type, .. }
            | K::TypedTuple { value_type, .. } => *value_type,
            K::MapContains { .. } => ValueType::Boolean,
            K::MapGet { result_type, .. } => *result_type,
            K::Conditional { then_value, .. } => self.type_of(then_value)?,
            other => {
                return Err(unknown(format!(
                    "the static frontend does not build {other:?}"
                )));
            }
        })
    }
}

fn strip_generic<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.strip_prefix(name)?
        .strip_prefix('[')?
        .strip_suffix(']')
}

fn split_generic(text: &str) -> Vec<&str> {
    let mut parts = vec![];
    let mut depth = 0usize;
    let mut start = 0usize;
    for (at, character) in text.char_indices() {
        match character {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(text[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim());
    parts.into_iter().filter(|part| !part.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ModuleInfo, lower_static, parse};

    #[test]
    fn a_continue_runs_the_for_increment_before_the_next_iteration() {
        let source = "def f(n: int) -> int:\n    total = 0\n    for i in range(n):\n        if i == 1:\n            continue\n        total = total + i\n    return total\n";
        let tree = parse(source).expect("the fixture parses");
        let info = ModuleInfo {
            name: "main".into(),
            file: "main.py".into(),
            package: String::new(),
            in_place: false,
        };
        let program = lower_static(&tree, source, &info).expect("the fixture lowers");
        let loop_body = program
            .functions
            .iter()
            .flat_map(|function| &function.body)
            .find_map(|statement| match statement {
                Statement::While { body, .. } => Some(body),
                _ => None,
            })
            .expect("for loop becomes a while loop");
        fn contains_continue(statements: &[Statement]) -> bool {
            statements.iter().any(|statement| match statement {
                Statement::Continue { .. } => true,
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => contains_continue(then_body) || contains_continue(else_body),
                Statement::While { body, .. } => contains_continue(body),
                _ => false,
            })
        }
        assert!(
            contains_continue(loop_body),
            "the fixture continues inside the loop: {loop_body:?}"
        );
        let Some(Statement::Assign { name, value, .. }) = loop_body.first() else {
            panic!(
                "the loop counter must advance before the continue can skip it, found {:?}",
                loop_body.first()
            );
        };
        assert!(name.starts_with("__uast_for_"), "counter name: {name}");
        assert!(
            matches!(
                value.kind,
                K::Binary {
                    op: BinaryOp::Add,
                    ..
                }
            ),
            "the first statement advances the counter: {value:?}"
        );
    }
}
