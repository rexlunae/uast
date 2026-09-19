use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileAttribute {
    ReadOnly,
    Hidden,
    System,
    Archive,
    Compressed,
    Encrypted,
    Sparse,
    Immutable,
    AppendOnly,
}
