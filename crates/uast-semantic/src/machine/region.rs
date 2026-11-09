use super::{BlockId, Destination};
use serde::{Deserialize, Serialize};

/// One piece of a structured function body (plan step L4). Each block of the function
/// appears as one [`Block`](Region::Block), so the regions say in what shape the
/// blocks run, not what they compute: expressions come later (L5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Region {
    /// The block's instructions, its terminator aside: a block's jump or return is
    /// the region that follows it.
    Block(BlockId),
    /// The conditional transfer that ends `block`: `taken` runs when its guard holds
    /// and it branches, `not_taken` when it falls through. Control continues after the
    /// `If` when an arm ends without leaving.
    If {
        block: BlockId,
        taken: Vec<Region>,
        not_taken: Vec<Region>,
    },
    /// Runs `body` again and again, until a [`Break`](Region::Break) leaves it or a
    /// region leaves the function. The header's own test, if any, is an `If` inside.
    Loop { header: BlockId, body: Vec<Region> },
    /// Leaves the loop with this header.
    Break(BlockId),
    /// Starts the loop with this header again.
    Continue(BlockId),
    /// Jumps to a block placed elsewhere, where no structured statement fits: one of
    /// [`Structure::labels`](super::Structure::labels).
    Goto(BlockId),
    /// Control stops after `block`: it halts or traps, or it is the program's last
    /// and runs off its end. Nothing after it runs.
    Halt(BlockId),
    /// Control leaves the function from `block`: a return, a jump to another function
    /// or outside the program, or an unresolved jump.
    Leave {
        block: BlockId,
        destination: Destination,
    },
}
