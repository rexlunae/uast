use serde::{Deserialize, Serialize};

/// An operation on one bit-vector, giving a result of its width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnaryBitOp {
    /// Bitwise complement.
    Not,
    /// Two's-complement negation.
    Negate,
    /// The bytes in reverse order (x86 `bswap`, Arm `rev`, RISC-V `rev8`): what
    /// converts a value between byte orders.
    ByteSwap,
}
