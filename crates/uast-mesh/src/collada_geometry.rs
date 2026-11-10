//! A geometry a COLLADA document defines.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

use crate::{ColladaPrimitive, ColladaSource};

/// One `geometry` with a `mesh`: its sources and its primitives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColladaGeometry {
    pub offset: u64,
    pub id: Option<String>,
    pub name: Option<String>,
    pub sources: Vec<ColladaSource>,
    pub primitives: Vec<ColladaPrimitive>,
    pub node: NodeId,
}
