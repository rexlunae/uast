//! The index's `weight_map`, in the order the document lists it.

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::SafetensorsError;

/// The map from tensor name to shard, as the document writes it.
///
/// Two facts are lost by reading a JSON object into a map, and this keeps both. The **order** is
/// lossy: a `BTreeMap` sorts and an insertion-ordered map is not what the file said, so the pairs
/// stay a list. And a **repeated key** is silent: a map keeps the last one, so an index that names
/// one tensor twice would arrive with a single entry and the contradiction would never be seen —
/// which is the one thing this type exists to prevent, since the whole point of the index is that
/// a name has exactly one shard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetensorsWeightMap(pub Vec<(String, String)>);

impl<'de> Deserialize<'de> for SafetensorsWeightMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Pairs;

        impl<'de> Visitor<'de> for Pairs {
            type Value = SafetensorsWeightMap;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a map from tensor name to shard file name")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut pairs: Vec<(String, String)> = Vec::new();
                while let Some((name, shard)) = map.next_entry::<String, String>()? {
                    if pairs.iter().any(|(seen, _)| seen == &name) {
                        return Err(serde::de::Error::custom(duplicate(&name)));
                    }
                    pairs.push((name, shard));
                }

                Ok(SafetensorsWeightMap(pairs))
            }
        }

        deserializer.deserialize_map(Pairs)
    }
}

/// The message a repeated key produces, which is the error an index shows.
pub(crate) fn duplicate(name: &str) -> String {
    SafetensorsError::DuplicateIndexEntry {
        name: name.to_string(),
    }
    .to_string()
}
