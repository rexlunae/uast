use super::*;
use swc_ecma_ast::Pat;

impl Context<'_> {
    pub(super) fn lower_var(
        &mut self,
        variable: &swc_ecma_ast::VarDecl,
        out: &mut Vec<Statement>,
    ) -> R<()> {
        for declarator in &variable.decls {
            let Pat::Ident(identifier) = &declarator.name else {
                return Err(self.unsupported(
                    declarator.span,
                    "destructuring",
                    "destructuring declarations are not statically lowered",
                ));
            };
            let ty = match &identifier.type_ann {
                Some(annotation) => self.resolve_type(&annotation.type_ann)?,
                None => {
                    let init = declarator.init.as_ref().ok_or_else(|| {
                        self.unsupported(
                            declarator.span,
                            "unannotated variable",
                            "variable has neither a type nor an initializer",
                        )
                    })?;
                    self.infer_expression_type(init)?.ok_or_else(|| {
                        self.unsupported(
                            declarator.span,
                            "type inference",
                            "initializer type is not known locally",
                        )
                    })?
                }
            };
            let init = declarator.init.as_ref().ok_or_else(|| {
                self.unsupported(
                    declarator.span,
                    "uninitialized variable",
                    "variable has no initializer",
                )
            })?;
            let value = self.lower_expression(init, Some(ty))?;
            self.declare(identifier.id.sym.as_ref(), ty);
            out.push(Statement::Let {
                name: identifier.id.sym.to_string(),
                value_type: Some(ty),
                value,
                span: Span::EMPTY,
            });
        }
        Ok(())
    }
}
