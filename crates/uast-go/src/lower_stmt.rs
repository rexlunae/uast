use crate::lower_helpers::expression_place;
use crate::lowerer::Lowerer;
use crate::node_support::{children, error, field_children, text};
use crate::{Error, GoType, LoweredExpression};
use tree_sitter::Node;
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Literal, MatchArm, Pattern, Place, Signedness,
    Statement, ValueType,
};

impl Lowerer<'_> {
    /// Lowers a block's statement list.
    pub(crate) fn lower_block(&mut self, block: Node<'_>) -> Result<Vec<Statement>, Error> {
        let nodes = if let Some(list) = children(block)
            .into_iter()
            .find(|child| child.kind() == "statement_list")
        {
            children(list)
        } else {
            children(block)
        };
        self.lower_statement_sequence(&nodes)
    }

    /// Lowers a sequence of statements, nesting the rest of the block
    /// inside the match a multiple-result assignment needs.
    pub(crate) fn lower_statement_sequence(
        &mut self,
        nodes: &[Node<'_>],
    ) -> Result<Vec<Statement>, Error> {
        let mut out = Vec::new();
        let mut index = 0;
        while index < nodes.len() {
            let node = nodes[index];
            if matches!(
                node.kind(),
                "short_var_declaration" | "assignment_statement"
            ) && let Some(emitted) = self.try_tuple_destructure(node, &nodes[index + 1..])?
            {
                out.extend(emitted);
                return Ok(out);
            }
            out.extend(self.lower_statement(node)?);
            index += 1;
        }
        Ok(out)
    }

    fn try_tuple_destructure(
        &mut self,
        node: Node<'_>,
        rest: &[Node<'_>],
    ) -> Result<Option<Vec<Statement>>, Error> {
        let left = list_children(node, "left");
        let right = list_children(node, "right");
        if left.len() <= 1 || right.len() != 1 {
            return Ok(None);
        }
        let right_node = right[0];
        if right_node.kind() != "call_expression" {
            return Ok(None);
        }
        let declaring = node.kind() == "short_var_declaration";
        let lowered = self.lower_expr(right_node)?;
        let GoType::Tuple(element_types) = lowered.ty.clone() else {
            return Err(error(
                right_node,
                "a single expression assigned to several names does not return several values",
            ));
        };
        if element_types.len() != left.len() {
            return Err(error(
                node,
                format!(
                    "assignment has {} targets but the call returns {}",
                    left.len(),
                    element_types.len()
                ),
            ));
        }
        let tuple_type = self.value_type(&lowered.ty, node)?;
        let temp = self.fresh_name("tuple");
        let mut statements = lowered.prelude;
        statements.push(Statement::Let {
            name: temp.clone(),
            value_type: Some(tuple_type),
            value: lowered.value,
            span: Self::span(node),
        });
        let mut pattern_bindings = Vec::new();
        let mut temp_names = Vec::new();
        for index in 0..element_types.len() {
            let temp_name = self.fresh_name(&format!("field{index}"));
            pattern_bindings.push(Pattern::Binding(temp_name.clone()));
            temp_names.push(temp_name);
        }
        self.push_scope();
        let mut bindings: Vec<Statement> = Vec::new();
        for (index, target) in left.iter().enumerate() {
            let element_ty = element_types[index].clone();
            let value = Expression::new(K::Name(temp_names[index].clone()), Self::span(*target));
            let Some(name) = target_name(*target, self.source) else {
                let (prelude, place, _) = self.lower_lvalue(*target)?;
                bindings.extend(prelude);
                bindings.push(Statement::Set {
                    place,
                    value,
                    span: Self::span(*target),
                });
                continue;
            };
            if name == "_" {
                continue;
            }
            let element_vt = self.value_type(&element_ty, *target)?;
            if declaring && !self.exists_in_current_scope(&name) {
                bindings.push(Statement::Let {
                    name: name.clone(),
                    value_type: Some(element_vt),
                    value,
                    span: Self::span(*target),
                });
                self.declare(&name, element_ty);
            } else {
                bindings.push(Statement::Assign {
                    name: name.clone(),
                    value,
                    span: Self::span(*target),
                });
                if declaring {
                    self.declare(&name, element_ty);
                }
            }
        }
        let mut body = bindings;
        body.extend(self.lower_statement_sequence(rest)?);
        self.pop_scope();
        statements.push(Statement::Match {
            scrutinee: Expression::new(K::Name(temp), Self::span(node)),
            arms: vec![MatchArm {
                pattern: Pattern::Tuple(pattern_bindings),
                guard: None,
                body,
            }],
        });
        Ok(Some(statements))
    }
}

pub(crate) fn list_children<'tree>(node: Node<'tree>, field: &str) -> Vec<Node<'tree>> {
    match node.child_by_field_name(field) {
        Some(list) => children(list),
        None => Vec::new(),
    }
}

