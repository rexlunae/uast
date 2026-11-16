//! When the right operand of an operator answers.

use crate::Value;
use std::rc::Rc;
use uast_semantic::BinaryOp;

/// When the right operand of `left op right` is asked what the result is,
/// in a language whose classes have a member for that side
/// ([`Host::operator_method`] with `reflected`).
///
/// The left operand is asked first and the right one when it has no member
/// or declines, except between two objects, where Python's order is kept:
/// a class deriving from the left operand's knows more than it does, and
/// two objects of one class have one answer.
///
/// [`Host::operator_method`]: crate::Host::operator_method
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RightTurn {
    /// After the left operand, when that has no member or declines.
    After,
    /// Before the left operand, and not again after it: the right
    /// operand's class derives from the left one's and says its side of
    /// the operator anew (or, for a comparison, derives from it at all).
    Before,
    /// Not at all: both operands are of one class, whose member for the
    /// left side has answered for it. A comparison is still asked from the
    /// right, since each side has its own question there.
    Never,
}

impl RightTurn {
    /// When `right` is asked for `left op right`, `reflected` being the
    /// member its class answers with.
    pub(crate) fn of(op: BinaryOp, left: &Value, right: &Value, reflected: &str) -> Self {
        let (Value::Object(l), Value::Object(r)) = (left, right) else {
            return Self::After;
        };
        let comparison = matches!(
            op,
            BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
        );
        if Rc::ptr_eq(&l.class, &r.class) {
            return if comparison { Self::After } else { Self::Never };
        }
        if !r.class.derives(&l.class) {
            return Self::After;
        }
        if comparison {
            return Self::Before;
        }
        match (r.class.member(reflected), l.class.member(reflected)) {
            (Some(theirs), Some(ours)) if theirs.same(&ours) => Self::After,
            (Some(_), _) => Self::Before,
            (None, _) => Self::After,
        }
    }
}
