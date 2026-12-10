//! The operations on two sets that make a third.

use crate::library::bit_op::BitOp;

/// What `a | b`, `a & b`, `a ^ b` and `a - b` of sets, and the methods
/// `union`, `intersection`, `symmetric_difference` and `difference`, make.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SetOp {
    Union,
    Intersection,
    Difference,
    SymmetricDifference,
}

impl SetOp {
    /// Whether an element of the left set is in the result, given whether
    /// the right set has it.
    pub(crate) const fn keeps_left(self, in_right: bool) -> bool {
        match self {
            Self::Union => true,
            Self::Intersection => in_right,
            Self::Difference | Self::SymmetricDifference => !in_right,
        }
    }

    /// Whether the elements only the right set has are in the result.
    pub(crate) const fn keeps_right_only(self) -> bool {
        matches!(self, Self::Union | Self::SymmetricDifference)
    }
}

impl From<BitOp> for SetOp {
    fn from(op: BitOp) -> Self {
        match op {
            BitOp::And => Self::Intersection,
            BitOp::Or => Self::Union,
            BitOp::Xor => Self::SymmetricDifference,
        }
    }
}
