//! What making finalizers of a program's destructors changed of it.
use crate::{MemberRole, Program, Statement};
use std::collections::BTreeMap;

/// What making finalizers of destructors changed of a program, to put back.
#[derive(Default)]
pub(crate) struct Promoted {
    /// The body each function changed had before the first change of
    /// it, by where the function is among the program's.
    pub(crate) bodies: BTreeMap<usize, Vec<Statement>>,
    /// The members made finalizers.
    pub(crate) members: Vec<usize>,
}

impl Promoted {
    /// Puts `program` back as it was.
    pub(crate) fn undo(self, program: &mut Program) {
        for (at, body) in self.bodies {
            program.functions[at].body = body;
        }
        for at in self.members {
            program.members[at].role = MemberRole::Destructor;
        }
    }

    /// Adds what a later change, `after`, changed: a function changed
    /// before keeps the body it had first, and the one `after` took out
    /// is dropped.
    pub(crate) fn then(&mut self, after: Promoted) {
        for (at, body) in after.bodies {
            self.bodies.entry(at).or_insert(body);
        }
        self.members.extend(after.members);
    }
}
