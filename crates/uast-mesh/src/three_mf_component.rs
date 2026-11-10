//! A component of a 3MF object.

use serde::{Deserialize, Serialize};
use uast_core::{Decimal, NodeId};

/// One `component`: another object placed inside this one by a transform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreeMfComponent {
    pub offset: u64,
    pub object_id: u64,
    /// The twelve numbers of the affine transform, row by row of its 4×3
    /// matrix; `None` when the component has none (the identity).
    pub transform: Option<Vec<Decimal>>,
    pub node: NodeId,
}
