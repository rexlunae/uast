use serde::{Deserialize, Serialize};

/// How a value of some type sits in memory: its size and alignment in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Layout {
    pub size: u64,
    pub align: u64,
}
