//! Which limits or accents an `UnderOver` node places under and over its base, in the order they are written.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Which limits or accents an `UnderOver` node places under and over its base, in the order they are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LimitPosition {
    /// Something under the base only.
    #[serde(rename = "under")]
    Under,
    /// Something over the base only.
    #[serde(rename = "over")]
    Over,
    /// Something under and then something over the base.
    #[serde(rename = "underover")]
    UnderOver,
    /// Something over and then something under the base.
    #[serde(rename = "overunder")]
    OverUnder,
}

impl LimitPosition {
    /// Every value, in declaration order.
    pub const ALL: [Self; 4] = [Self::Under, Self::Over, Self::UnderOver, Self::OverUnder];

    /// The name written in an attribute (MathML's spelling where MathML has one).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Under => "under",
            Self::Over => "over",
            Self::UnderOver => "underover",
            Self::OverUnder => "overunder",
        }
    }

    /// The value a name names, the inverse of `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.name() == name)
    }
}

impl fmt::Display for LimitPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::LimitPosition;

    #[test]
    fn names_round_trip() {
        for value in LimitPosition::ALL {
            assert_eq!(LimitPosition::from_name(value.name()), Some(value));
            assert_eq!(value.to_string(), value.name());
            let json = serde_json::to_string(&value).expect("serialize");
            assert_eq!(json, format!("\"{}\"", value.name()));
        }
        assert_eq!(LimitPosition::from_name("no-such-value"), None);
    }
}
