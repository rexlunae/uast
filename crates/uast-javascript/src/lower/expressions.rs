use super::*;
use uast_semantic::{Expression, ExpressionKind, Function, Statement, UnaryOp, ValueType};

impl Lowering {
    pub(super) fn expression(&mut self, expression: &swc_ecma_ast::Expr) -> R<Expression> {
        use swc_ecma_ast::Expr;
        match expression {
            Expr::Lit(literal) => self.literal(literal),
            Expr::Ident(ident) => Ok(match ident.sym.as_ref() {
                "undefined" => unit(),
                "NaN" => number(f64::NAN),
                "Infinity" => number(f64::INFINITY),
                other => name(other),
            }),
            Expr::This(_) => Ok(match self.this_stack.iter().rev().flatten().next() {
                Some(local) => name(local),
                None => unit(),
            }),
            Expr::Paren(paren) => self.expression(&paren.expr),
            Expr::Array(array) => {
                let mut elements = Vec::new();
                for element in array.elems.iter().flatten() {
                    elements.push(self.expression(&element.expr)?);
                }
                Ok(expr(ExpressionKind::Sequence {
                    value_type: ValueType::Dynamic,
                    elements,
                }))
            }
            Expr::Object(object) => self.lower_object(object),
            Expr::Fn(function) => {
                let label = function
                    .ident
                    .as_ref()
                    .map(|ident| ident.sym.to_string())
                    .unwrap_or_else(|| "closure".to_string());
                let program_fn = self.function_arrow_like_function(&label, &function.function)?;
                Ok(expr(ExpressionKind::Function { name: program_fn }))
            }
            Expr::Arrow(arrow) => self.lower_arrow(arrow),
            Expr::Class(class) => {
                let class_name = class
                    .ident
                    .as_ref()
                    .map(|ident| ident.sym.to_string())
                    .unwrap_or_else(|| "Class".to_string());
                self.lower_class(&class.class, &class_name)
            }
            Expr::Unary(unary) => self.lower_unary(unary),
            Expr::Update(update) => self.update_value(update),
            Expr::Bin(bin) => self.lower_bin(bin),
            Expr::Assign(assignment) => {
                if assignment.op == swc_ecma_ast::AssignOp::Assign {
                    self.assignment_value(assignment)
                } else {
                    self.compound_assignment(assignment)
                }
            }
            Expr::Cond(conditional) => {
                let condition = self.expression(&conditional.test)?;
                let then_value = self.expression(&conditional.cons)?;
                let else_value = self.expression(&conditional.alt)?;
                Ok(expr(ExpressionKind::Conditional {
                    condition: Box::new(condition),
                    then_value: Box::new(then_value),
                    else_value: Box::new(else_value),
                }))
            }
            Expr::Member(member) => self.member_expression(member),
            Expr::Call(call) => self.lower_call(call),
            Expr::New(new_expr) => {
                let callee = self.expression(&new_expr.callee)?;
                let arguments = self.call_arguments(new_expr.args.as_deref().unwrap_or(&[]))?;
                Ok(invoke(callee, arguments))
            }
            Expr::Await(await_expr) => {
                let value = self.expression(&await_expr.arg)?;
                Ok(intrinsic(JsIntrinsic::Await, vec![value]))
            }
            Expr::Seq(sequence) => {
                let mut last = unit();
                for expression in &sequence.exprs {
                    last = self.expression(expression)?;
                }
                Ok(last)
            }
            Expr::TsAs(cast) => self.expression(&cast.expr),
            Expr::TsConstAssertion(cast) => self.expression(&cast.expr),
            Expr::TsNonNull(non_null) => self.expression(&non_null.expr),
            Expr::TsTypeAssertion(cast) => self.expression(&cast.expr),
            Expr::TsInstantiation(instantiation) => self.expression(&instantiation.expr),
            Expr::TsSatisfies(satisfies) => self.expression(&satisfies.expr),
            _ => Err(JavaScriptLowerError::unsupported(
                "expression",
                format!("expression is not lowered: {expression:?}"),
            )),
        }
    }

