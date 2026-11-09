//! The FMI versions this crate reads.

use serde::{Deserialize, Serialize};

/// A version of the Functional Mock-up Interface standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FmiVersion {
    /// FMI 2.0 (2014) and its 2.0.x maintenance releases.
    V2,
    /// FMI 3.0 (2022) and its 3.0.x maintenance releases.
    V3,
}

impl FmiVersion {
    /// The version an `fmiVersion` attribute states: `2.0`, `3.0`, `3.0.1`,
    /// or a 3.0 pre-release such as `3.0-beta.2`.
    pub fn from_attribute(text: &str) -> Option<Self> {
        let major = text.split(['.', '-']).next()?;
        match major {
            "2" if text.starts_with("2.0") => Some(Self::V2),
            "3" if text.starts_with("3.0") => Some(Self::V3),
            _ => None,
        }
    }

    /// The version as the language names it, `2.0`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::V2 => "2.0",
            Self::V3 => "3.0",
        }
    }

    /// The tree's language, `code:fmi@3.0`.
    pub fn language(self) -> String {
        format!("code:fmi@{}", self.name())
    }
}
