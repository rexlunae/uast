//! The index that says which shard holds which tensor.

use serde::{Deserialize, Serialize};

use crate::SafetensorsError;
use crate::safetensors_index_document::SafetensorsIndexDocument;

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
    ///
    /// The document's shape is fixed by the format, so it is deserialized into the shape rather
    /// than walked — with two properties this reader will not lose: the map's **order**, which is
    /// what the file listed its tensors in, and its **uniqueness**, because a name repeated in the
    /// document would otherwise arrive as one entry and the contradiction would never be seen.
    pub fn parse(text: &str) -> Result<Self, SafetensorsError> {
        let document: SafetensorsIndexDocument =
            serde_json::from_str(text).map_err(|error| SafetensorsError::Index {
                message: error.to_string(),
            })?;

        Ok(Self {
            total_bytes: document
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.total_size),
            weight_map: document.weight_map.0,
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

#[cfg(test)]
mod tests {
    use super::SafetensorsIndex;
    use crate::SafetensorsError;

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
    fn the_index_keeps_the_order_the_document_lists() {
        // A map would sort this, and the release did not: the order a document lists its tensors
        // in is a fact about the document, so it survives reading.
        let index = SafetensorsIndex::parse(
            r#"{"weight_map": {
                "z.w": "model-00001-of-00002.safetensors",
                "a.w": "model-00002-of-00002.safetensors",
                "m.w": "model-00001-of-00002.safetensors"
            }}"#,
        )
        .expect("an index");

        let names: Vec<&str> = index
            .weight_map
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(names, vec!["z.w", "a.w", "m.w"]);
        // And the shards come back in the order the document first mentions them, not sorted.
        assert_eq!(
            index.shards(),
            vec![
                "model-00001-of-00002.safetensors",
                "model-00002-of-00002.safetensors"
            ]
        );
    }

    #[test]
    fn a_tensor_the_document_names_twice_is_refused() {
        // A map keeps the last entry, so a repeated name would arrive as one entry, the
        // contradiction would never be seen, and the set would be built on one of the two answers.
        let refused = SafetensorsIndex::parse(
            r#"{"weight_map": {
                "a.w": "model-00001-of-00002.safetensors",
                "a.w": "model-00002-of-00002.safetensors"
            }}"#,
        );

        match refused {
            Err(SafetensorsError::Index { message }) => {
                assert!(message.contains("names the tensor a.w twice"), "{message}");
            }
            other => panic!("expected the repeat to be refused, got {other:?}"),
        }
    }

    #[test]
    fn a_document_that_is_not_an_index_is_refused() {
        // The weight map *is* the index, so a document without one declares nothing at all —
        // and one whose values are not names is not a map of names either.
        assert!(matches!(
            SafetensorsIndex::parse(r#"{"metadata": {"total_size": 0}}"#),
            Err(SafetensorsError::Index { .. })
        ));
        assert!(matches!(
            SafetensorsIndex::parse(r#"{"weight_map": {"a.w": 4}}"#),
            Err(SafetensorsError::Index { .. })
        ));
        assert!(SafetensorsIndex::parse("not json at all").is_err());

        // A map that is present and empty is an index of nothing, which is a well-formed
        // document that says nothing about any tensor.
        let empty =
            SafetensorsIndex::parse(r#"{"weight_map": {}}"#).expect("an index with no entries");
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
        assert!(empty.shards().is_empty());
    }
}
