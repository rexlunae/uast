use serde::{Deserialize, Serialize};

/// Negate wraps on a [`Fixed`](crate::ValueType::Fixed) integer; BitNot flips each of
/// its bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnaryOp {
    Negate,
    Not,
    BitNot,
}
