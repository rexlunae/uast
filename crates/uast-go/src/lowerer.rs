use crate::node_support::{children, error, text};
use crate::{ConstantValue, Error, GoType, PackageIndex, TypeTable};
use std::collections::HashMap;
use tree_sitter::Node;
use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind as K, Global, GlobalInit, GlobalMeta, Implementation, Literal,
    Member, MemberRole, Program, ValueType,
};

/// Lowers one Go source file against its package's declarations.
pub struct Lowerer<'a> {
    pub source: &'a str,
    pub root: Node<'a>,
    pub package: &'a PackageIndex,
    pub types: TypeTable,
    pub program: Program,
    pub scopes: Vec<HashMap<String, GoType>>,
    pub imports: HashMap<String, String>,
    pub results: Vec<GoType>,
    pub named_results: Vec<String>,
    pub counter: usize,
    pub entry: Option<String>,
    pub receiver_var: Option<String>,
}

impl<'a> Lowerer<'a> {
    /// Creates a lowerer for the CST of `source` with its package index.
    pub fn new(source: &'a str, root: Node<'a>, package: &'a PackageIndex) -> Result<Self, Error> {
        let types = TypeTable::new(package).map_err(Error::new)?;
        Ok(Self {
            source,
            root,
            package,
            types,
            program: Program::default(),
            scopes: vec![HashMap::new()],
            imports: HashMap::new(),
            results: Vec::new(),
            named_results: Vec::new(),
            counter: 0,
            entry: None,
            receiver_var: None,
        })
    }

    /// Lowers the file into a `Program`, with its entry point when it
    /// declares `main`.
    pub fn lower(mut self) -> Result<(Program, Option<String>), Error> {
        self.collect_imports()?;
        self.collect_package_globals()?;
        self.register_members_and_implementations()?;
        self.lower_declarations()?;
        self.program.types = std::mem::take(&mut self.types.types);
        Ok((self.program, self.entry))
    }

    fn collect_imports(&mut self) -> Result<(), Error> {
        for child in children(self.root) {
            if child.kind() != "import_declaration" {
                continue;
            }
            let mut specs = Vec::new();
            for part in children(child) {
                if part.kind() == "import_spec_list" {
                    specs.extend(children(part));
                } else {
                    specs.push(part);
                }
            }
            for spec in specs {
                if spec.kind() != "import_spec" {
                    continue;
                }
                let path_node = spec
                    .child_by_field_name("path")
                    .ok_or_else(|| error(spec, "import without a path"))?;
                let path = crate::literals::string_literal(path_node, self.source)?;
                match path.as_str() {
                    "unsafe" => {
                        return Err(error(spec, "unsupported construct: the unsafe package"));
                    }
                    "reflect" => {
                        return Err(error(spec, "unsupported construct: the reflect package"));
                    }
                    "C" => {
                        return Err(error(spec, "unsupported construct: cgo (import \"C\")"));
                    }
                    _ => {}
                }
                let alias = spec
                    .child_by_field_name("name")
                    .map(|node| text(node, self.source));
                if matches!(alias, Some("_") | Some(".")) {
                    continue;
                }
                let local = match alias {
                    Some(alias) => alias.to_string(),
                    None => path.rsplit('/').next().unwrap_or(path.as_str()).to_string(),
                };
                self.imports.insert(local, path);
            }
        }
        Ok(())
    }
}

impl<'a> Lowerer<'a> {
    fn collect_package_globals(&mut self) -> Result<(), Error> {
        for (name, info) in &self.package.constants {
            let value_type = self
                .types
                .value_type(&info.value_type)
                .map_err(Error::new)?;
            let value = self.constant_expression(&info.value, &info.value_type)?;
            self.program.globals.push(Global {
                name: name.clone(),
                value_type,
                value,
                span: Span::EMPTY,
                constant: true,
            });
        }
        let variable_names: Vec<String> = self.package.variables.keys().cloned().collect();
        for name in variable_names {
            let info = self.package.variables[&name].clone();
            let ty = info.value_type.clone();
            if ty == GoType::Unknown {
                continue;
            }
            let value_type = self.types.value_type(&ty).map_err(Error::new)?;
            let value = match &info.initial {
                Some(initial) => self.constant_expression(initial, &ty)?,
                None => self.zero_expression(ty.clone(), value_type)?,
            };
            self.program.globals.push(Global {
                name: name.clone(),
                value_type,
                value,
                span: Span::EMPTY,
                constant: false,
            });
            self.program.global_meta.insert(
                name,
                GlobalMeta {
                    init_order: GlobalInit::Constant,
                    ..GlobalMeta::default()
                },
            );
        }
        Ok(())
    }

