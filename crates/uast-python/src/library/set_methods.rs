//! The methods and operators of `set` and `frozenset`.

use crate::library::helpers::{Outcome, arg, fail, method};
use crate::library::py_set::PySet;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Map, Value};
use uast_semantic::BinaryOp;

/// A new set holding `elements`.
pub(crate) fn make(elements: Map, frozen: bool) -> Value {
    Value::Opaque(Rc::new(PySet {
        elements: RefCell::new(elements),
        frozen,
        view: false,
    }))
}

/// A dict's `keys()`, holding `keys`.
pub(crate) fn keys_view(keys: Vec<Value>) -> Value {
    let mut elements = Map::new();
    for key in keys {
        let _ = elements.insert(key, Value::None);
    }
    Value::Opaque(Rc::new(PySet {
        elements: RefCell::new(elements),
        frozen: true,
        view: true,
    }))
}

/// The method `name` of the set `value`, bound to it.
pub(crate) fn member(value: &Value, set: &PySet, name: &str) -> Option<Value> {
    let changes = matches!(
        name,
        "add"
            | "discard"
            | "remove"
            | "pop"
            | "clear"
            | "update"
            | "difference_update"
            | "intersection_update"
    );
    if changes && set.frozen {
        return None;
    }
    let body: fn(&mut Interpreter, &PySet, Arguments) -> Outcome = match name {
        "add" => |i, s, a| {
            let v = arg(i, &a, 0, "element")?;
            i.prepare_key(&v)?;
            insert(i, &mut s.elements.borrow_mut(), v)?;
            Ok(Value::None)
        },
        "discard" => |i, s, a| {
            let v = arg(i, &a, 0, "element")?;
            i.prepare_key(&v)?;
            s.elements.borrow_mut().remove(&v).ok();
            Ok(Value::None)
        },
        "remove" => |i, s, a| {
            let v = arg(i, &a, 0, "element")?;
            i.prepare_key(&v)?;
            let removed = s.elements.borrow_mut().remove(&v).ok().flatten();
            match removed {
                Some(_) => Ok(Value::None),
                None => {
                    let shown = crate::library::format::py_repr(i, &v)?;
                    Err(fail(i, ErrorKind::Key, shown))
                }
            }
        },
        "pop" => |i, s, _| {
            let first = s.elements.borrow().keys().into_iter().next();
            match first {
                Some(k) => {
                    s.elements.borrow_mut().remove(&k).ok();
                    Ok(k)
                }
                None => Err(fail(i, ErrorKind::Key, "pop from an empty set")),
            }
        },
        "clear" => |_, s, _| {
            s.elements.borrow_mut().clear();
            Ok(Value::None)
        },
        "update" => |i, s, a| {
            for other in &a.positional {
                for v in i.elements(other)? {
                    insert(i, &mut s.elements.borrow_mut(), v)?;
                }
            }
            Ok(Value::None)
        },
        "difference_update" => |i, s, a| {
            for other in &a.positional {
                for v in i.elements(other)? {
                    s.elements.borrow_mut().remove(&v).ok();
                }
            }
            Ok(Value::None)
        },
        "intersection_update" => |i, s, a| {
            let mut kept = s.elements.borrow().clone();
            for other in &a.positional {
                let other = elements_of(i, other)?;
                kept = combine(&kept, &other, BinaryOp::BitAnd);
            }
            *s.elements.borrow_mut() = kept;
            Ok(Value::None)
        },
        "union" => |i, s, a| fold(i, s, a, BinaryOp::BitOr),
        "intersection" => |i, s, a| fold(i, s, a, BinaryOp::BitAnd),
        "difference" => |i, s, a| fold(i, s, a, BinaryOp::Subtract),
        "symmetric_difference" => |i, s, a| fold(i, s, a, BinaryOp::BitXor),
        "issubset" => |i, s, a| {
            let other = arg(i, &a, 0, "other")?;
            let other = elements_of(i, &other)?;
            Ok(Value::Bool(subset(&s.elements.borrow(), &other)))
        },
        "issuperset" => |i, s, a| {
            let other = arg(i, &a, 0, "other")?;
            let other = elements_of(i, &other)?;
            Ok(Value::Bool(subset(&other, &s.elements.borrow())))
        },
        "isdisjoint" => |i, s, a| {
            let other = arg(i, &a, 0, "other")?;
            let other = elements_of(i, &other)?;
            Ok(Value::Bool(
                combine(&s.elements.borrow(), &other, BinaryOp::BitAnd).is_empty(),
            ))
        },
        "copy" => |_, s, _| Ok(make(s.elements.borrow().clone(), s.frozen)),
        _ => return None,
    };
    Some(method(name, value, move |i, r, a| {
        let Some(s) = r.opaque::<PySet>() else {
            unreachable!()
        };
        body(i, s, a)
    }))
}

