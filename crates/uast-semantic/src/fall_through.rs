use crate::{ExpressionKind, Literal, Statement};
use std::collections::HashSet;

/// Whether control can run off the end of a body (plan step L5a): along fall-through,
/// conditionals, loops and their `Break`s, and `Goto`s to the labels they name.
///
/// A label is reachable when control falls into it or a reachable `Goto` names it, so
/// the walk repeats until the set of reachable labels stops growing. A loop is
/// entered when control reaches it or a reachable label inside it; it ends when its
/// condition can be false (any condition but the literal `true`) and control reaches
/// the condition, by reaching the loop, running off the end of its body or a
/// reachable `Continue`, or when a reachable `Break` leaves it. A jump into the body
/// skips the condition until the body ends.
pub(crate) struct FallThrough<'a> {
    labels: HashSet<String>,
    /// Whether the walk found a label it had not known was reachable.
    grew: bool,
    /// The enclosing loops: each one's label, and whether a reachable `Break` leaves
    /// it and a reachable `Continue` restarts it.
    loops: Vec<(Option<String>, bool, bool)>,
    /// Addresses of `Statement::Match` nodes proven exhaustive by the checker.
    exhaustive_matches: &'a HashSet<usize>,
}

impl<'a> FallThrough<'a> {
    /// Whether control entering `body` at its start can leave its end.
    pub(crate) fn falls_off(body: &[Statement], exhaustive_matches: &'a HashSet<usize>) -> bool {
        let mut walk = Self {
            labels: HashSet::new(),
            grew: true,
            loops: Vec::new(),
            exhaustive_matches,
        };
        let mut live = true;
        while walk.grew {
            walk.grew = false;
            live = walk.statements(body, true);
        }
        live
    }

    /// The loop a `Break` or `Continue` with `label` acts on.
    fn target(&mut self, label: &Option<String>) -> Option<&mut (Option<String>, bool, bool)> {
        match label {
            None => self.loops.last_mut(),
            Some(name) => self
                .loops
                .iter_mut()
                .rev()
                .find(|(l, _, _)| l.as_ref() == Some(name)),
        }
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
                    self.loops.push((label.clone(), false, false));
                    let ends = self.statements(body, live);
                    let (_, broken, continued) = self.loops.pop().expect("pushed");
                    let forever = condition.kind == ExpressionKind::Literal(Literal::Boolean(true));
                    let tested = live || ends || continued;
                    live = (tested && !forever) || broken;
                }
                Statement::Break { label } => {
                    if live && let Some((_, broken, _)) = self.target(label) {
                        *broken = true;
                    }
                    live = false;
                }
                Statement::Continue { label } => {
                    if live && let Some((_, _, continued)) = self.target(label) {
                        *continued = true;
                    }
                    live = false;
                }
                Statement::Let { .. }
                | Statement::Assign { .. }
                | Statement::Print { .. }
                | Statement::Assert { .. }
                | Statement::Evaluate { .. }
                | Statement::Store { .. }
                | Statement::VolatileStore { .. }
                | Statement::Fence { .. }
                | Statement::Set { .. }
                | Statement::Push { .. }
                | Statement::Remove { .. }
                | Statement::MapInsert { .. }
                | Statement::SetInsert { .. }
                | Statement::ContainerRemove { .. }
                | Statement::Spread { .. }
                | Statement::Unbind { .. } => {}
                Statement::Raise { .. } | Statement::TypedRaise { .. } => live = false,
                Statement::Defer { body } => {
                    self.statements(body, live);
                }
                Statement::Match { arms, .. } => {
                    let known_exhaustive = self
                        .exhaustive_matches
                        .contains(&(statement as *const Statement as usize));
                    if known_exhaustive || !arms.is_empty() {
                        let exhaustive = known_exhaustive
                            || {
                                let irrefutable = |p: &crate::Pattern| {
                                    matches!(
                                        p,
                                        crate::Pattern::Wildcard | crate::Pattern::Binding(_)
                                    )
                                };
                                let has_catch_all = arms
                                    .iter()
                                    .any(|arm| arm.guard.is_none() && irrefutable(&arm.pattern));
                                let has_some_and_none = arms.iter().any(|arm| {
                                arm.guard.is_none()
                                    && matches!(&arm.pattern, crate::Pattern::Some(inner) if irrefutable(inner))
                            }) && arms.iter().any(|arm| {
                                arm.guard.is_none() && matches!(arm.pattern, crate::Pattern::None)
                            });
                                let has_bool_both = arms.iter().any(|arm| {
                                    arm.guard.is_none()
                                        && matches!(
                                            arm.pattern,
                                            crate::Pattern::Literal(Literal::Boolean(true))
                                        )
                                }) && arms.iter().any(|arm| {
                                    arm.guard.is_none()
                                        && matches!(
                                            arm.pattern,
                                            crate::Pattern::Literal(Literal::Boolean(false))
                                        )
                                });
                                has_catch_all || has_some_and_none || has_bool_both
                            };
                        let mut any_live = live && !exhaustive;
                        for arm in arms {
                            any_live |= self.statements(&arm.body, live);
                        }
                        live = any_live;
                    }
                }
                Statement::TypedTry {
                    body,
                    handlers,
                    finally_body,
                } => {
                    let mut any = self.statements(body, live);
                    for h in handlers {
                        any |= self.statements(&h.body, live);
                    }
                    let finally_live = self.statements(finally_body, live);
                    live = finally_live && any;
                }
                Statement::Select { arms, default_body } => {
                    let mut any = false;
                    for arm in arms {
                        any |= self.statements(&arm.body, live);
                    }
                    if let Some(default) = default_body {
                        any |= self.statements(default, live);
                    } else if arms.is_empty() {
                        any = live;
                    }
                    live = any;
                }
                // Dynamic control flow: assume the end may be reached when
                // the start is.
                Statement::ForEach { body, label, .. } => {
                    self.loops.push((label.clone(), false, false));
                    self.statements(body, live);
                    self.loops.pop();
                }
                Statement::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    let mut any = self.statements(body, live);
                    for h in handlers {
                        any |= self.statements(&h.body, live);
                    }
                    any |= self.statements(else_body, live);
                    live = self.statements(finally_body, live) && (any || live);
                }
            }
        }
        live
    }
}
