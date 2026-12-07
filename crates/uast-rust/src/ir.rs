//! Small builders for semantic IR.

use crate::intrinsic::Intrinsic;
use crate::intrinsic_keyword::IntrinsicKeyword;
use uast_core::Span;
use uast_semantic::{
    Argument, BinaryOp, Expression, ExpressionKind as K, Literal, Statement, ValueType,
};

pub(crate) fn e(kind: K, span: Span) -> Expression {
    Expression::new(kind, span)
}
pub(crate) fn name(n: &str, span: Span) -> Expression {
    e(K::Name(n.into()), span)
}
pub(crate) fn string(s: &str, span: Span) -> Expression {
    e(K::Literal(Literal::String(s.into())), span)
}
pub(crate) fn bytes(value: Vec<u8>, span: Span) -> Expression {
    e(K::Literal(Literal::Bytes(value)), span)
}
pub(crate) fn none(span: Span) -> Expression {
    e(K::Literal(Literal::Unit), span)
}
pub(crate) fn int(i: i128, span: Span) -> Expression {
    e(K::Literal(Literal::Integer(i.to_string())), span)
}
pub(crate) fn binary(op: BinaryOp, left: Expression, right: Expression, span: Span) -> Expression {
    e(
        K::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span,
    )
}
pub(crate) fn field(value: Expression, f: &str, span: Span) -> Expression {
    e(
        K::Field {
            value: Box::new(value),
            field: f.into(),
        },
        span,
    )
}
pub(crate) fn index(value: Expression, i: Expression, span: Span) -> Expression {
    e(
        K::Index {
            value: Box::new(value),
            index: Box::new(i),
        },
        span,
    )
}
pub(crate) fn invoke(callee: Expression, arguments: Vec<Argument>, span: Span) -> Expression {
    e(
        K::Invoke {
            callee: Box::new(callee),
            arguments,
        },
        span,
    )
}
/// The runtime function `which`, as the IR names it: `$add`.
pub(crate) fn intrinsic(which: Intrinsic, span: Span) -> Expression {
    e(K::Name(which.to_string()), span)
}
/// A call of the runtime function `which` with these arguments in order.
pub(crate) fn call(which: Intrinsic, arguments: Vec<Expression>, span: Span) -> Expression {
    invoke(
        intrinsic(which, span),
        arguments.into_iter().map(Argument::Positional).collect(),
        span,
    )
}
/// The keyword argument only the lowering passes, `keyword = value`.
pub(crate) fn keyword(keyword: IntrinsicKeyword, value: Expression) -> Argument {
    Argument::Keyword(keyword.as_str().into(), value)
}
pub(crate) fn list(elements: Vec<Expression>, span: Span) -> Expression {
    e(
        K::Sequence {
            value_type: ValueType::Dynamic,
            elements,
        },
        span,
    )
}
pub(crate) fn let_(n: &str, value: Expression, span: Span) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(ValueType::Dynamic),
        value,
        span,
    }
}
pub(crate) fn assign(n: &str, value: Expression, span: Span) -> Statement {
    Statement::Assign {
        name: n.into(),
        value,
        span,
    }
}

pub(crate) fn bool_(b: bool, span: Span) -> Expression {
    e(K::Literal(Literal::Boolean(b)), span)
}
pub(crate) fn not(value: Expression, span: Span) -> Expression {
    e(
        K::Unary {
            op: uast_semantic::UnaryOp::Not,
            operand: Box::new(value),
        },
        span,
    )
}
pub(crate) fn and(left: Expression, right: Expression, span: Span) -> Expression {
    binary(BinaryOp::And, left, right, span)
}
pub(crate) fn tuple(elements: Vec<Expression>, span: Span) -> Expression {
    e(K::Tuple { elements }, span)
}
pub(crate) fn function(n: &str, span: Span) -> Expression {
    e(K::Function { name: n.into() }, span)
}
pub(crate) fn evaluate(value: Expression) -> Statement {
    Statement::Evaluate { value }
}
pub(crate) fn if_(
    condition: Expression,
    then_body: Vec<Statement>,
    else_body: Vec<Statement>,
) -> Statement {
    Statement::If {
        condition,
        then_body,
        else_body,
    }
}
/// The statements of `body` in a scope of their own, so the names they
/// bind end with them.
pub(crate) fn scoped(body: Vec<Statement>, span: Span) -> Statement {
    if_(bool_(true, span), body, vec![])
}
