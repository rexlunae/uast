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
/// A class that defines the operation changes its object, and one that
/// does not has `left op right` through the operands' classes. A list, a
/// set or a dict (or the one an object of a class deriving from it keeps)
/// is changed where it is, so that every other name for it sees the change.
/// Anything else is `left op right`.
fn augmented(i: &mut Interpreter, op: BinaryOp, left: &Value, right: &Value) -> Outcome {
    use BinaryOp as B;
    // A string formats, whatever the right side's class would answer.
    if let (B::Modulo, Value::Str(template)) = (op, left) {
        return crate::library::format::percent(i, template, right);
    }
    if let Some(result) = i.in_place(op, left, right)? {
        return Ok(result);
    }
    let kept = i.host().unwrap(left);
    let target = kept.as_ref().unwrap_or(left);
    match (target, op) {
        // Any iterable, where `+` takes only a list.
        (Value::List(_), B::Add) => {
            change(i, target, "extend", right)?;
            Ok(left.clone())
        }
        (Value::List(list), B::Multiply) => {
            let result = i.binary_of_values(op, target, right)?;
            let Value::List(repeated) = &result else {
                return Ok(result);
            };
            let elements = repeated.borrow().clone();
            *list.borrow_mut() = elements;
            Ok(left.clone())
        }
        // A mapping or an iterable of pairs, where `|` takes only a dict.
        (Value::Map(map), B::BitOr) if !map.borrow().is_namespace() => {
            change(i, target, "update", right)?;
            Ok(left.clone())
        }
        (Value::Opaque(_), B::BitOr | B::BitAnd | B::Subtract | B::BitXor) => {
            let other = i.host().unwrap(right);
            let other = other.as_ref().unwrap_or(right);
            let result = i.binary_of_values(op, target, other)?;
            match (target.opaque::<PySet>(), result.opaque::<PySet>()) {
                (Some(set), Some(combined))
                    if !set.frozen && !set.view && other.opaque::<PySet>().is_some() =>
                {
                    let elements = combined.elements.borrow().clone();
                    *set.elements.borrow_mut() = elements;
                    Ok(left.clone())
                }
                _ => Ok(result),
            }
        }
        _ => i.binary_of_values(op, left, right),
    }
}

/// Calls the method `name` of the built-in container `target` with `value`.
fn change(i: &mut Interpreter, target: &Value, name: &str, value: &Value) -> Result<(), Exception> {
    let method = i.member(target, name)?;
    i.call(&method, Arguments::new(vec![value.clone()]))?;
    Ok(())
}
