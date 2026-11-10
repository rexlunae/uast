//! One shape of a rigid body.

use serde::{Deserialize, Serialize};
use uast_core::ShapeKind;

use crate::ShapeRole;

/// One shape a body is drawn or collides as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodyShape {
    /// Byte offset of the element the tree re-types as the `Geometry`.
    pub offset: u64,
    /// `None` when the document names a shape this crate does not know.
    pub kind: Option<ShapeKind>,
    pub role: ShapeRole,
}
