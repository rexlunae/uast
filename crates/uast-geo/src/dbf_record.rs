//! One record of a dBASE table.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

/// A record: its node, whose children are its values in field order, and
/// whether it is marked deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DbfRecord {
    pub node: NodeId,
    /// A deleted record stays in the file until the table is packed; a
    /// shapefile's record of the same number is deleted with it.
    pub deleted: bool,
}
