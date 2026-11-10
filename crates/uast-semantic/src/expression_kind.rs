use crate::{BinaryOp, Expression, Literal, Place, UnaryOp, ValueType};
use serde::{Deserialize, Serialize};
use uast_core::ByteOrder;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpressionKind {
    Literal(Literal),
    /// A local binding or parameter, or else a [`Global`](crate::Global).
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
    /// The `value_type` stored at `address`, a `Pointer`, its bytes in `order`. The
    /// order is stated exactly when the value is wider than one byte (spec 0001 §4.4).
    Load {
        value_type: ValueType,
        address: Box<Expression>,
        order: Option<ByteOrder>,
    },
    /// The `field` of a record value.
    Field {
        value: Box<Expression>,
        field: String,
    },
    /// The element at `index`, a `Fixed` integer, of an array value. An index
    /// outside the array stops the program.
    Index {
        value: Box<Expression>,
        index: Box<Expression>,
    },
    /// A record of `value_type` holding these fields, each named at most once
    /// and in the record's order; the fields not named are zero. A union
    /// (an overlapping record) names at most one.
    Record {
        value_type: ValueType,
        fields: Vec<(String, Expression)>,
    },
    /// An array of `value_type` holding these elements at these indices, in
    /// increasing order; the elements not given are zero.
    Array {
        value_type: ValueType,
        elements: Vec<(u64, Expression)>,
    },
    /// The value of `value_type` whose bytes are all zero: `0`, `false`, the
    /// null pointer, or a record or array of those.
    Zero(ValueType),
    /// The `Pointer` to a place. The place stays where it is for as long as
    /// its variable is in scope (for a global, always), and reading or writing
    /// it through the pointer is reading or writing the variable.
    Address(Place),
}
