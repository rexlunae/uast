use serde::{Deserialize, Serialize};

/// The type-level effect vocabulary of `Stream` nodes (spec 0001 §8.2,
/// closed in v1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StreamEffect {
    Pure,
    Read,
    Write,
    Call,
    External,
}

impl StreamEffect {
    /// The canonical attribute term.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pure => "pure",
            Self::Read => "read",
            Self::Write => "write",
            Self::Call => "call",
            Self::External => "external",
        }
    }

    /// Parses a canonical attribute term.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pure" => Some(Self::Pure),
            "read" => Some(Self::Read),
            "write" => Some(Self::Write),
            "call" => Some(Self::Call),
            "external" => Some(Self::External),
            _ => None,
        }
    }

    /// Encodes an effect set as sorted, comma-joined canonical terms — the
    /// value stored in a stream node's `effects` attribute.
    pub fn canonical_set(effects: &[Self]) -> String {
        let mut terms: Vec<&'static str> = effects.iter().map(|e| e.as_str()).collect();
        terms.sort_unstable();
        terms.dedup();
        terms.join(",")
    }

    /// Decodes a canonical set string.
    pub fn parse_set(s: &str) -> Vec<Self> {
        if s.is_empty() {
            return Vec::new();
        }
        s.split(',').filter_map(Self::parse).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::StreamEffect;

    #[test]
    fn canonical_sets_are_sorted_and_deduplicated() {
        let set = StreamEffect::canonical_set(&[
            StreamEffect::Call,
            StreamEffect::Read,
            StreamEffect::Call,
        ]);
        assert_eq!(set, "call,read");
        assert_eq!(
            StreamEffect::parse_set("call,read"),
            vec![StreamEffect::Call, StreamEffect::Read]
        );
        assert!(StreamEffect::parse_set("").is_empty());
    }
}
