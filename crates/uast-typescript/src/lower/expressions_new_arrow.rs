use super::*;
use swc_ecma_ast::{ArrowExpr, ArrowFunctionBody, Expr, Pat, TsType};
use uast_semantic::TypeDefinition;

impl Context<'_> {
    pub(super) fn lower_new(&mut self, new_expr: &swc_ecma_ast::NewExpr) -> R<Expression> {
        let Expr::Ident(ident) = &*new_expr.callee else {
            return Err(self.unsupported(
                new_expr.span,
                "new expression",
                "new on an expression is not statically lowered",
            ));
        };
        let name = ident.sym.to_string();
        let arguments: Vec<TsType> = new_expr
            .type_args
            .as_ref()
            .map(|params| params.params.iter().map(|ty| (**ty).clone()).collect())
            .unwrap_or_default();
        match name.as_str() {
            "Map" if arguments.len() == 2 => {
                let key = self.resolve_type(&arguments[0])?;
                let value = self.resolve_type(&arguments[1])?;
                let value_type = self.mapping_type(key, value);
                Ok(expr(ExpressionKind::TypedMap {
                    value_type,
                    entries: Vec::new(),
                }))
            }
            "Set" if arguments.len() == 1 => {
                let element = self.resolve_type(&arguments[0])?;
                let value_type = self.set_type(element);
                Ok(expr(ExpressionKind::SetLiteral {
                    value_type,
                    elements: Vec::new(),
                }))
            }
            _ => Err(self.unsupported(
                new_expr.span,
                "new expression",
                "this constructor is not statically lowered",
            )),
        }
    }

    pub(super) fn lower_arrow(
        &mut self,
        arrow: &ArrowExpr,
        expected: Option<ValueType>,
    ) -> R<Expression> {
        if arrow.type_params.is_some() {
            return Err(self.unsupported(
                arrow.span,
                "generic arrow function",
                "generic arrow functions are not statically lowered",
            ));
        }
        let mut parameters = Vec::new();
        for parameter in &arrow.params {
            let Pat::Ident(identifier) = parameter else {
                return Err(self.unsupported(
                    arrow.span,
                    "arrow parameter",
                    "destructured arrow parameter is not statically lowered",
                ));
            };
            let annotation = identifier.type_ann.as_ref().ok_or_else(|| {
                self.unsupported(
                    arrow.span,
                    "unannotated parameter",
                    "arrow parameter has no type annotation",
                )
            })?;
            let ty = self.resolve_type(&annotation.type_ann)?;
            parameters.push(Parameter::new(identifier.id.sym.as_ref(), ty, Span::EMPTY));
        }
        let return_type = match &arrow.return_type {
            Some(annotation) => self.resolve_type(&annotation.type_ann)?,
            None => match &*arrow.body {
                ArrowFunctionBody::Expr(expression) => self
                    .infer_expression_type(expression)?
                    .unwrap_or(ValueType::Unit),
                ArrowFunctionBody::FunctionBody(_) => ValueType::Unit,
            },
        };
        let parameter_types: Vec<ValueType> = parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect();
        let value_type = match expected {
            Some(ty @ ValueType::Aggregate(id))
                if matches!(
                    self.types.get(id.0 as usize),
                    Some(TypeDefinition::Function { .. })
                ) =>
            {
                ty
            }
            _ => self.function_type(parameter_types, return_type),
        };
        let program_name = self.fresh("closure");
        self.push_scope();
        for parameter in &parameters {
            self.declare(&parameter.name, parameter.value_type);
        }
        let previous_return = self.current_return;
        self.current_return = return_type;
        let body = match &*arrow.body {
            ArrowFunctionBody::Expr(expression) => vec![Statement::Return {
                value: self.lower_expression(expression, Some(return_type))?,
            }],
            ArrowFunctionBody::FunctionBody(function_body) => {
                let mut body = Vec::new();
                self.lower_statements(&function_body.stmts, &mut body)?;
                body
            }
        };
        self.current_return = previous_return;
        self.pop_scope();
        self.functions.push(Function {
            name: program_name.clone(),
            parameters,
            return_type,
            body,
            span: Span::EMPTY,
        });
        Ok(expr(ExpressionKind::Closure {
            function: program_name,
            value_type,
            captures: Vec::new(),
        }))
    }
}
