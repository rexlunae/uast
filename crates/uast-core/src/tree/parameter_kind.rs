use std::fmt;

use serde::{Deserialize, Serialize};

/// The `kind` attribute of `Parameter` nodes (spec 0001 §5.2). A parameter
/// without the attribute is positional.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ParameterKind {
    /// Passed by position (or, in Python, also by name).
    Positional,
    /// Passed by name only.
    Keyword,
    /// The positional arguments left over (`*args`).
    Vararg,
    /// The keyword arguments left over (`**kwargs`).
    Kwarg,
}

impl ParameterKind {
    /// Every kind, in the order the specification lists them.
    pub const ALL: [Self; 4] = [Self::Positional, Self::Keyword, Self::Vararg, Self::Kwarg];

    /// The canonical attribute string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Positional => "positional",
            Self::Keyword => "keyword",
            Self::Vararg => "vararg",
            Self::Kwarg => "kwarg",
        }
    }

    /// Parses the canonical attribute string.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == s)
    }
}

impl fmt::Display for ParameterKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::ParameterKind;

    #[test]
    fn strings_round_trip() {
        for kind in ParameterKind::ALL {
            assert_eq!(ParameterKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ParameterKind::parse("keyword_only"), None);
    }
}
