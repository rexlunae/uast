//! A rigid body of a robot or mechanism.

use serde::{Deserialize, Serialize};
use uast_core::Quantity;

use crate::{BodyShape, InertiaTensor};

/// A rigid body: a URDF or SDFormat link, an MJCF body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RigidBody {
    /// Byte offset of the element the tree re-types as the `Body`.
    pub offset: u64,
    /// `None` for an MJCF body that has no name.
    pub name: Option<String>,
    /// The SDFormat model the body belongs to, as a `::` path for a nested
    /// model; `None` in URDF and MJCF.
    pub scope: Option<String>,
    /// The stated mass in kilograms; `None` when the document leaves it to
    /// be worked out (MJCF from its geoms) or to a default.
    pub mass: Option<Quantity>,
    pub inertia: Option<InertiaTensor>,
    pub shapes: Vec<BodyShape>,
}
