//! What a table in a formula is laid out for.

use serde::{Deserialize, Serialize};
use std::fmt;

/// What a table in a formula is laid out for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TableKind {
    /// A matrix or vector; its fences are the `Fenced` around it.
    #[serde(rename = "matrix")]
    Matrix,
    /// A piecewise definition: one value and one condition per row.
    #[serde(rename = "cases")]
    Cases,
    /// Equations aligned at a column, one per row.
    #[serde(rename = "aligned")]
    Aligned,
    /// A general array with declared columns.
    #[serde(rename = "array")]
    Array,
}

impl TableKind {
    /// Every value, in declaration order.
    pub const ALL: [Self; 4] = [Self::Matrix, Self::Cases, Self::Aligned, Self::Array];

    /// The name written in an attribute (MathML's spelling where MathML has one).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Matrix => "matrix",
            Self::Cases => "cases",
            Self::Aligned => "aligned",
            Self::Array => "array",
        }
    }

    /// The value a name names, the inverse of `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.name() == name)
    }
}

impl fmt::Display for TableKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::TableKind;

    #[test]
    fn names_round_trip() {
        for value in TableKind::ALL {
            assert_eq!(TableKind::from_name(value.name()), Some(value));
            assert_eq!(value.to_string(), value.name());
            let json = serde_json::to_string(&value).expect("serialize");
            assert_eq!(json, format!("\"{}\"", value.name()));
        }
        assert_eq!(TableKind::from_name("no-such-value"), None);
    }
}