    fn lower_bin(&mut self, bin: &swc_ecma_ast::BinExpr) -> R<Expression> {
        let left = self.expression(&bin.left)?;
        let right = self.expression(&bin.right)?;
        if bin.op == swc_ecma_ast::BinaryOp::Exp {
            return Ok(invoke(field(name("Math"), "pow"), vec![left, right]));
        }
        if bin.op == swc_ecma_ast::BinaryOp::Add {
            return Ok(js_add(left, right));
        }
        if bin.op == swc_ecma_ast::BinaryOp::NullishCoalescing {
            let temporary = self.fresh("nullish");
            let condition = binary(
                BinaryOp::NotEqual,
                expr(ExpressionKind::Assign {
                    name: temporary.clone(),
                    value: Box::new(left),
                }),
                unit(),
            );
            return Ok(expr(ExpressionKind::Conditional {
                condition: Box::new(condition),
                then_value: Box::new(name(&temporary)),
                else_value: Box::new(right),
            }));
        }
        let op = match bin.op {
            swc_ecma_ast::BinaryOp::Sub => BinaryOp::Subtract,
            swc_ecma_ast::BinaryOp::Mul => BinaryOp::Multiply,
            swc_ecma_ast::BinaryOp::Div => BinaryOp::Divide,
            swc_ecma_ast::BinaryOp::Mod => BinaryOp::Remainder,
            swc_ecma_ast::BinaryOp::EqEq | swc_ecma_ast::BinaryOp::EqEqEq => BinaryOp::Equal,
            swc_ecma_ast::BinaryOp::NotEq | swc_ecma_ast::BinaryOp::NotEqEq => BinaryOp::NotEqual,
            swc_ecma_ast::BinaryOp::Lt => BinaryOp::Less,
            swc_ecma_ast::BinaryOp::LtEq => BinaryOp::LessEqual,
            swc_ecma_ast::BinaryOp::Gt => BinaryOp::Greater,
            swc_ecma_ast::BinaryOp::GtEq => BinaryOp::GreaterEqual,
            swc_ecma_ast::BinaryOp::LogicalAnd => BinaryOp::And,
            swc_ecma_ast::BinaryOp::LogicalOr => BinaryOp::Or,
            swc_ecma_ast::BinaryOp::BitAnd => BinaryOp::BitAnd,
            swc_ecma_ast::BinaryOp::BitOr => BinaryOp::BitOr,
            swc_ecma_ast::BinaryOp::BitXor => BinaryOp::BitXor,
            swc_ecma_ast::BinaryOp::LShift => BinaryOp::ShiftLeft,
            swc_ecma_ast::BinaryOp::RShift | swc_ecma_ast::BinaryOp::ZeroFillRShift => {
                BinaryOp::ShiftRight
            }
            _ => {
                return Err(JavaScriptLowerError::unsupported(
                    "binary operator",
                    format!("operator is not lowered: {:?}", bin.op),
                ));
            }
        };
        Ok(binary(op, left, right))
    }

    fn literal(&mut self, literal: &swc_ecma_ast::Lit) -> R<Expression> {
        use swc_ecma_ast::Lit;
        match literal {
            Lit::Str(text) => Ok(string(&text.value.to_string_lossy())),
            Lit::Bool(value) => Ok(boolean(value.value)),
            Lit::Num(value) => Ok(number(value.value)),
            Lit::Null(_) => Ok(unit()),
            Lit::Regex(regex) => Ok(intrinsic(
                JsIntrinsic::Regex,
                vec![string(&regex.exp), string(&regex.flags)],
            )),
            _ => Err(JavaScriptLowerError::unsupported(
                "literal",
                "literal is not lowered",
            )),
        }
    }

