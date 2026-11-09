//! A geometry issue and the node it belongs to.

use serde::{Deserialize, Serialize};
use uast_core::{GeometryIssue, NodeId};

/// An issue found in one geometry of a tree: the geometry's node, and the issue,
/// whose path leads from that node down to the part that breaks the rule.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LocatedIssue {
    pub geometry: NodeId,
    pub issue: GeometryIssue,
}
