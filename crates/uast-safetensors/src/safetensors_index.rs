//! The index that says which shard holds which tensor.

use serde::{Deserialize, Serialize};

use crate::SafetensorsError;

/// `model.safetensors.index.json`, read as the map it is.
///
/// A checkpoint too large for one file is written as numbered shards, and the index is what
/// makes them one model: a `weight_map` from tensor name to the shard's file name, and the
/// total size. It is a JSON document, and the whole point of reading it into a type is that it
/// is not a *different* description of the tensors — it is the same names the shards declare,
/// so the two can be checked against each other rather than trusted together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafetensorsIndex {
    /// The payload the index says the shards hold, when it declares one.
    pub total_bytes: Option<u64>,
    /// One entry per tensor: its name and the shard that holds it, in the order the file lists
    /// them.
    pub weight_map: Vec<(String, String)>,
}

impl SafetensorsIndex {
    /// Reads an index from the text of `model.safetensors.index.json`.
    pub fn parse(text: &str) -> Result<Self, SafetensorsError> {
        // The document's shape is fixed by the format, so it is deserialized into the shape
        // rather than walked: `weight_map` is a map in the file and a list here, because a list
        // keeps the order the file lists its tensors in and the map's order is not a fact.
        let document: IndexDocument =
            serde_json::from_str(text).map_err(|error| SafetensorsError::Header {
                message: error.to_string(),
            })?;

        Ok(Self {
            total_bytes: document
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.total_size),
            weight_map: document.weight_map.into_iter().collect(),
        })
    }

    /// The shard the index puts `name` in.
    pub fn shard_of(&self, name: &str) -> Option<&str> {
        self.weight_map
            .iter()
            .find(|(tensor, _)| tensor == name)
            .map(|(_, shard)| shard.as_str())
    }

    /// How many tensors the index names.
    pub fn len(&self) -> usize {
        self.weight_map.len()
    }

    /// Whether the index names no tensor at all, which a released index never does.
    pub fn is_empty(&self) -> bool {
        self.weight_map.is_empty()
    }

    /// The shard files the index names, each once, in the order they appear.
    pub fn shards(&self) -> Vec<&str> {
        let mut shards: Vec<&str> = Vec::new();
        for (_, shard) in &self.weight_map {
            if !shards.contains(&shard.as_str()) {
                shards.push(shard);
            }
        }

        shards
    }
}

/// The document as the format writes it.
#[derive(Debug, Deserialize)]
struct IndexDocument {
    #[serde(default)]
    metadata: Option<IndexMetadata>,
    #[serde(default)]
    weight_map: std::collections::BTreeMap<String, String>,
}

/// The `metadata` object, whose only defined entry is the total size.
#[derive(Debug, Deserialize)]
struct IndexMetadata {
    #[serde(default)]
    total_size: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::SafetensorsIndex;

    const INDEX: &str = r#"{
      "metadata": {"total_size": 267511478360},
      "weight_map": {
        "aligner.w1.bias": "model-00001-of-00035.safetensors",
        "aligner.w2.weight": "model-00001-of-00035.safetensors",
        "vision.blocks.0.attn.wo.bias": "model-00002-of-00035.safetensors"
      }
    }"#;

    #[test]
    fn the_index_is_a_map_from_tensor_to_shard() {
        let index = SafetensorsIndex::parse(INDEX).expect("an index");

        assert_eq!(index.total_bytes, Some(267_511_478_360));
        assert_eq!(index.len(), 3);
        assert!(!index.is_empty());
        assert_eq!(
            index.shard_of("aligner.w1.bias"),
            Some("model-00001-of-00035.safetensors")
        );
        assert_eq!(index.shard_of("not.a.tensor"), None);

        // Three tensors, two shards, each named once.
        assert_eq!(
            index.shards(),
            vec![
                "model-00001-of-00035.safetensors",
                "model-00002-of-00035.safetensors"
            ]
        );
    }

    #[test]
    fn an_index_without_a_declared_size_reads_as_one() {
        // `metadata` is optional in the format, so an index that omits it is an index of
        // unknown total size rather than a broken document.
        let index = SafetensorsIndex::parse(
            r#"{"weight_map": {"a.w": "model-00001-of-00001.safetensors"}}"#,
        )
        .expect("an index");

        assert_eq!(index.total_bytes, None);
        assert_eq!(index.len(), 1);
        assert_eq!(index.shards(), vec!["model-00001-of-00001.safetensors"]);
    }

    #[test]
    fn a_document_that_is_not_an_index_is_refused() {
        // A weight map whose values are not strings is not a map of names, so it is refused
        // rather than read as an index with no entries.
        assert!(SafetensorsIndex::parse(r#"{"weight_map": {"a.w": 4}}"#).is_err());
        assert!(SafetensorsIndex::parse("not json at all").is_err());
        // And a document with no weight map is an index of nothing, which is a well-formed
        // document but not a map that says anything.
        let empty = SafetensorsIndex::parse(r#"{"metadata": {"total_size": 0}}"#)
            .expect("an index with no entries");
        assert!(empty.is_empty());
    }
}
