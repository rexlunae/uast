use super::{BlockId, Region};

/// What structuring does on reaching a block from another (plan step L4).
pub(crate) enum StructureStep {
    /// Place the block here, after the region before it.
    Place(BlockId),
    /// Stop: the block is where the enclosing region continues.
    Stop,
    /// End with this region: a `Break`, `Continue` or `Goto`.
    End(Region),
}
