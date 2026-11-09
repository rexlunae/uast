//! One IGES directory entry.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

/// A directory entry: two directory lines that name an entity and say
/// where its parameter data is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgesEntry {
    /// Where its first line starts, in bytes.
    pub offset: u64,
    /// The sequence number of its first line, the number other entries use to point at it.
    pub sequence: u64,
    /// The entity type number, such as 110 for a line or 128 for a rational B-spline surface.
    pub entity_type: i64,
    /// The form number, which picks a variant of the type.
    pub form: i64,
    /// The sequence number of its first parameter line.
    pub parameter: i64,
    /// How many parameter lines it has.
    pub parameter_lines: i64,
    /// Its label, up to eight characters, when it has one.
    pub label: Option<String>,
    /// Its `Entry` node.
    pub node: NodeId,
}
