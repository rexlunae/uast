//! How Python's own types answer their side of an operator, for an operand
//! of one of them or an object of a class deriving from one whose class
//! says nothing itself of that side.

use crate::library::py_set::PySet;
use uast_eval::{BinaryOp, Inherited, Value};

/// How `own` answers its side of `op` with `other` on the other side
/// (`right` when `own` is the right operand), as CPython's type slots do.
///
/// A number takes a number no wider than itself: an int's operators take
/// no float (CPython's `long_add` declines one), a float's take an int,
/// and a float has no bitwise operators or shifts at all (`2.5 & I(2)`
/// asks the int subclass's `__rand__`). A dict's `|` and comparisons take a
/// dict, a set's operators a set, a dict's keys view's operators any
/// iterable (and refuse what is not one themselves), and a sequence
/// compares with a sequence of its kind. A sequence concatenates
/// from the left only, and repeats from either side, once both operands'
/// classes have declined; a string or bytes formats with `%` from the left,
/// and from the right only a string or bytes of its kind.
pub(crate) fn inherited(op: BinaryOp, own: &Value, other: &Value, right: bool) -> Inherited {
    use BinaryOp as B;
    let comparison = matches!(
        op,
        B::Equal | B::NotEqual | B::Less | B::LessEqual | B::Greater | B::GreaterEqual
    );
    let takes = |yes: bool| {
        if yes {
            Inherited::Takes
        } else {
            Inherited::Declines
        }
    };
    match own {
        Value::Bool(_) | Value::Int(_) | Value::Float(_) => {
            let bitwise = matches!(
                op,
                B::BitAnd | B::BitOr | B::BitXor | B::ShiftLeft | B::ShiftRight
            );
            let float = matches!(own, Value::Float(_));
            takes(
                !(float && bitwise)
                    && matches!((width(own), width(other)), (Some(a), Some(b)) if b <= a),
            )
        }
        Value::Str(_) | Value::Bytes(_) if op == B::Modulo => {
            takes(!right || same_kind(own, other))
        }
        Value::Str(_) | Value::Bytes(_) | Value::List(_) | Value::Tuple(_) => match op {
            B::Add if !right => Inherited::Last,
            B::Multiply => Inherited::Last,
            _ if comparison => takes(same_kind(own, other)),
            _ => Inherited::Declines,
        },
        Value::Map(_) => {
            takes(matches!(op, B::BitOr | B::Equal | B::NotEqual) && matches!(other, Value::Map(_)))
        }
        Value::Opaque(_) if own.opaque::<PySet>().is_some() => {
            let set_operator = matches!(op, B::BitOr | B::BitAnd | B::Subtract | B::BitXor);
            let view = own.opaque::<PySet>().is_some_and(|set| set.view);
            let set = other.opaque::<PySet>().is_some();
            takes((set_operator && (set || view)) || (comparison && set))
        }
        Value::None => Inherited::Declines,
        _ => Inherited::Last,
    }
}

/// How wide a number is: an int (or bool) is narrower than a float.
fn width(value: &Value) -> Option<u8> {
    match value {
        Value::Bool(_) | Value::Int(_) => Some(0),
        Value::Float(_) => Some(1),
        _ => None,
    }
}

/// Whether `a` and `b` are values of one kind (two strings, two lists).
fn same_kind(a: &Value, b: &Value) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}
