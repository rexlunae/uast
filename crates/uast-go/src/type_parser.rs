use crate::Error;
use crate::GoType;
use crate::node_support::{children, error, text};
// numeric literal helpers live in `numeric_literals`
use std::collections::BTreeMap;
use tree_sitter::Node;

/// Parses a Go type syntax node into a [`GoType`].
pub(crate) fn parse_type(
    node: Node<'_>,
    source: &str,
    consts: &BTreeMap<String, i64>,
) -> Result<GoType, Error> {
    match node.kind() {
        "type_identifier" | "identifier" => Ok(predeclared_or_named(text(node, source))),
        "parenthesized_type" => {
            let inner = children(node)
                .into_iter()
                .next()
                .ok_or_else(|| error(node, "empty parenthesized type"))?;
            parse_type(inner, source, consts)
        }
        "pointer_type" => {
            let inner = children(node)
                .into_iter()
                .next()
                .ok_or_else(|| error(node, "pointer type without a target"))?;
            Ok(GoType::Pointer(Box::new(parse_type(
                inner, source, consts,
            )?)))
        }
        "slice_type" => {
            let element = node
                .child_by_field_name("element")
                .or_else(|| children(node).into_iter().next())
                .ok_or_else(|| error(node, "slice type without an element"))?;
            Ok(GoType::Slice(Box::new(parse_type(
                element, source, consts,
            )?)))
        }
        "array_type" => {
            let element = node
                .child_by_field_name("element")
                .ok_or_else(|| error(node, "array type without an element"))?;
            let length = node
                .child_by_field_name("length")
                .ok_or_else(|| error(node, "array type without a length"))?;
            let len =
                crate::numeric_literals::const_int(length, source, consts).ok_or_else(|| {
                    error(length, "array length is not a constant integer expression")
                })?;
            if len < 0 {
                return Err(error(length, "array length is negative"));
            }
            Ok(GoType::Array(
                Box::new(parse_type(element, source, consts)?),
                len as u64,
            ))
        }
        "implicit_length_array_type" => {
            let element = node
                .child_by_field_name("element")
                .or_else(|| children(node).into_iter().next())
                .ok_or_else(|| error(node, "array type without an element"))?;
            Ok(GoType::Array(
                Box::new(parse_type(element, source, consts)?),
                0,
            ))
        }
        "map_type" => {
            let key = node
                .child_by_field_name("key")
                .ok_or_else(|| error(node, "map type without a key"))?;
            let value = node
                .child_by_field_name("value")
                .ok_or_else(|| error(node, "map type without a value"))?;
            Ok(GoType::Map(
                Box::new(parse_type(key, source, consts)?),
                Box::new(parse_type(value, source, consts)?),
            ))
        }
        "channel_type" => {
            let value = node
                .child_by_field_name("value")
                .or_else(|| children(node).into_iter().next())
                .ok_or_else(|| error(node, "channel type without an element"))?;
            Ok(GoType::Chan(Box::new(parse_type(value, source, consts)?)))
        }
        "function_type" => {
            let parameters = node
                .child_by_field_name("parameters")
                .ok_or_else(|| error(node, "function type without parameters"))?;
            let params = crate::parameter_parser::parse_parameter_list(parameters, source, consts)?;
            let results = match node.child_by_field_name("result") {
                Some(result) => crate::parameter_parser::parse_result(result, source, consts)?,
                None => Vec::new(),
            };
            Ok(GoType::Func {
                parameters: params.into_iter().map(|(_, ty)| ty).collect(),
                results: results.into_iter().map(|(_, ty)| ty).collect(),
            })
        }
        "qualified_type" => {
            let package = node
                .child_by_field_name("package")
                .map(|node| text(node, source))
                .unwrap_or("");
            let name = node
                .child_by_field_name("name")
                .map(|node| text(node, source))
                .unwrap_or("");
            Ok(GoType::Named(format!("{package}.{name}")))
        }
        "generic_type" => Err(crate::node_support::unsupported(
            node,
            "generic types and type arguments",
        )),
        "struct_type" => Err(crate::node_support::unsupported(
            node,
            "anonymous struct types",
        )),
        "interface_type" => Err(crate::node_support::unsupported(
            node,
            "anonymous interface types",
        )),
        "negated_type" => Err(crate::node_support::unsupported(
            node,
            "type-set constraints",
        )),
        other => Err(error(node, format!("unsupported type node {other:?}"))),
    }
}

pub(crate) fn predeclared_or_named(name: &str) -> GoType {
    match name {
        "bool" => GoType::Bool,
        "string" => GoType::String,
        "int8" => GoType::Int8,
        "int16" => GoType::Int16,
        "int32" | "rune" => GoType::Int32,
        "int" | "int64" => GoType::Int64,
        "uint8" | "byte" => GoType::Uint8,
        "uint16" => GoType::Uint16,
        "uint32" => GoType::Uint32,
        "uint" | "uint64" => GoType::Uint64,
        "uintptr" => GoType::Uintptr,
        "float32" => GoType::Float32,
        "float64" => GoType::Float64,
        "error" => GoType::Error,
        other => GoType::Named(other.to_string()),
    }
}
