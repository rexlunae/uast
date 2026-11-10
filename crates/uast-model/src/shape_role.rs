//! What a body's shape is for.

use serde::{Deserialize, Serialize};

/// What a body's shape is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeRole {
    /// Drawn only: a URDF or SDFormat `visual`.
    Visual,
    /// Collided with only: a URDF or SDFormat `collision`.
    Collision,
    /// Both drawn and collided with: an MJCF `geom`, whose contact
    /// settings decide what it collides with.
    Both,
}

impl ShapeRole {
    /// Its name, `collision`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Visual => "visual",
            Self::Collision => "collision",
            Self::Both => "both",
        }
    }
}
