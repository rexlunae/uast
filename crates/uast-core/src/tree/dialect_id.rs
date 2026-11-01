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
    /// JSON, registry id 4.
    pub const JSON: Self = Self(4);
    /// Python, registry id 5.
    pub const PYTHON: Self = Self(5);
    /// YAML, registry id 6.
    pub const YAML: Self = Self(6);
    /// TSX, registry id 7. A distinct grammar from TypeScript, because `.tsx`
    /// accepts JSX that the plain TypeScript grammar rejects.
    pub const TSX: Self = Self(7);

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
    /// This is the string boundary for input the project controls: a corpus
    /// config, a file extension, a CLI flag. File-extension aliases are
    /// accepted here because that is where they occur.
    pub fn from_name(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        Some(match lower.as_str() {
            "core" => Self::CORE,
            "rust" | "rs" => Self::RUST,
            "typescript" | "ts" => Self::TYPESCRIPT,
            "javascript" | "js" => Self::JAVASCRIPT,
            "json" => Self::JSON,
            "python" | "py" => Self::PYTHON,
            "yaml" | "yml" => Self::YAML,
            _ => return None,
        })
    }

    /// Parses a dialect from a root's `language` attribute.
    ///
    /// Deliberately stricter than [`from_name`](Self::from_name): only exact
    /// grammar names count, never extension aliases. The attribute shares a
    /// namespace with BCP 47 language tags, and `ts` (Tsonga) and `py` are
    /// real language tags, so accepting aliases there would turn a Tsonga
    /// passage into a TypeScript tree.
    pub fn from_grammar_name(name: &str) -> Option<Self> {
        Some(match name.trim() {
            "core" => Self::CORE,
            "rust" => Self::RUST,
            "typescript" => Self::TYPESCRIPT,
            "javascript" => Self::JAVASCRIPT,
            "json" => Self::JSON,
            "python" => Self::PYTHON,
            "yaml" => Self::YAML,
            "tsx" => Self::TSX,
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
            4 => "json",
            5 => "python",
            6 => "yaml",
            7 => "tsx",
            _ => return None,
        })
    }

    /// Whether this dialect names a grammar for code or data rather than
    /// natural language.
    pub const fn is_grammar(self) -> bool {
        matches!(self.0, 1..=7)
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
        assert_eq!(DialectId::from_name("Python"), Some(DialectId::PYTHON));
        assert_eq!(DialectId::from_name(" Rust "), Some(DialectId::RUST));
        assert_eq!(DialectId::from_name("rs"), Some(DialectId::RUST));
        assert_eq!(DialectId::from_name("cobol"), None);
    }

    #[test]
    fn grammar_dialects_are_distinct_from_core() {
        for id in [
            DialectId::JSON,
            DialectId::PYTHON,
            DialectId::YAML,
            DialectId::RUST,
        ] {
            assert!(id.is_grammar(), "{id}");
            assert_ne!(id, DialectId::CORE);
        }
        assert!(!DialectId::CORE.is_grammar());
        assert!(!DialectId::from_registry_id(200).is_grammar());
    }

    #[test]
    fn unknown_ids_stay_typed_and_display_as_numbers() {
        let unknown = DialectId::from_registry_id(200);
        assert_eq!(unknown.name(), None);
        assert_eq!(unknown.to_string(), "dialect#200");
        assert!(!unknown.is_core());
    }
}
