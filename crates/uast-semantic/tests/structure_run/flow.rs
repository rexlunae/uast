use uast_semantic::machine::{BlockId, Region};

/// How a run of structured regions ended.
pub enum Flow {
    /// Control went on past the last region.
    Next,
    Break(BlockId),
    Continue(BlockId),
    Goto(BlockId),
    /// Control left the function, or stopped.
    Left,
    /// The run took more steps than it was allowed.
    Exhausted,
}

/// Whether `block` is placed somewhere in `region`.
pub fn holds(region: &Region, block: BlockId) -> bool {
    match region {
        Region::Block(placed) => *placed == block,
        Region::If {
            taken, not_taken, ..
        } => taken
            .iter()
            .chain(not_taken)
            .any(|region| holds(region, block)),
        Region::Loop { body, .. } => body.iter().any(|region| holds(region, block)),
        _ => false,
    }
}
