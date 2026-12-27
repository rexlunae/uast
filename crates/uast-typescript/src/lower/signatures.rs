use super::*;
use swc_common::Spanned;
use swc_ecma_ast::{FnDecl, FunctionBody, Lit, Stmt};

impl Context<'_> {
    /// Records the signature and thrown type of a function so callers before
    /// its body can be lowered.
    pub(super) fn collect_function(&mut self, declaration: &FnDecl) -> R<()> {
        let raw = declaration.ident.sym.to_string();
        let name = if raw == "main" {
            self.renames.insert(raw, "__uast_main".into());
            "__uast_main".to_string()
        } else {
            raw
        };
        self.type_params = declaration
            .function
            .type_params
            .as_ref()
            .map(|params| {
                params
                    .params
                    .iter()
                    .map(|param| param.name.sym.to_string())
                    .collect()
            })
            .unwrap_or_default();
        let mut parameters = Vec::new();
        for param in &declaration.function.params {
            let swc_ecma_ast::Pat::Ident(identifier) = &param.pat else {
                return Err(self.unsupported(
                    param.span,
                    "parameter",
                    "destructured parameter is not statically lowered",
                ));
            };
            let annotation = identifier.type_ann.as_ref().ok_or_else(|| {
                self.unsupported(
                    identifier.id.span,
                    "unannotated parameter",
                    "parameter has no type annotation",
                )
            })?;
            parameters.push(self.resolve_type(&annotation.type_ann)?);
        }
        let mut return_type = match &declaration.function.return_type {
            Some(annotation) => self.resolve_type(&annotation.type_ann)?,
            None => ValueType::Unit,
        };
        if declaration.function.is_async
            && let Some(output) = self.future_output(return_type)
        {
            return_type = output;
        }
        let throws = self.scan_throws(declaration.function.body.as_ref())?;
        self.signatures
            .insert(name, (parameters, return_type, throws));
        self.type_params.clear();
        Ok(())
    }

    fn scan_throws(&self, body: Option<&FunctionBody>) -> R<Option<ValueType>> {
        let Some(body) = body else {
            return Ok(None);
        };
        let mut found = None;
        self.scan_throws_statements(&body.stmts, &mut found)?;
        Ok(found)
    }

    fn scan_throws_statements(&self, statements: &[Stmt], found: &mut Option<ValueType>) -> R<()> {
        for statement in statements {
            match statement {
                Stmt::Throw(throw) => {
                    let ty = self.throw_type(&throw.arg)?;
                    match found {
                        Some(existing) if *existing != ty => {
                            return Err(self.unsupported(
                                throw.span,
                                "exception type",
                                "throws of different static types are not lowered",
                            ));
                        }
                        Some(_) => {}
                        None => *found = Some(ty),
                    }
                }
                Stmt::If(branch) => {
                    self.scan_throws_statement(&branch.cons, found)?;
                    if let Some(alternative) = &branch.alt {
                        self.scan_throws_statement(alternative, found)?;
                    }
                }
                Stmt::Block(block) => self.scan_throws_statements(&block.stmts, found)?,
                Stmt::Try(_) => {}
                _ => {}
            }
        }
        Ok(())
    }

    fn scan_throws_statement(&self, statement: &Stmt, found: &mut Option<ValueType>) -> R<()> {
        self.scan_throws_statements(std::slice::from_ref(statement), found)
    }

    fn throw_type(&self, expression: &swc_ecma_ast::Expr) -> R<ValueType> {
        match expression {
            swc_ecma_ast::Expr::Lit(Lit::Str(_)) => Ok(ValueType::String),
            swc_ecma_ast::Expr::Lit(Lit::Num(_)) => Ok(ValueType::Float),
            swc_ecma_ast::Expr::Lit(Lit::Bool(_)) => Ok(ValueType::Boolean),
            swc_ecma_ast::Expr::Ident(ident) => self.lookup(ident.sym.as_ref()).ok_or_else(|| {
                self.unsupported(
                    ident.span,
                    "exception type",
                    "untyped thrown name is not statically lowered",
                )
            }),
            other => Err(self.unsupported(
                other.span(),
                "exception type",
                "thrown expression has no static type",
            )),
        }
    }
}
