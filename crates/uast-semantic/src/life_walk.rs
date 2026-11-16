use crate::life::Life;
use crate::{Expression, Statement};

/// The walk [`Life::after`] makes of an owner's statements.
pub(crate) struct LifeWalk<'a> {
    pub(crate) moves: &'a dyn Fn(&Expression) -> bool,
    pub(crate) uses: &'a dyn Fn(&Expression) -> bool,
    pub(crate) named: &'a dyn Fn(&str) -> bool,
    pub(crate) jumps: bool,
    /// Whether a condition holds exactly when the owner holds nothing
    /// (true) or exactly when it holds its value (false).
    pub(crate) absent: &'a dyn Fn(&Expression) -> Option<bool>,
    /// Whether a statement stores the owner where it is kept: a move out
    /// of it, of which the value stored is no other use.
    pub(crate) stores: &'a dyn Fn(&Statement) -> bool,
}

impl LifeWalk<'_> {
    /// The moves and the other uses in `e`. What a move is made of is not
    /// looked into.
    /// The moves and the other uses in `statement`'s own expressions.
    fn counts(&self, statement: &Statement) -> (usize, usize) {
        let (mut moved, mut used) = (0, 0);
        let stores = (self.stores)(statement);
        let kept = match statement {
            Statement::Store { value, .. } | Statement::Set { value, .. } if stores => Some(value),
            _ => None,
        };
        if stores {
            moved += 1;
        }
        for expression in crate::names::expressions(statement) {
            if kept.is_some_and(|kept| std::ptr::eq(kept, expression)) {
                continue;
            }
            self.count(expression, &mut moved, &mut used);
        }
        (moved, used)
    }

    fn count(&self, e: &Expression, moved: &mut usize, used: &mut usize) {
        if (self.moves)(e) {
            *moved += 1;
            return;
        }
        if (self.uses)(e) {
            *used += 1;
        }
        for child in crate::references::children(e) {
            self.count(child, moved, used);
        }
    }

    pub(crate) fn block(&self, body: &[Statement], mut life: Life, looping: bool) -> Option<Life> {
        for statement in body {
            if life == Life::Left {
                break;
            }
            // A `Let` of the owner's name here binds a new variable: the
            // rest of this block names that one, not the owner, so the
            // owner can neither be moved nor used in it. The value it is
            // bound to is computed first, and still names the owner.
            let shadows = matches!(statement, Statement::Let { name, .. } if (self.named)(name));
            let (moved, mut used) = self.counts(statement);
            match statement {
                Statement::Assign { name, .. } if (self.named)(name) => used += 1,
                Statement::Set { place, .. } if (self.named)(&place.root) => used += 1,
                _ => {}
            }
            if moved + used > 0 && life == Life::Moved {
                return None;
            }
            if moved > 1 || (moved == 1 && (used > 0 || looping || self.jumps)) {
                return None;
            }
            if moved == 1 {
                life = Life::Moved;
            }
            if shadows {
                break;
            }
            match statement {
                Statement::Return { .. } | Statement::Break { .. } | Statement::Continue { .. } => {
                    life = Life::Left
                }
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    let then = self.block(then_body, life, looping)?;
                    let otherwise = self.block(else_body, life, looping)?;
                    life = match (then, otherwise) {
                        (Life::Left, other) | (other, Life::Left) => other,
                        (Life::Held, Life::Held) => Life::Held,
                        _ => Life::Moved,
                    };
                }
                other => {
                    // A body that may run again, or not at all.
                    for inner in crate::names::bodies(other) {
                        self.block(inner, life, true)?;
                    }
                }
            }
        }
        Some(life)
    }
}

impl LifeWalk<'_> {
    /// Whether `body` moves the owner out on every path through it: yes,
    /// not before its end (`false`), or not on a path that returns (none).
    pub(crate) fn surely(&self, body: &[Statement]) -> Option<bool> {
        for statement in body {
            let (moved, _) = self.counts(statement);
            if moved > 0 {
                return Some(true);
            }
            match statement {
                Statement::Return { .. } => return None,
                // On the branch where the owner holds nothing, nothing is
                // left to move out.
                Statement::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    let absent = (self.absent)(condition);
                    let then = absent == Some(true) || self.surely(then_body)?;
                    let otherwise = absent == Some(false) || self.surely(else_body)?;
                    if then & otherwise {
                        return Some(true);
                    }
                }
                other => {
                    // A body that may not run moves nothing for sure, and
                    // must not return without having moved.
                    for inner in crate::names::bodies(other) {
                        self.surely(inner)?;
                    }
                }
            }
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ExpressionKind, Literal, Place};
    use uast_core::Span;

    fn bind(name: &str) -> Statement {
        Statement::Let {
            name: name.into(),
            value_type: None,
            value: Expression::new(
                ExpressionKind::Literal(Literal::Integer("0".into())),
                Span::EMPTY,
            ),
            span: Span::EMPTY,
        }
    }

    fn move_out(name: &str) -> Expression {
        Expression::new(
            ExpressionKind::Move {
                place: Place {
                    root: name.into(),
                    path: vec![],
                },
            },
            Span::EMPTY,
        )
    }

    /// A `Let` of the owner's name in a nested block binds another variable:
    /// what follows in that block names that one, so the owner itself is
    /// neither moved nor used there.
    #[test]
    fn a_shadowing_binding_in_a_nested_block_is_not_the_owner() {
        let named = "p";
        let walk = LifeWalk {
            moves: &|e| matches!(&e.kind, ExpressionKind::Move { place } if place.root == named),
            uses: &|e| matches!(&e.kind, ExpressionKind::Name(n) if n == named),
            named: &|n| n == named,
            jumps: false,
            absent: &|_| None,
            stores: &|_| false,
        };
        // The inner block redeclares `p`, then moves `p` and uses it: both
        // are the inner binding, so the outer owner is left held.
        let inner = vec![
            bind("p"),
            Statement::Evaluate {
                value: move_out("p"),
            },
            Statement::Print {
                values: vec![Expression::new(
                    ExpressionKind::Name("p".into()),
                    Span::EMPTY,
                )],
            },
        ];
        let body = vec![Statement::If {
            condition: Expression::new(
                ExpressionKind::Literal(Literal::Boolean(true)),
                Span::EMPTY,
            ),
            then_body: inner,
            else_body: vec![],
        }];
        assert_eq!(walk.block(&body, Life::Held, false), Some(Life::Held));
    }
}
