use crate::node_support::{children, error, field_children, text};
use crate::{
    ConstantInfo, ConstantValue, Error, FunctionSignature, GoType, InterfaceDefinition,
    MethodDefinition, StructDefinition, VariableInfo,
};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// Everything a Go package declares at its top level, gathered from all
/// files of the package so a file can be lowered against its siblings.
#[derive(Debug, Clone, Default)]
pub struct PackageIndex {
    pub package_name: String,
    pub structs: BTreeMap<String, StructDefinition>,
    pub interfaces: BTreeMap<String, InterfaceDefinition>,
    pub aliases: BTreeMap<String, GoType>,
    pub functions: BTreeMap<String, FunctionSignature>,
    pub methods: BTreeMap<String, BTreeMap<String, MethodDefinition>>,
    pub variables: BTreeMap<String, VariableInfo>,
    pub constants: BTreeMap<String, ConstantInfo>,
    pub constant_ints: BTreeMap<String, i64>,
}

/// Scans every source of one Go package into a [`PackageIndex`].
pub fn scan_package(sources: &[&str]) -> Result<PackageIndex, Error> {
    let mut index = PackageIndex::default();
    let mut iter = sources.iter();
    let Some(first) = iter.next() else {
        return Ok(index);
    };
    index.package_name = parse_package_name(first)?;
    for source in iter {
        let name = parse_package_name(source)?;
        if name != index.package_name {
            return Err(Error::new(format!(
                "Go package has conflicting package names {name:?} and {:?}",
                index.package_name
            )));
        }
    }
    let mut const_ints = BTreeMap::new();
    for source in sources {
        collect_constant_values(source, &mut index, &mut const_ints)?;
    }
    index.constant_ints = const_ints;
    for source in sources {
        scan_declarations(source, &mut index)?;
    }
    Ok(index)
}

pub(crate) fn parse_cst(source: &str) -> Result<tree_sitter::Tree, Error> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&crate::kind_mapper::language())
        .map_err(|error| Error::new(format!("cannot start Go parser: {error}")))?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| Error::new("tree-sitter produced no Go tree"))?;
    if tree.root_node().has_error() {
        return Err(first_syntax_error(tree.root_node()));
    }
    Ok(tree)
}

fn first_syntax_error(root: Node<'_>) -> Error {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.is_error() || node.is_missing() {
            return error(node, "Go syntax error near this construct");
        }
        let mut cursor = node.walk();
        let mut children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        children.reverse();
        stack.extend(children);
    }
    error(root, "Go source has syntax errors")
}

fn parse_package_name(source: &str) -> Result<String, Error> {
    let tree = parse_cst(source)?;
    let root = tree.root_node();
    for child in children(root) {
        if child.kind() == "package_clause" {
            let name = children(child)
                .into_iter()
                .find(|child| child.kind() == "package_identifier")
                .map(|child| text(child, source).to_string())
                .ok_or_else(|| error(child, "package clause without a name"))?;
            return Ok(name);
        }
    }
    Err(error(root, "Go file has no package clause"))
}

