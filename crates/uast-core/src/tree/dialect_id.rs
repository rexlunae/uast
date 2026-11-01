//! Dialect identity from the dialect registry.

use serde::{Deserialize, Serialize};

/// A grammar dialect, named by its registry id (spec 0001 §7.3, dialect
/// registry).
///
/// Dialects are a closed set assigned by the registry, so this is a type
/// rather than a name: a `DialectId` is what a node's [`NodeType`] already
/// carries, and it is what selection APIs take instead of a bare string.
/// Text appears only at the boundaries — a file extension, a corpus config, a
/// CLI flag — and is parsed there by [`DialectId::from_name`].
///
/// [`NodeType`]: crate::NodeType
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DialectId(u8);

impl DialectId {
    /// The core vocabulary fixed by spec 0001 §5.2, permanently id 0.
    pub const CORE: Self = Self(0);
    /// Rust, registry id 1.
    pub const RUST: Self = Self(1);
    /// TypeScript, registry id 2.
    pub const TYPESCRIPT: Self = Self(2);
    /// JavaScript, registry id 3.
    pub const JAVASCRIPT: Self = Self(3);

    /// The dialect of a raw registry id.
    ///
    /// Only the id is carried, not the name: the registry is the authority,
    /// and an unknown id is still a well-formed dialect identity.
    pub const fn from_registry_id(id: u8) -> Self {
        Self(id)
    }

    /// The registry id.
    pub const fn registry_id(self) -> u8 {
        self.0
    }

    /// Whether this is the core vocabulary.
    pub const fn is_core(self) -> bool {
        self.0 == Self::CORE.0
    }

    /// Parses a dialect name as it appears in a config, file extension, or
    /// CLI argument.
    ///
    /// This is the string boundary: names are accepted here and nowhere else.
    /// The set is closed, so an unrecognised name is `None` rather than a new
    /// dialect.
    pub fn from_name(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        Some(match lower.as_str() {
            "core" => Self::CORE,
            "rust" | "rs" => Self::RUST,
            "typescript" | "ts" => Self::TYPESCRIPT,
            "javascript" | "js" => Self::JAVASCRIPT,
            _ => return None,
        })
    }

    /// The registry name, for messages and for writing a config back out.
    pub const fn name(self) -> Option<&'static str> {
        Some(match self.0 {
            0 => "core",
            1 => "rust",
            2 => "typescript",
            3 => "javascript",
            _ => return None,
        })
    }
}

impl std::fmt::Display for DialectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "dialect#{}", self.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DialectId;

    #[test]
    fn names_round_trip_through_the_registry() {
        for id in [
            DialectId::CORE,
            DialectId::RUST,
            DialectId::TYPESCRIPT,
            DialectId::JAVASCRIPT,
        ] {
            let name = id.name().expect("registered dialect has a name");
            assert_eq!(DialectId::from_name(name), Some(id));
        }
    }

    #[test]
    fn names_are_case_and_alias_insensitive() {
        assert_eq!(DialectId::from_name("Python"), None);
        assert_eq!(DialectId::from_name(" Rust "), Some(DialectId::RUST));
        assert_eq!(DialectId::from_name("rs"), Some(DialectId::RUST));
    }

    #[test]
    fn unknown_ids_stay_typed_and_display_as_numbers() {
        let unknown = DialectId::from_registry_id(200);
        assert_eq!(unknown.name(), None);
        assert_eq!(unknown.to_string(), "dialect#200");
        assert!(!unknown.is_core());
    }
}
