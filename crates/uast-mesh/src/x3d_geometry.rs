//! A geometry node of an X3D scene.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

use crate::X3dGeometryKind;

/// One geometry node, with the points its `Coordinate` holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct X3dGeometry {
    pub offset: u64,
    pub kind: X3dGeometryKind,
    /// The name it is defined under, `DEF`.
    pub def: Option<String>,
    /// The points of its `Coordinate`, directly or through `USE`; `None`
    /// without one.
    pub points: Option<u64>,
    pub node: NodeId,
}
