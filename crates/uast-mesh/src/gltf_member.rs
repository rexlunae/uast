//! One member of a JSON object, as the glTF reader sees it.

use uast_core::NodeId;

/// One member of a JSON object: its decoded key and its value node.
pub(crate) struct Member {
    pub(crate) key: String,
    pub(crate) value: NodeId,
}
