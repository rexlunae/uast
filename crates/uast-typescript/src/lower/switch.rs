use super::*;
use swc_ecma_ast::{Expr, Lit, Stmt};
use uast_semantic::{MatchArm, Pattern};

impl Context<'_> {
    pub(super) fn lower_switch(&mut self, statement: &Stmt, out: &mut Vec<Statement>) -> R<()> {
        let Stmt::Switch(switch) = statement else {
            unreachable!()
        };
        let Expr::Member(member) = &*switch.discriminant else {
            return Err(self.unsupported(
                switch.span,
                "switch",
                "switch on a value other than a discriminated union field is not lowered",
            ));
        };
        let (Expr::Ident(object), swc_ecma_ast::MemberProp::Ident(field)) =
            (&*member.obj, &member.prop)
        else {
            return Err(self.unsupported(
                switch.span,
                "switch",
                "switch on a value other than a discriminated union field is not lowered",
            ));
        };
        let variable = object.sym.to_string();
        let ty = self.lookup(&variable).ok_or_else(|| {
            self.unsupported(
                switch.span,
                "switch",
                "unknown discriminated union variable",
            )
        })?;
        let Some((enum_name, variants)) = self.enum_parts(ty) else {
            return Err(self.unsupported(
                switch.span,
                "switch",
                "switch discriminates only an Enum",
            ));
        };
        if self.discriminant(&enum_name) != Some(field.sym.as_ref()) {
            return Err(self.unsupported(
                switch.span,
                "switch",
                "switch is not on the union's discriminant",
            ));
        }
        let mut arms = Vec::new();
        let mut default_arm = None;
        for (index, case) in switch.cases.iter().enumerate() {
            if index + 1 < switch.cases.len() && !case_terminates(case) {
                return Err(self.unsupported(
                    case.span,
                    "switch case",
                    "this switch case falls through; fallthrough is not statically lowered",
                ));
            }
            let is_default = case.test.is_none();
            let pattern = match &case.test {
                Some(test) => {
                    let Expr::Lit(Lit::Str(tag)) = &**test else {
                        return Err(self.unsupported(
                            case.span,
                            "switch case",
                            "discriminated union cases must be string literals",
                        ));
                    };
                    let tag = tag.value.to_string_lossy().into_owned();
                    let fields = variants
                        .iter()
                        .find(|(variant, _)| *variant == tag)
                        .map(|(_, fields)| fields.clone())
                        .ok_or_else(|| {
                            self.unsupported(
                                case.span,
                                "switch case",
                                format!("unknown union variant {tag:?}"),
                            )
                        })?;
                    Pattern::Variant {
                        variant: tag,
                        bindings: fields
                            .iter()
                            .map(|(name, _)| (name.clone(), Pattern::Binding(name.clone())))
                            .collect(),
                    }
                }
                None => Pattern::Wildcard,
            };
            let mut body = Vec::new();
            self.push_scope();
            if let Pattern::Variant { variant, .. } = &pattern
                && let Some((_, fields)) = variants.iter().find(|(name, _)| name == variant)
            {
                self.denatured
                    .push(std::iter::once((variable.clone(), fields.clone())).collect());
                for (name, field_type) in fields {
                    self.declare(name, *field_type);
                }
            }
            let statements: Vec<Stmt> = case
                .cons
                .iter()
                .filter(|statement| !matches!(statement, Stmt::Break(_)))
                .cloned()
                .collect();
            let result = self.lower_statements(&statements, &mut body);
            if matches!(pattern, Pattern::Variant { .. }) {
                self.denatured.pop();
            }
            self.pop_scope();
            result?;
            let arm = MatchArm {
                pattern,
                guard: None,
                body,
            };
            if is_default {
                default_arm = Some(arm);
            } else {
                arms.push(arm);
            }
        }
        if let Some(arm) = default_arm {
            arms.push(arm);
        } else {
            arms.push(MatchArm {
                pattern: Pattern::Wildcard,
                guard: None,
                body: Vec::new(),
            });
        }
        out.push(Statement::Match {
            scrutinee: name(&variable),
            arms,
        });
        Ok(())
    }
}

fn case_terminates(case: &swc_ecma_ast::SwitchCase) -> bool {
    case.cons.last().is_some_and(|statement| {
        matches!(statement, Stmt::Return(_) | Stmt::Throw(_) | Stmt::Break(_))
    })
}
