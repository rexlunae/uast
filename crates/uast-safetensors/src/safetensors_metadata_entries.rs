//! The `__metadata__` map of a safetensors header.

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

/// The `__metadata__` map, read in the order the header holds it.
///
/// A JSON object cannot be deserialized into `Vec<(String, String)>` directly,
/// and a `HashMap` would answer with an order of its own, so the type reads
/// itself: it is its own visitor, and the state the visitor needs is the state
/// the type holds.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct MetadataEntries(pub Vec<(String, String)>);

impl<'de> Deserialize<'de> for MetadataEntries {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(Self::default())
    }
}

impl<'de> Visitor<'de> for MetadataEntries {
    type Value = Self;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a map of strings")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self, A::Error> {
        let mut entries = self;
        while let Some(key) = map.next_key::<String>()? {
            entries.0.push((key, map.next_value::<String>()?));
        }
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::MetadataEntries;

    #[test]
    fn the_entries_keep_the_order_of_the_map() {
        let entries: MetadataEntries =
            serde_json::from_str(r#"{"format": "pt", "a": "1"}"#).expect("the map parses");

        assert_eq!(
            entries.0,
            vec![
                ("format".to_string(), "pt".to_string()),
                ("a".to_string(), "1".to_string())
            ]
        );
    }
}
