//! What making finalizers of a program's destructors changed of it.
use crate::{MemberRole, Program, Statement};

/// What making finalizers of destructors changed of a program, to put back.
#[derive(Default)]
pub(crate) struct Promoted {
    /// The bodies replaced, each with the function it was of, in the
    /// order they were replaced.
    pub(crate) bodies: Vec<(usize, Vec<Statement>)>,
    /// The members made finalizers.
    pub(crate) members: Vec<usize>,
}

impl Promoted {
    /// Puts `program` back as it was.
    pub(crate) fn undo(self, program: &mut Program) {
        for (at, body) in self.bodies.into_iter().rev() {
            program.functions[at].body = body;
        }
        for at in self.members {
            program.members[at].role = MemberRole::Destructor;
        }
    }
}
