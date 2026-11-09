//! An item a 3MF model builds.

use serde::{Deserialize, Serialize};
use uast_core::{Decimal, NodeId};

/// One build `item`: an object to manufacture, placed by a transform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreeMfItem {
    pub offset: u64,
    pub object_id: u64,
    /// The twelve numbers of the affine transform, row by row of its 4×3
    /// matrix; `None` when the item has none (the identity).
    pub transform: Option<Vec<Decimal>>,
    pub node: NodeId,
}
