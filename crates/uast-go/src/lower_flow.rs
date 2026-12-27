use crate::lower_stmt::list_children;
use crate::lowerer::{Lowerer, function_name};
use crate::node_support::{children, error, text};
use crate::{Error, FunctionSignature, GoType, LoweredExpression};
use std::collections::BTreeSet;
use tree_sitter::Node;
use uast_core::Span;
use uast_semantic::{
    BinaryOp, CaptureKind, Expression, ExpressionKind as K, Function, Literal, Parameter,
    SelectArm, Statement, ValueType,
};

impl Lowerer<'_> {
    pub(crate) fn lower_flow_statement(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        match node.kind() {
            "return_statement" => self.lower_return(node),
            "defer_statement" => self.lower_defer(node),
            "go_statement" => self.lower_go(node),
            "if_statement" => self.lower_if(node),
            "for_statement" => self.lower_for(node, None),
            "select_statement" => self.lower_select(node),
            "expression_switch_statement" => self.lower_expression_switch(node),
            "break_statement" | "continue_statement" => Ok(vec![self.lower_break_continue(node)]),
            "goto_statement" => {
                let label = children(node)
                    .into_iter()
                    .next()
                    .map(|child| text(child, self.source).to_string())
                    .ok_or_else(|| error(node, "goto without a label"))?;
                Ok(vec![Statement::Goto { label }])
            }
            "labeled_statement" => self.lower_labeled(node),
            _ => Err(error(
                node,
                format!("unsupported control statement {}", node.kind()),
            )),
        }
    }

    fn lower_return(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        let expression_list = children(node)
            .into_iter()
            .find(|child| child.kind() == "expression_list")
            .or_else(|| children(node).into_iter().next());
        let expressions: Vec<Node<'_>> = match expression_list {
            Some(list) => children(list),
            None => Vec::new(),
        };
        if expressions.is_empty() {
            if self.results.is_empty() {
                return Ok(vec![Statement::Return {
                    value: Expression::new(K::Literal(Literal::Unit), Self::span(node)),
                }]);
            }
            return Err(error(
                node,
                "return without values in a function with results",
            ));
        }
        if self.results.is_empty() {
            return Err(error(
                node,
                "return with a value in a function with no results",
            ));
        }
        if self.results.len() == 1 {
            if expressions.len() != 1 {
                return Err(error(node, "return value count mismatch"));
            }
            let target = self.results[0].clone();
            let lowered = self.lower_expr(expressions[0])?;
            let lowered = self.coerce(lowered, &target, expressions[0])?;
            let mut out = lowered.prelude;
            out.push(Statement::Return {
                value: lowered.value,
            });
            return Ok(out);
        }
        if expressions.len() == 1 {
            let lowered = self.lower_expr(expressions[0])?;
            let target = GoType::Tuple(self.results.clone());
            let lowered = self.coerce(lowered, &target, expressions[0])?;
            let mut out = lowered.prelude;
            out.push(Statement::Return {
                value: lowered.value,
            });
            return Ok(out);
        }
        if expressions.len() != self.results.len() {
            return Err(error(node, "return value count mismatch"));
        }
        let mut out = Vec::new();
        let mut elements = Vec::new();
        for (expression, expected) in expressions.iter().zip(self.results.clone()) {
            let lowered = self.lower_expr(*expression)?;
            let lowered = self.coerce(lowered, &expected, *expression)?;
            out.extend(lowered.prelude);
            elements.push(lowered.value);
        }
        let tuple_go = GoType::Tuple(self.results.clone());
        let tuple_type = self.value_type(&tuple_go, node)?;
        out.push(Statement::Return {
            value: Expression::new(
                K::TypedTuple {
                    value_type: tuple_type,
                    elements,
                },
                Self::span(node),
            ),
        });
        Ok(out)
    }

    fn lower_defer(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        let expression = children(node)
            .into_iter()
            .next()
            .ok_or_else(|| error(node, "defer without an expression"))?;
        let body = self.lower_expression_statement(expression)?;
        Ok(vec![Statement::Defer { body }])
    }

    fn lower_go(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        let expression = children(node)
            .into_iter()
            .next()
            .ok_or_else(|| error(node, "go without a call"))?;
        let call = if expression.kind() == "parenthesized_expression" {
            children(expression)
                .into_iter()
                .next()
                .unwrap_or(expression)
        } else {
            expression
        };
        if call.kind() != "call_expression" {
            return Err(error(call, "go statement needs a call expression"));
        }
        let callee = call
            .child_by_field_name("function")
            .ok_or_else(|| error(call, "goroutine call without a function"))?;
        let argument_nodes = argument_children(call);
        if callee.kind() == "func_literal" {
            return self.lower_go_func_literal(callee, &argument_nodes, call);
        }
        if callee.kind() == "selector_expression" {
            return Err(error(
                callee,
                "goroutines calling a method directly are not supported; use a function or function literal",
            ));
        }
        let go_name = text(callee, self.source).to_string();
        let Some(signature) = self.package.functions.get(&go_name).cloned() else {
            return Err(error(
                callee,
                format!("unknown goroutine function {go_name:?}"),
            ));
        };
        let (parameters, result) = self
            .types
            .signature_types(&signature)
            .map_err(|message| error(callee, message))?;
        let fn_type = self
            .types
            .function_value_type(parameters, result, CaptureKind::None);
        let handle_type = self.thread_handle_type(result, callee)?;
        let mut out = Vec::new();
        let mut arguments = Vec::new();
        for (index, argument) in argument_nodes.iter().enumerate() {
            let expected = signature
                .parameters
                .get(index)
                .map(|(_, ty)| ty.clone())
                .ok_or_else(|| error(*argument, "too many goroutine arguments"))?;
            let lowered = self.lower_expr(*argument)?;
            let lowered = self.coerce(lowered, &expected, *argument)?;
            out.extend(lowered.prelude);
            arguments.push(lowered.value);
        }
        let callee_expr = Expression::new(
            K::Closure {
                function: function_name(&go_name),
                value_type: fn_type,
                captures: Vec::new(),
            },
            Self::span(callee),
        );
        self.emit_spawn(out, callee_expr, arguments, handle_type, call)
    }

    fn emit_spawn(
        &mut self,
        out: Vec<Statement>,
        callee: Expression,
        arguments: Vec<Expression>,
        handle_type: ValueType,
        node: Node<'_>,
    ) -> Result<Vec<Statement>, Error> {
        let mut out = out;
        out.push(Statement::Evaluate {
            value: Expression::new(
                K::Spawn {
                    callee: Box::new(callee),
                    arguments,
                    result_type: handle_type,
                },
                Self::span(node),
            ),
        });
        Ok(out)
    }

    fn thread_handle_type(
        &mut self,
        result: ValueType,
        node: Node<'_>,
    ) -> Result<ValueType, Error> {
        let _ = node;
        Ok(self.types.thread_handle_value_type(result))
    }

    fn lower_break_continue(&self, node: Node<'_>) -> Statement {
        let label = children(node)
            .into_iter()
            .find(|child| child.kind() == "label_name")
            .map(|child| text(child, self.source).to_string());
        if node.kind() == "break_statement" {
            Statement::Break { label }
        } else {
            Statement::Continue { label }
        }
    }

    fn lower_labeled(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        let label = node
            .child_by_field_name("label")
            .map(|label| text(label, self.source).to_string())
            .or_else(|| {
                children(node)
                    .into_iter()
                    .find(|child| child.kind() == "label_name")
                    .map(|child| text(child, self.source).to_string())
            })
            .ok_or_else(|| error(node, "labeled statement without a label"))?;
        let inner = children(node)
            .into_iter()
            .find(|child| child.kind() != "label_name");
        let Some(inner) = inner else {
            return Ok(vec![Statement::Label { name: label }]);
        };
        if inner.kind() == "for_statement" {
            return self.lower_for(inner, Some(label));
        }
        if inner.kind() == "expression_switch_statement" {
            return self.lower_expression_switch(inner);
        }
        let mut out = vec![Statement::Label { name: label }];
        out.extend(self.lower_statement(inner)?);
        Ok(out)
    }
}

