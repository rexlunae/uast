//! A data source of a COLLADA mesh.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

/// One `source`: an array of values and the accessor that reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColladaSource {
    pub offset: u64,
    pub id: Option<String>,
    /// The elements its accessor reads, `count`; `None` without one.
    pub count: Option<u64>,
    /// The values each element spans, the accessor's `stride`.
    pub stride: u64,
    pub node: NodeId,
}
