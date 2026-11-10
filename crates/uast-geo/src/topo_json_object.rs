//! One named object of a TopoJSON topology.

use serde::{Deserialize, Serialize};
use uast_core::GeometryKind;

/// A member of a topology's `objects`: its name, its geometry kind (`None` for
/// a null geometry, whose `type` is `null`), how many arcs it references, and
/// whether every reference names an arc the topology has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopoJsonObject {
    pub name: String,
    pub kind: Option<GeometryKind>,
    pub arc_references: usize,
    pub arcs_ok: bool,
}
