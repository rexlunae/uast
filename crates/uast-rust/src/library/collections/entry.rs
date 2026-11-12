use super::*;

/// A map's entry for a key: `map.entry(key)`.
pub struct Entry {
    pub map: Value,
    pub key: Value,
}
