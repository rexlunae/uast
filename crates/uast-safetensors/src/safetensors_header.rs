//! The JSON header of a safetensors file, read in the order the file holds it.

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::{MetadataEntries, RawTensor};

/// The header as the file writes it.
///
/// The header is one JSON object whose keys are either `__metadata__` or a
/// tensor name. Reading it keeps the file's order, because the order of the
/// tensors is part of what the file says — a `BTreeMap` would answer with an
/// order of its own.
///
/// The type is its own deserializer visitor: a header is read by collecting its
/// entries, which is exactly what the type holds, so a separate visitor would be
/// a second name for the same state.
pub(crate) struct Header {
    /// The `__metadata__` entries, in the order the header holds them.
    pub metadata: MetadataEntries,
    /// The tensor descriptors, in the order the header holds them.
    pub tensors: Vec<RawTensor>,
}

impl<'de> Deserialize<'de> for Header {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(Self::empty())
    }
}

impl Header {
    fn empty() -> Self {
        Self {
            metadata: MetadataEntries::default(),
            tensors: Vec::new(),
        }
    }
}

impl<'de> Visitor<'de> for Header {
    type Value = Self;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a safetensors header object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self, A::Error> {
        let mut header = self;
        let mut metadata_seen = false;

        while let Some(key) = map.next_key::<String>()? {
            if key == "__metadata__" {
                // One metadata map per header: a second one would replace the
                // first and take its entries with it.
                if metadata_seen {
                    return Err(serde::de::Error::custom(
                        "the header holds __metadata__ twice",
                    ));
                }
                metadata_seen = true;
                header.metadata = map.next_value::<MetadataEntries>()?;
            } else {
                // The key *is* the tensor's name, so it is read as the name.
                let mut tensor: RawTensor = map.next_value()?;
                tensor.name = key;
                header.tensors.push(tensor);
            }
        }

        Ok(header)
    }
}

#[cfg(test)]
mod tests {
    use super::Header;

    #[test]
    fn the_header_keeps_the_order_and_the_metadata() {
        let header: Header = serde_json::from_str(
            r#"{"__metadata__": {"format": "pt"},
                "b.weight": {"dtype": "I8", "shape": [4, 8], "data_offsets": [0, 32]},
                "a.weight": {"dtype": "BF16", "shape": [2], "data_offsets": [32, 36]}}"#,
        )
        .expect("the header parses");

        assert_eq!(
            header.metadata.0,
            vec![("format".to_string(), "pt".to_string())]
        );
        // The order is the file's, not an alphabetical one.
        assert_eq!(header.tensors[0].name, "b.weight");
        assert_eq!(header.tensors[1].name, "a.weight");
        assert_eq!(header.tensors[0].offsets, (0, 32));
        assert_eq!(header.tensors[0].shape, vec![4, 8]);
        assert_eq!(header.tensors[0].dtype, "I8");
    }

    #[test]
    fn a_header_without_metadata_still_reads() {
        let header: Header = serde_json::from_str(
            r#"{"w": {"dtype": "F32", "shape": [1], "data_offsets": [0, 4]}}"#,
        )
        .expect("the header parses");

        assert!(header.metadata.0.is_empty());
        assert_eq!(header.tensors.len(), 1);
        assert_eq!(header.tensors[0].name, "w");
    }

    #[test]
    fn a_second_metadata_map_is_refused() {
        // A JSON object may repeat a key, and a second `__metadata__` would
        // replace the first and take its entries with it.
        let parsed: Result<Header, _> = serde_json::from_str(
            r#"{"__metadata__": {"format": "pt"},
                "__metadata__": {"other": "value"},
                "w": {"dtype": "F32", "shape": [1], "data_offsets": [0, 4]}}"#,
        );

        assert!(parsed.is_err(), "a second metadata map is not a header");
    }
}
