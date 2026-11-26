use std::ops::Range;

use crate::Embedder;

/// The source being read, and the parts of it in another language.
pub(super) struct Reader<'a> {
    pub(super) source: &'a str,
    pub(super) embedder: Option<&'a dyn Embedder>,
    pub(super) parts: &'a [Range<usize>],
}
