//! The methods of values: which part of the standard library answers
//! `value.name(...)`.

use crate::library::collections::{self, Entry, RangeValue, RustMap};
use crate::library::compare::{clone_value, compare, equal, ordering_value};
use crate::library::format::{self, DebugBuilder, Formatter};
use crate::library::globals::{self, Module, TypeName};
use crate::library::helpers::*;
use crate::library::iterators::{self, Iter};
use crate::library::os::{self, CommandValue, FileValue, StdStream};
use crate::library::types::TraitValue;
use crate::library::values::*;
use crate::library::{RustHost, numbers, strings};
use crate::primitive::Primitive;
use std::rc::Rc;
use uast_eval::{Arguments, BoundMethod, Exception, Interpreter, Native, Value};

/// The type names the program's impls on standard types are kept under
/// that apply to `v`.
fn impl_keys(v: &Value) -> Vec<&'static str> {
    match v {
        Value::Str(_) => vec!["str", "String", "char"],
        Value::Int(_) => Primitive::INTEGERS.iter().map(|p| p.as_str()).collect(),
        Value::Float(_) => vec!["f64", "f32"],
        Value::Bool(_) => vec!["bool"],
        Value::List(_) | Value::Bytes(_) => vec!["Vec", "slice"],
        Value::Tuple(_) => vec!["tuple"],
        Value::None => vec!["()"],
        Value::Opaque(o) if o.is::<RustString>() => vec!["String", "str"],
        Value::Opaque(o) if o.is::<PathValue>() => vec!["PathBuf", "Path"],
        Value::Opaque(o) if o.is::<CStrValue>() => vec!["CStr", "CString"],
        Value::Opaque(o) if o.is::<RustMap>() => vec!["HashMap", "BTreeMap", "HashSet", "BTreeSet"],
        _ => vec![],
    }
}

pub(crate) fn member(h: &mut RustHost, value: &Value, name: &str) -> Option<Value> {
    // Fields of the values that have them.
    if let Some(m) = value.opaque::<Module>() {
        let path = m.0.clone();
        return globals::module_member(h, &path, name);
    }
    if let Some(t) = value.opaque::<TypeName>() {
        let ty = t.0.clone();
        return globals::type_member(h, &ty, name);
    }
    if let Some(r) = value.opaque::<RangeValue>()
        && matches!(name, "start" | "end")
    {
        return Some(if name == "start" {
            r.start.clone()
        } else {
            r.end.clone()
        });
    }
    if let Some(o) = deref(value).opaque::<os::OutputValue>() {
        match name {
            "status" => return Some(o.status.clone()),
            "stdout" => return Some(o.stdout.clone()),
            "stderr" => return Some(o.stderr.clone()),
            _ => {}
        }
    }
    // Through a reference or `Rc`, the members of what it reaches, but
    // for `clone` of an `Rc`, which shares.
    let through = value.opaque::<Reference>().is_some()
        || (value.opaque::<Shared>().is_some() && name != "clone");
    if through {
        let inner = deref(value);
        if matches!(inner, Value::Object(_)) {
            let name = name.to_string();
            return Some(Native::value(&name.clone(), move |i, a| {
                let f = i.member(&inner, &name)?;
                i.call(&f, a)
            }));
        }
    }
    let target = if through { deref(value) } else { value.clone() };
    // The program's impls on standard types, then on every type.
    for key in impl_keys(&target).into_iter().chain(["*"]) {
        if let Some(f) = h.impls.get(key).and_then(|m| m.get_str(name)) {
            return Some(match &f {
                Value::Function(_) => Value::Method(Rc::new(BoundMethod {
                    receiver: target.clone(),
                    function: f,
                })),
                _ => f,
            });
        }
    }
    let name_owned = name.to_string();
    Some(method(&target, name, move |i, mut a| {
        let receiver = if a.positional.is_empty() {
            Value::None
        } else {
            a.positional.remove(0)
        };
        dispatch(i, &receiver, &name_owned, a)
    }))
}

/// Whether an error says only that the value has no such method.
fn missing(e: &Exception) -> bool {
    text(&e.value)
        .is_some_and(|m| m.contains("has no method") || m.contains("method of something else"))
}

fn dispatch(i: &mut Interpreter, v: &Value, name: &str, a: Arguments) -> Outcome {
    if let Some(done) = first(i, v, name, &a) {
        return done;
    }
    match by_kind(i, v, name, a.clone()) {
        Err(e) if missing(&e) => match last(i, v, name, &a) {
            Some(done) => done,
            None => Err(e),
        },
        other => other,
    }
}