pub(crate) fn argument_children(call: Node<'_>) -> Vec<Node<'_>> {
    match call.child_by_field_name("arguments") {
        Some(arguments) => children(arguments)
            .into_iter()
            .map(unwrap_variadic_argument)
            .collect(),
        None => Vec::new(),
    }
}

fn unwrap_variadic_argument(node: Node<'_>) -> Node<'_> {
    if node.kind() == "variadic_argument" {
        children(node).into_iter().next().unwrap_or(node)
    } else {
        node
    }
}

pub(crate) fn signature_with_captures(
    captures: &[(String, GoType)],
    signature: &FunctionSignature,
) -> FunctionSignature {
    let mut parameters = captures.to_vec();
    parameters.extend(signature.parameters.clone());
    FunctionSignature {
        parameters,
        results: signature.results.clone(),
    }
}

impl Lowerer<'_> {
    fn lower_if(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        self.push_scope();
        let mut out = Vec::new();
        if let Some(initializer) = node.child_by_field_name("initializer") {
            out.extend(self.lower_statement(initializer)?);
        }
        let condition_node = node
            .child_by_field_name("condition")
            .ok_or_else(|| error(node, "if without a condition"))?;
        let condition = self.lower_expr(condition_node)?;
        let condition = self.coerce(condition, &GoType::Bool, condition_node)?;
        out.extend(condition.prelude);
        let consequence = node
            .child_by_field_name("consequence")
            .ok_or_else(|| error(node, "if without a body"))?;
        self.push_scope();
        let then_body = self.lower_block(consequence)?;
        self.pop_scope();
        let else_body = match node.child_by_field_name("alternative") {
            Some(alternative) if alternative.kind() == "if_statement" => {
                self.lower_if(alternative)?
            }
            Some(alternative) => {
                self.push_scope();
                let body = self.lower_block(alternative)?;
                self.pop_scope();
                body
            }
            None => Vec::new(),
        };
        self.pop_scope();
        out.push(Statement::If {
            condition: condition.value,
            then_body,
            else_body,
        });
        Ok(out)
    }

    pub(crate) fn lower_for(
        &mut self,
        node: Node<'_>,
        label: Option<String>,
    ) -> Result<Vec<Statement>, Error> {
        let body = node
            .child_by_field_name("body")
            .ok_or_else(|| error(node, "for without a body"))?;
        let header = children(node)
            .into_iter()
            .find(|child| child.id() != body.id());
        match header.map(|child| child.kind()) {
            None => {
                let body_statements = self.lower_loop_body(body)?;
                Ok(vec![Statement::While {
                    condition: Expression::new(
                        K::Literal(Literal::Boolean(true)),
                        Self::span(node),
                    ),
                    body: body_statements,
                    label,
                }])
            }
            Some("for_clause") => {
                let clause = header.expect("header is for_clause");
                self.lower_for_clause(clause, body, label, node)
            }
            Some("range_clause") => {
                let clause = header.expect("header is range_clause");
                self.lower_range_clause(clause, body, label, node)
            }
            Some(_) => {
                let condition_node = header.expect("header is condition");
                let condition = self.lower_expr(condition_node)?;
                let condition = self.coerce(condition, &GoType::Bool, condition_node)?;
                let mut out = condition.prelude;
                let body_statements = self.lower_loop_body(body)?;
                out.push(Statement::While {
                    condition: condition.value,
                    body: body_statements,
                    label,
                });
                Ok(out)
            }
        }
    }

    fn lower_loop_body(&mut self, body: Node<'_>) -> Result<Vec<Statement>, Error> {
        self.push_scope();
        let statements = self.lower_block(body)?;
        self.pop_scope();
        Ok(statements)
    }

    fn lower_for_clause(
        &mut self,
        clause: Node<'_>,
        body: Node<'_>,
        label: Option<String>,
        node: Node<'_>,
    ) -> Result<Vec<Statement>, Error> {
        self.push_scope();
        let mut out = Vec::new();
        if let Some(initializer) = clause.child_by_field_name("initializer") {
            out.extend(self.lower_statement(initializer)?);
        }
        let condition = match clause.child_by_field_name("condition") {
            Some(condition_node) => {
                let condition = self.lower_expr(condition_node)?;
                let condition = self.coerce(condition, &GoType::Bool, condition_node)?;
                out.extend(condition.prelude);
                condition.value
            }
            None => Expression::new(K::Literal(Literal::Boolean(true)), Self::span(node)),
        };
        let update = match clause.child_by_field_name("update") {
            Some(update) => self.lower_statement(update)?,
            None => Vec::new(),
        };
        let mut loop_body = self.lower_loop_body(body)?;
        loop_body.extend(update);
        self.pop_scope();
        out.push(Statement::While {
            condition,
            body: loop_body,
            label,
        });
        Ok(out)
    }

    fn lower_range_clause(
        &mut self,
        clause: Node<'_>,
        body: Node<'_>,
        label: Option<String>,
        node: Node<'_>,
    ) -> Result<Vec<Statement>, Error> {
        let left = list_children(clause, "left");
        let right_node = clause
            .child_by_field_name("right")
            .ok_or_else(|| error(clause, "range without an expression"))?;
        let declaring = range_declares(clause);
        let right = self.lower_expr(right_node)?;
        let ty = right.ty.clone();
        let resolved = self.resolve_alias(&ty);
        let mut out = right.prelude;
        self.push_scope();
        let is_map = matches!(resolved, GoType::Map(..));
        let range_name = self.fresh_name("range");
        let range_expr = if is_map {
            right.value.clone()
        } else {
            let range_vt = self.value_type(&ty, right_node)?;
            out.push(Statement::Let {
                name: range_name.clone(),
                value_type: Some(range_vt),
                value: right.value.clone(),
                span: Self::span(right_node),
            });
            self.declare(&range_name, ty.clone());
            Expression::new(K::Name(range_name.clone()), Span::EMPTY)
        };
        match resolved {
            GoType::Slice(element) | GoType::Array(element, _) => {
                let index_name = self.fresh_name("index");
                let i64_vt = self.types.value_type(&GoType::Int64).map_err(Error::new)?;
                out.push(Statement::Let {
                    name: index_name.clone(),
                    value_type: Some(i64_vt),
                    value: Expression::new(
                        K::Literal(Literal::Fixed {
                            value: "0".into(),
                            bits: 64,
                            signedness: uast_semantic::Signedness::Signed,
                        }),
                        Span::EMPTY,
                    ),
                    span: Span::EMPTY,
                });
                self.declare(&index_name, GoType::Int64);
                let length = self.length_expression(
                    Expression::new(K::Name(range_name.clone()), Self::span(node)),
                    &ty,
                    right_node,
                )?;
                let condition = Expression::new(
                    K::Binary {
                        op: BinaryOp::Less,
                        left: Box::new(Expression::new(K::Name(index_name.clone()), Span::EMPTY)),
                        right: Box::new(length),
                    },
                    Span::EMPTY,
                );
                self.push_scope();
                let mut loop_body = Vec::new();
                if let Some(target) = left.first() {
                    loop_body.extend(self.assign_to_target(
                        *target,
                        LoweredExpression::new(
                            Expression::new(K::Name(index_name.clone()), Span::EMPTY),
                            GoType::Int64,
                        ),
                        declaring,
                        *target,
                    )?);
                }
                if let Some(target) = left.get(1) {
                    let element_type = (*element).clone();
                    let element_expr = Expression::new(
                        K::Index {
                            value: Box::new(Expression::new(
                                K::Name(range_name.clone()),
                                Span::EMPTY,
                            )),
                            index: Box::new(Expression::new(
                                K::Name(index_name.clone()),
                                Span::EMPTY,
                            )),
                        },
                        Span::EMPTY,
                    );
                    loop_body.extend(self.assign_to_target(
                        *target,
                        LoweredExpression::new(element_expr, element_type),
                        declaring,
                        *target,
                    )?);
                }
                loop_body.extend(self.lower_block(body)?);
                let one = Expression::new(
                    K::Literal(Literal::Fixed {
                        value: "1".into(),
                        bits: 64,
                        signedness: uast_semantic::Signedness::Signed,
                    }),
                    Span::EMPTY,
                );
                let increment = Expression::new(
                    K::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(Expression::new(K::Name(index_name.clone()), Span::EMPTY)),
                        right: Box::new(one),
                    },
                    Span::EMPTY,
                );
                loop_body.push(Statement::Assign {
                    name: index_name,
                    value: increment,
                    span: Span::EMPTY,
                });
                self.pop_scope();
                self.pop_scope();
                out.push(Statement::While {
                    condition,
                    body: loop_body,
                    label,
                });
                Ok(out)
            }
            GoType::Map(key, value) => {
                let key_name = left
                    .first()
                    .and_then(|target| crate::lower_stmt::target_name(*target, self.source))
                    .filter(|name| name != "_")
                    .unwrap_or_else(|| self.fresh_name("key"));
                self.push_scope();
                let mut loop_body = Vec::new();
                if let Some(target) = left.first()
                    && crate::lower_stmt::target_name(*target, self.source).as_deref() != Some("_")
                {
                    loop_body.extend(self.assign_to_target(
                        *target,
                        LoweredExpression::new(
                            Expression::new(K::Name(key_name.clone()), Span::EMPTY),
                            (*key).clone(),
                        ),
                        declaring,
                        *target,
                    )?);
                }
                if let Some(target) = left.get(1) {
                    let val_vt = self.value_type(&value, *target)?;
                    let option_vt = self.types.optional_value_type(val_vt);
                    let map_get = Expression::new(
                        K::MapGet {
                            map: Box::new(range_expr.clone()),
                            key: Box::new(Expression::new(K::Name(key_name.clone()), Span::EMPTY)),
                            result_type: option_vt,
                        },
                        Span::EMPTY,
                    );
                    let opt_name = self.fresh_name("map_value");
                    loop_body.push(Statement::Let {
                        name: opt_name.clone(),
                        value_type: Some(option_vt),
                        value: map_get,
                        span: Span::EMPTY,
                    });
                    let helper = self.optional_get_helper(&value, *target)?;
                    let extracted = Expression::new(
                        K::Call {
                            function: helper,
                            arguments: vec![Expression::new(K::Name(opt_name), Span::EMPTY)],
                        },
                        Span::EMPTY,
                    );
                    loop_body.extend(self.assign_to_target(
                        *target,
                        LoweredExpression::new(extracted, (*value).clone()),
                        declaring,
                        *target,
                    )?);
                }
                loop_body.extend(self.lower_block(body)?);
                self.pop_scope();
                self.pop_scope();
                out.push(Statement::ForEach {
                    name: key_name,
                    iterable: range_expr,
                    body: loop_body,
                    label,
                });
                Ok(out)
            }
            GoType::String => {
                let index_name = self.fresh_name("index");
                let i64_vt = self.types.value_type(&GoType::Int64).map_err(Error::new)?;
                out.push(Statement::Let {
                    name: index_name.clone(),
                    value_type: Some(i64_vt),
                    value: Expression::new(
                        K::Literal(Literal::Fixed {
                            value: "0".into(),
                            bits: 64,
                            signedness: uast_semantic::Signedness::Signed,
                        }),
                        Span::EMPTY,
                    ),
                    span: Span::EMPTY,
                });
                self.declare(&index_name, GoType::Int64);
                let length = self.length_expression(
                    Expression::new(K::Name(range_name), Self::span(node)),
                    &GoType::String,
                    right_node,
                )?;
                let condition = Expression::new(
                    K::Binary {
                        op: BinaryOp::Less,
                        left: Box::new(Expression::new(K::Name(index_name.clone()), Span::EMPTY)),
                        right: Box::new(length),
                    },
                    Span::EMPTY,
                );
                self.push_scope();
                let mut loop_body = Vec::new();
                if let Some(target) = left.first() {
                    loop_body.extend(self.assign_to_target(
                        *target,
                        LoweredExpression::new(
                            Expression::new(K::Name(index_name.clone()), Span::EMPTY),
                            GoType::Int64,
                        ),
                        declaring,
                        *target,
                    )?);
                }
                loop_body.extend(self.lower_block(body)?);
                let one = Expression::new(
                    K::Literal(Literal::Fixed {
                        value: "1".into(),
                        bits: 64,
                        signedness: uast_semantic::Signedness::Signed,
                    }),
                    Span::EMPTY,
                );
                loop_body.push(Statement::Assign {
                    name: index_name.clone(),
                    value: Expression::new(
                        K::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(Expression::new(K::Name(index_name), Span::EMPTY)),
                            right: Box::new(one),
                        },
                        Span::EMPTY,
                    ),
                    span: Span::EMPTY,
                });
                self.pop_scope();
                self.pop_scope();
                out.push(Statement::While {
                    condition,
                    body: loop_body,
                    label,
                });
                Ok(out)
            }
            _ => Err(error(
                right_node,
                format!("range over {ty:?} is not supported"),
            )),
        }
    }
}

