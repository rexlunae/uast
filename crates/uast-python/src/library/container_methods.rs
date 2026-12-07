//! The methods of `list`, `tuple` and `dict`.

use crate::library::builtins::{merge, sort};
use crate::library::helpers::{Outcome, arg, clamp, fail, integer, method, opt};
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Map, Value};

type ListBody = fn(&mut Interpreter, &Rc<RefCell<Vec<Value>>>, Arguments) -> Outcome;
type MapBody = fn(&mut Interpreter, &Rc<RefCell<Map>>, Arguments) -> Outcome;

/// The method `name` of a list, bound to it.
pub(crate) fn list_member(list: &Rc<RefCell<Vec<Value>>>, name: &str) -> Option<Value> {
    let body: ListBody = match name {
        "append" => |i, l, a| {
            let v = arg(i, &a, 0, "object")?;
            i.watch(&Value::List(l.clone()));
            i.watch(&v);
            l.borrow_mut().push(v);
            Ok(Value::None)
        },
        "extend" => |i, l, a| {
            let v = arg(i, &a, 0, "iterable")?;
            let items = i.elements(&v)?;
            i.watch(&Value::List(l.clone()));
            items.iter().for_each(|v| i.watch(v));
            l.borrow_mut().extend(items);
            Ok(Value::None)
        },
        "insert" => |i, l, a| {
            let at = arg(i, &a, 0, "index")?;
            let at = integer(i, &at)?;
            let v = arg(i, &a, 1, "object")?;
            i.watch(&Value::List(l.clone()));
            i.watch(&v);
            let length = l.borrow().len();
            l.borrow_mut().insert(clamp(at, length), v);
            Ok(Value::None)
        },
        "pop" => |i, l, a| {
            // The index is worked out before the length is read: converting
            // it may run `__index__`, which can change the list.
            let given = match opt(&a, 0, "index") {
                Some(v) => Some(integer(i, &v)?),
                None => None,
            };
            let length = l.borrow().len();
            if length == 0 {
                return Err(fail(i, ErrorKind::Index, "pop from empty list"));
            }
            let at = given.unwrap_or(-1);
            let at = if at < 0 { at + length as i128 } else { at };
            if at < 0 || at >= length as i128 {
                return Err(fail(i, ErrorKind::Index, "pop index out of range"));
            }
            Ok(l.borrow_mut().remove(at as usize))
        },
        "remove" => |i, l, a| {
            let v = arg(i, &a, 0, "value")?;
            let end = l.borrow().len();
            match first_equal(i, &Live::List(l), 0, end, &v)? {
                Some(at) => {
                    // An element's `__eq__` may have shortened the list;
                    // then there is nothing left there to take out.
                    let mut items = l.borrow_mut();
                    if at < items.len() {
                        items.remove(at);
                    }
                    Ok(Value::None)
                }
                None => Err(fail(i, ErrorKind::Value, "list.remove(x): x not in list")),
            }
        },
        "index" => |i, l, a| index(i, &Live::List(l), a),
        "count" => |i, l, a| {
            let v = arg(i, &a, 0, "value")?;
            count_equal(i, &Live::List(l), &v)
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
        "index" => |i, t, a| index(i, &Live::Tuple(t), a),
        "count" => |i, t, a| {
            let v = arg(i, &a, 0, "value")?;
            count_equal(i, &Live::Tuple(t), &v)
        },
        _ => return None,
    };
    let receiver = Value::Tuple(tuple.clone());
    Some(method(name, &receiver, move |i, r, a| {
        let Value::Tuple(t) = r else { unreachable!() };
        body(i, t, a)
    }))
}

/// The elements of a list or a tuple, read one at a time: a list as it
/// is when each is read, since an element's `__eq__` may change it.
enum Live<'a> {
    List(&'a Rc<RefCell<Vec<Value>>>),
    Tuple(&'a [Value]),
}

impl Live<'_> {
    fn len(&self) -> usize {
        match self {
            Live::List(l) => l.borrow().len(),
            Live::Tuple(t) => t.len(),
        }
    }

    fn get(&self, at: usize) -> Option<Value> {
        match self {
            Live::List(l) => l.borrow().get(at).cloned(),
            Live::Tuple(t) => t.get(at).cloned(),
        }
    }
}

fn index(i: &mut Interpreter, items: &Live, a: Arguments) -> Outcome {
    let v = arg(i, &a, 0, "value")?;
    let len = items.len();
    let start = match opt(&a, 1, "start") {
        Some(s) => clamp(integer(i, &s)?, len),
        None => 0,
    };
    let end = match opt(&a, 2, "stop") {
        Some(s) => clamp(integer(i, &s)?, len),
        None => len,
    };
    if let Some(at) = first_equal(i, items, start, end, &v)? {
        return Ok(Value::Int(at as i128));
    }
    Err(fail(i, ErrorKind::Value, "value is not in the sequence"))
}

/// Where the first element from `start` up to `end` equal to `v` is, as
/// `==` says (through the classes' equality), reading the elements as
/// they are when each is compared.
fn first_equal(
    i: &mut Interpreter,
    items: &Live,
    start: usize,
    end: usize,
    v: &Value,
) -> Result<Option<usize>, Exception> {
    let mut at = start;
    while at < end {
        let Some(x) = items.get(at) else { break };
        if i.element_equal(&x, v)? {
            return Ok(Some(at));
        }
        at += 1;
    }
    Ok(None)
}

/// How many elements are equal to `v`, as `==` says, reading them as they
/// are when each is compared.
fn count_equal(i: &mut Interpreter, items: &Live, v: &Value) -> Outcome {
    let mut n = 0;
    let mut at = 0;
    while let Some(x) = items.get(at) {
        if i.element_equal(&x, v)? {
            n += 1;
        }
        at += 1;
    }
    Ok(Value::Int(n))
}

/// What `map` holds under `key`, which must be one a map can hold.
fn found(
    i: &mut Interpreter,
    map: &Rc<RefCell<Map>>,
    key: &Value,
) -> Result<Option<Value>, Exception> {
    let found = map.borrow().get(key);
    found.map_err(|_| i.fault(uast_eval::Fault::NoKey { key: key.clone() }))
}

/// The method `name` of a dict, bound to it.
pub(crate) fn map_member(map: &Rc<RefCell<Map>>, name: &str) -> Option<Value> {
    let body: MapBody = match name {
        "get" => |i, m, a| {
            let k = arg(i, &a, 0, "key")?;
            let k = i.key_in(&k, m)?;
            let found = found(i, m, &k)?;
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
            let k = i.key_in(&k, m)?;
            if let Some(v) = found(i, m, &k)? {
                return Ok(v);
            }
            let default = a.get(1, "default").cloned().unwrap_or(Value::None);
            if m.borrow_mut().insert(k.clone(), default.clone()).is_err() {
                return Err(i.fault(uast_eval::Fault::NoKey { key: k }));
            }
            Ok(default)
        },
        "pop" => |i, m, a| {
            let k = arg(i, &a, 0, "key")?;
            // Nothing is looked for in a dict that holds nothing, so
            // CPython never asks such a key's hash: not a class's own
            // `__hash__`, and not whether the key has one.
            let empty = m.borrow().is_empty();
            let removed = if empty {
                None
            } else {
                let k = i.key_in(&k, m)?;
                let removed = m.borrow_mut().remove(&k);
                match removed {
                    Ok(removed) => removed,
                    Err(_) => return Err(i.fault(uast_eval::Fault::NoKey { key: k })),
                }
            };
            match (removed, a.get(1, "default")) {
                (Some(v), _) => Ok(v),
                (None, Some(default)) => Ok(default.clone()),
                (None, None) => Err(i.missing_key(&k)),
            }
        },
        "popitem" => |i, m, _| {
            // By the key it was set with.
            let last = m.borrow_mut().pop_end(true);
            match last {
                Some((k, v)) => Ok(Value::tuple(vec![k, v])),
                None => Err(fail(i, ErrorKind::Key, "popitem(): dictionary is empty")),
            }
        },
        "update" => |i, m, a| {
            // Set in place, so a module's namespace stays linked to it.
            // Pairs are set as each is given: hashing a key may change
            // what is yet to come. A mapping's entries are gathered first
            // (reading them may run the program).
            let mut added = Map::new();
            match a.positional.first() {
                Some(source @ Value::Map(_)) => merge(i, &mut added, source)?,
                Some(source @ Value::Object(_)) if i.member(source, "keys").is_ok() => {
                    merge(i, &mut added, source)?;
                }
                Some(pairs) => {
                    let mut steps = i.steps(pairs)?;
                    let mut at = 0;
                    while let Some(pair) = i.step(&mut steps)? {
                        let (k, v) = crate::library::builtins::pair(i, &pair, at)?;
                        at += 1;
                        let k = i.key_in(&k, m)?;
                        match k.key() {
                            Some(key) => m.borrow_mut().insert_keyed(key, k, v),
                            None => return Err(i.fault(uast_eval::Fault::NoKey { key: k })),
                        };
                    }
                }
                None => {}
            }
            for (k, v) in &a.keywords {
                added.insert_str(k, v.clone());
            }
            let added: Vec<(Value, Value)> =
                added.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            for (k, v) in added {
                // The key of an equal one already in the dict.
                let k = i.key_in(&k, m)?;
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
        "copy" => |_, m, _| Ok(Value::map(m.borrow().entries_copy())),
        _ => return None,
    };
    let receiver = Value::Map(map.clone());
    Some(method(name, &receiver, move |i, r, a| {
        let Value::Map(m) = r else { unreachable!() };
        body(i, m, a)
    }))
}
