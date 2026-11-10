//! A primitive of a COLLADA mesh.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

use crate::ColladaPrimitiveKind;

/// One `triangles`, `polylist`, `lines` or other primitive element.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColladaPrimitive {
    pub offset: u64,
    pub kind: ColladaPrimitiveKind,
    /// The primitives it declares, its `count`.
    pub count: u64,
    /// The material symbol it binds, `material`.
    pub material: Option<String>,
    pub node: NodeId,
}
