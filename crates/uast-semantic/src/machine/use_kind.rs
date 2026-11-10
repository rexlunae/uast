use serde::{Deserialize, Serialize};

/// Why an instruction uses a storage location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UseKind {
    /// The instruction's transfers, guard or target read it.
    Read,
    /// A call may read it: an argument register of the calling convention.
    CallArgument,
    /// A return hands it to the caller: the result register.
    ReturnValue,
}
