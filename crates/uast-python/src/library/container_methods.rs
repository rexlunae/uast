//! The methods of `list`, `tuple` and `dict`.

use crate::library::builtins::{merge, sort};
use crate::library::helpers::{Outcome, arg, clamp, fail, integer, method, opt};
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Interpreter, Map, Value, equal};

type ListBody = fn(&mut Interpreter, &Rc<RefCell<Vec<Value>>>, Arguments) -> Outcome;
type MapBody = fn(&mut Interpreter, &Rc<RefCell<Map>>, Arguments) -> Outcome;

/// The method `name` of a list, bound to it.
pub(crate) fn list_member(list: &Rc<RefCell<Vec<Value>>>, name: &str) -> Option<Value> {
    let body: ListBody = match name {
        "append" => |i, l, a| {
            let v = arg(i, &a, 0, "object")?;
            l.borrow_mut().push(v);
            Ok(Value::None)
        },
        "extend" => |i, l, a| {
            let v = arg(i, &a, 0, "iterable")?;
            let items = i.elements(&v)?;
            l.borrow_mut().extend(items);
            Ok(Value::None)
        },
        "insert" => |i, l, a| {
            let at = arg(i, &a, 0, "index")?;
            let at = integer(i, &at)?;
            let v = arg(i, &a, 1, "object")?;
            let length = l.borrow().len();
            l.borrow_mut().insert(clamp(at, length), v);
            Ok(Value::None)
        },
        "pop" => |i, l, a| {
            let length = l.borrow().len();
            if length == 0 {
                return Err(fail(i, ErrorKind::Index, "pop from empty list"));
            }
            let at = match opt(&a, 0, "index") {
                Some(v) => integer(i, &v)?,
                None => -1,
            };
            let at = if at < 0 { at + length as i128 } else { at };
            if at < 0 || at >= length as i128 {
                return Err(fail(i, ErrorKind::Index, "pop index out of range"));
            }
            Ok(l.borrow_mut().remove(at as usize))
        },
        "remove" => |i, l, a| {
            let v = arg(i, &a, 0, "value")?;
            let found = l.borrow().iter().position(|x| equal(x, &v));
            match found {
                Some(at) => {
                    l.borrow_mut().remove(at);
                    Ok(Value::None)
                }
                None => Err(fail(i, ErrorKind::Value, "list.remove(x): x not in list")),
            }
        },
        "index" => |i, l, a| {
            let items = l.borrow().clone();
            index(i, &items, a)
        },
        "count" => |i, l, a| {
            let v = arg(i, &a, 0, "value")?;
            Ok(Value::Int(
                l.borrow().iter().filter(|x| equal(x, &v)).count() as i128,
            ))
        },
        "sort" => |i, l, a| {
            let items = l.borrow().clone();
            let key = a.keyword("key").cloned();
            let reverse = a.keyword("reverse").is_some_and(Value::truthy);
            let sorted = sort(i, items, key, reverse)?;
            *l.borrow_mut() = sorted;
            Ok(Value::None)
        },
        "reverse" => |_, l, _| {
            l.borrow_mut().reverse();
            Ok(Value::None)
        },
        "clear" => |_, l, _| {
            l.borrow_mut().clear();
            Ok(Value::None)
        },
        "copy" => |_, l, _| Ok(Value::list(l.borrow().clone())),
        _ => return None,
    };
    let receiver = Value::List(list.clone());
    Some(method(name, &receiver, move |i, r, a| {
        let Value::List(l) = r else { unreachable!() };
        body(i, l, a)
    }))
}

/// The method `name` of a tuple, bound to it.
pub(crate) fn tuple_member(tuple: &Rc<[Value]>, name: &str) -> Option<Value> {
    let body: fn(&mut Interpreter, &[Value], Arguments) -> Outcome = match name {
        "index" => index,
        "count" => |i, t, a| {
            let v = arg(i, &a, 0, "value")?;
            Ok(Value::Int(t.iter().filter(|x| equal(x, &v)).count() as i128))
        },
        _ => return None,
    };
    let receiver = Value::Tuple(tuple.clone());
    Some(method(name, &receiver, move |i, r, a| {
        let Value::Tuple(t) = r else { unreachable!() };
        body(i, t, a)
    }))
}

