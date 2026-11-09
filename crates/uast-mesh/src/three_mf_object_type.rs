//! What a 3MF object is for.

use serde::{Deserialize, Serialize};

/// The `type` of a 3MF object (3MF Core §4.1); `model` when unstated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ThreeMfObjectType {
    Model,
    Support,
    SolidSupport,
    Surface,
    Other,
}

impl ThreeMfObjectType {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Support => "support",
            Self::SolidSupport => "solidsupport",
            Self::Surface => "surface",
            Self::Other => "other",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Model,
            Self::Support,
            Self::SolidSupport,
            Self::Surface,
            Self::Other,
        ]
        .into_iter()
        .find(|kind| kind.name() == name)
    }
}