fn insert(i: &mut Interpreter, elements: &mut Map, v: Value) -> Result<(), Exception> {
    i.prepare_key(&v)?;
    let kind = v.kind_name();
    elements
        .insert(v, Value::None)
        .map_err(|_| fail(i, ErrorKind::Type, format!("unhashable type: {kind}")))
}

/// The elements of any iterable, as a set's map.
fn elements_of(i: &mut Interpreter, v: &Value) -> Result<Map, Exception> {
    if let Some(s) = v.opaque::<PySet>() {
        return Ok(s.elements.borrow().clone());
    }
    let mut out = Map::new();
    for e in i.elements(v)? {
        insert(i, &mut out, e)?;
    }
    Ok(out)
}

fn fold(i: &mut Interpreter, s: &PySet, a: Arguments, op: BinaryOp) -> Outcome {
    let mut out = s.elements.borrow().clone();
    for other in &a.positional {
        let other = elements_of(i, other)?;
        out = combine(&out, &other, op);
    }
    Ok(make(out, s.frozen))
}

fn subset(a: &Map, b: &Map) -> bool {
    a.keys().iter().all(|k| matches!(b.get(k), Ok(Some(_))))
}

/// `a op b` for the set operators `|`, `&`, `-` and `^`.
fn combine(a: &Map, b: &Map, op: BinaryOp) -> Map {
    let has = |m: &Map, k: &Value| matches!(m.get(k), Ok(Some(_)));
    let mut out = Map::new();
    let mut add = |k: &Value| {
        out.insert(k.clone(), Value::None).ok();
    };
    match op {
        BinaryOp::BitOr => {
            a.keys().iter().for_each(&mut add);
            b.keys().iter().for_each(&mut add);
        }
        BinaryOp::BitAnd => a.keys().iter().filter(|k| has(b, k)).for_each(&mut add),
        BinaryOp::Subtract => a.keys().iter().filter(|k| !has(b, k)).for_each(&mut add),
        _ => {
            a.keys().iter().filter(|k| !has(b, k)).for_each(&mut add);
            b.keys().iter().filter(|k| !has(a, k)).for_each(&mut add);
        }
    }
    out
}

/// A binary operator with a set on either side, or `None` when neither is.
pub(crate) fn binary(
    op: BinaryOp,
    left: &Value,
    right: &Value,
) -> Option<Result<Value, (ErrorKind, String)>> {
    use BinaryOp as B;
    let l = left.opaque::<PySet>();
    let r = right.opaque::<PySet>();
    if let (B::In | B::NotIn, Some(r)) = (op, r) {
        return Some(match r.elements.borrow().get(left) {
            Ok(found) => Ok(Value::Bool(found.is_some() == (op == B::In))),
            Err(_) => Err((
                ErrorKind::Type,
                format!("unhashable type: {}", left.kind_name()),
            )),
        });
    }
    // A dict's keys view takes any iterable in its set operators; a set
    // takes only sets (and views).
    if matches!(op, B::BitOr | B::BitAnd | B::Subtract | B::BitXor) {
        let keys = |v: &Value| -> Option<Map> {
            let elements: Vec<Value> = match v {
                Value::List(l) => l.borrow().clone(),
                Value::Tuple(t) => t.to_vec(),
                _ => return None,
            };
            let mut map = Map::new();
            for e in elements {
                map.insert(e, Value::None).ok()?;
            }
            Some(map)
        };
        match (l, r) {
            (Some(l), None) if l.view => {
                let b = keys(right)?;
                return Some(Ok(make(combine(&l.elements.borrow(), &b, op), false)));
            }
            (None, Some(r)) if r.view => {
                let a = keys(left)?;
                return Some(Ok(make(combine(&a, &r.elements.borrow(), op), false)));
            }
            _ => {}
        }
    }
    let (l, r) = (l?, r?);
    let (a, b) = (l.elements.borrow(), r.elements.borrow());
    Some(Ok(match op {
        B::BitOr | B::BitAnd | B::Subtract | B::BitXor => {
            make(combine(&a, &b, op), l.frozen && !l.view)
        }
        B::Equal => Value::Bool(a.len() == b.len() && subset(&a, &b)),
        B::NotEqual => Value::Bool(!(a.len() == b.len() && subset(&a, &b))),
        B::LessEqual => Value::Bool(subset(&a, &b)),
        B::Less => Value::Bool(a.len() < b.len() && subset(&a, &b)),
        B::GreaterEqual => Value::Bool(subset(&b, &a)),
        B::Greater => Value::Bool(b.len() < a.len() && subset(&b, &a)),
        _ => return None,
    }))
}