fn collect_constant_values(
    source: &str,
    index: &mut PackageIndex,
    const_ints: &mut BTreeMap<String, i64>,
) -> Result<(), Error> {
    let tree = parse_cst(source)?;
    let root = tree.root_node();
    for child in children(root) {
        if child.kind() != "const_declaration" {
            continue;
        }
        let mut iota = 0i64;
        let mut previous: Option<(Option<GoType>, Node<'_>)> = None;
        for spec in children(child) {
            if spec.kind() != "const_spec" {
                continue;
            }
            let names = field_children(spec, "name");
            let explicit_type = match spec.child_by_field_name("type") {
                Some(node) => Some(crate::type_parser::parse_type(node, source, const_ints)?),
                None => None,
            };
            let value_list = spec.child_by_field_name("value");
            let values: Vec<Node<'_>> = value_list.map(children).unwrap_or_default();
            if values.is_empty() && previous.is_none() {
                return Err(error(spec, "const declaration without a value"));
            }
            if let Some(&first) = values.first() {
                previous = Some((explicit_type.clone(), first));
            }
            for (position, name_node) in names.iter().enumerate() {
                let name = text(*name_node, source).to_string();
                let (ty, expr_node) = if position < values.len() {
                    (explicit_type.clone(), values[position])
                } else if let Some((prev_type, prev_expr)) = &previous {
                    (
                        explicit_type.clone().or_else(|| prev_type.clone()),
                        *prev_expr,
                    )
                } else {
                    return Err(error(spec, "const spec has fewer values than names"));
                };
                let value = eval_constant(expr_node, source, &index.constants, Some(iota))
                    .ok_or_else(|| error(expr_node, "unsupported constant expression"))?;
                if let ConstantValue::Int(value) = &value {
                    const_ints.insert(name.clone(), *value);
                }
                let value_type = ty.unwrap_or_else(|| constant_type(&value));
                index
                    .constants
                    .insert(name, ConstantInfo { value_type, value });
            }
            iota += 1;
        }
    }
    Ok(())
}

fn constant_type(value: &ConstantValue) -> GoType {
    match value {
        ConstantValue::Int(_) => GoType::Int64,
        ConstantValue::Float(_) => GoType::Float64,
        ConstantValue::Bool(_) => GoType::Bool,
        ConstantValue::String(_) => GoType::String,
    }
}

fn eval_constant(
    node: Node<'_>,
    source: &str,
    constants: &BTreeMap<String, ConstantInfo>,
    iota: Option<i64>,
) -> Option<ConstantValue> {
    match node.kind() {
        "int_literal" => crate::numeric_literals::int_literal(node, source)
            .ok()
            .map(ConstantValue::Int),
        "float_literal" => crate::numeric_literals::float_literal(node, source)
            .ok()
            .map(ConstantValue::Float),
        "interpreted_string_literal" | "raw_string_literal" => {
            crate::literals::string_literal(node, source)
                .ok()
                .map(ConstantValue::String)
        }
        "rune_literal" => crate::literals::rune_literal(node, source)
            .ok()
            .map(|c| ConstantValue::Int(i64::from(c as u32))),
        "true" => Some(ConstantValue::Bool(true)),
        "false" => Some(ConstantValue::Bool(false)),
        "iota" => iota.map(ConstantValue::Int),
        "identifier" => constants
            .get(text(node, source))
            .map(|info| info.value.clone()),
        "parenthesized_expression" => {
            let inner = children(node).into_iter().next()?;
            eval_constant(inner, source, constants, iota)
        }
        "unary_expression" => {
            let op = text(node.child_by_field_name("operator")?, source);
            let operand = eval_constant(
                node.child_by_field_name("operand")?,
                source,
                constants,
                iota,
            )?;
            match (op, operand) {
                ("-", ConstantValue::Int(v)) => Some(ConstantValue::Int(v.checked_neg()?)),
                ("+", ConstantValue::Int(v)) => Some(ConstantValue::Int(v)),
                ("-", ConstantValue::Float(v)) => Some(ConstantValue::Float(format!("-{v}"))),
                ("+", ConstantValue::Float(v)) => Some(ConstantValue::Float(v)),
                ("!", ConstantValue::Bool(b)) => Some(ConstantValue::Bool(!b)),
                _ => None,
            }
        }
        "binary_expression" => {
            let op = text(node.child_by_field_name("operator")?, source);
            let left = eval_constant(node.child_by_field_name("left")?, source, constants, iota)?;
            let right = eval_constant(node.child_by_field_name("right")?, source, constants, iota)?;
            eval_binary(op, left, right)
        }
        "type_conversion_expression" => {
            let operand = node.child_by_field_name("operand")?;
            eval_constant(operand, source, constants, iota)
        }
        _ => None,
    }
}

fn eval_binary(op: &str, left: ConstantValue, right: ConstantValue) -> Option<ConstantValue> {
    match (left, right) {
        (ConstantValue::Int(l), ConstantValue::Int(r)) => {
            let value = match op {
                "+" => l.checked_add(r)?,
                "-" => l.checked_sub(r)?,
                "*" => l.checked_mul(r)?,
                "/" if r != 0 => l.checked_div(r)?,
                "%" if r != 0 => l.checked_rem(r)?,
                "<<" if (0..64).contains(&r) => l.checked_shl(r as u32)?,
                ">>" if (0..64).contains(&r) => l.checked_shr(r as u32)?,
                "|" => l | r,
                "&" => l & r,
                "^" => l ^ r,
                "==" => return Some(ConstantValue::Bool(l == r)),
                "!=" => return Some(ConstantValue::Bool(l != r)),
                "<" => return Some(ConstantValue::Bool(l < r)),
                "<=" => return Some(ConstantValue::Bool(l <= r)),
                ">" => return Some(ConstantValue::Bool(l > r)),
                ">=" => return Some(ConstantValue::Bool(l >= r)),
                _ => return None,
            };
            Some(ConstantValue::Int(value))
        }
        (ConstantValue::String(l), ConstantValue::String(r)) => match op {
            "+" => Some(ConstantValue::String(format!("{l}{r}"))),
            "==" => Some(ConstantValue::Bool(l == r)),
            "!=" => Some(ConstantValue::Bool(l != r)),
            _ => None,
        },
        (ConstantValue::Bool(l), ConstantValue::Bool(r)) => match op {
            "&&" => Some(ConstantValue::Bool(l && r)),
            "||" => Some(ConstantValue::Bool(l || r)),
            "==" => Some(ConstantValue::Bool(l == r)),
            "!=" => Some(ConstantValue::Bool(l != r)),
            _ => None,
        },
        _ => None,
    }
}
fn scan_declarations(source: &str, index: &mut PackageIndex) -> Result<(), Error> {
    let tree = parse_cst(source)?;
    let root = tree.root_node();
    for child in children(root) {
        match child.kind() {
            "type_declaration" => scan_type_declaration(child, source, index)?,
            "function_declaration" => scan_function(child, source, index)?,
            "method_declaration" => scan_method(child, source, index)?,
            "var_declaration" => scan_vars(child, source, index)?,
            "const_declaration" => scan_const_types(child, source, index)?,
            _ => {}
        }
    }
    Ok(())
}

fn scan_type_declaration(
    node: Node<'_>,
    source: &str,
    index: &mut PackageIndex,
) -> Result<(), Error> {
    for spec in children(node) {
        match spec.kind() {
            "type_spec" | "type_alias" => {
                if spec.child_by_field_name("type_parameters").is_some() {
                    return Err(crate::node_support::unsupported(
                        spec,
                        "generic type parameters",
                    ));
                }
                let name_node = spec
                    .child_by_field_name("name")
                    .ok_or_else(|| error(spec, "type declaration without a name"))?;
                let name = text(name_node, source).to_string();
                let ty_node = spec
                    .child_by_field_name("type")
                    .ok_or_else(|| error(spec, "type declaration without a type"))?;
                match ty_node.kind() {
                    "struct_type" => {
                        let fields = crate::field_parser::parse_struct_fields(
                            ty_node,
                            source,
                            &index.constant_ints,
                        )?;
                        index
                            .structs
                            .insert(name.clone(), StructDefinition { name, fields });
                    }
                    "interface_type" => {
                        let methods =
                            parse_interface_methods(ty_node, source, &index.constant_ints)?;
                        index
                            .interfaces
                            .insert(name.clone(), InterfaceDefinition { name, methods });
                    }
                    _ => {
                        let underlying =
                            crate::type_parser::parse_type(ty_node, source, &index.constant_ints)?;
                        index.aliases.insert(name, underlying);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_interface_methods(
    node: Node<'_>,
    source: &str,
    consts: &BTreeMap<String, i64>,
) -> Result<Vec<crate::InterfaceMethodDefinition>, Error> {
    let mut methods = Vec::new();
    for child in children(node) {
        match child.kind() {
            "method_elem" => {
                let name = child
                    .child_by_field_name("name")
                    .map(|name| text(name, source).to_string())
                    .ok_or_else(|| error(child, "interface method without a name"))?;
                let signature = crate::parameter_parser::parse_signature(child, source, consts)?;
                methods.push(crate::InterfaceMethodDefinition { name, signature });
            }
            "type_elem" => {
                return Err(crate::node_support::unsupported(
                    child,
                    "embedded interfaces and type sets",
                ));
            }
            _ => {}
        }
    }
    Ok(methods)
}

fn scan_function(node: Node<'_>, source: &str, index: &mut PackageIndex) -> Result<(), Error> {
    if node.child_by_field_name("type_parameters").is_some() {
        return Err(crate::node_support::unsupported(
            node,
            "generic function type parameters",
        ));
    }
    let name = node
        .child_by_field_name("name")
        .map(|name| text(name, source).to_string())
        .ok_or_else(|| error(node, "function declaration without a name"))?;
    let signature = crate::parameter_parser::parse_signature(node, source, &index.constant_ints)?;
    index.functions.insert(name, signature);
    Ok(())
}

fn scan_method(node: Node<'_>, source: &str, index: &mut PackageIndex) -> Result<(), Error> {
    let receiver = node
        .child_by_field_name("receiver")
        .ok_or_else(|| error(node, "method declaration without a receiver"))?;
    let receivers =
        crate::parameter_parser::parse_parameter_list(receiver, source, &index.constant_ints)?;
    let Some((receiver_name, receiver_ty)) = receivers.into_iter().next() else {
        return Err(error(receiver, "method receiver is empty"));
    };
    let (receiver_type, receiver_pointer) = match receiver_ty {
        GoType::Named(name) => (name, false),
        GoType::Pointer(inner) => match *inner {
            GoType::Named(name) => (name, true),
            _ => {
                return Err(crate::node_support::unsupported(
                    receiver,
                    "method receiver that is not a named type or pointer to one",
                ));
            }
        },
        _ => {
            return Err(crate::node_support::unsupported(
                receiver,
                "method receiver that is not a named type or pointer to one",
            ));
        }
    };
    let name = node
        .child_by_field_name("name")
        .map(|name| text(name, source).to_string())
        .ok_or_else(|| error(node, "method declaration without a name"))?;
    let signature = crate::parameter_parser::parse_signature(node, source, &index.constant_ints)?;
    index
        .methods
        .entry(receiver_type.clone())
        .or_default()
        .insert(
            name.clone(),
            MethodDefinition {
                receiver_name,
                receiver_type,
                receiver_pointer,
                name,
                signature,
            },
        );
    Ok(())
}

fn scan_vars(node: Node<'_>, source: &str, index: &mut PackageIndex) -> Result<(), Error> {
    for spec in children(node) {
        if spec.kind() != "var_spec" {
            continue;
        }
        let names = field_children(spec, "name");
        let explicit = match spec.child_by_field_name("type") {
            Some(ty) => Some(crate::type_parser::parse_type(
                ty,
                source,
                &index.constant_ints,
            )?),
            None => None,
        };
        let values: Vec<Node<'_>> = spec
            .child_by_field_name("value")
            .map(children)
            .unwrap_or_default();
        for (position, name) in names.iter().enumerate() {
            let name = text(*name, source).to_string();
            let value_node = values
                .get(position)
                .copied()
                .or_else(|| values.first().copied());
            let initial =
                value_node.and_then(|node| eval_constant(node, source, &index.constants, None));
            let ty = explicit.clone().unwrap_or_else(|| {
                initial
                    .as_ref()
                    .map(constant_type)
                    .unwrap_or(GoType::Unknown)
            });
            index.variables.insert(
                name,
                VariableInfo {
                    value_type: ty,
                    initial,
                },
            );
        }
    }
    Ok(())
}

fn scan_const_types(node: Node<'_>, source: &str, index: &mut PackageIndex) -> Result<(), Error> {
    for spec in children(node) {
        if spec.kind() != "const_spec" {
            continue;
        }
        let explicit = match spec.child_by_field_name("type") {
            Some(ty) => Some(crate::type_parser::parse_type(
                ty,
                source,
                &index.constant_ints,
            )?),
            None => None,
        };
        if let Some(ty) = explicit {
            for name in field_children(spec, "name") {
                let name = text(name, source);
                if let Some(info) = index.constants.get_mut(name) {
                    info.value_type = ty.clone();
                }
            }
        }
    }
    Ok(())
}