/// Methods every value answers alike, before its own.
fn first(i: &mut Interpreter, v: &Value, name: &str, a: &Arguments) -> Option<Outcome> {
    let other = arg(a, 0);
    Some(match name {
        "clone" | "cloned" if !is_iterator(v) && option_of(v).is_none() => clone_value(i, v),
        "to_string" => format::display(i, v).map(string),
        "eq" => equal(i, v, &other).map(Value::Bool),
        "ne" => equal(i, v, &other).map(|b| Value::Bool(!b)),
        "lt" | "le" | "gt" | "ge" if !is_iterator(v) => compare(i, v, &other).map(|o| {
            Value::Bool(match name {
                "lt" => o.is_lt(),
                "le" => o.is_le(),
                "gt" => o.is_gt(),
                _ => o.is_ge(),
            })
        }),
        "cmp" if !is_iterator(v) => compare(i, v, &other).map(|o| ordering_value(i, o)),
        "partial_cmp" if !is_iterator(v) => compare(i, v, &other).map(|o| {
            let o = ordering_value(i, o);
            some(i, o)
        }),
        "into" if wanted(a).is_some() => globals::convert(i, v, &wanted(a).unwrap_or_default()),
        "try_into" if wanted(a).is_some() => {
            globals::try_convert(i, v, &wanted(a).unwrap_or_default())
        }
        "fmt" => {
            let f = arg(a, 0);
            let shown = match f.opaque::<Formatter>() {
                Some(fm) if fm.spec.kind == format::FormatKind::Debug => {
                    format::debug(i, v, fm.spec.alternate, 0)
                }
                _ => format::display(i, v),
            };
            shown.map(|s| {
                if let Some(fm) = deref(&f).opaque::<Formatter>() {
                    fm.buffer.borrow_mut().push_str(&s);
                }
                ok(i, Value::None)
            })
        }
        "hash" => Ok(Value::None),
        _ => return None,
    })
}

fn is_iterator(v: &Value) -> bool {
    let v = deref(v);
    v.opaque::<Iter>().is_some()
}

/// Methods every value answers alike when its own type has none of the
/// name: conversions to itself.
fn last(i: &mut Interpreter, v: &Value, name: &str, a: &Arguments) -> Option<Outcome> {
    Some(Ok(match name {
        "as_ref" | "as_mut" | "borrow" | "borrow_mut" | "deref" | "deref_mut" | "into"
        | "by_ref" | "as_deref" | "to_owned" | "into_inner" => deref(v),
        "unwrap_or_default" | "or_default" => {
            let held = match option_of(v) {
                Some(held) => held,
                None => result_of(v)?.ok(),
            };
            match held {
                Some(x) => x,
                None => {
                    if wanted(a).is_none()
                        && let Some(d) = read_field(v, "$default")
                    {
                        return Some(clone_value(i, &d));
                    }
                    let Some(ty) = wanted(a) else {
                        return Some(Ok(Value::Opaque(Rc::new(UnknownDefault))));
                    };
                    return Some(numbers::default_of(i, &ty));
                }
            }
        }
        _ => return None,
    }))
}

