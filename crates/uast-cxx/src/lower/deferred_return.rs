use super::{Cleanup, OrderSide};

/// A `return` whose enclosing temporaries' destruction waits until the
/// assignment's operand order is known.
#[derive(Debug)]
pub(crate) struct DeferredReturn {
    /// The pending temporaries, in the order they were made.
    pub(crate) pending: Vec<Cleanup>,
    /// The assignment frames being lowered, innermost last, each with
    /// which operand it was in when the return was lowered.
    pub(crate) frames: Vec<(usize, OrderSide)>,
}
