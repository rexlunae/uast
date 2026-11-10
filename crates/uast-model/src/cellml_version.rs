//! The CellML versions this crate reads.

use serde::{Deserialize, Serialize};

/// A version of CellML, which a document states by its namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CellmlVersion {
    /// CellML 1.0 (2001).
    V1_0,
    /// CellML 1.1 (2006), which adds imports.
    V1_1,
    /// CellML 2.0 (2020), which replaces the two interfaces with one,
    /// connections' `map_components` with attributes, and adds resets.
    V2_0,
}

impl CellmlVersion {
    /// Every version, oldest first.
    pub const ALL: [Self; 3] = [Self::V1_0, Self::V1_1, Self::V2_0];

    /// The namespace the version's elements are in.
    pub const fn namespace(self) -> &'static str {
        match self {
            Self::V1_0 => "http://www.cellml.org/cellml/1.0#",
            Self::V1_1 => "http://www.cellml.org/cellml/1.1#",
            Self::V2_0 => "http://www.cellml.org/cellml/2.0#",
        }
    }

    /// The version a namespace states.
    pub fn from_namespace(namespace: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|version| version.namespace() == namespace)
    }

    /// The version as the language names it, `1.1`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::V1_0 => "1.0",
            Self::V1_1 => "1.1",
            Self::V2_0 => "2.0",
        }
    }

    /// The tree's language, `code:cellml@2.0`.
    pub fn language(self) -> String {
        format!("code:cellml@{}", self.name())
    }

    /// Whether the version is 1.0 or 1.1, with two interfaces per variable
    /// and `map_components`.
    pub const fn is_1x(self) -> bool {
        matches!(self, Self::V1_0 | Self::V1_1)
    }
}
