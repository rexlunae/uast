use super::{DefinitionId, Storage, UseKind};
use serde::{Deserialize, Serialize};

/// One use of a storage location by an instruction, and the definition that reaches
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UseSite {
    /// An index into the lifted program's instructions.
    pub instruction: usize,
    pub storage: Storage,
    pub definition: DefinitionId,
    pub kind: UseKind,
}
