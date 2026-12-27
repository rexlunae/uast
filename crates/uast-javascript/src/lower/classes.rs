use super::*;
use uast_semantic::{Expression, ExpressionKind, Function, Parameter, ParameterKind, ValueType};

impl Lowering {
    /// The value bound to a function declaration's name: a class when
    /// prototype methods were assigned to it, otherwise its closure.
    pub(super) fn function_binding(
        &mut self,
        local: &str,
        function: &swc_ecma_ast::Function,
    ) -> R<Expression> {
        if let Some(methods) = self.prototypes.get(local).cloned() {
            let constructor = self.method_function(&format!("{local}_ctor"), function)?;
            let mut entries = vec![(
                string("constructor"),
                expr(ExpressionKind::Function { name: constructor }),
            )];
            for (method_name, program_fn) in methods {
                entries.push((
                    string(&method_name),
                    expr(ExpressionKind::Function { name: program_fn }),
                ));
            }
            return Ok(expr(ExpressionKind::Class {
                name: local.to_string(),
                bases: vec![],
                members: Box::new(expr(ExpressionKind::Map { entries })),
                constructor: "constructor".to_string(),
            }));
        }
        let program_fn = self.function_lower(local, function)?;
        Ok(expr(ExpressionKind::Function { name: program_fn }))
    }

    /// Lowers one function declaration's body into a program function and
    /// returns its program name.
    pub(super) fn function_lower(
        &mut self,
        label: &str,
        function: &swc_ecma_ast::Function,
    ) -> R<String> {
        let program_name = self.fresh(&format!("fn_{label}"));
        let parameters = self.parameters(&function.params)?;
        self.this_stack.push(None);
        let body = match &function.body {
            Some(body) => self.lower_block(&body.stmts, false)?,
            None => vec![],
        };
        self.this_stack.pop();
        self.functions.push(Function {
            name: program_name.clone(),
            parameters,
            return_type: ValueType::Dynamic,
            body,
            span: Span::EMPTY,
        });
        Ok(program_name)
    }

    /// Lowers a method body with `this` bound to the receiver parameter the
    /// evaluator prepends when it calls a class member.
    pub(super) fn method_function(
        &mut self,
        label: &str,
        function: &swc_ecma_ast::Function,
    ) -> R<String> {
        let program_name = self.fresh(&format!("method_{label}"));
        let mut parameters = vec![Parameter::new("__this", ValueType::Dynamic, Span::EMPTY)];
        parameters.extend(self.parameters(&function.params)?);
        self.this_stack.push(Some("__this".to_string()));
        let body = match &function.body {
            Some(body) => self.lower_block(&body.stmts, false)?,
            None => vec![],
        };
        self.this_stack.pop();
        self.functions.push(Function {
            name: program_name.clone(),
            parameters,
            return_type: ValueType::Dynamic,
            body,
            span: Span::EMPTY,
        });
        Ok(program_name)
    }

    pub(super) fn parameters(&mut self, params: &[swc_ecma_ast::Param]) -> R<Vec<Parameter>> {
        let mut out = Vec::new();
        for parameter in params {
            self.parameter(&parameter.pat, &mut out)?;
        }
        Ok(out)
    }