    fn lower_object(&mut self, object: &swc_ecma_ast::ObjectLit) -> R<Expression> {
        use swc_ecma_ast::Prop;
        let mut fields = Vec::new();
        for property in &object.props {
            let swc_ecma_ast::PropOrSpread::Prop(property) = property else {
                return Err(JavaScriptLowerError::unsupported(
                    "object spread",
                    "object spread is not lowered",
                ));
            };
            match &**property {
                Prop::Shorthand(ident) => {
                    fields.push((ident.sym.to_string(), name(ident.sym.as_ref())));
                }
                Prop::KeyValue(entry) => {
                    let key = match &entry.key {
                        swc_ecma_ast::PropName::Ident(ident) => ident.sym.to_string(),
                        swc_ecma_ast::PropName::Str(text) => {
                            text.value.to_string_lossy().into_owned()
                        }
                        swc_ecma_ast::PropName::Num(value) => format!("{}", value.value),
                        _ => {
                            return Err(JavaScriptLowerError::unsupported(
                                "computed property",
                                "computed object keys are not lowered",
                            ));
                        }
                    };
                    fields.push((key, self.expression(&entry.value)?));
                }
                Prop::Method(method) => {
                    let key = match &method.key {
                        swc_ecma_ast::PropName::Ident(ident) => ident.sym.to_string(),
                        swc_ecma_ast::PropName::Str(text) => {
                            text.value.to_string_lossy().into_owned()
                        }
                        _ => {
                            return Err(JavaScriptLowerError::unsupported(
                                "method",
                                "computed method key is not lowered",
                            ));
                        }
                    };
                    let program_fn = self.function_arrow_like_function(&key, &method.function)?;
                    fields.push((key, expr(ExpressionKind::Function { name: program_fn })));
                }
                _ => {
                    return Err(JavaScriptLowerError::unsupported(
                        "object property",
                        "object property is not lowered",
                    ));
                }
            }
        }
        Ok(expr(ExpressionKind::Record {
            value_type: ValueType::Dynamic,
            fields,
        }))
    }

    fn function_arrow_like_function(
        &mut self,
        label: &str,
        function: &swc_ecma_ast::Function,
    ) -> R<String> {
        let program_name = self.fresh(&format!("fn_{label}"));
        let parameters = self.parameters(&function.params)?;
        let body = match &function.body {
            Some(body) => {
                self.this_stack.push(None);
                let lowered = self.lower_block(&body.stmts, false)?;
                self.this_stack.pop();
                lowered
            }
            None => vec![],
        };
        self.functions.push(Function {
            name: program_name.clone(),
            parameters,
            return_type: ValueType::Dynamic,
            body,
            span: Span::EMPTY,
        });
        Ok(program_name)
    }

    fn lower_arrow(&mut self, arrow: &swc_ecma_ast::ArrowExpr) -> R<Expression> {
        let program_name = self.fresh("arrow");
        let mut parameters = Vec::new();
        for parameter in &arrow.params {
            self.parameter(parameter, &mut parameters)?;
        }
        let body = match &*arrow.body {
            swc_ecma_ast::ArrowFunctionBody::FunctionBody(body) => {
                self.lower_block(&body.stmts, false)?
            }
            swc_ecma_ast::ArrowFunctionBody::Expr(expression) => {
                vec![Statement::Return {
                    value: self.expression(expression)?,
                }]
            }
        };
        self.functions.push(Function {
            name: program_name.clone(),
            parameters,
            return_type: ValueType::Dynamic,
            body,
            span: Span::EMPTY,
        });
        Ok(expr(ExpressionKind::Function { name: program_name }))
    }

    fn lower_unary(&mut self, unary: &swc_ecma_ast::UnaryExpr) -> R<Expression> {
        use swc_ecma_ast::UnaryOp as S;
        match unary.op {
            S::Minus => Ok(expr(ExpressionKind::Unary {
                op: UnaryOp::Negate,
                operand: Box::new(self.expression(&unary.arg)?),
            })),
            S::Plus => self.expression(&unary.arg),
            S::Bang => Ok(expr(ExpressionKind::Unary {
                op: UnaryOp::Not,
                operand: Box::new(self.expression(&unary.arg)?),
            })),
            S::Tilde => Ok(expr(ExpressionKind::Unary {
                op: UnaryOp::BitNot,
                operand: Box::new(self.expression(&unary.arg)?),
            })),
            S::TypeOf => Ok(intrinsic(
                JsIntrinsic::TypeOf,
                vec![self.expression(&unary.arg)?],
            )),
            S::Void => Ok(unit()),
            S::Delete => Ok(boolean(true)),
        }
    }

    fn member_expression(&mut self, member: &swc_ecma_ast::MemberExpr) -> R<Expression> {
        let object = self.expression(&member.obj)?;
        match &member.prop {
            swc_ecma_ast::MemberProp::Ident(name) => Ok(field(object, name.sym.as_ref())),
            swc_ecma_ast::MemberProp::Computed(computed) => {
                let index = self.expression(&computed.expr)?;
                Ok(expr(ExpressionKind::Index {
                    value: Box::new(object),
                    index: Box::new(index),
                }))
            }
            swc_ecma_ast::MemberProp::PrivateName(_) => Err(JavaScriptLowerError::unsupported(
                "private name",
                "private members are not lowered",
            )),
        }
    }

