use crate::names::{bodies, expressions, reads};
use crate::{ExpressionKind, Literal, Statement};
use std::collections::{BTreeSet, HashMap};

type Live = BTreeSet<String>;

/// The variables live before and after each statement of one body (plan step L5c): those
/// some path from there reads before writing them. A path runs on through
/// conditionals, loops, their `Break`s and `Continue`s, and `Goto`s to the labels
/// they name, so the walk repeats until what is live at each label and each loop's
/// condition stops growing.
///
/// Statements are known by address, so the body must not move or change while the
/// liveness is in use. Names are taken to be one variable each wherever they are
/// bound, so a body that binds one name twice must not be asked.
pub(crate) struct Liveness {
    before: HashMap<*const Statement, Live>,
    after: HashMap<*const Statement, Live>,
    /// What is live at each label, and at each loop's condition.
    labels: HashMap<String, Live>,
    conditions: HashMap<*const Statement, Live>,
    /// The enclosing loops: each one's label and address, and what is live after it.
    loops: Vec<(Option<String>, *const Statement, Live)>,
    grew: bool,
}

impl Liveness {
    pub(crate) fn of(body: &[Statement]) -> Self {
        let mut walk = Self {
            before: HashMap::new(),
            after: HashMap::new(),
            labels: HashMap::new(),
            conditions: HashMap::new(),
            loops: Vec::new(),
            grew: true,
        };
        while walk.grew {
            walk.grew = false;
            walk.statements(body, Live::new());
        }
        walk
    }

    /// What is live after `statement`.
    pub(crate) fn after(&self, statement: &Statement) -> &Live {
        &self.after[&(statement as *const _)]
    }

    /// What is live on entry to `body`, which goes on where `after` is live.
    pub(crate) fn entry<'a>(&'a self, body: &[Statement], after: &'a Live) -> &'a Live {
        match body.first() {
            Some(first) => &self.before[&(first as *const _)],
            None => after,
        }
    }

    fn grow(set: &mut Live, more: &Live) -> bool {
        let before = set.len();
        set.extend(more.iter().cloned());
        set.len() != before
    }

    /// The loop a `Break` or `Continue` with `label` acts on.
    fn target(&self, label: &Option<String>) -> Option<&(Option<String>, *const Statement, Live)> {
        match label {
            None => self.loops.last(),
            Some(name) => self
                .loops
                .iter()
                .rev()
                .find(|(l, _, _)| l.as_ref() == Some(name)),
        }
    }

    /// What is live on entry to `body`, when `live` is live after it.
    fn statements(&mut self, body: &[Statement], mut live: Live) -> Live {
        for statement in body.iter().rev() {
            self.after.insert(statement, live.clone());
            live = self.statement(statement, live);
            self.before.insert(statement, live.clone());
        }
        live
    }

    fn statement(&mut self, statement: &Statement, mut live: Live) -> Live {
        match statement {
            Statement::Let { name, value, .. } | Statement::Assign { name, value, .. } => {
                live.remove(name);
                reads(value, &mut live);
                live
            }
            Statement::Return { value } => {
                let mut live = Live::new();
                reads(value, &mut live);
                live
            }
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                let mut entry = self.statements(then_body, live.clone());
                entry.extend(self.statements(else_body, live));
                reads(condition, &mut entry);
                entry
            }
            Statement::While {
                condition, label, ..
            } => {
                let key = statement as *const Statement;
                let tested = self.conditions.get(&key).cloned().unwrap_or_default();
                self.loops.push((label.clone(), key, live.clone()));
                let body = &bodies(statement)[0];
                let mut entry = self.statements(body, tested);
                self.loops.pop();
                reads(condition, &mut entry);
                if condition.kind != ExpressionKind::Literal(Literal::Boolean(true)) {
                    entry.extend(live);
                }
                let known = self.conditions.entry(key).or_default();
                if Self::grow(known, &entry) {
                    self.grew = true;
                }
                entry
            }
            Statement::Break { label } => self
                .target(label)
                .map(|(_, _, after)| after.clone())
                .unwrap_or_default(),
            Statement::Continue { label } => self
                .target(label)
                .and_then(|(_, key, _)| self.conditions.get(key).cloned())
                .unwrap_or_default(),
            Statement::Goto { label } => self.labels.get(label).cloned().unwrap_or_default(),
            Statement::Label { name } => {
                let known = self.labels.entry(name.clone()).or_default();
                if Self::grow(known, &live) {
                    self.grew = true;
                }
                live
            }
            Statement::Set { place, .. } => {
                // A write to part of a variable leaves the rest of it as it was.
                live.insert(place.root.clone());
                for expression in expressions(statement) {
                    reads(expression, &mut live);
                }
                live
            }
            Statement::Print { .. }
            | Statement::Assert { .. }
            | Statement::Evaluate { .. }
            | Statement::Store { .. }
            | Statement::VolatileStore { .. }
            | Statement::Fence { .. }
            | Statement::Push { .. }
            | Statement::Remove { .. }
            | Statement::MapInsert { .. }
            | Statement::SetInsert { .. }
            | Statement::ContainerRemove { .. }
            | Statement::Spread { .. }
            | Statement::Unbind { .. }
            | Statement::Raise { .. }
            | Statement::TypedRaise { .. } => {
                for expression in expressions(statement) {
                    reads(expression, &mut live);
                }
                live
            }
            // Compound / dynamic statements: every name the statement and its bodies
            // mention is taken to be live before it.
            Statement::ForEach { .. }
            | Statement::Try { .. }
            | Statement::TypedTry { .. }
            | Statement::Match { .. }
            | Statement::Defer { .. }
            | Statement::Select { .. } => {
                let mut all = live;
                crate::names::each_statement(std::slice::from_ref(statement), &mut |s| {
                    for e in expressions(s) {
                        reads(e, &mut all);
                    }
                });
                all
            }
        }
    }
}
