use serde::{Deserialize, Serialize};

/// The empty object `{}` that marks, in a kind row, an attribute whose value
/// is the node's own source text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CompactSourceMarker {}
