//! How an operator character behaves in a formula's layout.

use serde::{Deserialize, Serialize};
use std::fmt;

/// How an operator character behaves in a formula's layout.
///
/// These are TeX's atom classes, which Unicode's `MathClass` data and MathML's operator
/// dictionary also follow: they decide spacing, and they are the first evidence of
/// meaning a reader has (a relation separates the sides of a statement).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OperatorClass {
    /// A symbol that is neither an operator nor a fence (`∞`, `∂`, `′`).
    #[serde(rename = "ordinary")]
    Ordinary,
    /// A large operator that takes limits (`∑`, `∫`, `⋃`).
    #[serde(rename = "large")]
    Large,
    /// A binary operator (`+`, `×`, `∪`).
    #[serde(rename = "binary")]
    Binary,
    /// A relation (`=`, `≤`, `∈`, `→`).
    #[serde(rename = "relation")]
    Relation,
    /// An opening fence (`(`, `[`, `⟨`).
    #[serde(rename = "open")]
    Open,
    /// A closing fence (`)`, `]`, `⟩`).
    #[serde(rename = "close")]
    Close,
    /// A fence that opens or closes by position (`|`, `‖`).
    #[serde(rename = "fence")]
    Fence,
    /// Punctuation (`,`, `;`).
    #[serde(rename = "punctuation")]
    Punctuation,
    /// An accent placed over or under a base (a hat, a bar, a vector arrow).
    #[serde(rename = "accent")]
    Accent,
    /// A prefix operator (`¬`, `√`, `∇`).
    #[serde(rename = "prefix")]
    Prefix,
}

impl OperatorClass {
    /// Every value, in declaration order.
    pub const ALL: [Self; 10] = [
        Self::Ordinary,
        Self::Large,
        Self::Binary,
        Self::Relation,
        Self::Open,
        Self::Close,
        Self::Fence,
        Self::Punctuation,
        Self::Accent,
        Self::Prefix,
    ];

    /// The name written in an attribute (MathML's spelling where MathML has one).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ordinary => "ordinary",
            Self::Large => "large",
            Self::Binary => "binary",
            Self::Relation => "relation",
            Self::Open => "open",
            Self::Close => "close",
            Self::Fence => "fence",
            Self::Punctuation => "punctuation",
            Self::Accent => "accent",
            Self::Prefix => "prefix",
        }
    }

    /// The value a name names, the inverse of `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.name() == name)
    }
}

impl fmt::Display for OperatorClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::OperatorClass;

    #[test]
    fn names_round_trip() {
        for value in OperatorClass::ALL {
            assert_eq!(OperatorClass::from_name(value.name()), Some(value));
            assert_eq!(value.to_string(), value.name());
            let json = serde_json::to_string(&value).expect("serialize");
            assert_eq!(json, format!("\"{}\"", value.name()));
        }
        assert_eq!(OperatorClass::from_name("no-such-value"), None);
    }
}
