//! Which axis of a scene points up.

use serde::{Deserialize, Serialize};

/// The axis a COLLADA asset's `up_axis` names as up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UpAxis {
    X,
    /// COLLADA's default.
    Y,
    Z,
}

impl UpAxis {
    /// The name COLLADA writes, `Y_UP`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::X => "X_UP",
            Self::Y => "Y_UP",
            Self::Z => "Z_UP",
        }
    }

    /// The axis a COLLADA name names, the inverse of [`UpAxis::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::X, Self::Y, Self::Z]
            .into_iter()
            .find(|axis| axis.name() == name)
    }
}
