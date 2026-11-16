//! The turns of a loop under way.

use crate::{Kept, Scope, Steps};
use std::rc::Rc;

/// A loop under way, asked for the element of each turn
/// ([`Interpreter::turn`]): where its steps are while its body runs.
///
/// [`Interpreter::turn`]: crate::Interpreter::turn
pub enum Turns {
    /// With whoever loops, when no generator is running.
    Own(Steps),
    /// With the generator running, whose body may stop in the loop's.
    Kept(Kept),
}

impl Turns {
    /// Says that `scope` is the scope of the turn whose body runs now. A
    /// generator running the loop keeps it with the loop's steps until
    /// the next turn is asked for, so that what the turn's variables hold
    /// is counted while the generator is stopped in the body.
    pub fn keep(&self, scope: &Rc<Scope>) {
        if let Turns::Kept(kept) = self {
            kept.keep_turn(Some(scope.clone()));
        }
    }

    /// Says that the turn whose scope was [kept](Self::keep) is over.
    pub fn let_go(&self) {
        if let Turns::Kept(kept) = self {
            kept.keep_turn(None);
        }
    }
}
