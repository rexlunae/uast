use crate::Error;
use crate::FunctionSignature;
use crate::GoType;
use crate::node_support::{children, error, field_children, text};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// Parses a parameter list into `(name, type)` pairs. Unnamed parameters
/// have an empty name.
pub(crate) fn parse_parameter_list(
    node: Node<'_>,
    source: &str,
    consts: &BTreeMap<String, i64>,
) -> Result<Vec<(String, GoType)>, Error> {
    let mut out = Vec::new();
    for child in children(node) {
        match child.kind() {
            "parameter_declaration" => {
                let ty_node = child
                    .child_by_field_name("type")
                    .ok_or_else(|| error(child, "parameter without a type"))?;
                let ty = crate::type_parser::parse_type(ty_node, source, consts)?;
                let names = field_children(child, "name");
                if names.is_empty() {
                    out.push((String::new(), ty));
                } else {
                    for name in names {
                        out.push((text(name, source).to_string(), ty.clone()));
                    }
                }
            }
            "variadic_parameter_declaration" => {
                let ty_node = child
                    .child_by_field_name("type")
                    .ok_or_else(|| error(child, "variadic parameter without a type"))?;
                let element = crate::type_parser::parse_type(ty_node, source, consts)?;
                let ty = GoType::Slice(Box::new(element));
                let names = field_children(child, "name");
                if names.is_empty() {
                    out.push((String::new(), ty));
                } else {
                    for name in names {
                        out.push((text(name, source).to_string(), ty.clone()));
                    }
                }
            }
            other => {
                return Err(error(
                    child,
                    format!("unexpected node {other:?} in parameter list"),
                ));
            }
        }
    }
    Ok(out)
}

/// Parses a function's result list or single result type.
pub(crate) fn parse_result(
    node: Node<'_>,
    source: &str,
    consts: &BTreeMap<String, i64>,
) -> Result<Vec<(String, GoType)>, Error> {
    if node.kind() == "parameter_list" {
        parse_parameter_list(node, source, consts)
    } else {
        Ok(vec![(
            String::new(),
            crate::type_parser::parse_type(node, source, consts)?,
        )])
    }
}

/// Builds a signature, giving unnamed parameters and results
/// deterministic placeholder names.
pub(crate) fn name_parameters(
    parameters: Vec<(String, GoType)>,
    results: Vec<(String, GoType)>,
) -> FunctionSignature {
    let parameters = parameters
        .into_iter()
        .enumerate()
        .map(|(index, (name, ty))| {
            let name = if name.is_empty() {
                format!("p{index}")
            } else {
                name
            };
            (name, ty)
        })
        .collect();
    let results = results
        .into_iter()
        .enumerate()
        .map(|(index, (name, ty))| {
            let name = if name.is_empty() {
                format!("r{index}")
            } else {
                name
            };
            (name, ty)
        })
        .collect();
    FunctionSignature {
        parameters,
        results,
    }
}

/// Parses the signature of a `function_declaration`, `method_declaration`,
/// or `method_elem` node.
pub(crate) fn parse_signature(
    node: Node<'_>,
    source: &str,
    consts: &BTreeMap<String, i64>,
) -> Result<FunctionSignature, Error> {
    let parameters = node
        .child_by_field_name("parameters")
        .ok_or_else(|| error(node, "declaration without parameters"))?;
    let params = parse_parameter_list(parameters, source, consts)?;
    let results = match node.child_by_field_name("result") {
        Some(result) => parse_result(result, source, consts)?,
        None => Vec::new(),
    };
    Ok(name_parameters(params, results))
}
