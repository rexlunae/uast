//! The methods and operators of `set` and `frozenset`.

use crate::library::helpers::{Outcome, arg, fail, method};
use crate::library::py_set::PySet;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Fault, Interpreter, Key, Map, Value};
use uast_semantic::BinaryOp;

/// A new set holding `elements`.
pub(crate) fn make(elements: Map, frozen: bool) -> Value {
    Value::Opaque(Rc::new(PySet {
        elements: Rc::new(RefCell::new(elements)),
        frozen,
        view: false,
    }))
}

/// A dict's `keys()`: a view of the dict's own map, so it follows the
/// dict's changes.
pub(crate) fn keys_view(map: &Rc<RefCell<Map>>) -> Value {
    Value::Opaque(Rc::new(PySet {
        elements: map.clone(),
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
            insert_in(i, &s.elements, v)?;
            Ok(Value::None)
        },
        "discard" => |i, s, a| {
            let v = arg(i, &a, 0, "element")?;
            taken(i, s, &v)?;
            Ok(Value::None)
        },
        "remove" => |i, s, a| {
            let v = arg(i, &a, 0, "element")?;
            match taken(i, s, &v)? {
                Some(_) => Ok(Value::None),
                None => Err(i.missing_key(&v)),
            }
        },
        "pop" => |i, s, _| {
            // The first in the order iterating the set gives.
            let Some(first) = crate::library::set_order::ordered(s).into_iter().next() else {
                return Err(fail(i, ErrorKind::Key, "pop from an empty set"));
            };
            // Removed by the key it was stored under: an element hashed by
            // its class may have been numbered again since, as a key
            // elsewhere (Devin on #258).
            let stored = s
                .elements
                .borrow()
                .iter_keyed()
                .find(|(_, element, _)| element.same(&first))
                .map(|(k, _, _)| k.clone());
            match stored {
                Some(k) => {
                    s.elements.borrow_mut().remove_keyed(&k);
                }
                None => {
                    let _ = s.elements.borrow_mut().remove(&first);
                }
            }
            Ok(first)
        },
        "clear" => |_, s, _| {
            s.elements.borrow_mut().clear();
            Ok(Value::None)
        },
        "update" => |i, s, a| {
            for other in &a.positional {
                let mut steps = i.steps(other)?;
                while let Some(v) = i.step(&mut steps)? {
                    insert_in(i, &s.elements, v)?;
                }
            }
            Ok(Value::None)
        },
        "difference_update" => |i, s, a| {
            for other in &a.positional {
                let mut steps = i.steps(other)?;
                while let Some(v) = i.step(&mut steps)? {
                    let v = i.key_in(&v, &s.elements)?;
                    s.elements.borrow_mut().remove(&v).ok();
                }
            }
            Ok(Value::None)
        },
        "intersection_update" => |i, s, a| {
            let mut kept = s.elements.borrow().clone();
            for other in &a.positional {
                let other = elements_of(i, other, &kept)?;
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
            let other = elements_of(i, &other, &s.elements.borrow().clone())?;
            Ok(Value::Bool(subset(&s.elements.borrow(), &other)))
        },
        "issuperset" => |i, s, a| {
            let other = arg(i, &a, 0, "other")?;
            if let Some(other) = other.opaque::<PySet>() {
                let other = other.elements.borrow().clone();
                return Ok(Value::Bool(subset(&other, &s.elements.borrow())));
            }
            // No further than the first element the set has not.
            let mut steps = i.steps(&other)?;
            while let Some(element) = i.step(&mut steps)? {
                if !holds(i, s, &element)? {
                    return Ok(Value::Bool(false));
                }
            }
            Ok(Value::Bool(true))
        },
        "isdisjoint" => |i, s, a| {
            let other = arg(i, &a, 0, "other")?;
            if let Some(other) = other.opaque::<PySet>() {
                let other = other.elements.borrow().clone();
                return Ok(Value::Bool(
                    combine(&s.elements.borrow(), &other, BinaryOp::BitAnd).is_empty(),
                ));
            }
            // No further than the first element the set has too.
            let mut steps = i.steps(&other)?;
            while let Some(element) = i.step(&mut steps)? {
                if holds(i, s, &element)? {
                    return Ok(Value::Bool(false));
                }
            }
            Ok(Value::Bool(true))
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

/// What is looked for in a set for `v`: a set, which is no key, is looked
/// for as the frozen set it equals.
fn sought(v: &Value) -> Value {
    match v.opaque::<PySet>() {
        Some(set) if !set.frozen && !set.view => make(set.elements.borrow().clone(), true),
        _ => v.clone(),
    }
}

/// Takes `v` out of the set `s`, and gives what was there for it.
fn taken(i: &mut Interpreter, s: &PySet, v: &Value) -> Result<Option<Value>, Exception> {
    let key = i.key_in(&sought(v), &s.elements)?;
    let removed = s.elements.borrow_mut().remove(&key);
    removed.map_err(|_| i.fault(Fault::NoKey { key: v.clone() }))
}

fn insert(i: &mut Interpreter, elements: &mut Map, v: Value) -> Result<(), Exception> {
    let v = i.key_for(&v, elements)?;
    elements
        .insert(v.clone(), Value::None)
        .map_err(|_| i.fault(Fault::NoKey { key: v }))
}

/// Whether `set` has an element equal to `v`.
fn holds(i: &mut Interpreter, set: &PySet, v: &Value) -> Result<bool, Exception> {
    let v = i.key_in(v, &set.elements)?;
    match v.key() {
        Some(key) => Ok(set.elements.borrow().contains_key(&key)),
        None => Err(i.fault(Fault::NoKey { key: v })),
    }
}

/// Adds `v` to a set's shared map, comparing it with the elements there
/// before the map is borrowed to change it.
fn insert_in(i: &mut Interpreter, elements: &RefCell<Map>, v: Value) -> Result<(), Exception> {
    let v = i.key_in(&v, elements)?;
    let added = elements.borrow_mut().insert(v.clone(), Value::None);
    added.map_err(|_| i.fault(Fault::NoKey { key: v }))
}

/// The elements of any iterable, as a set's map whose keys are those of
/// `like` where they equal its elements.
fn elements_of(i: &mut Interpreter, v: &Value, like: &Map) -> Result<Map, Exception> {
    let out = match v.opaque::<PySet>() {
        Some(s) => s.elements.borrow().clone(),
        None => {
            let mut out = Map::new();
            let mut steps = i.steps(v)?;
            while let Some(e) = i.step(&mut steps)? {
                insert(i, &mut out, e)?;
            }
            out
        }
    };
    if !(like.has_hashed() && out.has_hashed()) {
        return Ok(out);
    }
    let like = Rc::new(RefCell::new(like.clone()));
    let out = Rc::new(RefCell::new(out));
    i.reconcile_maps(&like, &out)?;
    Ok(out.take())
}

fn fold(i: &mut Interpreter, s: &PySet, a: Arguments, op: BinaryOp) -> Outcome {
    let mut out = s.elements.borrow().clone();
    for other in &a.positional {
        let other = elements_of(i, other, &out)?;
        out = combine(&out, &other, op);
    }
    Ok(make(out, s.frozen))
}

fn subset(a: &Map, b: &Map) -> bool {
    a.iter_keyed().all(|(k, _, _)| b.contains_key(k))
}

/// `a op b` for the set operators `|`, `&`, `-` and `^`.
fn combine(a: &Map, b: &Map, op: BinaryOp) -> Map {
    let mut out = Map::new();
    let mut add = |(k, key, _): (&Key, &Value, &Value)| {
        out.insert_keyed(k.clone(), key.clone(), Value::None);
    };
    match op {
        BinaryOp::BitOr => {
            a.iter_keyed().for_each(&mut add);
            b.iter_keyed().for_each(&mut add);
        }
        BinaryOp::BitAnd => a
            .iter_keyed()
            .filter(|(k, _, _)| b.contains_key(k))
            .for_each(&mut add),
        BinaryOp::Subtract => a
            .iter_keyed()
            .filter(|(k, _, _)| !b.contains_key(k))
            .for_each(&mut add),
        _ => {
            a.iter_keyed()
                .filter(|(k, _, _)| !b.contains_key(k))
                .for_each(&mut add);
            b.iter_keyed()
                .filter(|(k, _, _)| !a.contains_key(k))
                .for_each(&mut add);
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
        // A dict's keys are looked through as the dict is.
        let sought = if r.view { left.clone() } else { sought(left) };
        return Some(match r.elements.borrow().get(&sought) {
            Ok(found) => Ok(Value::Bool(found.is_some() == (op == B::In))),
            // What is no key has no hash: a list, a dict or a set.
            Err(_) => Err((
                ErrorKind::Type,
                format!(
                    "unhashable type: '{}'",
                    match crate::library::wording::unhashable(left) {
                        Value::Map(_) => "dict",
                        Value::Opaque(_) if l.is_some_and(|l| l.view) => "dict_keys",
                        Value::Opaque(_) => "set",
                        other => other.kind_name(),
                    }
                ),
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