    pub(super) fn parameter(&mut self, pat: &swc_ecma_ast::Pat, out: &mut Vec<Parameter>) -> R<()> {
        match pat {
            swc_ecma_ast::Pat::Ident(identifier) => {
                out.push(Parameter::new(
                    identifier.id.sym.as_ref(),
                    ValueType::Dynamic,
                    Span::EMPTY,
                ));
            }
            swc_ecma_ast::Pat::Assign(assigned) => {
                let default = self.expression(&assigned.right)?;
                let swc_ecma_ast::Pat::Ident(identifier) = &*assigned.left else {
                    return Err(JavaScriptLowerError::unsupported(
                        "parameter",
                        "destructured default parameter is not lowered",
                    ));
                };
                let mut parameter =
                    Parameter::new(identifier.id.sym.as_ref(), ValueType::Dynamic, Span::EMPTY);
                parameter.default = Some(default);
                out.push(parameter);
            }
            swc_ecma_ast::Pat::Rest(_) => {
                let mut parameter = Parameter::new("__rest", ValueType::Dynamic, Span::EMPTY);
                parameter.kind = ParameterKind::Rest;
                out.push(parameter);
            }
            _ => {
                return Err(JavaScriptLowerError::unsupported(
                    "parameter",
                    "destructuring parameter is not lowered",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn lower_class(
        &mut self,
        class: &swc_ecma_ast::Class,
        class_name: &str,
    ) -> R<Expression> {
        let mut constructor_name = None;
        let mut methods: Vec<(String, String)> = Vec::new();
        for member in &class.body {
            match member {
                swc_ecma_ast::ClassMember::Constructor(constructor) => {
                    let function = function_from_constructor(constructor);
                    constructor_name =
                        Some(self.method_function(&format!("{class_name}_ctor"), &function)?);
                }
                swc_ecma_ast::ClassMember::Method(method) if !method.is_static => {
                    if method.kind != swc_ecma_ast::MethodKind::Method {
                        continue;
                    }
                    let method_name = match &method.key {
                        swc_ecma_ast::PropName::Ident(ident) => ident.sym.to_string(),
                        swc_ecma_ast::PropName::Str(text) => {
                            text.value.to_string_lossy().into_owned()
                        }
                        _ => continue,
                    };
                    let program_fn = self.method_function(
                        &format!("{class_name}_{method_name}"),
                        &method.function,
                    )?;
                    methods.push((method_name, program_fn));
                }
                _ => {}
            }
        }
        let constructor_name = match constructor_name {
            Some(name) => name,
            None => {
                let parameters = vec![Parameter::new("__this", ValueType::Dynamic, Span::EMPTY)];
                let name = self.fresh(&format!("{class_name}_ctor"));
                self.functions.push(Function {
                    name: name.clone(),
                    parameters,
                    return_type: ValueType::Dynamic,
                    body: vec![],
                    span: Span::EMPTY,
                });
                name
            }
        };
        let mut entries = vec![(
            string("constructor"),
            expr(ExpressionKind::Function {
                name: constructor_name,
            }),
        )];
        for (method_name, program_fn) in methods {
            entries.push((
                string(&method_name),
                expr(ExpressionKind::Function { name: program_fn }),
            ));
        }
        let bases = match &class.super_class {
            Some(base) => vec![self.expression(base)?],
            None => vec![],
        };
        Ok(expr(ExpressionKind::Class {
            name: class_name.to_string(),
            bases,
            members: Box::new(expr(ExpressionKind::Map { entries })),
            constructor: "constructor".to_string(),
        }))
    }
}

/// The `Function` a prototype assignment's right-hand side gives, when it is
/// a function expression or arrow function.
pub(super) fn method_function(expression: &swc_ecma_ast::Expr) -> Option<swc_ecma_ast::Function> {
    match expression {
        swc_ecma_ast::Expr::Fn(function) => Some((*function.function).clone()),
        swc_ecma_ast::Expr::Arrow(arrow) => Some(function_from_arrow(arrow)),
        _ => None,
    }
}

fn function_from_arrow(arrow: &swc_ecma_ast::ArrowExpr) -> swc_ecma_ast::Function {
    let body = match &*arrow.body {
        swc_ecma_ast::ArrowFunctionBody::FunctionBody(body) => body.clone(),
        swc_ecma_ast::ArrowFunctionBody::Expr(expression) => swc_ecma_ast::FunctionBody {
            span: arrow.span,
            stmts: vec![swc_ecma_ast::Stmt::Return(swc_ecma_ast::ReturnStmt {
                span: arrow.span,
                arg: Some(expression.clone()),
            })],
        },
    };
    swc_ecma_ast::Function {
        params: arrow
            .params
            .iter()
            .cloned()
            .map(swc_ecma_ast::Param::from)
            .collect(),
        body: Some(body),
        is_generator: arrow.is_generator,
        is_async: arrow.is_async,
        ..swc_ecma_ast::Function::default()
    }
}

fn function_from_constructor(constructor: &swc_ecma_ast::Constructor) -> swc_ecma_ast::Function {
    let params = constructor
        .params
        .iter()
        .filter_map(|parameter| match parameter {
            swc_ecma_ast::ParamOrTsParamProp::Param(param) => Some(param.clone()),
            _ => None,
        })
        .collect();
    swc_ecma_ast::Function {
        params,
        body: constructor.body.clone(),
        ..swc_ecma_ast::Function::default()
    }
}