pub(crate) fn target_name(node: Node<'_>, source: &str) -> Option<String> {
    match node.kind() {
        "identifier" | "blank_identifier" => Some(text(node, source).to_string()),
        _ => None,
    }
}

impl Lowerer<'_> {
    pub(crate) fn lower_statement(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        match node.kind() {
            "expression_statement" => {
                let child = children(node)
                    .into_iter()
                    .next()
                    .ok_or_else(|| error(node, "empty expression statement"))?;
                self.lower_expression_statement(child)
            }
            "assignment_statement" => self.lower_assignment(node),
            "short_var_declaration" => self.lower_short_var(node),
            "var_declaration" => self.lower_var_declaration(node),
            "const_declaration" => self.lower_local_consts(node),
            "inc_statement" => self.lower_inc_dec(node, true),
            "dec_statement" => self.lower_inc_dec(node, false),
            "send_statement" => self.lower_send_statement(node),
            "return_statement"
            | "defer_statement"
            | "go_statement"
            | "if_statement"
            | "for_statement"
            | "select_statement"
            | "expression_switch_statement"
            | "break_statement"
            | "continue_statement"
            | "goto_statement"
            | "labeled_statement" => self.lower_flow_statement(node),
            "block" => self.lower_block(node),
            "empty_statement" | "comment" => Ok(Vec::new()),
            other => Err(error(node, format!("unsupported statement {other:?}"))),
        }
    }

    pub(crate) fn lower_expression_statement(
        &mut self,
        node: Node<'_>,
    ) -> Result<Vec<Statement>, Error> {
        if let Some(statements) = self.lower_print_call_statement(node)? {
            return Ok(statements);
        }
        let lowered = self.lower_expr(node)?;
        let mut out = lowered.prelude;
        out.push(Statement::Evaluate {
            value: lowered.value,
        });
        Ok(out)
    }

    fn lower_local_consts(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        let mut specs = Vec::new();
        for child in children(node) {
            if child.kind() == "const_spec" {
                specs.push(child);
            }
        }
        let mut out = Vec::new();
        for spec in specs {
            let names = field_children(spec, "name");
            let values: Vec<Node<'_>> = spec
                .child_by_field_name("value")
                .map(children)
                .unwrap_or_default();
            let explicit = match spec.child_by_field_name("type") {
                Some(ty) => Some(crate::type_parser::parse_type(
                    ty,
                    self.source,
                    &self.package.constant_ints,
                )?),
                None => None,
            };
            for (index, name) in names.iter().enumerate() {
                let name = text(*name, self.source).to_string();
                let value_node = values
                    .get(index)
                    .copied()
                    .or_else(|| values.first().copied())
                    .ok_or_else(|| error(spec, "local const without a value"))?;
                let lowered = self.lower_expr(value_node)?;
                let lowered = match &explicit {
                    Some(ty) => self.coerce(lowered, ty, value_node)?,
                    None => lowered,
                };
                let value_type = self.value_type(&lowered.ty, value_node)?;
                out.extend(lowered.prelude);
                out.push(Statement::Let {
                    name: name.clone(),
                    value_type: Some(value_type),
                    value: lowered.value,
                    span: Self::span(spec),
                });
                self.declare(&name, lowered.ty);
            }
        }
        Ok(out)
    }

    fn lower_var_declaration(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        let mut specs = Vec::new();
        for child in children(node) {
            if child.kind() == "var_spec" {
                specs.push(child);
            } else if child.kind() == "var_spec_list" {
                specs.extend(
                    children(child)
                        .into_iter()
                        .filter(|spec| spec.kind() == "var_spec"),
                );
            }
        }
        let mut out = Vec::new();
        for spec in specs {
            let names = field_children(spec, "name");
            let explicit = match spec.child_by_field_name("type") {
                Some(ty) => Some(crate::type_parser::parse_type(
                    ty,
                    self.source,
                    &self.package.constant_ints,
                )?),
                None => None,
            };
            let values: Vec<Node<'_>> = spec
                .child_by_field_name("value")
                .map(children)
                .unwrap_or_default();
            if values.is_empty() {
                let ty = explicit
                    .clone()
                    .ok_or_else(|| error(spec, "var declaration without a type or value"))?;
                for name_node in &names {
                    let name = text(*name_node, self.source).to_string();
                    let value_type = self.value_type(&ty, *name_node)?;
                    let value = self.zero_expression(ty.clone(), value_type)?;
                    out.push(Statement::Let {
                        name: name.clone(),
                        value_type: Some(value_type),
                        value,
                        span: Self::span(*name_node),
                    });
                    self.declare(&name, ty.clone());
                }
                continue;
            }
            for (index, name_node) in names.iter().enumerate() {
                let name = text(*name_node, self.source).to_string();
                let value_node = if index < values.len() {
                    values[index]
                } else {
                    values[0]
                };
                let lowered = self.lower_expr(value_node)?;
                let lowered = match &explicit {
                    Some(ty) => self.coerce(lowered, ty, value_node)?,
                    None => lowered,
                };
                if lowered.ty == GoType::Nil {
                    return Err(error(value_node, "nil needs an explicit var type"));
                }
                let value_type = self.value_type(&lowered.ty, value_node)?;
                out.extend(lowered.prelude);
                out.push(Statement::Let {
                    name: name.clone(),
                    value_type: Some(value_type),
                    value: lowered.value,
                    span: Self::span(*name_node),
                });
                self.declare(&name, lowered.ty);
            }
        }
        Ok(out)
    }
}