    fn lower_call(&mut self, call: &swc_ecma_ast::CallExpr) -> R<Expression> {
        let arguments = self.call_arguments(&call.args)?;
        match &call.callee {
            swc_ecma_ast::Callee::Expr(callee) => {
                if let swc_ecma_ast::Expr::Member(member) = &**callee {
                    let object = self.expression(&member.obj)?;
                    let callee = match &member.prop {
                        swc_ecma_ast::MemberProp::Ident(name) => field(object, name.sym.as_ref()),
                        swc_ecma_ast::MemberProp::Computed(computed) => {
                            let index = self.expression(&computed.expr)?;
                            expr(ExpressionKind::Index {
                                value: Box::new(object),
                                index: Box::new(index),
                            })
                        }
                        swc_ecma_ast::MemberProp::PrivateName(_) => {
                            return Err(JavaScriptLowerError::unsupported(
                                "private name",
                                "private members are not lowered",
                            ));
                        }
                    };
                    return Ok(invoke(callee, arguments));
                }
                Ok(invoke(self.expression(callee)?, arguments))
            }
            _ => Err(JavaScriptLowerError::unsupported(
                "call",
                "dynamic import or super call is not lowered",
            )),
        }
    }

    fn call_arguments(&mut self, args: &[swc_ecma_ast::ExprOrSpread]) -> R<Vec<Expression>> {
        let mut arguments = Vec::new();
        for argument in args {
            if argument.spread.is_some() {
                return Err(JavaScriptLowerError::unsupported(
                    "spread",
                    "spread arguments are not lowered",
                ));
            }
            arguments.push(self.expression(&argument.expr)?);
        }
        Ok(arguments)
    }

    pub(super) fn assignment_value(
        &mut self,
        assignment: &swc_ecma_ast::AssignExpr,
    ) -> R<Expression> {
        let right = self.expression(&assignment.right)?;
        let swc_ecma_ast::AssignTarget::Simple(target) = &assignment.left else {
            return Err(JavaScriptLowerError::unsupported(
                "assignment",
                "pattern assignment is not lowered",
            ));
        };
        match target {
            swc_ecma_ast::SimpleAssignTarget::Ident(identifier) => {
                Ok(expr(ExpressionKind::Assign {
                    name: identifier.id.sym.to_string(),
                    value: Box::new(right),
                }))
            }
            swc_ecma_ast::SimpleAssignTarget::Member(member) => {
                let object = self.expression(&member.obj)?;
                let key = match &member.prop {
                    swc_ecma_ast::MemberProp::Ident(name) => string(name.sym.as_ref()),
                    swc_ecma_ast::MemberProp::Computed(computed) => {
                        self.expression(&computed.expr)?
                    }
                    swc_ecma_ast::MemberProp::PrivateName(_) => {
                        return Err(JavaScriptLowerError::unsupported(
                            "private name",
                            "private members are not lowered",
                        ));
                    }
                };
                Ok(intrinsic(JsIntrinsic::Set, vec![object, key, right]))
            }
            swc_ecma_ast::SimpleAssignTarget::Paren(paren) => {
                let inner = swc_ecma_ast::AssignExpr {
                    span: assignment.span,
                    op: assignment.op,
                    left: clone_assign_target(&paren.expr)?,
                    right: assignment.right.clone(),
                };
                self.assignment_value(&inner)
            }
            _ => Err(JavaScriptLowerError::unsupported(
                "assignment",
                "assignment target is not lowered",
            )),
        }
    }

