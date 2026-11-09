//! The type of a dBASE field.

use serde::{Deserialize, Serialize};

/// What a field holds, by the letter its descriptor writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DbfFieldType {
    /// `C`: text, padded with spaces.
    Character,
    /// `N`: a decimal number written as text, right-aligned.
    Numeric,
    /// `F`: a floating-point number written as text.
    Float,
    /// `L`: T, Y, F, N, or `?` for unknown.
    Logical,
    /// `D`: a date as YYYYMMDD.
    Date,
    /// `M`: a block number in a `.dbt` memo file.
    Memo,
    /// Any other letter, kept as written.
    Other(u8),
}

impl DbfFieldType {
    /// The type a descriptor's letter names.
    pub const fn of_code(code: u8) -> Self {
        match code {
            b'C' => Self::Character,
            b'N' => Self::Numeric,
            b'F' => Self::Float,
            b'L' => Self::Logical,
            b'D' => Self::Date,
            b'M' => Self::Memo,
            other => Self::Other(other),
        }
    }

    /// The letter a descriptor writes.
    pub const fn code(self) -> u8 {
        match self {
            Self::Character => b'C',
            Self::Numeric => b'N',
            Self::Float => b'F',
            Self::Logical => b'L',
            Self::Date => b'D',
            Self::Memo => b'M',
            Self::Other(code) => code,
        }
    }
}
