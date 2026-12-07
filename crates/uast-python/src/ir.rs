//! Small builders for semantic IR.

use crate::intrinsic::Intrinsic;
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
/// A bytes literal of `text`, each character of which is one byte.
pub(crate) fn bytes(text: &str, span: Span) -> Expression {
    e(
        K::Literal(Literal::Bytes(
            text.chars().map(|c| c as u32 as u8).collect(),
        )),
        span,
    )
}
pub(crate) fn none(span: Span) -> Expression {
    e(K::Literal(Literal::Unit), span)
}
pub(crate) fn int(i: usize, span: Span) -> Expression {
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
/// A call of what the program's name `callee` is where it is called (a
/// built-in such as `type` unless the program binds the name).
pub(crate) fn call(callee: &str, arguments: Vec<Expression>, span: Span) -> Expression {
    invoke(
        name(callee, span),
        arguments.into_iter().map(Argument::Positional).collect(),
        span,
    )
}
/// The intrinsic `which`, by the name it is bound under.
pub(crate) fn intrinsic(which: Intrinsic, span: Span) -> Expression {
    name(which.symbol(), span)
}
/// A call of the intrinsic `which` with `arguments`.
pub(crate) fn run(which: Intrinsic, arguments: Vec<Expression>, span: Span) -> Expression {
    invoke(
        intrinsic(which, span),
        arguments.into_iter().map(Argument::Positional).collect(),
        span,
    )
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

/// A Python binary operator. `%` goes through the intrinsic [`Intrinsic::Mod`], since on
/// a string it formats, which needs the running program.
pub(crate) fn operate(op: BinaryOp, left: Expression, right: Expression, span: Span) -> Expression {
    if op == BinaryOp::Modulo {
        run(Intrinsic::Mod, vec![left, right], span)
    } else {
        binary(op, left, right, span)
    }
}

/// What `target op= value` makes of the target, given the target's value:
/// the built-in for the operator, which changes that value where it is
/// when its type does. `None` for an operator with no augmented
/// assignment.
pub(crate) fn in_place(
    op: BinaryOp,
    current: Expression,
    value: Expression,
    span: Span,
) -> Option<Expression> {
    let builtin = crate::library::in_place::builtin(op)?;
    Some(run(builtin, vec![current, value], span))
}
