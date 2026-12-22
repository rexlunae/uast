use serde::{Deserialize, Serialize};

/// An IEEE-754 binary floating-point format, used for
/// [`ValueType::Complex`](crate::ValueType::Complex) and
/// [`ValueType::FloatVector`](crate::ValueType::FloatVector).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FloatFormat {
    /// IEEE-754 binary16 (2 bytes).
    F16,
    /// IEEE-754 binary32 (4 bytes).
    F32,
    /// IEEE-754 binary64 (8 bytes).
    F64,
    /// IEEE-754 binary128 (16 bytes).
    F128,
}

impl FloatFormat {
    /// Width in bits.
    pub const fn bits(self) -> u16 {
        match self {
            Self::F16 => 16,
            Self::F32 => 32,
            Self::F64 => 64,
            Self::F128 => 128,
        }
    }

    /// Size and natural alignment in bytes.
    pub const fn bytes(self) -> u64 {
        (self.bits() as u64) / 8
    }
}
