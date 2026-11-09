//! One chunk of a GLB file, as laid out.

use crate::GlbChunkType;

/// One chunk of a GLB file: where it starts, its data, and its type.
pub(crate) struct Chunk {
    pub(crate) start: usize,
    pub(crate) data: usize,
    pub(crate) end: usize,
    pub(crate) kind: GlbChunkType,
}