    pub(super) fn update_value(&mut self, update: &swc_ecma_ast::UpdateExpr) -> R<Expression> {
        let delta = match update.op {
            swc_ecma_ast::UpdateOp::PlusPlus => BinaryOp::Add,
            swc_ecma_ast::UpdateOp::MinusMinus => BinaryOp::Subtract,
        };
        match &*update.arg {
            swc_ecma_ast::Expr::Ident(ident) => {
                let local = ident.sym.to_string();
                Ok(expr(ExpressionKind::Assign {
                    name: local.clone(),
                    value: Box::new(binary(delta, name(&local), number(1.0))),
                }))
            }
            swc_ecma_ast::Expr::Member(member) => {
                let object = self.expression(&member.obj)?;
                let key = match &member.prop {
                    swc_ecma_ast::MemberProp::Ident(name) => string(name.sym.as_ref()),
                    swc_ecma_ast::MemberProp::Computed(computed) => {
                        self.expression(&computed.expr)?
                    }
                    swc_ecma_ast::MemberProp::PrivateName(_) => {
                        return Err(JavaScriptLowerError::unsupported(
                            "private name",
                            "private members are not lowered",
                        ));
                    }
                };
                let current = expr(ExpressionKind::Index {
                    value: Box::new(object.clone()),
                    index: Box::new(key.clone()),
                });
                Ok(intrinsic(
                    JsIntrinsic::Set,
                    vec![object, key, binary(delta, current, number(1.0))],
                ))
            }
            _ => Err(JavaScriptLowerError::unsupported(
                "update",
                "update target is not lowered",
            )),
        }
    }

    fn compound_assignment(&mut self, assignment: &swc_ecma_ast::AssignExpr) -> R<Expression> {
        let op = match assignment.op {
            swc_ecma_ast::AssignOp::AddAssign => BinaryOp::Add,
            swc_ecma_ast::AssignOp::SubAssign => BinaryOp::Subtract,
            swc_ecma_ast::AssignOp::MulAssign => BinaryOp::Multiply,
            swc_ecma_ast::AssignOp::DivAssign => BinaryOp::Divide,
            swc_ecma_ast::AssignOp::ModAssign => BinaryOp::Remainder,
            _ => {
                return Err(JavaScriptLowerError::unsupported(
                    "compound assignment",
                    "compound assignment operator is not lowered",
                ));
            }
        };
        let swc_ecma_ast::AssignTarget::Simple(target) = &assignment.left else {
            return Err(JavaScriptLowerError::unsupported(
                "compound assignment",
                "pattern assignment is not lowered",
            ));
        };
        let right = self.expression(&assignment.right)?;
        let combine = |left: Expression, right: Expression| match assignment.op {
            swc_ecma_ast::AssignOp::AddAssign => js_add(left, right),
            _ => binary(op, left, right),
        };
        match target {
            swc_ecma_ast::SimpleAssignTarget::Ident(identifier) => {
                let local = identifier.id.sym.to_string();
                Ok(expr(ExpressionKind::Assign {
                    name: local.clone(),
                    value: Box::new(combine(name(&local), right)),
                }))
            }
            swc_ecma_ast::SimpleAssignTarget::Member(member) => {
                let object = self.expression(&member.obj)?;
                let key = match &member.prop {
                    swc_ecma_ast::MemberProp::Ident(name) => string(name.sym.as_ref()),
                    swc_ecma_ast::MemberProp::Computed(computed) => {
                        self.expression(&computed.expr)?
                    }
                    _ => {
                        return Err(JavaScriptLowerError::unsupported(
                            "private name",
                            "private members are not lowered",
                        ));
                    }
                };
                let current = expr(ExpressionKind::Index {
                    value: Box::new(object.clone()),
                    index: Box::new(key.clone()),
                });
                Ok(intrinsic(
                    JsIntrinsic::Set,
                    vec![object, key, combine(current, right)],
                ))
            }
            _ => Err(JavaScriptLowerError::unsupported(
                "compound assignment",
                "assignment target is not lowered",
            )),
        }
    }
}

fn js_add(left: Expression, right: Expression) -> Expression {
    intrinsic(JsIntrinsic::Concat, vec![left, right])
}

fn clone_assign_target(expression: &swc_ecma_ast::Expr) -> R<swc_ecma_ast::AssignTarget> {
    match expression {
        swc_ecma_ast::Expr::Ident(ident) => Ok(swc_ecma_ast::AssignTarget::Simple(
            swc_ecma_ast::SimpleAssignTarget::Ident(swc_ecma_ast::BindingIdent {
                id: ident.clone(),
                type_ann: None,
            }),
        )),
        swc_ecma_ast::Expr::Member(member) => Ok(swc_ecma_ast::AssignTarget::Simple(
            swc_ecma_ast::SimpleAssignTarget::Member(member.clone()),
        )),
        _ => Err(JavaScriptLowerError::unsupported(
            "assignment",
            "parenthesized assignment target is not lowered",
        )),
    }
}
