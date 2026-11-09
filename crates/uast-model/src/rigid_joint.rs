//! A joint between two rigid bodies.

use serde::{Deserialize, Serialize};
use uast_core::{Decimal, JointKind, Quantity};

/// A joint: how a child body moves against its parent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RigidJoint {
    /// Byte offset of the element the tree re-types as the `Joint`.
    pub offset: u64,
    /// `None` for an MJCF joint that has no name.
    pub name: Option<String>,
    /// The SDFormat model the joint belongs to; `None` in URDF and MJCF.
    pub scope: Option<String>,
    /// `None` when the document names a type this crate does not know.
    pub kind: Option<JointKind>,
    /// The parent body as the document names it; `world` for the world in
    /// SDFormat and MJCF, and `None` for an MJCF joint of a body with no
    /// name.
    pub parent: Option<String>,
    pub child: Option<String>,
    /// The axis as stated, in the joint's frame.
    pub axis: Option<[Decimal; 3]>,
    /// The lower and upper limits, in radians or degrees for an angular
    /// joint and metres for a prismatic one.
    pub lower: Option<Quantity>,
    pub upper: Option<Quantity>,
}
