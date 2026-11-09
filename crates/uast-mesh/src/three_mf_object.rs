//! An object a 3MF model defines.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

use crate::ThreeMfObjectType;

/// One `object`: a mesh, or components placing other objects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreeMfObject {
    pub offset: u64,
    pub id: u64,
    pub object_type: ThreeMfObjectType,
    pub name: Option<String>,
    pub vertices: usize,
    pub triangles: usize,
    /// The objects its components place, by id.
    pub components: Vec<u64>,
    pub node: NodeId,
}
