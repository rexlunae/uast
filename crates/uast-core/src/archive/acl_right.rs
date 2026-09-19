use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AclRight {
    Read,
    Write,
    Execute,
    ListDirectory,
    ReadAttributes,
    WriteAttributes,
    Delete,
    ChangePermissions,
    TakeOwnership,
}
