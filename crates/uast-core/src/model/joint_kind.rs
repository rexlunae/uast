//! How a joint lets two bodies move.

use serde::{Deserialize, Serialize};

/// How a joint lets its child body move against its parent: the union of
/// URDF's, SDFormat's and MJCF's joint types.
///
/// MJCF's `hinge` is `Revolute` when it has a range and `Continuous` when it
/// has none, its `slide` is `Prismatic` and its `free` is `Floating`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum JointKind {
    /// No motion: the two bodies are one.
    Fixed,
    /// Rotation about an axis, between limits.
    Revolute,
    /// Rotation about an axis, without limits.
    Continuous,
    /// Translation along an axis.
    Prismatic,
    /// Translation in a plane.
    Planar,
    /// All six degrees of freedom.
    Floating,
    /// Rotation about a point.
    Ball,
    /// Rotation coupled to translation along one axis.
    Screw,
    /// Rotation about two perpendicular axes, coupled as a universal joint.
    Universal,
    /// Rotation about two axes (SDFormat).
    Revolute2,
    /// Two revolute joints coupled by a gear ratio (SDFormat).
    Gearbox,
}

impl JointKind {
    /// Every kind.
    pub const ALL: [Self; 11] = [
        Self::Fixed,
        Self::Revolute,
        Self::Continuous,
        Self::Prismatic,
        Self::Planar,
        Self::Floating,
        Self::Ball,
        Self::Screw,
        Self::Universal,
        Self::Revolute2,
        Self::Gearbox,
    ];

    /// The name URDF and SDFormat give it, `revolute`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Revolute => "revolute",
            Self::Continuous => "continuous",
            Self::Prismatic => "prismatic",
            Self::Planar => "planar",
            Self::Floating => "floating",
            Self::Ball => "ball",
            Self::Screw => "screw",
            Self::Universal => "universal",
            Self::Revolute2 => "revolute2",
            Self::Gearbox => "gearbox",
        }
    }

    /// The kind a name names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Whether the joint rotates, so that its limits are angles. A screw's
    /// limits are angles too: its translation follows from its pitch.
    pub const fn is_angular(self) -> bool {
        matches!(
            self,
            Self::Revolute
                | Self::Continuous
                | Self::Screw
                | Self::Ball
                | Self::Universal
                | Self::Revolute2
                | Self::Gearbox
        )
    }
}
