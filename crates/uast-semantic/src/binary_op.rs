use serde::{Deserialize, Serialize};

/// FloorDivide and Modulo round toward negative infinity (Python semantics).
/// And/Or are short-circuit operations on booleans, not truthiness conversions.
///
/// On [`Fixed`](crate::ValueType::Fixed) integers, Add, Subtract and Multiply wrap;
/// Divide and Remainder round toward zero, as machine division does, and dividing by
/// zero or the signed minimum by -1 is undefined. The bitwise operators act on the
/// bits. A shift takes a `Fixed` amount of any width and is undefined for an amount
/// as wide as its left operand or wider; ShiftRight copies the sign bit of a signed
/// operand and shifts in zeros otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    FloorDivide,
    Modulo,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    Remainder,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    /// Raising to a power.
    Power,
    /// Whether the left value is an element of the right (a key of a map,
    /// a substring of a string).
    In,
    NotIn,
    /// Whether both sides are the same object, not only equal values.
    Is,
    IsNot,
}
