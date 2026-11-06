//! A sharded checkpoint and its index, as serde writes the pair.

use serde::{Deserialize, Serialize};

use crate::{SafetensorsIndex, SafetensorsShard};

/// A set as a document, which is what serde reads and writes.
///
/// The set's invariants are its constructor's, and a document is not an invariant: this shape is
/// how a set goes through the constructor again on the way in, so a hand-edited file cannot
/// arrive as a set the constructor would have refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SafetensorsSetDocument {
    pub(crate) shards: Vec<SafetensorsShard>,
    #[serde(default)]
    pub(crate) index: Option<SafetensorsIndex>,
}
