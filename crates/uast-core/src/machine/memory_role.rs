//! The part a term plays in a memory reference.

use super::MachineError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// What one term of a `Memory` reference contributes to the address.
///
/// A reader states it on each register and constant under a `Memory` node, as the
/// [`MemoryRole::KEY`] attribute, because position alone does not say it: AT&T's
/// `(,%rcx,8)` has no base, Intel's `[rdi + 4*rcx + 8]` puts the scale before the
/// index, and Arm's `[r0, r1, lsl #2]` scales by a shift. A term with no role (a
/// shift's `lsl`) is a modifier of the term after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryRole {
    /// The register the address starts from.
    Base,
    /// The register added to the base, after scaling.
    Index,
    /// The factor the index is multiplied by.
    Scale,
    /// The amount the index is shifted left by (Arm's `lsl #2`), a scale of `1 << n`.
    Shift,
    /// A constant or symbol added to the address.
    Displacement,
}

impl MemoryRole {
    /// The attribute key that states a memory term's role.
    pub const KEY: &'static str = "role";

    /// Every role.
    pub const ALL: [Self; 5] = [
        Self::Base,
        Self::Index,
        Self::Scale,
        Self::Shift,
        Self::Displacement,
    ];

    /// The spelling used in attributes.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Index => "index",
            Self::Scale => "scale",
            Self::Shift => "shift",
            Self::Displacement => "displacement",
        }
    }

    /// The role spelled `name`, or `None`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.name() == name)
    }
}

impl FromStr for MemoryRole {
    type Err = MachineError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_name(value)
            .ok_or_else(|| MachineError(format!("{value:?} is not a memory role")))
    }
}

impl fmt::Display for MemoryRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::MemoryRole;

    #[test]
    fn names_round_trip() {
        for role in MemoryRole::ALL {
            assert_eq!(role.name().parse::<MemoryRole>().unwrap(), role);
            assert_eq!(serde_json::to_string(&role).unwrap(), format!("\"{role}\""));
        }
        assert!("offset".parse::<MemoryRole>().is_err());
    }
}
