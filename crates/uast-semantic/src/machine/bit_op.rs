use serde::{Deserialize, Serialize};

/// An operation on two bit-vectors of one width, giving a result of that width.
///
/// Arithmetic wraps. Signedness is part of the operation where it changes the result
/// (division, remainder, right shift), as it is in machine code, because the bits do
/// not carry it. A shift amount is the right operand, at the same width, read as
/// unsigned; shifting by the width or more gives zero (or, for an arithmetic right
/// shift, copies of the sign bit), as SMT-LIB's bit-vector shifts do. Instruction sets
/// that take the amount modulo the width (x86, RISC-V) mask it in their transfers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BitOp {
    Add,
    Subtract,
    Multiply,
    UnsignedDivide,
    SignedDivide,
    UnsignedRemainder,
    SignedRemainder,
    And,
    Or,
    Xor,
    ShiftLeft,
    /// A right shift filling with zeros.
    LogicalShiftRight,
    /// A right shift filling with the sign bit.
    ArithmeticShiftRight,
    RotateRight,
}
