//! A primitive's references, gathered before its geometry is read.

use crate::PrimitiveMode;

/// A primitive's references, gathered before its geometry is read.
pub(crate) struct PrimitiveRefs {
    pub(crate) mesh: usize,
    pub(crate) index: usize,
    pub(crate) offset: u64,
    pub(crate) mode: Option<PrimitiveMode>,
    pub(crate) position: Option<usize>,
    /// The `indices` accessor, when it names one that exists.
    pub(crate) indices: Option<usize>,
    /// Whether the primitive has an `indices` member at all: one that names
    /// no accessor is not an unindexed primitive.
    pub(crate) indices_stated: bool,
}
