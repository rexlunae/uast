use crate::Error;
use crate::FieldDefinition;
use crate::GoType;
use crate::node_support::{child_of_kind, children, error, field_children, text};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// Parses a struct's field declarations.
pub(crate) fn parse_struct_fields(
    node: Node<'_>,
    source: &str,
    consts: &BTreeMap<String, i64>,
) -> Result<Vec<FieldDefinition>, Error> {
    let list = child_of_kind(node, "field_declaration_list").unwrap_or(node);
    let mut fields = Vec::new();
    for child in children(list) {
        if child.kind() != "field_declaration" {
            continue;
        }
        let ty_node = child
            .child_by_field_name("type")
            .ok_or_else(|| error(child, "struct field without a type"))?;
        let ty = crate::type_parser::parse_type(ty_node, source, consts)?;
        let names = field_children(child, "name");
        if names.is_empty() {
            let name = match &ty {
                GoType::Named(name) => name.clone(),
                GoType::Pointer(inner) => match inner.as_ref() {
                    GoType::Named(name) => name.clone(),
                    _ => "embedded".to_string(),
                },
                _ => "embedded".to_string(),
            };
            fields.push(FieldDefinition {
                name,
                value_type: ty,
            });
        } else {
            for name in names {
                fields.push(FieldDefinition {
                    name: text(name, source).to_string(),
                    value_type: ty.clone(),
                });
            }
        }
    }
    Ok(fields)
}
