use std::fmt;

use serde::{Deserialize, Serialize};

/// The `kind` attribute of `Loop` nodes (spec 0001 §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LoopKind {
    /// Iteration over the values of an iterable (`for x in xs`).
    For,
    /// Repetition while a condition holds.
    While,
}

impl LoopKind {
    /// Every kind, in the order the specification lists them.
    pub const ALL: [Self; 2] = [Self::For, Self::While];

    /// The canonical attribute string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::For => "for",
            Self::While => "while",
        }
    }

    /// Parses the canonical attribute string.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == s)
    }
}

impl fmt::Display for LoopKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::LoopKind;

    #[test]
    fn strings_round_trip() {
        for kind in LoopKind::ALL {
            assert_eq!(LoopKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(LoopKind::parse("do_while"), None);
    }
}
