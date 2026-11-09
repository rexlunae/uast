use serde::{Deserialize, Serialize};
/// FloorDivide and Modulo round toward negative infinity (Python semantics).
/// And/Or are short-circuit operations on booleans, not truthiness conversions.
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
}
