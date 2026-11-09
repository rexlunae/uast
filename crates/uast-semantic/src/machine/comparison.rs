use serde::{Deserialize, Serialize};

/// A comparison of two bit-vectors of one width, giving one bit.
///
/// Ordering comparisons say whether they read the bits as signed or unsigned, because
/// machine code decides that per instruction (`jl` against `jb`, `slt` against `sltu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    Equal,
    NotEqual,
    UnsignedLess,
    UnsignedLessOrEqual,
    SignedLess,
    SignedLessOrEqual,
}
