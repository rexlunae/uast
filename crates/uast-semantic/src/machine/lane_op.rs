use super::{BitOp, Comparison};
use serde::{Deserialize, Serialize};

/// What [`Value::Lanes`](super::Value::Lanes) does to each lane: SIMD
/// instructions (x86's `paddd`, `pcmpgtb`, `psrld`; Arm's `add v0.4s`) apply one
/// operation to every lane of a register at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneOp {
    /// The operation on each pair of lanes; a shift shifts every lane by one
    /// amount.
    Bit(BitOp),
    /// The comparison of each pair of lanes, giving the lane all ones where it
    /// holds and zero where it does not.
    Compare(Comparison),
}

impl LaneOp {
    /// Whether the operation is a shift, whose right operand is one amount for
    /// every lane rather than a vector.
    pub fn is_shift(self) -> bool {
        matches!(
            self,
            Self::Bit(BitOp::ShiftLeft | BitOp::LogicalShiftRight | BitOp::ArithmeticShiftRight)
        )
    }

    /// Whether the operation reads its lanes as signed.
    pub fn is_signed(self) -> bool {
        matches!(
            self,
            Self::Bit(BitOp::ArithmeticShiftRight)
                | Self::Compare(Comparison::SignedLess | Comparison::SignedLessOrEqual)
        )
    }
}