fn range_declares(clause: Node<'_>) -> bool {
    for index in 0..clause.child_count() {
        if let Some(child) = clause.child(index)
            && child.kind() == ":="
        {
            return true;
        }
    }
    false
}

impl Lowerer<'_> {
    fn lower_select(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        let mut out = Vec::new();
        let mut arms = Vec::new();
        let mut default_body = None;
        for case in children(node) {
            match case.kind() {
                "communication_case" => {
                    let communication = case
                        .child_by_field_name("communication")
                        .or_else(|| {
                            children(case).into_iter().find(|child| {
                                matches!(child.kind(), "send_statement" | "receive_statement")
                            })
                        })
                        .ok_or_else(|| error(case, "select case without communication"))?;
                    match communication.kind() {
                        "send_statement" => {
                            let channel_node = communication
                                .child_by_field_name("channel")
                                .ok_or_else(|| error(communication, "send case without channel"))?;
                            let value_node = communication
                                .child_by_field_name("value")
                                .ok_or_else(|| error(communication, "send case without value"))?;
                            let channel = self.lower_expr(channel_node)?;
                            let element_go = self
                                .channel_element_go_type(&channel.ty)
                                .ok_or_else(|| error(channel_node, "send case needs a channel"))?;
                            let channel = self.channel_aggregate(channel, channel_node)?;
                            let value = self.lower_expr(value_node)?;
                            let value = self.coerce(value, &element_go, value_node)?;
                            out.extend(channel.prelude);
                            out.extend(value.prelude);
                            let body = self.lower_case_body(case)?;
                            arms.push(SelectArm {
                                channel: channel.value,
                                binding: None,
                                send_value: Some(value.value),
                                body,
                            });
                        }
                        "receive_statement" => {
                            let right = communication
                                .child_by_field_name("right")
                                .or_else(|| children(communication).last().copied())
                                .ok_or_else(|| {
                                    error(communication, "receive case without channel")
                                })?;
                            let channel_node = if right.kind() == "unary_expression" {
                                let operator = right
                                    .child_by_field_name("operator")
                                    .map(|op| text(op, self.source))
                                    .unwrap_or("");
                                if operator == "<-" {
                                    right.child_by_field_name("operand").unwrap_or(right)
                                } else {
                                    right
                                }
                            } else {
                                right
                            };
                            let channel = self.lower_expr(channel_node)?;
                            let element_go =
                                self.channel_element_go_type(&channel.ty).ok_or_else(|| {
                                    error(channel_node, "receive case needs a channel")
                                })?;
                            let channel = self.channel_aggregate(channel, channel_node)?;
                            out.extend(channel.prelude);
                            let left = list_children(communication, "left");
                            let binding = left
                                .first()
                                .and_then(|target| {
                                    crate::lower_stmt::target_name(*target, self.source)
                                })
                                .filter(|name| name != "_");
                            self.push_scope();
                            if let Some(binding) = &binding {
                                self.declare(binding, element_go.clone());
                            }
                            let body = self.lower_case_body(case)?;
                            self.pop_scope();
                            arms.push(SelectArm {
                                channel: channel.value,
                                binding,
                                send_value: None,
                                body,
                            });
                        }
                        other => {
                            return Err(error(
                                communication,
                                format!("unexpected select communication {other:?}"),
                            ));
                        }
                    }
                }
                "default_case" => {
                    default_body = Some(self.lower_case_body(case)?);
                }
                _ => {}
            }
        }
        out.push(Statement::Select { arms, default_body });
        Ok(out)
    }

    fn lower_case_body(&mut self, case: Node<'_>) -> Result<Vec<Statement>, Error> {
        let Some(list) = children(case)
            .into_iter()
            .find(|child| child.kind() == "statement_list")
        else {
            return Ok(Vec::new());
        };
        self.lower_statement_sequence(&children(list))
    }

    fn lower_expression_switch(&mut self, node: Node<'_>) -> Result<Vec<Statement>, Error> {
        self.push_scope();
        let mut out = Vec::new();
        if let Some(initializer) = node.child_by_field_name("initializer") {
            out.extend(self.lower_statement(initializer)?);
        }
        let value_node = node.child_by_field_name("value");
        let scrutinee = match value_node {
            Some(value_node) => {
                let value = self.lower_expr(value_node)?;
                out.extend(value.prelude);
                let value_type = self.value_type(&value.ty, value_node)?;
                let name = self.fresh_name("switch");
                out.push(Statement::Let {
                    name: name.clone(),
                    value_type: Some(value_type),
                    value: value.value,
                    span: Self::span(value_node),
                });
                self.declare(&name, value.ty.clone());
                Some((Expression::new(K::Name(name), Self::span(node)), value.ty))
            }
            None => None,
        };
        let mut cases = Vec::new();
        let mut default_body = Vec::new();
        for case in children(node) {
            match case.kind() {
                "expression_case" => {
                    let mut condition: Option<Expression> = None;
                    for value_node in list_children(case, "value") {
                        let part = match &scrutinee {
                            Some((scrutinee, ty)) => {
                                let value = self.lower_expr(value_node)?;
                                let value = self.coerce(value, ty, value_node)?;
                                out.extend(value.prelude);
                                Expression::new(
                                    K::Binary {
                                        op: BinaryOp::Equal,
                                        left: Box::new(scrutinee.clone()),
                                        right: Box::new(value.value),
                                    },
                                    Self::span(value_node),
                                )
                            }
                            None => {
                                let value = self.lower_expr(value_node)?;
                                let value = self.coerce(value, &GoType::Bool, value_node)?;
                                out.extend(value.prelude);
                                value.value
                            }
                        };
                        condition = Some(match condition {
                            None => part,
                            Some(previous) => Expression::new(
                                K::Binary {
                                    op: BinaryOp::Or,
                                    left: Box::new(previous),
                                    right: Box::new(part),
                                },
                                Self::span(case),
                            ),
                        });
                    }
                    let body = self.lower_case_body(case)?;
                    if let Some(condition) = condition {
                        cases.push((condition, body));
                    }
                }
                "default_case" => {
                    default_body = self.lower_case_body(case)?;
                }
                _ => {}
            }
        }
        let mut chain = default_body;
        for (condition, body) in cases.into_iter().rev() {
            chain = vec![Statement::If {
                condition,
                then_body: body,
                else_body: chain,
            }];
        }
        out.extend(chain);
        self.pop_scope();
        Ok(out)
    }
}

