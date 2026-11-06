//! `model.safetensors.index.json` as the format writes it.

use serde::Deserialize;

use crate::SafetensorsWeightMap;
use crate::safetensors_index_metadata::SafetensorsIndexMetadata;

/// The document, in the shape the release writes it.
///
/// This is the *document*, not the fact: the order and the uniqueness of the weight map are
/// properties of this shape, and reading it into [`SafetensorsIndex`] is what turns it into a
/// fact that can be checked against the shards.
///
/// [`SafetensorsIndex`]: crate::SafetensorsIndex
#[derive(Debug, Deserialize)]
pub(crate) struct SafetensorsIndexDocument {
    #[serde(default)]
    pub(crate) metadata: Option<SafetensorsIndexMetadata>,
    pub(crate) weight_map: SafetensorsWeightMap,
}
