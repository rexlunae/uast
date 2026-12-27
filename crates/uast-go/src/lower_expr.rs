use crate::lowerer::Lowerer;
use crate::node_support::{children, error, text};
use crate::{Error, GoType, LoweredExpression};
use tree_sitter::Node;
use uast_semantic::{BinaryOp, Expression, ExpressionKind as K, Literal, Signedness, UnaryOp};

impl Lowerer<'_> {
    /// Lowers one Go expression node.
    pub(crate) fn lower_expr(&mut self, node: Node<'_>) -> Result<LoweredExpression, Error> {
        match node.kind() {
            "identifier" | "package_identifier" => self.lower_identifier(node),
            "int_literal" => {
                let value = crate::numeric_literals::int_literal(node, self.source)?;
                Ok(LoweredExpression::new(
                    Expression::new(
                        K::Literal(Literal::Fixed {
                            value: value.to_string(),
                            bits: 64,
                            signedness: Signedness::Signed,
                        }),
                        Self::span(node),
                    ),
                    GoType::Int64,
                ))
            }
            "float_literal" => {
                let value = crate::numeric_literals::float_literal(node, self.source)?;
                Ok(LoweredExpression::new(
                    Expression::new(K::Literal(Literal::Float(value)), Self::span(node)),
                    GoType::Float64,
                ))
            }
            "rune_literal" => {
                let value = crate::literals::rune_literal(node, self.source)?;
                Ok(LoweredExpression::new(
                    Expression::new(
                        K::Literal(Literal::Fixed {
                            value: u32::from(value).to_string(),
                            bits: 32,
                            signedness: Signedness::Signed,
                        }),
                        Self::span(node),
                    ),
                    GoType::Int32,
                ))
            }
            "interpreted_string_literal" | "raw_string_literal" => {
                let value = crate::literals::string_literal(node, self.source)?;
                Ok(LoweredExpression::new(
                    Expression::new(K::Literal(Literal::String(value)), Self::span(node)),
                    GoType::String,
                ))
            }
            "true" | "false" => Ok(LoweredExpression::new(
                Expression::new(
                    K::Literal(Literal::Boolean(node.kind() == "true")),
                    Self::span(node),
                ),
                GoType::Bool,
            )),
            "nil" => Ok(LoweredExpression::new(
                Expression::new(K::Literal(Literal::Unit), Self::span(node)),
                GoType::Nil,
            )),
            "parenthesized_expression" => {
                let inner = children(node)
                    .into_iter()
                    .next()
                    .ok_or_else(|| error(node, "empty parenthesized expression"))?;
                self.lower_expr(inner)
            }
            "unary_expression" => self.lower_unary(node),
            "binary_expression" => self.lower_binary(node),
            "selector_expression" => self.lower_selector(node),
            "index_expression" => self.lower_index(node),
            "slice_expression" => self.lower_slice_expression(node),
            "call_expression" => self.lower_call(node),
            "composite_literal" => self.lower_composite_literal(node),
            "type_conversion_expression" => self.lower_conversion(node),
            "func_literal" => self.lower_func_literal_value(node),
            "type_assertion_expression" => {
                Err(crate::node_support::unsupported(node, "type assertions"))
            }
            "type_instantiation_expression" | "generic_type" => Err(
                crate::node_support::unsupported(node, "generic type arguments"),
            ),
            "value" => Err(crate::node_support::unsupported(node, "value expressions")),
            other => Err(error(
                node,
                format!("unsupported expression node {other:?}"),
            )),
        }
    }

    pub(crate) fn lower_identifier(&mut self, node: Node<'_>) -> Result<LoweredExpression, Error> {
        let name = text(node, self.source).to_string();
        let Some(ty) = self.lookup(&name) else {
            if self.imports.contains_key(&name) {
                return Err(error(node, format!("package {name:?} used as a value")));
            }
            if self.package.functions.contains_key(&name) {
                return Err(error(node, format!("function {name:?} used as a value")));
            }
            return Err(error(node, format!("unknown identifier {name:?}")));
        };
        if self.receiver_var.as_deref() == Some(name.as_str()) {
            let value = Expression::new(
                K::Target {
                    reference: Box::new(Expression::new(K::Name(name), Self::span(node))),
                },
                Self::span(node),
            );
            return Ok(LoweredExpression::new(value, ty));
        }
        Ok(LoweredExpression::new(
            Expression::new(K::Name(name), Self::span(node)),
            ty,
        ))
    }

    fn lower_unary(&mut self, node: Node<'_>) -> Result<LoweredExpression, Error> {
        let operator = node
            .child_by_field_name("operator")
            .map(|op| text(op, self.source).to_string())
            .ok_or_else(|| error(node, "unary expression without an operator"))?;
        let operand_node = node
            .child_by_field_name("operand")
            .ok_or_else(|| error(node, "unary expression without an operand"))?;
        match operator.as_str() {
            "+" => self.lower_expr(operand_node),
            "-" => {
                let operand = self.lower_expr(operand_node)?;
                let ty = operand.ty.clone();
                let value = Expression::new(
                    K::Unary {
                        op: UnaryOp::Negate,
                        operand: Box::new(operand.value),
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::with_prelude(operand.prelude, value, ty))
            }
            "!" => {
                let operand = self.lower_expr(operand_node)?;
                let value = Expression::new(
                    K::Unary {
                        op: UnaryOp::Not,
                        operand: Box::new(operand.value),
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::with_prelude(
                    operand.prelude,
                    value,
                    GoType::Bool,
                ))
            }
            "^" => {
                let operand = self.lower_expr(operand_node)?;
                let ty = operand.ty.clone();
                let value = Expression::new(
                    K::Unary {
                        op: UnaryOp::BitNot,
                        operand: Box::new(operand.value),
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::with_prelude(operand.prelude, value, ty))
            }
            "*" => {
                let operand = self.lower_expr(operand_node)?;
                let GoType::Pointer(inner) = self.resolve_alias(&operand.ty) else {
                    return Err(error(node, "dereference of a non-pointer"));
                };
                let value = Expression::new(
                    K::Target {
                        reference: Box::new(operand.value),
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::with_prelude(
                    operand.prelude,
                    value,
                    (*inner).clone(),
                ))
            }
            "&" => {
                let operand = self.lower_expr(operand_node)?;
                let ty = operand.ty.clone();
                if ty == GoType::Nil {
                    return Err(error(operand_node, "cannot take the address of nil"));
                }
                let pointer_ty = GoType::Pointer(Box::new(ty.clone()));
                let pointer_vt = self.value_type(&pointer_ty, node)?;
                let (mut prelude, place) = self.place_for_lowered(operand, node)?;
                let value = Expression::new(
                    K::Borrow {
                        place,
                        value_type: pointer_vt,
                    },
                    Self::span(node),
                );
                prelude.clear();
                let borrow = Expression::new(value.kind, Self::span(node));
                Ok(LoweredExpression::new(borrow, pointer_ty))
            }
            "<-" => {
                let channel = self.lower_expr(operand_node)?;
                let element_go = self
                    .channel_element_go_type(&channel.ty)
                    .ok_or_else(|| error(operand_node, "receive needs a channel"))?;
                let channel = self.channel_aggregate(channel, node)?;
                let result_type = self.value_type(&element_go, node)?;
                let value = Expression::new(
                    K::Receive {
                        channel: Box::new(channel.value),
                        result_type,
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::with_prelude(
                    channel.prelude,
                    value,
                    element_go,
                ))
            }
            other => Err(error(node, format!("unsupported unary operator {other:?}"))),
        }
    }
}

impl Lowerer<'_> {
    fn lower_binary(&mut self, node: Node<'_>) -> Result<LoweredExpression, Error> {
        let operator = node
            .child_by_field_name("operator")
            .map(|op| text(op, self.source).to_string())
            .ok_or_else(|| error(node, "binary expression without an operator"))?;
        let left_node = node
            .child_by_field_name("left")
            .ok_or_else(|| error(node, "binary expression without a left operand"))?;
        let right_node = node
            .child_by_field_name("right")
            .ok_or_else(|| error(node, "binary expression without a right operand"))?;
        let mut left = self.lower_expr(left_node)?;
        let mut right = self.lower_expr(right_node)?;
        if left.ty == GoType::Nil && right.ty != GoType::Nil {
            let target = right.ty.clone();
            left = self.nil_expression(&target, left_node)?;
        }
        if right.ty == GoType::Nil && left.ty != GoType::Nil {
            let target = left.ty.clone();
            right = self.nil_expression(&target, right_node)?;
        }
        if left.ty == GoType::Nil || right.ty == GoType::Nil {
            return Err(error(node, "cannot compare two nil values"));
        }
        if operator != "=="
            && operator != "!="
            && operator != "<"
            && operator != "<="
            && operator != ">"
            && operator != ">="
            && operator != "&&"
            && operator != "||"
        {
            if left.ty.is_integer() && right.ty.is_float() {
                left = self.coerce(left, &right.ty.clone(), left_node)?;
            } else if (right.ty.is_integer() && left.ty.is_float())
                || (left.ty != right.ty && left.ty.is_integer() && right.ty.is_integer())
            {
                right = self.coerce(right, &left.ty.clone(), right_node)?;
            }
        }
        let mut prelude = left.prelude;
        prelude.extend(right.prelude);
        let left_ty = left.ty.clone();
        let is_comparison = matches!(
            operator.as_str(),
            "==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||"
        );
        if operator == "&^" {
            let right_not = Expression::new(
                K::Unary {
                    op: UnaryOp::BitNot,
                    operand: Box::new(right.value),
                },
                Self::span(right_node),
            );
            let value = Expression::new(
                K::Binary {
                    op: BinaryOp::BitAnd,
                    left: Box::new(left.value),
                    right: Box::new(right_not),
                },
                Self::span(node),
            );
            return Ok(LoweredExpression::with_prelude(prelude, value, left_ty));
        }
        let op = crate::lower_stmt::binary_operator(&operator)
            .ok_or_else(|| error(node, format!("unsupported binary operator {operator:?}")))?;
        let value = Expression::new(
            K::Binary {
                op,
                left: Box::new(left.value),
                right: Box::new(right.value),
            },
            Self::span(node),
        );
        let ty = if is_comparison { GoType::Bool } else { left_ty };
        Ok(LoweredExpression::with_prelude(prelude, value, ty))
    }

    fn lower_selector(&mut self, node: Node<'_>) -> Result<LoweredExpression, Error> {
        let operand_node = node
            .child_by_field_name("operand")
            .ok_or_else(|| error(node, "selector without an operand"))?;
        let field_node = node
            .child_by_field_name("field")
            .ok_or_else(|| error(node, "selector without a field"))?;
        let field = text(field_node, self.source).to_string();
        if operand_node.kind() == "identifier" {
            let package = text(operand_node, self.source);
            if self.lookup(package).is_none()
                && let Some(path) = self.imports.get(package).cloned()
            {
                return self.lower_package_value(&path, &field, node);
            }
        }
        let operand = self.lower_expr(operand_node)?;
        let resolved = self.resolve_alias(&operand.ty);
        let mut ty = resolved.clone();
        let mut value = operand.value;
        let prelude = operand.prelude;
        if let GoType::Pointer(inner) = &resolved {
            ty = (**inner).clone();
            value = Expression::new(
                K::Target {
                    reference: Box::new(value),
                },
                Self::span(operand_node),
            );
        }
        let GoType::Named(struct_name) = &ty else {
            return Err(error(node, format!("selector {field:?} on {ty:?}")));
        };
        if self.types.struct_id(struct_name).is_none() {
            return Err(error(
                node,
                format!("selector {field:?} on non-struct {struct_name:?}"),
            ));
        }
        let Some(definition) = self.package.structs.get(struct_name) else {
            return Err(error(node, format!("unknown struct {struct_name:?}")));
        };
        let Some(field_definition) = definition.fields.iter().find(|f| f.name == field) else {
            if self
                .package
                .methods
                .get(struct_name)
                .is_some_and(|methods| methods.contains_key(&field))
            {
                return Err(error(node, "method values are not supported"));
            }
            return Err(error(
                node,
                format!("no field {field:?} in struct {struct_name:?}"),
            ));
        };
        let field_type = field_definition.value_type.clone();
        let field_value = Expression::new(
            K::Field {
                value: Box::new(value),
                field,
            },
            Self::span(node),
        );
        Ok(LoweredExpression::with_prelude(
            prelude,
            field_value,
            field_type,
        ))
    }

    fn lower_index(&mut self, node: Node<'_>) -> Result<LoweredExpression, Error> {
        let operand_node = node
            .child_by_field_name("operand")
            .ok_or_else(|| error(node, "index expression without an operand"))?;
        let index_node = node
            .child_by_field_name("index")
            .ok_or_else(|| error(node, "index expression without an index"))?;
        let operand = self.lower_expr(operand_node)?;
        let index = self.lower_expr(index_node)?;
        let resolved = self.resolve_alias(&operand.ty);
        match resolved {
            GoType::Slice(element) | GoType::Array(element, _) => {
                let value = Expression::new(
                    K::Index {
                        value: Box::new(operand.value),
                        index: Box::new(index.value),
                    },
                    Self::span(node),
                );
                let mut prelude = operand.prelude;
                prelude.extend(index.prelude);
                Ok(LoweredExpression::with_prelude(
                    prelude,
                    value,
                    (*element).clone(),
                ))
            }
            GoType::Map(key_go, val_go) => {
                let index = self.coerce(index, &key_go, index_node)?;
                let val_vt = self.value_type(&val_go, node)?;
                let option_vt = self.types.optional_value_type(val_vt);
                let map_get = Expression::new(
                    K::MapGet {
                        map: Box::new(operand.value),
                        key: Box::new(index.value),
                        result_type: option_vt,
                    },
                    Self::span(node),
                );
                let helper = self.optional_get_helper(&val_go, node)?;
                let value = Expression::new(
                    K::Call {
                        function: helper,
                        arguments: vec![map_get],
                    },
                    Self::span(node),
                );
                let mut prelude = operand.prelude;
                prelude.extend(index.prelude);
                Ok(LoweredExpression::with_prelude(
                    prelude,
                    value,
                    (*val_go).clone(),
                ))
            }
            GoType::String => Err(crate::node_support::unsupported(node, "indexing a string")),
            other => Err(error(node, format!("cannot index {other:?}"))),
        }
    }

    fn lower_slice_expression(&mut self, node: Node<'_>) -> Result<LoweredExpression, Error> {
        if node.child_by_field_name("capacity").is_some() {
            return Err(crate::node_support::unsupported(
                node,
                "three-index slice expressions",
            ));
        }
        let operand_node = node
            .child_by_field_name("operand")
            .ok_or_else(|| error(node, "slice without an operand"))?;
        let operand = self.lower_expr(operand_node)?;
        let mut prelude = operand.prelude;
        let start = match node.child_by_field_name("start") {
            Some(bound) => {
                let lowered = self.lower_expr(bound)?;
                prelude.extend(lowered.prelude);
                Some(Box::new(lowered.value))
            }
            None => None,
        };
        let stop = match node.child_by_field_name("end") {
            Some(bound) => {
                let lowered = self.lower_expr(bound)?;
                prelude.extend(lowered.prelude);
                Some(Box::new(lowered.value))
            }
            None => None,
        };
        let ty = operand.ty.clone();
        let value = Expression::new(
            K::Slice {
                value: Box::new(operand.value),
                start,
                stop,
                step: None,
            },
            Self::span(node),
        );
        Ok(LoweredExpression::with_prelude(prelude, value, ty))
    }

    fn lower_conversion(&mut self, node: Node<'_>) -> Result<LoweredExpression, Error> {
        let type_node = node
            .child_by_field_name("type")
            .ok_or_else(|| error(node, "conversion without a type"))?;
        let operand_node = node
            .child_by_field_name("operand")
            .ok_or_else(|| error(node, "conversion without an operand"))?;
        let target =
            crate::type_parser::parse_type(type_node, self.source, &self.package.constant_ints)?;
        self.convert_to(target, operand_node, node)
    }

    /// Converts `operand_node` to `target`, including the byte-slice and
    /// string conversions Go spells like function calls.
    pub(crate) fn convert_to(
        &mut self,
        target: GoType,
        operand_node: Node<'_>,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let operand = self.lower_expr(operand_node)?;
        let resolved_target = self.resolve_alias(&target);
        let bytes_ty = GoType::Slice(Box::new(GoType::Uint8));
        if resolved_target == bytes_ty && matches!(operand.ty, GoType::String | GoType::Error) {
            let mut converted = self.intrinsic_call(
                crate::intrinsic::GoIntrinsic::BytesFromString,
                vec![operand],
                vec![GoType::String],
                bytes_ty,
                node,
            )?;
            converted.ty = target;
            return Ok(converted);
        }
        if matches!(resolved_target, GoType::String | GoType::Error)
            && self.resolve_alias(&operand.ty) == bytes_ty
        {
            let mut converted = self.intrinsic_call(
                crate::intrinsic::GoIntrinsic::StringFromBytes,
                vec![operand],
                vec![bytes_ty],
                GoType::String,
                node,
            )?;
            converted.ty = target;
            return Ok(converted);
        }
        self.coerce(operand, &target, node)
    }
}
