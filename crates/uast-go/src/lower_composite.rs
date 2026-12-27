use crate::lowerer::Lowerer;
use crate::node_support::{children, error, text};
use crate::{Error, GoType, LoweredExpression};
use tree_sitter::Node;
use uast_semantic::{Expression, ExpressionKind as K, ValueType};

impl Lowerer<'_> {
    pub(crate) fn lower_composite_literal(
        &mut self,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let type_node = node
            .child_by_field_name("type")
            .ok_or_else(|| error(node, "composite literal without a type"))?;
        let body = node
            .child_by_field_name("body")
            .ok_or_else(|| error(node, "composite literal without a body"))?;
        let target =
            crate::type_parser::parse_type(type_node, self.source, &self.package.constant_ints)?;
        let resolved = self.resolve_alias(&target);
        match resolved.clone() {
            GoType::Named(name) if self.types.struct_id(&name).is_some() => {
                self.lower_struct_literal(&name, target, body, node)
            }
            GoType::Slice(element) => {
                let element_go = (*element).clone();
                let slice_vt = self.value_type(&resolved, node)?;
                let entries = literal_entries(body);
                let mut prelude = Vec::new();
                let mut elements = Vec::new();
                for (key, value) in entries {
                    if key.is_some() {
                        return Err(crate::node_support::unsupported(
                            value,
                            "keyed slice literals",
                        ));
                    }
                    let lowered = self.lower_expr(value)?;
                    let lowered = self.coerce(lowered, &element_go, value)?;
                    prelude.extend(lowered.prelude);
                    elements.push(lowered.value);
                }
                let value = Expression::new(
                    K::Sequence {
                        value_type: slice_vt,
                        elements,
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::with_prelude(prelude, value, target))
            }
            GoType::Array(element, declared_len) => {
                let element_go = (*element).clone();
                let entries = literal_entries(body);
                let mut prelude = Vec::new();
                let mut elements: Vec<(u64, Node<'_>)> = Vec::new();
                let mut next = 0u64;
                for (key, value) in entries {
                    let index = match key {
                        Some(key) => crate::numeric_literals::const_int(
                            unwrap_literal_element(key),
                            self.source,
                            &self.package.constant_ints,
                        )
                        .ok_or_else(|| error(key, "array index is not a constant integer"))?,
                        None => next as i64,
                    };
                    if index < 0 {
                        return Err(error(value, "array index is negative"));
                    }
                    next = (index as u64) + 1;
                    elements.push((index as u64, value));
                }
                let length = if declared_len == 0 {
                    elements
                        .iter()
                        .map(|(index, _)| *index + 1)
                        .max()
                        .unwrap_or(0)
                } else {
                    declared_len
                };
                let array_go = GoType::Array(Box::new(element_go.clone()), length);
                let array_vt = self.value_type(&array_go, node)?;
                elements.sort_by_key(|(index, _)| *index);
                let mut lowered_elements = Vec::new();
                for (index, value_node) in elements {
                    let lowered = self.lower_expr(value_node)?;
                    let lowered = self.coerce(lowered, &element_go, value_node)?;
                    prelude.extend(lowered.prelude);
                    lowered_elements.push((index, lowered.value));
                }
                let value = Expression::new(
                    K::Array {
                        value_type: array_vt,
                        elements: lowered_elements,
                    },
                    Self::span(node),
                );
                let result_ty = match target {
                    GoType::Array(_, 0) => array_go,
                    other => other,
                };
                Ok(LoweredExpression::with_prelude(prelude, value, result_ty))
            }
            GoType::Map(key_go, value_go) => {
                let map_vt = self.value_type(&resolved, node)?;
                let entries = literal_entries(body);
                let mut prelude = Vec::new();
                let mut lowered_entries = Vec::new();
                for (key, value) in entries {
                    let Some(key_node) = key else {
                        return Err(error(value, "map literal entry without a key"));
                    };
                    let key_lowered = self.lower_expr(unwrap_literal_element(key_node))?;
                    let key_lowered = self.coerce(key_lowered, &key_go, key_node)?;
                    let value_lowered = self.lower_expr(value)?;
                    let value_lowered = self.coerce(value_lowered, &value_go, value)?;
                    prelude.extend(key_lowered.prelude);
                    prelude.extend(value_lowered.prelude);
                    lowered_entries.push((key_lowered.value, value_lowered.value));
                }
                let value = Expression::new(
                    K::TypedMap {
                        value_type: map_vt,
                        entries: lowered_entries,
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::with_prelude(prelude, value, target))
            }
            other => Err(error(
                node,
                format!("unsupported composite literal type {other:?}"),
            )),
        }
    }

    fn lower_struct_literal(
        &mut self,
        struct_name: &str,
        target: GoType,
        body: Node<'_>,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let definition = self
            .package
            .structs
            .get(struct_name)
            .cloned()
            .ok_or_else(|| error(node, format!("unknown struct {struct_name:?}")))?;
        let entries = literal_entries(body);
        let mut provided: Vec<Option<Node<'_>>> = vec![None; definition.fields.len()];
        let mut next = 0usize;
        for (key, value) in entries {
            let index = match key {
                Some(key) => {
                    let key_text = text(unwrap_literal_element(key), self.source);
                    definition
                        .fields
                        .iter()
                        .position(|field| field.name == key_text)
                        .ok_or_else(|| {
                            error(
                                key,
                                format!("no field {key_text:?} in struct {struct_name:?}"),
                            )
                        })?
                }
                None => {
                    let index = next;
                    next += 1;
                    index
                }
            };
            if index >= definition.fields.len() {
                return Err(error(value, "too many fields in struct literal"));
            }
            if provided[index].is_some() {
                return Err(error(value, "struct field given twice in literal"));
            }
            provided[index] = Some(value);
        }
        let struct_id = self
            .types
            .struct_id(struct_name)
            .ok_or_else(|| error(node, "struct has no type id"))?;
        let struct_vt = ValueType::Aggregate(struct_id);
        let mut prelude = Vec::new();
        let mut fields = Vec::new();
        for (field, given) in definition.fields.iter().zip(provided) {
            let expression = match given {
                Some(value_node) => {
                    let lowered = self.lower_expr(value_node)?;
                    let lowered = self.coerce(lowered, &field.value_type, value_node)?;
                    prelude.extend(lowered.prelude);
                    lowered.value
                }
                None => {
                    let field_vt = self.value_type(&field.value_type, node)?;
                    self.zero_expression(field.value_type.clone(), field_vt)?
                }
            };
            fields.push((field.name.clone(), expression));
        }
        let value = Expression::new(
            K::Record {
                value_type: struct_vt,
                fields,
            },
            Self::span(node),
        );
        Ok(LoweredExpression::with_prelude(prelude, value, target))
    }
}

pub(crate) fn literal_entries<'tree>(body: Node<'tree>) -> Vec<(Option<Node<'tree>>, Node<'tree>)> {
    let mut out = Vec::new();
    for child in children(body) {
        match child.kind() {
            "keyed_element" => {
                let key = child.child_by_field_name("key");
                let value = child.child_by_field_name("value").unwrap_or(child);
                out.push((key, unwrap_literal_element(value)));
            }
            "literal_element" => out.push((None, unwrap_literal_element(child))),
            _ => out.push((None, child)),
        }
    }
    out
}

fn unwrap_literal_element(node: Node<'_>) -> Node<'_> {
    if node.kind() == "literal_element" {
        children(node).into_iter().next().unwrap_or(node)
    } else {
        node
    }
}
