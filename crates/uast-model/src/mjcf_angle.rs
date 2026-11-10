//! The unit MJCF writes angles in.

/// The unit an MJCF `compiler` says angles are written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MjcfAngle {
    /// MuJoCo's default.
    Degree,
    Radian,
}

impl MjcfAngle {
    /// The `compiler`'s `angle` value, `degree` or `radian`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "degree" => Some(Self::Degree),
            "radian" => Some(Self::Radian),
            _ => None,
        }
    }

    /// The unit's UCUM code.
    pub(crate) const fn ucum(self) -> &'static str {
        match self {
            Self::Degree => "deg",
            Self::Radian => "rad",
        }
    }
}
