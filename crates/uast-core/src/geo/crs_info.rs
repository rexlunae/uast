//! What the built-in table knows about a coordinate reference system.

use super::{AxisOrder, CrsKind};
use serde::{Deserialize, Serialize};

/// The facts about a CRS a reader needs to say what a file's coordinates mean:
/// its name, what its ordinates measure, and the order of its axes.
///
/// The table behind [`CrsId::info`](super::CrsId::info) covers the systems most
/// files use. A code it does not know is still a well-formed reference; only its
/// facts are unknown.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CrsInfo {
    pub name: String,
    pub kind: CrsKind,
    pub axis_order: AxisOrder,
}
