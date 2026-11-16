//! Rust's equality, order, hashing and cloning of values: by what they
//! hold, as `#[derive(PartialEq, Ord, Hash, Clone)]` give, unless the
//! program's own impls say otherwise.

use crate::library::collections::RustMap;
use crate::library::helpers::*;
use crate::library::values::*;
use std::cmp::Ordering;
use std::rc::Rc;
use uast_eval::{Arguments, Exception, Interpreter, Value};

/// The program's own method `name` of an object's class, when it is the
/// program's (not one the host gave every class).
fn own(v: &Value, name: &str) -> Option<Value> {
    match v {
        Value::Object(o) => match o.class.member(name) {
            Some(f @ Value::Function(_)) => Some(f),
            Some(Value::Native(n))
                if !matches!(
                    &*n.name,
                    "eq" | "ne" | "lt" | "le" | "gt" | "ge" | "clone" | "default"
                ) =>
            {
                Some(Value::Native(n))
            }
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn equal(i: &mut Interpreter, a: &Value, b: &Value) -> Result<bool, Exception> {
    let (a, b) = (deref(a), deref(b));
    if is_text(&a) && is_text(&b) {
        return Ok(text(&a) == text(&b));
    }
    Ok(match (&a, &b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Int(x), Value::Float(y)) | (Value::Float(y), Value::Int(x)) => (*x as f64) == *y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::None, Value::None) => true,
        (Value::Bytes(_) | Value::List(_), Value::Bytes(_) | Value::List(_))
            if matches!(a, Value::Bytes(_)) || matches!(b, Value::Bytes(_)) =>
        {
            bytes_of(&a) == bytes_of(&b)
        }
        (Value::List(x), Value::List(y)) => {
            if Rc::ptr_eq(x, y) {
                return Ok(true);
            }
            let (x, y) = (x.borrow().clone(), y.borrow().clone());
            elements_equal(i, &x, &y)?
        }
        (Value::Tuple(x), Value::Tuple(y)) => elements_equal(i, x, y)?,
        (Value::Object(x), Value::Object(_)) => {
            if let Some(eq) = own(&a, "eq") {
                let r = i.call(&eq, Arguments::new(vec![a.clone(), b.clone()]))?;
                return Ok(r.truthy());
            }
            let Value::Object(y) = &b else { unreachable!() };
            if !Rc::ptr_eq(&x.class, &y.class) {
                return Ok(false);
            }
            let fx: Vec<(Value, Value)> = x
                .fields
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (k, v) in fx {
                // What the host keeps on a value is not part of it.
                if text(&k).is_some_and(|k| k.starts_with('$')) {
                    continue;
                }
                let w = y
                    .fields
                    .borrow()
                    .get(&k)
                    .ok()
                    .flatten()
                    .unwrap_or(Value::None);
                if !equal(i, &v, &w)? {
                    return Ok(false);
                }
            }
            true
        }
        (Value::Opaque(x), Value::Opaque(y)) => {
            if Rc::ptr_eq(x, y) {
                return Ok(true);
            }
            if let (Some(m), Some(n)) = (x.downcast_ref::<RustMap>(), y.downcast_ref::<RustMap>()) {
                return m.equal(i, n);
            }
            if let (Some(p), Some(q)) =
                (x.downcast_ref::<PathValue>(), y.downcast_ref::<PathValue>())
            {
                return Ok(*p.0.borrow() == *q.0.borrow());
            }
            if let (Some(p), Some(q)) = (
                x.downcast_ref::<crate::library::values::StdVariant>(),
                y.downcast_ref::<crate::library::values::StdVariant>(),
            ) {
                return Ok(p == q);
            }
            if let (Some(p), Some(q)) =
                (x.downcast_ref::<CStrValue>(), y.downcast_ref::<CStrValue>())
            {
                return Ok(p.0 == q.0);
            }
            if let (Some(p), Some(q)) = (x.downcast_ref::<IoError>(), y.downcast_ref::<IoError>()) {
                return Ok(p.kind == q.kind && p.message == q.message);
            }
            if let (Some(p), Some(q)) = (x.downcast_ref::<Cell>(), y.downcast_ref::<Cell>()) {
                let (p, q) = (p.0.borrow().clone(), q.0.borrow().clone());
                return equal(i, &p, &q);
            }
            if let (Some(p), Some(q)) = (
                x.downcast_ref::<ExitStatus>(),
                y.downcast_ref::<ExitStatus>(),
            ) {
                return Ok(p.0 == q.0);
            }
            false
        }
        _ => false,
    })
}

fn elements_equal(i: &mut Interpreter, x: &[Value], y: &[Value]) -> Result<bool, Exception> {
    if x.len() != y.len() {
        return Ok(false);
    }
    for (a, b) in x.iter().zip(y) {
        if !equal(i, a, b)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The order of an `Ordering` value.
pub(crate) fn ordering_of(v: &Value) -> Option<Ordering> {
    let v = deref(v);
    if let Some(Some(inner)) = option_of(&v) {
        return ordering_of(&inner);
    }
    match class_name(&v)?.as_str() {
        "Less" => Some(Ordering::Less),
        "Equal" => Some(Ordering::Equal),
        "Greater" => Some(Ordering::Greater),
        _ => None,
    }
}

pub(crate) fn ordering_value(i: &mut Interpreter, o: Ordering) -> Value {
    let name = match o {
        Ordering::Less => "Less",
        Ordering::Equal => "Equal",
        Ordering::Greater => "Greater",
    };
    let Some(Value::Class(e)) = host(i).prelude_value("Ordering") else {
        return Value::None;
    };
    e.members.borrow().get_str(name).unwrap_or(Value::None)
}

pub(crate) fn compare(i: &mut Interpreter, a: &Value, b: &Value) -> Result<Ordering, Exception> {
    let (a, b) = (deref(a), deref(b));
    if is_text(&a) && is_text(&b) {
        return Ok(text(&a).cmp(&text(&b)));
    }
    Ok(match (&a, &b) {
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        (Value::Float(_) | Value::Int(_), Value::Float(_) | Value::Int(_)) => {
            let (x, y) = (float_of(&a).unwrap_or(0.0), float_of(&b).unwrap_or(0.0));
            x.partial_cmp(&y).unwrap_or(Ordering::Equal)
        }
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::None, Value::None) => Ordering::Equal,
        (
            Value::List(_) | Value::Tuple(_) | Value::Bytes(_),
            Value::List(_) | Value::Tuple(_) | Value::Bytes(_),
        ) => {
            let x = elements(&a);
            let y = elements(&b);
            for (p, q) in x.iter().zip(&y) {
                let o = compare(i, p, q)?;
                if o != Ordering::Equal {
                    return Ok(o);
                }
            }
            x.len().cmp(&y.len())
        }
        (Value::Object(x), Value::Object(y)) => {
            for name in ["cmp", "partial_cmp"] {
                if let Some(f) = own(&a, name) {
                    let r = i.call(&f, Arguments::new(vec![a.clone(), b.clone()]))?;
                    return Ok(ordering_of(&r).unwrap_or(Ordering::Equal));
                }
            }
            let index = |c: &Rc<uast_eval::Class>| match c.member("$index") {
                Some(Value::Int(n)) => n,
                _ => 0,
            };
            let o = index(&x.class).cmp(&index(&y.class));
            if o != Ordering::Equal {
                return Ok(o);
            }
            let fields = match x.class.member("$fields") {
                Some(Value::Tuple(t)) => t.iter().filter_map(text).collect::<Vec<_>>(),
                _ => vec![],
            };
            for f in fields {
                let p = read_field(&a, &f).unwrap_or(Value::None);
                let q = read_field(&b, &f).unwrap_or(Value::None);
                let o = compare(i, &p, &q)?;
                if o != Ordering::Equal {
                    return Ok(o);
                }
            }
            Ordering::Equal
        }
        (Value::Opaque(x), Value::Opaque(y)) => {
            if let (Some(p), Some(q)) =
                (x.downcast_ref::<PathValue>(), y.downcast_ref::<PathValue>())
            {
                return Ok(p.0.borrow().cmp(&*q.0.borrow()));
            }
            if let (Some(p), Some(q)) =
                (x.downcast_ref::<CStrValue>(), y.downcast_ref::<CStrValue>())
            {
                return Ok(p.0.cmp(&q.0));
            }
            Ordering::Equal
        }
        _ => {
            return Err(wrong(
                i,
                format!("comparing a {} with a {}", a.kind_name(), b.kind_name()),
            ));
        }
    })
}

fn elements(v: &Value) -> Vec<Value> {
    match v {
        Value::List(l) => l.borrow().clone(),
        Value::Tuple(t) => t.to_vec(),
        Value::Bytes(b) => b.iter().map(|x| Value::Int(*x as i128)).collect(),
        _ => vec![],
    }
}

/// A hash of what a value holds, equal for values [`equal`] calls equal
/// (but for objects with their own `eq`, which hash by class alone).
pub(crate) fn hash(v: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fn feed(v: &Value, h: &mut std::collections::hash_map::DefaultHasher) {
        let v = deref(v);
        if let Some(t) = text(&v)
            && is_text(&v)
        {
            0u8.hash(h);
            t.hash(h);
            return;
        }
        match &v {
            Value::Int(n) => {
                1u8.hash(h);
                n.hash(h);
            }
            Value::Bool(b) => {
                2u8.hash(h);
                b.hash(h);
            }
            Value::Float(f) => {
                3u8.hash(h);
                f.to_bits().hash(h);
            }
            Value::None => 4u8.hash(h),
            Value::List(_) | Value::Tuple(_) | Value::Bytes(_) => {
                5u8.hash(h);
                for e in elements(&v) {
                    feed(&e, h);
                }
            }
            Value::Object(o) => {
                6u8.hash(h);
                o.class.name.hash(h);
                if own(&v, "eq").is_none() {
                    let mut fields: Vec<(String, Value)> = o
                        .fields
                        .borrow()
                        .iter()
                        .filter_map(|(k, v)| {
                            text(k)
                                .filter(|k| !k.starts_with('$'))
                                .map(|k| (k, v.clone()))
                        })
                        .collect();
                    fields.sort_by(|a, b| a.0.cmp(&b.0));
                    for (k, v) in fields {
                        k.hash(h);
                        feed(&v, h);
                    }
                }
            }
            Value::Opaque(o) => {
                if let Some(p) = o.downcast_ref::<PathValue>() {
                    7u8.hash(h);
                    p.0.borrow().hash(h);
                } else if let Some(c) = o.downcast_ref::<CStrValue>() {
                    11u8.hash(h);
                    c.0.hash(h);
                } else if let Some(v) = o.downcast_ref::<crate::library::values::StdVariant>() {
                    10u8.hash(h);
                    v.hash(h);
                } else {
                    8u8.hash(h);
                }
            }
            _ => 9u8.hash(h),
        }
    }
    feed(v, &mut h);
    h.finish()
}

/// `value.clone()`: a copy holding copies, sharing nothing that can
/// change with the original (but what an `Rc` shares).
pub(crate) fn clone_value(i: &mut Interpreter, v: &Value) -> Result<Value, Exception> {
    cloned(i, v, true)
}

/// A `Copy` value copied: as [`clone_value`] copies it, without any
/// `clone` of the program's, which a copy never calls.
pub(crate) fn copy_value(i: &mut Interpreter, v: &Value) -> Result<Value, Exception> {
    cloned(i, v, false)
}

fn cloned(i: &mut Interpreter, v: &Value, own_clone: bool) -> Result<Value, Exception> {
    if v.opaque::<Shared>().is_some() {
        return Ok(v.clone());
    }
    let v = deref(v);
    if v.opaque::<Shared>().is_some() {
        return Ok(v.clone());
    }
    Ok(match &v {
        Value::List(l) => {
            let items = l.borrow().clone();
            let mut out = Vec::with_capacity(items.len());
            for x in &items {
                out.push(cloned(i, x, own_clone)?);
            }
            Value::list(out)
        }
        Value::Tuple(t) => {
            let mut out = Vec::with_capacity(t.len());
            for x in t.iter() {
                out.push(cloned(i, x, own_clone)?);
            }
            Value::tuple(out)
        }
        Value::Object(o) => {
            if own_clone && let Some(f) = own(&v, "clone") {
                return i.call(&f, Arguments::new(vec![v.clone()]));
            }
            let copy = i.allocate(&o.class);
            let fields: Vec<(Value, Value)> = o
                .fields
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (k, x) in fields {
                let x = cloned(i, &x, own_clone)?;
                if let (Value::Object(c), Some(k)) = (&copy, text(&k)) {
                    c.fields.borrow_mut().insert_str(&k, x);
                }
            }
            copy
        }
        Value::Opaque(o) => {
            if let Some(s) = o.downcast_ref::<RustString>() {
                string(s.0.borrow().clone())
            } else if let Some(p) = o.downcast_ref::<PathValue>() {
                path_value(p.0.borrow().clone())
            } else if let Some(m) = o.downcast_ref::<RustMap>() {
                m.copy(i)?
            } else if let Some(c) = o.downcast_ref::<Cell>() {
                let inner = c.0.borrow().clone();
                let inner = cloned(i, &inner, own_clone)?;
                Value::Opaque(Rc::new(Cell(std::cell::RefCell::new(inner))))
            } else if let Some(e) = o.downcast_ref::<IoError>() {
                Value::Opaque(Rc::new(IoError {
                    kind: e.kind.clone(),
                    message: e.message.clone(),
                    code: e.code,
                }))
            } else {
                v.clone()
            }
        }
        _ => v.clone(),
    })
}
