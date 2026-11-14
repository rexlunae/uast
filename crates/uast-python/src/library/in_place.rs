//! Augmented assignment: `target op= value`.

use crate::library::helpers::{Outcome, arg, native};
use crate::library::py_set::PySet;
use uast_eval::{Arguments, Exception, Interpreter, Map, Value};
use uast_semantic::BinaryOp;

/// The operators Python has an augmented assignment for.
const OPERATORS: [BinaryOp; 12] = [
    BinaryOp::Add,
    BinaryOp::Subtract,
    BinaryOp::Multiply,
    BinaryOp::Divide,
    BinaryOp::FloorDivide,
    BinaryOp::Modulo,
    BinaryOp::Power,
    BinaryOp::ShiftLeft,
    BinaryOp::ShiftRight,
    BinaryOp::BitAnd,
    BinaryOp::BitOr,
    BinaryOp::BitXor,
];

/// The member a class defines `target op= value` with, as Python names it.
pub(crate) fn method(op: BinaryOp) -> Option<&'static str> {
    use BinaryOp as B;
    Some(match op {
        B::Add => "__iadd__",
        B::Subtract => "__isub__",
        B::Multiply => "__imul__",
        B::Divide => "__itruediv__",
        B::FloorDivide => "__ifloordiv__",
        B::Modulo | B::Remainder => "__imod__",
        B::Power => "__ipow__",
        B::ShiftLeft => "__ilshift__",
        B::ShiftRight => "__irshift__",
        B::BitAnd => "__iand__",
        B::BitOr => "__ior__",
        B::BitXor => "__ixor__",
        _ => return None,
    })
}

/// The built-in a lowered `target op= value` calls with the target's value
/// and `value`: what it gives is what the target is then.
pub(crate) fn builtin(op: BinaryOp) -> Option<String> {
    method(op).map(|method| format!("${method}"))
}

/// Binds those built-ins in `m`.
pub(crate) fn insert(m: &mut Map) {
    for op in OPERATORS {
        let Some(name) = builtin(op) else { continue };
        let body = native(&name, move |i, a| {
            let target = arg(i, &a, 0, "target")?;
            let value = arg(i, &a, 1, "value")?;
            augmented(i, op, &target, &value)
        });
        m.insert_str(&name, body);
    }
}

/// `left op= right`, as Python does it: what the target is then.
///
/// CPython asks, in this order:
///
/// 1. the member a class of the program defines the operation with
///    (`__iadd__`), and when that declines only `left op right` (3 and 5);
/// 2. the types that have the operation as a number's: a dict (`|=`) and a
///    set (`|= &= -= ^=` with a set), and a list (`+=`) when it is the one
///    an object of a class deriving from `list` keeps, since such a class
///    has the list's `+=` in that place;
/// 3. `left op right` through the operands' classes (`__add__`, `__radd__`);
/// 4. a list as a sequence (`+=` with any iterable, `*=`);
/// 5. `left op right` of the values.
///
/// A container that is changed is changed where it is, so that every other
/// name for it sees the change, and the target stays the object it was.
fn augmented(i: &mut Interpreter, op: BinaryOp, left: &Value, right: &Value) -> Outcome {
    // A string formats, whatever the right side's class would answer.
    if let (BinaryOp::Modulo, Value::Str(template)) = (op, left) {
        return crate::library::format::percent(i, template, right);
    }
    if let (BinaryOp::Modulo, Value::Bytes(template)) = (op, left) {
        return crate::library::format::percent_bytes(i, template, right);
    }
    if let Some(result) = i.in_place(op, left, right)? {
        return Ok(result);
    }
    // A class that has the member and declined has said that its object
    // is not changed: what is left is `left op right`.
    if defines(left, op) {
        return i.binary(op, left, right);
    }
    let kept = i.host().unwrap(left);
    let target = kept.as_ref().unwrap_or(left);
    if as_number(i, op, target, right, kept.is_some())? {
        return Ok(left.clone());
    }
    if let Some(result) = i.overloaded(op, left, right)? {
        return Ok(result);
    }
    if as_sequence(i, op, target, right)? {
        return Ok(left.clone());
    }
    i.binary_of_values(op, left, right)
}

/// Whether the class of `left` has a member for `left op= right`.
fn defines(left: &Value, op: BinaryOp) -> bool {
    match (left, method(op)) {
        (Value::Object(object), Some(name)) => object.class.member(name).is_some(),
        _ => false,
    }
}

/// Changes `target` by `op` and `right` where its type has the operation
/// as a number's (see [`augmented`]); whether it did. `derived` says that
/// `target` is what an object of a class deriving from its type keeps.
fn as_number(
    i: &mut Interpreter,
    op: BinaryOp,
    target: &Value,
    right: &Value,
    derived: bool,
) -> Result<bool, Exception> {
    use BinaryOp as B;
    match (target, op) {
        (Value::List(_), B::Add) if derived => change(i, target, "extend", right)?,
        // A mapping or an iterable of pairs, where `|` takes only a dict.
        (Value::Map(map), B::BitOr) if !map.borrow().is_namespace() => {
            change(i, target, "update", right)?;
        }
        (Value::Opaque(_), B::BitOr | B::BitAnd | B::Subtract | B::BitXor) => {
            let other = i.host().unwrap(right);
            let other = other.as_ref().unwrap_or(right);
            // Only with a set: the other side's class is asked otherwise.
            let (Some(set), Some(_)) = (target.opaque::<PySet>(), other.opaque::<PySet>()) else {
                return Ok(false);
            };
            if set.frozen || set.view {
                return Ok(false);
            }
            let result = i.binary_of_values(op, target, other)?;
            let Some(combined) = result.opaque::<PySet>() else {
                return Ok(false);
            };
            let elements = combined.elements.borrow().clone();
            *set.elements.borrow_mut() = elements;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Changes the list `target` by `op` and `right` as a sequence is changed
/// (see [`augmented`]); whether it did.
fn as_sequence(
    i: &mut Interpreter,
    op: BinaryOp,
    target: &Value,
    right: &Value,
) -> Result<bool, Exception> {
    match (target, op) {
        // Any iterable, where `+` takes only a list.
        (Value::List(_), BinaryOp::Add) => change(i, target, "extend", right)?,
        (Value::List(list), BinaryOp::Multiply) => {
            let Value::List(repeated) = i.binary_of_values(op, target, right)? else {
                return Ok(false);
            };
            let elements = repeated.borrow().clone();
            *list.borrow_mut() = elements;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Calls the method `name` of the built-in container `target` with `value`.
fn change(i: &mut Interpreter, target: &Value, name: &str, value: &Value) -> Result<(), Exception> {
    let method = i.member(target, name)?;
    i.call(&method, Arguments::new(vec![value.clone()]))?;
    Ok(())
}
