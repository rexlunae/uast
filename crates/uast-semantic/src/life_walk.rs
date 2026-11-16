use crate::life::Life;
use crate::{Expression, Statement};

/// The walk [`Life::after`] makes of an owner's statements.
pub(crate) struct LifeWalk<'a> {
    pub(crate) moves: &'a dyn Fn(&Expression) -> bool,
    pub(crate) uses: &'a dyn Fn(&Expression) -> bool,
    pub(crate) named: &'a dyn Fn(&str) -> bool,
    pub(crate) jumps: bool,
}

impl LifeWalk<'_> {
    /// The moves and the other uses in `e`. What a move is made of is not
    /// looked into.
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
            let (mut moved, mut used) = (0, 0);
            for expression in crate::names::expressions(statement) {
                self.count(expression, &mut moved, &mut used);
            }
            match statement {
                Statement::Let { name, .. } | Statement::Assign { name, .. }
                    if (self.named)(name) =>
                {
                    used += 1
                }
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
            let (mut moved, mut used) = (0, 0);
            for expression in crate::names::expressions(statement) {
                self.count(expression, &mut moved, &mut used);
            }
            if moved > 0 {
                return Some(true);
            }
            match statement {
                Statement::Return { .. } => return None,
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    if self.surely(then_body)? & self.surely(else_body)? {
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
