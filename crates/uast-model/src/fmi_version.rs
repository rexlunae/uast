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
    /// The version an `fmiVersion` attribute states: `2.0`, `3.0`, a
    /// maintenance release such as `2.0.4` or `3.0.1`, or a 3.0 pre-release
    /// such as `3.0-beta.2`.
    pub fn from_attribute(text: &str) -> Option<Self> {
        let maintenance = |rest: &str| {
            rest.is_empty()
                || rest.strip_prefix('.').is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                })
        };
        if let Some(rest) = text.strip_prefix("2.0") {
            return maintenance(rest).then_some(Self::V2);
        }
        let rest = text.strip_prefix("3.0")?;
        let pre_release = rest
            .strip_prefix('-')
            .is_some_and(|label| !label.is_empty());
        (maintenance(rest) || pre_release).then_some(Self::V3)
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
