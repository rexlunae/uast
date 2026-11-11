use crate::Signedness;
use serde::{Deserialize, Serialize};

/// Numeric spellings are validated by Program::check; strings are decoded values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Literal {
    Integer(String),
    Float(String),
    Boolean(bool),
    String(String),
    /// A string of bytes, not of text (Python's `b"..."`).
    Bytes(Vec<u8>),
    Unit,
    /// A decimal integer of type [`ValueType::Fixed`](crate::ValueType::Fixed) with
    /// these `bits` and `signedness`, which must fit in it.
    Fixed {
        value: String,
        bits: u16,
        signedness: Signedness,
    },
}