impl Lowerer<'_> {
    fn lower_short_var(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        self.lower_assignment_like(node, true)
    }

    fn lower_assignment(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        let operator = node
            .child_by_field_name("operator")
            .map(|op| text(op, self.source).to_string())
            .unwrap_or_default();
        if operator != "=" {
            let left = list_children(node, "left");
            let right = list_children(node, "right");
            if left.len() != 1 || right.len() != 1 {
                return Err(error(
                    node,
                    "compound assignment takes one target and value",
                ));
            }
            let op_text = operator.trim_end_matches('=');
            let read = self.lower_expr(left[0])?;
            let read_ty = read.ty.clone();
            let rhs = self.lower_expr(right[0])?;
            let binary_op = binary_operator(op_text).ok_or_else(|| {
                error(
                    node,
                    format!("unsupported assignment operator {operator:?}"),
                )
            })?;
            let value = Expression::new(
                K::Binary {
                    op: binary_op,
                    left: Box::new(read.value),
                    right: Box::new(rhs.value),
                },
                Self::span(node),
            );
            let mut prelude = read.prelude;
            prelude.extend(rhs.prelude);
            let lowered = LoweredExpression::with_prelude(prelude, value, read_ty);
            return self.assign_to_target(left[0], lowered, false, node);
        }
        self.lower_assignment_like(node, false)
    }

    fn lower_assignment_like(
        &mut self,
        node: Node<'_>,
        declaring: bool,
    ) -> Result<Vec<Statement>, Error> {
        let left = list_children(node, "left");
        let right = list_children(node, "right");
        if left.is_empty() {
            return Err(error(node, "assignment without a target"));
        }
        // Map comma-ok assignment: v, ok := m[k]
        if left.len() == 2
            && right.len() == 1
            && right[0].kind() == "index_expression"
            && let Some(statements) = self.try_map_comma_ok(node, &left, right[0], declaring)?
        {
            return Ok(statements);
        }
        // Receive comma-ok: v, ok := <-ch
        if left.len() == 2 && right.len() == 1 && right[0].kind() == "unary_expression" {
            let operator = right[0]
                .child_by_field_name("operator")
                .map(|op| text(op, self.source))
                .unwrap_or("");
            if operator == "<-"
                && let Some(statements) =
                    self.try_receive_comma_ok(node, &left, right[0], declaring)?
            {
                return Ok(statements);
            }
        }
        if left.len() == 1 && right.len() == 1 {
            let lowered = self.lower_expr(right[0])?;
            return self.assign_to_target(left[0], lowered, declaring, node);
        }
        if left.len() != right.len() {
            return Err(error(node, "assignment target and value counts differ"));
        }
        let mut temps = Vec::new();
        let mut out = Vec::new();
        for value_node in &right {
            let lowered = self.lower_expr(*value_node)?;
            out.extend(lowered.prelude);
            let ty = lowered.ty.clone();
            if ty == GoType::Nil {
                return Err(error(*value_node, "nil needs a type context"));
            }
            let value_type = self.value_type(&ty, *value_node)?;
            let temp = self.fresh_name("assign");
            out.push(Statement::Let {
                name: temp.clone(),
                value_type: Some(value_type),
                value: lowered.value,
                span: Self::span(*value_node),
            });
            temps.push((temp, ty));
        }
        for (target, (temp, ty)) in left.iter().zip(temps) {
            let value = Expression::new(K::Name(temp), Self::span(*target));
            let lowered = LoweredExpression::new(value, ty);
            out.extend(self.assign_to_target(*target, lowered, declaring, node)?);
        }
        Ok(out)
    }

    pub(crate) fn assign_to_target(
        &mut self,
        target: Node<'_>,
        lowered: LoweredExpression,
        declaring: bool,
        node: Node<'_>,
    ) -> Result<Vec<Statement>, Error> {
        let mut lowered = lowered;
        let mut out = std::mem::take(&mut lowered.prelude);
        if let Some(name) = target_name(target, self.source) {
            if name == "_" {
                out.push(Statement::Evaluate {
                    value: lowered.value,
                });
                return Ok(out);
            }
            if declaring && !self.exists_in_current_scope(&name) {
                let ty = lowered.ty.clone();
                if ty == GoType::Nil {
                    return Err(error(target, "nil needs a type context"));
                }
                let value_type = self.value_type(&ty, target)?;
                out.push(Statement::Let {
                    name: name.clone(),
                    value_type: Some(value_type),
                    value: lowered.value,
                    span: Self::span(target),
                });
                self.declare(&name, ty);
                return Ok(out);
            }
            let lowered = match self.lookup(&name) {
                Some(ty) => self.coerce(lowered, &ty, target)?,
                None => lowered,
            };
            out.extend(lowered.prelude);
            out.push(Statement::Assign {
                name,
                value: lowered.value,
                span: Self::span(node),
            });
            return Ok(out);
        }
        if let Some(statements) = self.try_map_target(target, lowered.clone(), node)? {
            out.extend(statements);
            return Ok(out);
        }
        let (prelude, place, ty) = self.lower_lvalue(target)?;
        out.extend(prelude);
        let lowered = self.coerce(lowered, &ty, target)?;
        out.extend(lowered.prelude);
        out.push(Statement::Set {
            place,
            value: lowered.value,
            span: Self::span(node),
        });
        Ok(out)
    }

    /// Lowers the place a target expression names, with its Go type.
    pub(crate) fn lower_lvalue(
        &mut self,
        node: Node<'_>,
    ) -> Result<(Vec<Statement>, Place, GoType), Error> {
        let lowered = self.lower_expr(node)?;
        let ty = lowered.ty.clone();
        let Some(place) = expression_place(&lowered.value) else {
            return Err(error(node, "target is not assignable"));
        };
        Ok((lowered.prelude, place, ty))
    }

    fn lower_inc_dec(&mut self, node: Node<'_>, increment: bool) -> Result<Vec<Statement>, Error> {
        let target = children(node)
            .into_iter()
            .next()
            .ok_or_else(|| error(node, "increment without an operand"))?;
        let read = self.lower_expr(target)?;
        let ty = read.ty.clone();
        let value_type = self.value_type(&ty, target)?;
        let one = Expression::new(
            K::Literal(Literal::Fixed {
                value: "1".to_string(),
                bits: match value_type {
                    ValueType::Fixed { bits, .. } => bits,
                    _ => 64,
                },
                signedness: Signedness::Signed,
            }),
            Self::span(node),
        );
        let value = Expression::new(
            K::Binary {
                op: if increment {
                    BinaryOp::Add
                } else {
                    BinaryOp::Subtract
                },
                left: Box::new(read.value),
                right: Box::new(one),
            },
            Self::span(node),
        );
        let lowered = LoweredExpression::with_prelude(read.prelude, value, ty);
        self.assign_to_target(target, lowered, false, node)
    }

    fn lower_send_statement(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        let channel_node = node
            .child_by_field_name("channel")
            .ok_or_else(|| error(node, "send without a channel"))?;
        let value_node = node
            .child_by_field_name("value")
            .ok_or_else(|| error(node, "send without a value"))?;
        self.lower_send(channel_node, value_node, node)
    }
}

pub(crate) fn binary_operator(text: &str) -> Option<BinaryOp> {
    Some(match text {
        "+" => BinaryOp::Add,
        "-" => BinaryOp::Subtract,
        "*" => BinaryOp::Multiply,
        "/" => BinaryOp::Divide,
        "%" => BinaryOp::Remainder,
        "<<" => BinaryOp::ShiftLeft,
        ">>" => BinaryOp::ShiftRight,
        "&" => BinaryOp::BitAnd,
        "|" => BinaryOp::BitOr,
        "^" => BinaryOp::BitXor,
        "&&" => BinaryOp::And,
        "||" => BinaryOp::Or,
        "==" => BinaryOp::Equal,
        "!=" => BinaryOp::NotEqual,
        "<" => BinaryOp::Less,
        "<=" => BinaryOp::LessEqual,
        ">" => BinaryOp::Greater,
        ">=" => BinaryOp::GreaterEqual,
        _ => return None,
    })
}