fn by_kind(i: &mut Interpreter, v: &Value, name: &str, a: Arguments) -> Outcome {
    let v = deref(v);
    match &v {
        Value::Str(_) => strings::method(i, &v, name, a),
        Value::Int(_) | Value::Float(_) | Value::Bool(_) => numbers::method(i, &v, name, a),
        Value::List(_) | Value::Bytes(_) | Value::Tuple(_) => {
            collections::list_method(i, &v, name, a)
        }
        Value::Map(m) if m.borrow().get_str("$child").is_some() => {
            let child = m.borrow().get_str("$child").expect("checked");
            let child = child.opaque::<os::ChildValue>().expect("a child");
            os::child_method(i, child, name)
        }
        Value::Object(o) => {
            // The program's own iterator, adapted.
            if o.class.member("next").is_some() {
                let it = iterators::into_iter(i, &v)?;
                return iterators::method(i, &it, name, a);
            }
            Err(wrong(i, format!("a {} has no method {name}", o.class.name)))
        }
        Value::Opaque(o) => {
            if o.is::<RustString>() {
                strings::method(i, &v, name, a)
            } else if o.is::<Iter>() && name == "clone" {
                // What is left of it, read out once and given to both.
                let rest = iterators::collect_all(i, &v)?;
                if let Some(it) = v.opaque::<Iter>() {
                    *it.0.borrow_mut() = iterators::State::Items(rest.clone().into());
                }
                Ok(iterators::iter_of(i, rest))
            } else if o.is::<Iter>() {
                iterators::method(i, &v, name, a)
            } else if o.is::<RustMap>() {
                collections::map_method(i, &v, name, a)
            } else if o.is::<Entry>() {
                collections::entry_method(i, &v, name, a)
            } else if o.is::<RangeValue>() {
                range_method(i, &v, name, a)
            } else if o.is::<PathValue>() {
                os::path_method(i, &v, name, a)
            } else if let Some(s) = o.downcast_ref::<CStrValue>() {
                crate::library::c_strings::method(i, s, &v, name)
            } else if o.is::<CommandValue>() {
                os::command_method(i, &v, name, a)
            } else if o.is::<FileValue>() || o.is::<StdStream>() || o.is::<os::ChildStdin>() {
                os::file_method(i, &v, name, a)
            } else if o.is::<Formatter>() || o.is::<DebugBuilder>() {
                format::formatter_method(i, &v, name, a)
            } else if o.is::<Cell>() {
                cell_method(i, &v, name, a)
            } else if let Some(t) = o.downcast_ref::<TraitValue>() {
                trait_function(i, t, name, a)
            } else if let Some(e) = o.downcast_ref::<ContextError>() {
                context_method(i, e, name)
            } else if let Some(done) = os::value_method(i, &v, name, &a) {
                done
            } else {
                Err(wrong(
                    i,
                    format!("a {} has no method {name}", v.kind_name()),
                ))
            }
        }
        _ => Err(wrong(
            i,
            format!("a {} has no method {name}", v.kind_name()),
        )),
    }
}

fn range_method(i: &mut Interpreter, v: &Value, name: &str, a: Arguments) -> Outcome {
    let r = v.opaque::<RangeValue>().expect("a range");
    match name {
        "contains" => {
            let x = deref(&arg(&a, 0));
            let above = match &r.start {
                Value::None => true,
                s => compare(i, &x, s)?.is_ge(),
            };
            let below = match &r.end {
                Value::None => true,
                e => {
                    let o = compare(i, &x, e)?;
                    if r.inclusive { o.is_le() } else { o.is_lt() }
                }
            };
            Ok(Value::Bool(above && below))
        }
        "start" => Ok(r.start.clone()),
        "end" => Ok(r.end.clone()),
        "is_empty" => {
            let o = compare(i, &r.start, &r.end)?;
            Ok(Value::Bool(if r.inclusive { o.is_gt() } else { o.is_ge() }))
        }
        _ => {
            let it = iterators::into_iter(i, v)?;
            iterators::method(i, &it, name, a)
        }
    }
}

