//! A loop's steps, kept by the generator whose body is in the loop.

use crate::{Generator, Scope, Steps};
use std::rc::{Rc, Weak};

/// The steps of a loop that the generator running the loop keeps: off its
/// body's stack, where the collector cannot look, so that what the steps
/// hold is counted while the generator is stopped in the loop's body.
/// The scope of the turn the body is in is kept with them, and with it
/// the loop's variable.
///
/// Whoever loops holds this and nothing of the steps themselves. Letting
/// go of it ends the loop: the generator lets go of the steps, and of
/// those of any loop begun inside it.
pub struct Kept {
    /// The generator keeping the steps. Not a hold on it: this is on the
    /// generator's own stack, and would keep it for ever.
    generator: Weak<Generator>,
    /// How many loops the generator's body was in when this one began.
    depth: usize,
}

impl Kept {
    /// Has `generator` keep `steps` for a loop its body begins.
    pub(crate) fn new(generator: &Rc<Generator>, steps: Steps) -> Self {
        Self {
            generator: Rc::downgrade(generator),
            depth: generator.begin_loop(steps),
        }
    }

    /// The steps, taken from the generator while they are asked for the
    /// next element: asking may run code that loops itself. `None` when
    /// the generator is gone or the steps are taken already.
    pub(crate) fn take(&self) -> Option<Steps> {
        self.generator.upgrade()?.lend_loop(self.depth)
    }

    /// Hands the steps back to the generator.
    pub(crate) fn give_back(&self, steps: Steps) {
        if let Some(generator) = self.generator.upgrade() {
            generator.return_loop(self.depth, steps);
        }
    }

    /// Has the generator keep `scope`, the scope of the turn whose body
    /// runs now, or let go of the one it kept when the turn is over.
    pub(crate) fn keep_turn(&self, scope: Option<Rc<Scope>>) {
        if let Some(generator) = self.generator.upgrade() {
            generator.keep_turn(self.depth, scope);
        }
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        // A generator being dropped unwinds its body, and lets go of the
        // steps itself.
        if let Some(generator) = self.generator.upgrade() {
            generator.end_loop(self.depth);
        }
    }
}
