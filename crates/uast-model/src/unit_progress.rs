//! How far working out a CellML unit's dimension has got.

use uast_core::Dimension;

/// What working out a unit's dimension has reached.
pub(crate) enum Progress {
    /// Being worked out; meeting it again is a cycle.
    Open,
    Done(Option<Dimension>),
}