fn index(i: &mut Interpreter, items: &[Value], a: Arguments) -> Outcome {
    let v = arg(i, &a, 0, "value")?;
    let start = match opt(&a, 1, "start") {
        Some(s) => clamp(integer(i, &s)?, items.len()),
        None => 0,
    };
    let end = match opt(&a, 2, "stop") {
        Some(s) => clamp(integer(i, &s)?, items.len()),
        None => items.len(),
    };
    for (at, x) in items.iter().enumerate().take(end).skip(start) {
        if equal(x, &v) {
            return Ok(Value::Int(at as i128));
        }
    }
    Err(fail(i, ErrorKind::Value, "value is not in the sequence"))
}

/// The method `name` of a dict, bound to it.
pub(crate) fn map_member(map: &Rc<RefCell<Map>>, name: &str) -> Option<Value> {
    let body: MapBody = match name {
        "get" => |i, m, a| {
            let k = arg(i, &a, 0, "key")?;
            i.prepare_key_in(&k, m)?;
            let found = m.borrow().get(&k).ok().flatten();
            Ok(found.unwrap_or_else(|| a.get(1, "default").cloned().unwrap_or(Value::None)))
        },
        "keys" => |_, m, _| Ok(crate::library::set_methods::keys_view(m)),
        "values" => |_, m, _| Ok(Value::list(m.borrow().values())),
        "items" => |_, m, _| {
            Ok(Value::list(
                m.borrow()
                    .iter()
                    .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
                    .collect(),
            ))
        },
        "setdefault" => |i, m, a| {
            let k = arg(i, &a, 0, "key")?;
            i.prepare_key_in(&k, m)?;
            let found = m.borrow().get(&k).ok().flatten();
            if let Some(v) = found {
                return Ok(v);
            }
            let default = a.get(1, "default").cloned().unwrap_or(Value::None);
            let kind = k.kind_name();
            if m.borrow_mut().insert(k, default.clone()).is_err() {
                return Err(fail(i, ErrorKind::Type, format!("unhashable type: {kind}")));
            }
            Ok(default)
        },
        "pop" => |i, m, a| {
            let k = arg(i, &a, 0, "key")?;
            i.prepare_key_in(&k, m)?;
            let removed = m.borrow_mut().remove(&k).ok().flatten();
            match (removed, a.get(1, "default")) {
                (Some(v), _) => Ok(v),
                (None, Some(default)) => Ok(default.clone()),
                (None, None) => {
                    let shown = crate::library::format::py_repr(i, &k)?;
                    Err(fail(i, ErrorKind::Key, shown))
                }
            }
        },
        "popitem" => |i, m, _| {
            let last = m.borrow().keys().pop();
            match last {
                Some(k) => {
                    let v = m
                        .borrow_mut()
                        .remove(&k)
                        .ok()
                        .flatten()
                        .unwrap_or(Value::None);
                    Ok(Value::tuple(vec![k, v]))
                }
                None => Err(fail(i, ErrorKind::Key, "popitem(): dictionary is empty")),
            }
        },
        "update" => |i, m, a| {
            // Gathered first (reading the source may run the program), then
            // set in place, so a module's namespace stays linked to it.
            let mut added = Map::new();
            if let Some(source) = a.positional.first() {
                merge(i, &mut added, source)?;
            }
            for (k, v) in &a.keywords {
                added.insert_str(k, v.clone());
            }
            let added: Vec<(Value, Value)> =
                added.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            for (k, v) in added {
                // The key of an equal one already in the dict.
                i.prepare_key_in(&k, m)?;
                if let Some(key) = k.key() {
                    m.borrow_mut().insert_keyed(key, k, v);
                }
            }
            Ok(Value::None)
        },
        "clear" => |_, m, _| {
            m.borrow_mut().clear();
            Ok(Value::None)
        },
        "copy" => |_, m, _| Ok(Value::map(m.borrow().clone())),
        _ => return None,
    };
    let receiver = Value::Map(map.clone());
    Some(method(name, &receiver, move |i, r, a| {
        let Value::Map(m) = r else { unreachable!() };
        body(i, m, a)
    }))
}
