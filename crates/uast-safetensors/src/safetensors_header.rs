//! The JSON header of a safetensors file, read in the order the file holds it.

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

/// The header as the file writes it.
///
/// The header is one JSON object whose keys are either `__metadata__` or a
/// tensor name. The deserializer keeps the file's order, because the order of
/// the tensors is part of what the file says — a `BTreeMap` would answer with an
/// order of its own.
pub(crate) struct Header {
    /// The `__metadata__` entries, in the order the header holds them.
    pub metadata: Vec<(String, String)>,
    /// The tensor descriptors, in the order the header holds them.
    pub tensors: Vec<RawTensor>,
}

/// One tensor as the header writes it, before its offsets are made absolute.
pub(crate) struct RawTensor {
    pub name: String,
    pub dtype: String,
    pub shape: Vec<u64>,
    pub begin: u64,
    pub end: u64,
}

impl<'de> Deserialize<'de> for Header {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(HeaderVisitor)
    }
}

struct HeaderVisitor;

impl<'de> Visitor<'de> for HeaderVisitor {
    type Value = Header;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a safetensors header object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Header, A::Error> {
        let mut metadata = Vec::new();
        let mut tensors = Vec::new();

        while let Some(key) = map.next_key::<String>()? {
            if key == "__metadata__" {
                metadata = map.next_value::<MetadataEntries>()?.0;
            } else {
                let raw: RawTensorBody = map.next_value()?;
                tensors.push(RawTensor {
                    name: key,
                    dtype: raw.dtype,
                    shape: raw.shape,
                    begin: raw.data_offsets.0,
                    end: raw.data_offsets.1,
                });
            }
        }

        Ok(Header { metadata, tensors })
    }
}

/// The `__metadata__` map, read in the order the header holds it.
///
/// `Vec<(String, String)>` cannot be deserialized from a JSON object directly,
/// and a `HashMap` would answer with an order of its own, so the map gets a
/// visitor that keeps the file's order.
pub(crate) struct MetadataEntries(pub Vec<(String, String)>);

impl<'de> Deserialize<'de> for MetadataEntries {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(MetadataVisitor)
    }
}

struct MetadataVisitor;

impl<'de> Visitor<'de> for MetadataVisitor {
    type Value = MetadataEntries;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a map of strings")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<MetadataEntries, A::Error> {
        let mut entries = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            entries.push((key, map.next_value::<String>()?));
        }
        Ok(MetadataEntries(entries))
    }
}

/// The body of one tensor descriptor.
#[derive(Deserialize)]
struct RawTensorBody {
    dtype: String,
    shape: Vec<u64>,
    data_offsets: (u64, u64),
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
            header.metadata,
            vec![("format".to_string(), "pt".to_string())]
        );
        // The order is the file's, not an alphabetical one.
        assert_eq!(header.tensors[0].name, "b.weight");
        assert_eq!(header.tensors[1].name, "a.weight");
        assert_eq!(header.tensors[0].begin, 0);
        assert_eq!(header.tensors[0].end, 32);
        assert_eq!(header.tensors[0].shape, vec![4, 8]);
        assert_eq!(header.tensors[0].dtype, "I8");
    }

    #[test]
    fn a_header_without_metadata_still_reads() {
        let header: Header = serde_json::from_str(
            r#"{"w": {"dtype": "F32", "shape": [1], "data_offsets": [0, 4]}}"#,
        )
        .expect("the header parses");

        assert!(header.metadata.is_empty());
        assert_eq!(header.tensors.len(), 1);
    }
}