    fn constant_expression(
        &mut self,
        value: &ConstantValue,
        ty: &GoType,
    ) -> Result<Expression, Error> {
        let value_type = self.types.value_type(ty).map_err(Error::new)?;
        let literal = self.constant_literal(value, value_type)?;
        Ok(Expression::new(literal, Span::EMPTY))
    }

    fn constant_literal(
        &mut self,
        value: &ConstantValue,
        value_type: ValueType,
    ) -> Result<K, Error> {
        Ok(match value {
            ConstantValue::Int(value) => match value_type {
                ValueType::Float => K::Literal(Literal::Float(format!("{value}"))),
                ValueType::Fixed { bits, signedness } => K::Literal(Literal::Fixed {
                    value: value.to_string(),
                    bits,
                    signedness,
                }),
                _ => K::Literal(Literal::Integer(value.to_string())),
            },
            ConstantValue::Float(value) => K::Literal(Literal::Float(value.clone())),
            ConstantValue::Bool(value) => K::Literal(Literal::Boolean(*value)),
            ConstantValue::String(value) => K::Literal(Literal::String(value.clone())),
        })
    }

    fn register_members_and_implementations(&mut self) -> Result<(), Error> {
        for (receiver, methods) in &self.package.methods {
            let Some(struct_id) = self.types.struct_id(receiver) else {
                continue;
            };
            for method in methods.values() {
                self.program.members.push(Member {
                    of: struct_id,
                    function: method_function_name(receiver, &method.name),
                    name: method.name.clone(),
                    role: MemberRole::Method,
                });
            }
        }
        for (interface_name, interface) in &self.package.interfaces {
            let Some(interface_id) = self.types.interface_id(interface_name) else {
                continue;
            };
            for struct_name in self.package.structs.keys() {
                let Some(struct_id) = self.types.struct_id(struct_name) else {
                    continue;
                };
                let Some(methods) = self.package.methods.get(struct_name) else {
                    continue;
                };
                let mut functions = Vec::new();
                let mut fits = true;
                for required in &interface.methods {
                    let Some(implementation) = methods.get(&required.name) else {
                        fits = false;
                        break;
                    };
                    if implementation.receiver_pointer
                        || !signatures_match(&implementation.signature, &required.signature)
                    {
                        fits = false;
                        break;
                    }
                    functions.push(method_function_name(struct_name, &required.name));
                }
                if fits {
                    self.program.implementations.push(Implementation {
                        interface: interface_id,
                        of: struct_id,
                        functions,
                    });
                }
            }
        }
        Ok(())
    }
}

impl<'a> Lowerer<'a> {
    pub(crate) fn next_id(&mut self) -> usize {
        let id = self.counter;
        self.counter += 1;
        id
    }

    pub(crate) fn fresh_name(&mut self, base: &str) -> String {
        let id = self.next_id();
        format!("__go_{base}_{id}")
    }

    pub(crate) fn span(node: Node<'_>) -> Span {
        Span {
            start: node.start_byte() as u64,
            end: node.end_byte() as u64,
        }
    }

    pub(crate) fn lookup(&self, name: &str) -> Option<GoType> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        if let Some(info) = self.package.variables.get(name) {
            return Some(info.value_type.clone());
        }
        if let Some(info) = self.package.constants.get(name) {
            return Some(info.value_type.clone());
        }
        None
    }

    pub(crate) fn declare(&mut self, name: &str, ty: GoType) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ty);
        }
    }

    pub(crate) fn exists_in_current_scope(&self, name: &str) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.contains_key(name))
    }

    pub(crate) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(crate) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(crate) fn value_type(&mut self, ty: &GoType, node: Node<'_>) -> Result<ValueType, Error> {
        self.types
            .value_type(ty)
            .map_err(|message| error(node, message))
    }
}

/// The function name a Go method lowers to.
pub(crate) fn method_function_name(receiver: &str, method: &str) -> String {
    format!("__go_method_{receiver}__{method}")
}

/// The function name a Go top-level function lowers to.
pub(crate) fn function_name(name: &str) -> String {
    if name == "main" {
        "__go_main".to_string()
    } else {
        name.to_string()
    }
}

fn signatures_match(a: &crate::FunctionSignature, b: &crate::FunctionSignature) -> bool {
    a.parameter_types() == b.parameter_types() && a.result_types() == b.result_types()
}
