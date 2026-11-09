use crate::{ExpressionKind, Literal, Statement};
use std::collections::HashSet;

/// Whether control can run off the end of a body (plan step L5a): along fall-through,
/// conditionals, loops and their `Break`s, and `Goto`s to the labels they name.
///
/// A label is reachable when control falls into it or a reachable `Goto` names it, so
/// the walk repeats until the set of reachable labels stops growing. A loop is
/// entered when control reaches it or a reachable label inside it; it ends when its
/// condition can be false (any condition but the literal `true`) or a reachable
/// `Break` leaves it.
pub(crate) struct FallThrough {
    labels: HashSet<String>,
    /// Whether the walk found a label it had not known was reachable.
    grew: bool,
    /// The enclosing loops: each one's label, and whether a reachable `Break` leaves
    /// it.
    loops: Vec<(Option<String>, bool)>,
}

/// Whether `label` stands somewhere in `body`.
fn holds(body: &[Statement], label: &str) -> bool {
    body.iter().any(|statement| match statement {
        Statement::Label { name } => name == label,
        Statement::If {
            then_body,
            else_body,
            ..
        } => holds(then_body, label) || holds(else_body, label),
        Statement::While { body, .. } => holds(body, label),
        _ => false,
    })
}

impl FallThrough {
    /// Whether control entering `body` at its start can leave its end.
    pub(crate) fn falls_off(body: &[Statement]) -> bool {
        let mut walk = Self {
            labels: HashSet::new(),
            grew: true,
            loops: Vec::new(),
        };
        let mut live = true;
        while walk.grew {
            walk.grew = false;
            live = walk.statements(body, true);
        }
        live
    }

    fn reach(&mut self, label: &str) {
        if self.labels.insert(label.to_string()) {
            self.grew = true;
        }
    }

    /// Whether control leaves the end of `body`, entered at its start when `live`.
    fn statements(&mut self, body: &[Statement], mut live: bool) -> bool {
        for statement in body {
            match statement {
                Statement::Label { name } => live |= self.labels.contains(name),
                Statement::Goto { label } => {
                    if live {
                        self.reach(label);
                    }
                    live = false;
                }
                Statement::Return { .. } => live = false,
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    let then_live = self.statements(then_body, live);
                    let else_live = self.statements(else_body, live);
                    live = then_live || else_live;
                }
                Statement::While {
                    condition,
                    body,
                    label,
                } => {
                    let entered = live || self.labels.iter().any(|l| holds(body, l));
                    self.loops.push((label.clone(), false));
                    self.statements(body, live);
                    let (_, broken) = self.loops.pop().expect("pushed");
                    let forever = condition.kind == ExpressionKind::Literal(Literal::Boolean(true));
                    live = (entered && !forever) || broken;
                }
                Statement::Break { label } => {
                    if live {
                        let target = match label {
                            None => self.loops.last_mut(),
                            Some(name) => self
                                .loops
                                .iter_mut()
                                .rev()
                                .find(|(l, _)| l.as_ref() == Some(name)),
                        };
                        if let Some((_, broken)) = target {
                            *broken = true;
                        }
                    }
                    live = false;
                }
                Statement::Continue { .. } => live = false,
                Statement::Let { .. }
                | Statement::Assign { .. }
                | Statement::Print { .. }
                | Statement::Assert { .. }
                | Statement::Evaluate { .. }
                | Statement::Store { .. } => {}
            }
        }
        live
    }
}
