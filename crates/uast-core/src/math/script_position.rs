//! Which scripts a `Script` node carries after its base, in the order they are written.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Which scripts a `Script` node carries after its base, in the order they are written.
///
/// The order is part of the layout because a tree's children are in source order:
/// LaTeX accepts `x^2_i` as well as `x_i^2`, and both mean the same thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ScriptPosition {
    /// A subscript only.
    #[serde(rename = "sub")]
    Sub,
    /// A superscript only.
    #[serde(rename = "sup")]
    Sup,
    /// A subscript and then a superscript.
    #[serde(rename = "subsup")]
    SubSup,
    /// A superscript and then a subscript.
    #[serde(rename = "supsub")]
    SupSub,
}

impl ScriptPosition {
    /// Every value, in declaration order.
    pub const ALL: [Self; 4] = [Self::Sub, Self::Sup, Self::SubSup, Self::SupSub];

    /// The name written in an attribute (MathML's spelling where MathML has one).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sub => "sub",
            Self::Sup => "sup",
            Self::SubSup => "subsup",
            Self::SupSub => "supsub",
        }
    }

    /// The value a name names, the inverse of `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.name() == name)
    }
}

impl fmt::Display for ScriptPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::ScriptPosition;

    #[test]
    fn names_round_trip() {
        for value in ScriptPosition::ALL {
            assert_eq!(ScriptPosition::from_name(value.name()), Some(value));
            assert_eq!(value.to_string(), value.name());
            let json = serde_json::to_string(&value).expect("serialize");
            assert_eq!(json, format!("\"{}\"", value.name()));
        }
        assert_eq!(ScriptPosition::from_name("no-such-value"), None);
    }
}
