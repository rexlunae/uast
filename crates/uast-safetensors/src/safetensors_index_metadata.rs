//! The `metadata` object of an index: the total size it declares.

use serde::Deserialize;

/// The index's `metadata` object, whose only defined entry is the total size.
#[derive(Debug, Deserialize)]
pub(crate) struct SafetensorsIndexMetadata {
    /// The bytes the release declares its tensors occupy.
    #[serde(default)]
    pub(crate) total_size: Option<u64>,
}