impl Lowerer<'_> {
    fn lower_go_func_literal(
        &mut self,
        literal: Node<'_>,
        argument_nodes: &[Node<'_>],
        call: Node<'_>,
    ) -> Result<Vec<Statement>, Error> {
        let signature = crate::parameter_parser::parse_signature(
            literal,
            self.source,
            &self.package.constant_ints,
        )?;
        let body = literal
            .child_by_field_name("body")
            .ok_or_else(|| error(literal, "function literal without a body"))?;
        let parameter_names: Vec<String> = signature
            .parameters
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        let captures = self.collect_captures(body, &parameter_names);
        let helper_signature = signature_with_captures(&captures, &signature);
        let helper_name = self.fresh_name("func_literal");
        let mut parameters = Vec::new();
        for (name, ty) in &helper_signature.parameters {
            parameters.push(Parameter::new(
                name.clone(),
                self.value_type(ty, literal)?,
                Span::EMPTY,
            ));
        }
        let result_types: Vec<GoType> =
            signature.results.iter().map(|(_, ty)| ty.clone()).collect();
        let return_type = self
            .types
            .result_value_type(&result_types)
            .map_err(|message| error(literal, message))?;
        let previous_results = std::mem::replace(&mut self.results, result_types);
        let previous_named = std::mem::take(&mut self.named_results);
        let previous_receiver = self.receiver_var.take();
        self.push_scope();
        for (name, ty) in &helper_signature.parameters {
            self.declare(name, ty.clone());
        }
        let body_statements = self.lower_block(body)?;
        self.pop_scope();
        self.results = previous_results;
        self.named_results = previous_named;
        self.receiver_var = previous_receiver;
        self.program.functions.push(Function {
            name: helper_name.clone(),
            parameters,
            return_type,
            body: body_statements,
            span: Self::span(literal),
        });
        let mut out = Vec::new();
        let mut spawn_arguments = Vec::new();
        for (name, ty) in &captures {
            let value = if self.receiver_var.as_deref() == Some(name) {
                Expression::new(
                    K::Target {
                        reference: Box::new(Expression::new(
                            K::Name(name.clone()),
                            Self::span(call),
                        )),
                    },
                    Self::span(call),
                )
            } else {
                Expression::new(K::Name(name.clone()), Self::span(call))
            };
            spawn_arguments.push(value);
            let _ = ty;
        }
        for (index, argument) in argument_nodes.iter().enumerate() {
            let expected = signature
                .parameters
                .get(index)
                .map(|(_, ty)| ty.clone())
                .ok_or_else(|| error(*argument, "too many function literal arguments"))?;
            let lowered = self.lower_expr(*argument)?;
            let lowered = self.coerce(lowered, &expected, *argument)?;
            out.extend(lowered.prelude);
            spawn_arguments.push(lowered.value);
        }
        let (param_types, result) = self
            .types
            .signature_types(&helper_signature)
            .map_err(|message| error(literal, message))?;
        let fn_type = self
            .types
            .function_value_type(param_types, result, CaptureKind::None);
        let handle_type = self.thread_handle_type(result, literal)?;
        let callee_expr = Expression::new(
            K::Closure {
                function: helper_name,
                value_type: fn_type,
                captures: Vec::new(),
            },
            Self::span(call),
        );
        self.emit_spawn(out, callee_expr, spawn_arguments, handle_type, call)
    }

    pub(crate) fn collect_captures(
        &self,
        body: Node<'_>,
        parameters: &[String],
    ) -> Vec<(String, GoType)> {
        let mut locals: BTreeSet<String> = parameters.iter().cloned().collect();
        collect_declared_names(body, self.source, &mut locals);
        let mut names = BTreeSet::new();
        collect_identifier_names(body, self.source, &mut |name| {
            if !locals.contains(name) && self.outer_local_type(name).is_some() {
                names.insert(name.to_string());
            }
        });
        names
            .into_iter()
            .filter_map(|name| self.outer_local_type(&name).map(|ty| (name, ty)))
            .collect()
    }

    fn outer_local_type(&self, name: &str) -> Option<GoType> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }
}

fn collect_declared_names(node: Node<'_>, source: &str, names: &mut BTreeSet<String>) {
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "short_var_declaration" | "range_clause" => {
                if let Some(left) = node.child_by_field_name("left") {
                    for item in children(left) {
                        if matches!(item.kind(), "identifier" | "blank_identifier") {
                            names.insert(text(item, source).to_string());
                        }
                    }
                }
            }
            "var_spec" => {
                for index in 0..node.child_count() {
                    if node.field_name_for_child(index) == Some("name")
                        && let Some(child) = node.child(index)
                    {
                        names.insert(text(child, source).to_string());
                    }
                }
            }
            "parameter_declaration" | "variadic_parameter_declaration" => {
                for index in 0..node.child_count() {
                    if node.field_name_for_child(index) == Some("name")
                        && let Some(child) = node.child(index)
                    {
                        names.insert(text(child, source).to_string());
                    }
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.is_named() {
                stack.push(child);
            }
        }
    }
}

fn collect_identifier_names(node: Node<'_>, source: &str, visit: &mut impl FnMut(&str)) {
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" {
            visit(text(node, source));
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.is_named() {
                stack.push(child);
            }
        }
    }
}
