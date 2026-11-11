//! What the host adds to values: the methods of Python's built-in types,
//! operators on sets, and iterating the library's own values.

use crate::library::container_methods::{list_member, map_member, tuple_member};
use crate::library::helpers::method;
use crate::library::py_arg_parser::PyArgParser;
use crate::library::py_file::PyFile;
use crate::library::py_iter::PyIter;
use crate::library::py_match::PyMatch;
use crate::library::py_pattern::PyPattern;
use crate::library::py_set::PySet;
use crate::library::python_host::PythonHost;
use crate::library::super_proxy::SuperProxy;
use crate::library::{
    argparse_module, bytes_methods, file_methods, re_module, set_methods, str_methods,
};
use std::rc::Rc;
use uast_eval::{BoundMethod, Class, ErrorKind, Value};
use uast_semantic::BinaryOp;

/// The member `name` of `value` that Python gives it.
pub(crate) fn member(host: &mut PythonHost, value: &Value, name: &str) -> Option<Value> {
    match value {
        Value::Str(s) => str_methods::member(s, name),
        Value::Bytes(b) => bytes_methods::member(b, name),
        Value::List(l) => list_member(l, name),
        Value::Tuple(t) => host.named.member(t, name).or_else(|| tuple_member(t, name)),
        Value::Map(m) => map_member(m, name),
        Value::Int(n) => match name {
            "real" | "numerator" => Some(Value::Int(*n)),
            "imag" => Some(Value::Int(0)),
            "denominator" => Some(Value::Int(1)),
            "bit_length" => {
                let n = *n;
                Some(method(name, value, move |_, _, _| {
                    Ok(Value::Int(i128::from(
                        128 - n.unsigned_abs().leading_zeros(),
                    )))
                }))
            }
            _ => None,
        },
        Value::Float(f) => match name {
            "real" => Some(Value::Float(*f)),
            "imag" => Some(Value::Float(0.0)),
            "is_integer" => {
                let f = *f;
                Some(method(name, value, move |_, _, _| {
                    Ok(Value::Bool(f.is_finite() && f.fract() == 0.0))
                }))
            }
            _ => None,
        },
        Value::Object(o) => match name {
            "__class__" => Some(Value::Class(o.class.clone())),
            "__dict__" => Some(Value::map(o.fields.borrow().clone())),
            _ => None,
        },
        Value::Class(c) => match name {
            "__name__" | "__qualname__" => Some(Value::str(&*c.name)),
            "__bases__" => Some(Value::tuple(
                c.bases.iter().cloned().map(Value::Class).collect(),
            )),
            "__mro__" => Some(Value::tuple(
                order(c).into_iter().map(Value::Class).collect(),
            )),
            _ => None,
        },
        Value::Native(n) => match name {
            "__name__" | "__qualname__" => Some(Value::str(&*n.name)),
            _ => None,
        },
        Value::Function(c) => match name {
            "__name__" | "__qualname__" => {
                let full = c.name();
                // Synthetic names carry a `#n`; nested ones a path.
                let short = full.rsplit(['.', '#']).next().unwrap_or(full);
                Some(Value::str(short))
            }
            _ => None,
        },
        Value::Opaque(_) => {
            if let Some(set) = value.opaque::<PySet>() {
                set_methods::member(value, set, name)
            } else if value.opaque::<PyFile>().is_some() {
                file_methods::member(value, name)
            } else if value.opaque::<PyIter>().is_some() {
                match name {
                    "__iter__" => Some(method(name, value, |_, r, _| Ok(r.clone()))),
                    _ => None,
                }
            } else if value.opaque::<PyArgParser>().is_some() {
                argparse_module::parser_member(value, name)
            } else if let Some(p) = value.opaque::<PyPattern>() {
                re_module::pattern_member(value, p, name)
            } else if let Some(m) = value.opaque::<PyMatch>() {
                re_module::match_member(value, m, name)
            } else if let Some(proxy) = value.opaque::<SuperProxy>() {
                after(proxy, name)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// A class and its bases, in the order Python looks members up: depth
/// first, left to right, each class after every class that derives from it.
fn order(class: &Rc<Class>) -> Vec<Rc<Class>> {
    fn walk(c: &Rc<Class>, out: &mut Vec<Rc<Class>>) {
        out.push(c.clone());
        for base in &c.bases {
            walk(base, out);
        }
    }
    let mut all = vec![];
    walk(class, &mut all);
    let mut out: Vec<Rc<Class>> = vec![];
    for (n, c) in all.iter().enumerate() {
        if !all[n + 1..].iter().any(|later| Rc::ptr_eq(later, c)) {
            out.push(c.clone());
        }
    }
    out
}

/// `super(class, object).name`: the member from the classes after `class`
/// in the object's order, bound to the object.
fn after(proxy: &SuperProxy, name: &str) -> Option<Value> {
    let start = match &proxy.object {
        Value::Object(o) => o.class.clone(),
        Value::Class(c) => c.clone(),
        _ => return None,
    };
    let order = order(&start);
    let at = order.iter().position(|c| Rc::ptr_eq(c, &proxy.class))?;
    for class in &order[at + 1..] {
        let Some(found) = class.members.borrow().get_str(name) else {
            continue;
        };
        let binds = match &found {
            Value::Function(_) => true,
            Value::Native(n) => n.binds,
            _ => false,
        };
        return Some(if binds && matches!(proxy.object, Value::Object(_)) {
            Value::Method(Rc::new(BoundMethod {
                receiver: proxy.object.clone(),
                function: found,
            }))
        } else {
            found
        });
    }
    None
}

/// Operators the evaluator leaves to Python.
pub(crate) fn binary(
    op: BinaryOp,
    left: &Value,
    right: &Value,
) -> Option<Result<Value, (ErrorKind, String)>> {
    if let Some(result) = set_methods::binary(op, left, right) {
        return Some(result);
    }
    match (op, right) {
        (BinaryOp::In | BinaryOp::NotIn, Value::Opaque(_)) => {
            let elements = iterate(right)?;
            let found = elements.iter().any(|e| uast_eval::equal(e, left));
            Some(Ok(Value::Bool(found == (op == BinaryOp::In))))
        }
        _ => None,
    }
}

/// The elements of the library's own iterable values.
pub(crate) fn iterate(value: &Value) -> Option<Vec<Value>> {
    if let Some(set) = value.opaque::<PySet>() {
        return Some(set.elements.borrow().keys());
    }
    if let Some(it) = value.opaque::<PyIter>() {
        let mut at = it.next.borrow_mut();
        let rest = it.elements[(*at).min(it.elements.len())..].to_vec();
        *at = it.elements.len();
        return Some(rest);
    }
    if let Some(file) = value.opaque::<PyFile>() {
        let mut lines = vec![];
        while let Some(line) = file.next_line() {
            lines.push(file.read_value(line));
        }
        return Some(lines);
    }
    None
}

/// The member a class defines a binary operator with, as Python names it.
pub(crate) fn operator_method(op: BinaryOp, reflected: bool) -> Option<&'static str> {
    use BinaryOp as B;
    Some(match (op, reflected) {
        (B::Add, false) => "__add__",
        (B::Add, true) => "__radd__",
        (B::Subtract, false) => "__sub__",
        (B::Subtract, true) => "__rsub__",
        (B::Multiply, false) => "__mul__",
        (B::Multiply, true) => "__rmul__",
        (B::Divide, false) => "__truediv__",
        (B::Divide, true) => "__rtruediv__",
        (B::FloorDivide, false) => "__floordiv__",
        (B::FloorDivide, true) => "__rfloordiv__",
        (B::Modulo | B::Remainder, false) => "__mod__",
        (B::Modulo | B::Remainder, true) => "__rmod__",
        (B::Power, false) => "__pow__",
        (B::Power, true) => "__rpow__",
        (B::ShiftLeft, false) => "__lshift__",
        (B::ShiftLeft, true) => "__rlshift__",
        (B::ShiftRight, false) => "__rshift__",
        (B::ShiftRight, true) => "__rrshift__",
        (B::BitAnd, false) => "__and__",
        (B::BitAnd, true) => "__rand__",
        (B::BitOr, false) => "__or__",
        (B::BitOr, true) => "__ror__",
        (B::BitXor, false) => "__xor__",
        (B::BitXor, true) => "__rxor__",
        (B::Equal, _) => "__eq__",
        (B::NotEqual, _) => "__ne__",
        // Reflected comparisons swap: `a < b` is `b > a`.
        (B::Less, false) | (B::Greater, true) => "__lt__",
        (B::Greater, false) | (B::Less, true) => "__gt__",
        (B::LessEqual, false) | (B::GreaterEqual, true) => "__le__",
        (B::GreaterEqual, false) | (B::LessEqual, true) => "__ge__",
        (B::In, _) => "__contains__",
        _ => return None,
    })
}
