//! One shard of a checkpoint: a file and the name it is addressed by.

use serde::{Deserialize, Serialize};

use crate::SafetensorsFile;

/// One file of a sharded checkpoint.
///
/// The name is the file's *name*, not its path: it is what the index's `weight_map` holds and
/// how the set answers "which shard holds this tensor", so it has to be the same string in both
/// places or the two cannot be checked against each other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafetensorsShard {
    /// The file's name, as the index spells it.
    pub name: String,
    /// What the file declares.
    pub file: SafetensorsFile,
}
