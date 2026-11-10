use super::{DefinitionId, DefinitionSite, Storage};
use serde::{Deserialize, Serialize};

/// One definition of a storage location, in static single assignment form: every use
/// names exactly one definition, and a phi stands where definitions meet.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Definition {
    pub id: DefinitionId,
    pub storage: Storage,
    pub site: DefinitionSite,
    /// The definition this one keeps part of, when it does not replace the whole
    /// storage: a write to a slice of a register (`al` of `rax`), or a guarded
    /// write (Arm's `moveq`), which leaves the old value when the guard is false.
    pub merges: Option<DefinitionId>,
}
