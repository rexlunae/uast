use serde::{Deserialize, Serialize};

/// How the bits of a [`ValueType::Fixed`](crate::ValueType::Fixed) integer are read:
/// as two's complement or as a plain binary number. Comparison, division, remainder,
/// right shift and widening follow it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Signedness {
    Signed,
    Unsigned,
}
