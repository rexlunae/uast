use crate::{BinaryOp, Expression, Literal, UnaryOp, ValueType};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpressionKind {
    Literal(Literal),
    Name(String),
    Binary {
        op: BinaryOp,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expression>,
    },
    Call {
        function: String,
        arguments: Vec<Expression>,
    },
    /// `value` as type `to`. Between `Fixed` integers it keeps the low bits when
    /// narrowing and extends by the source's signedness when widening; a Boolean
    /// becomes 0 or 1 and a `Fixed` or `Integer` becomes a Boolean by being nonzero;
    /// an `Integer` must fit the `Fixed` it becomes; a `Pointer` and a `Fixed` trade
    /// bits.
    Convert {
        to: ValueType,
        value: Box<Expression>,
    },
    /// The `value_type` stored at `address`, a `Pointer`.
    Load {
        value_type: ValueType,
        address: Box<Expression>,
    },
}
