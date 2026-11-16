//! The turns of a loop under way.

use crate::{Kept, Steps};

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