/// `RefCell`, `Cell`, `Mutex` and their kin.
fn cell_method(i: &mut Interpreter, v: &Value, name: &str, a: Arguments) -> Outcome {
    let c = v.opaque::<Cell>().expect("a cell");
    let inside = || Value::Opaque(Rc::new(Reference::Inside(v.clone())));
    Ok(match name {
        "borrow" | "borrow_mut" | "get_mut" => inside(),
        "lock" | "read" | "write" | "try_borrow" | "try_borrow_mut" | "try_lock" => ok(i, inside()),
        "get" => match option_of(&c.0.borrow()) {
            // `OnceCell::get` gives an `Option` of what was set.
            _ if c.0.borrow().is_none_value() => nothing(i),
            _ => c.0.borrow().clone(),
        },
        "set" => {
            *c.0.borrow_mut() = arg(&a, 0);
            Value::None
        }
        "replace" => std::mem::replace(&mut *c.0.borrow_mut(), arg(&a, 0)),
        "take" => {
            let old = c.0.borrow().clone();
            let fresh = match option_of(&old) {
                Some(_) => nothing(i),
                None => {
                    numbers::default_of(i, &wanted(&a).unwrap_or_default()).unwrap_or(Value::None)
                }
            };
            *c.0.borrow_mut() = fresh;
            old
        }
        "into_inner" => c.0.borrow().clone(),
        // Atomics: one thread, so every ordering is the same.
        "load" => c.0.borrow().clone(),
        "store" => {
            *c.0.borrow_mut() = arg(&a, 0);
            Value::None
        }
        "fetch_add" | "fetch_sub" | "fetch_or" | "fetch_and" | "fetch_xor" | "fetch_max"
        | "fetch_min" => {
            let old = c.0.borrow().clone();
            let x = arg(&a, 0);
            let new = match (&old, &x, name) {
                (Value::Bool(p), Value::Bool(q), "fetch_or") => Value::Bool(*p || *q),
                (Value::Bool(p), Value::Bool(q), "fetch_and") => Value::Bool(*p && *q),
                (Value::Bool(p), Value::Bool(q), "fetch_xor") => Value::Bool(*p != *q),
                _ => {
                    let (p, q) = (int_of(&old).unwrap_or(0), int_of(&x).unwrap_or(0));
                    Value::Int(match name {
                        "fetch_add" => p + q,
                        "fetch_sub" => p - q,
                        "fetch_or" => p | q,
                        "fetch_and" => p & q,
                        "fetch_xor" => p ^ q,
                        "fetch_max" => p.max(q),
                        _ => p.min(q),
                    })
                }
            };
            *c.0.borrow_mut() = new;
            old
        }
        "compare_exchange" | "compare_exchange_weak" => {
            let old = c.0.borrow().clone();
            if equal(i, &old, &arg(&a, 0))? {
                *c.0.borrow_mut() = arg(&a, 1);
                ok(i, old)
            } else {
                err(i, old)
            }
        }
        "get_or_init" => {
            if c.0.borrow().is_none_value() {
                let made = i.call(&arg(&a, 0), Arguments::default())?;
                *c.0.borrow_mut() = made;
            }
            c.0.borrow().clone()
        }
        "update" => {
            let old = c.0.borrow().clone();
            let new = i.call(&arg(&a, 0), Arguments::new(vec![old]))?;
            *c.0.borrow_mut() = new.clone();
            new
        }
        "swap" => {
            let other = deref(&arg(&a, 0));
            match other.opaque::<Cell>() {
                Some(o) => {
                    std::mem::swap(&mut *c.0.borrow_mut(), &mut *o.0.borrow_mut());
                    Value::None
                }
                // An atomic's `swap(value, ordering)`.
                None => std::mem::replace(&mut *c.0.borrow_mut(), other),
            }
        }
        _ => {
            // What the cell holds answers the rest (`Mutex<Vec<_>>` used
            // through its guard).
            let inner = c.0.borrow().clone();
            let f = i.member(&inner, name)?;
            return i.call(&f, a);
        }
    })
}

trait NoneValue {
    fn is_none_value(&self) -> bool;
}

impl NoneValue for Value {
    fn is_none_value(&self) -> bool {
        matches!(self, Value::None)
    }
}

fn context_method(i: &mut Interpreter, e: &ContextError, name: &str) -> Outcome {
    Ok(match name {
        "root_cause" => {
            let mut cause = e.cause.clone();
            while let Some(inner) = cause.opaque::<ContextError>() {
                let next = inner.cause.clone();
                cause = next;
            }
            cause
        }
        "chain" => {
            let mut items = vec![e.context.clone()];
            let mut cause = e.cause.clone();
            loop {
                let next = cause
                    .opaque::<ContextError>()
                    .map(|c| (c.context.clone(), c.cause.clone()));
                match next {
                    Some((context, inner)) => {
                        items.push(context);
                        cause = inner;
                    }
                    None => break,
                }
            }
            items.push(cause);
            iterators::iter_of(i, items)
        }
        _ => return Err(wrong(i, format!("an error has no method {name}"))),
    })
}

/// `Trait::method(receiver, ...)` for a trait the program declares: the
/// receiver's own method, or the trait's default.
fn trait_function(i: &mut Interpreter, t: &TraitValue, name: &str, a: Arguments) -> Outcome {
    let mut rest = a.positional.clone();
    if rest.is_empty() {
        return Err(wrong(
            i,
            format!("{}::{name} called without its receiver", t.name),
        ));
    }
    let receiver = rest.remove(0);
    let qualified = format!("{}::{name}", t.name);
    let f = match i.member(&deref(&receiver), &qualified) {
        Ok(f) => f,
        Err(_) => i.member(&receiver, name)?,
    };
    let mut arguments = Arguments::new(rest);
    arguments.keywords = a.keywords.clone();
    i.call(&f, arguments)
}
