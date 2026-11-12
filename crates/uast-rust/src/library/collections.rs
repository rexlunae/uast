//! `Vec` and slices (the evaluator's lists), ranges, and the maps and
//! sets of `std::collections`.

use crate::library::compare::{clone_value, compare, equal, hash};
use crate::library::helpers::*;
use crate::library::iterators::{collect_all, iter_of};
use crate::library::values::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use uast_eval::{Arguments, Exception, Interpreter, Value};

/// A `HashMap`, `BTreeMap`, `HashSet` or `BTreeSet`: entries found by
/// what their keys hold. A set's entries have no values. Every map lists
/// its entries in key order, which a `BTreeMap` promises and a `HashMap`
/// may give.
pub struct RustMap {
    pub entries: RefCell<Vec<(Value, Value)>>,
    index: RefCell<HashMap<u64, Vec<usize>>>,
    pub set: bool,
    pub ordered: bool,
}

pub(crate) fn new_map(set: bool, ordered: bool) -> Value {
    Value::Opaque(Rc::new(RustMap {
        entries: RefCell::new(vec![]),
        index: RefCell::new(HashMap::new()),
        set,
        ordered,
    }))
}

/// A key as a map keeps it: a `String` as the text it holds now.
fn key(v: &Value) -> Value {
    let v = deref(v);
    match v.opaque::<RustString>() {
        Some(s) => Value::str(s.0.borrow().as_str()),
        None => v,
    }
}

impl RustMap {
    fn find(&self, i: &mut Interpreter, k: &Value) -> Result<Option<usize>, Exception> {
        let h = hash(k);
        let candidates = self.index.borrow().get(&h).cloned().unwrap_or_default();
        for at in candidates {
            let existing = self.entries.borrow()[at].0.clone();
            if equal(i, &existing, k)? {
                return Ok(Some(at));
            }
        }
        Ok(None)
    }

    /// The entry for `k` without running the program's own `==`.
    fn find_plain(&self, k: &Value) -> Option<usize> {
        let h = hash(k);
        let candidates = self.index.borrow().get(&h).cloned().unwrap_or_default();
        let kt = text(k);
        for at in candidates {
            let existing = &self.entries.borrow()[at].0;
            if existing.same(k)
                || (kt.is_some() && text(existing) == kt)
                || crate::library::format::debug_plain(existing)
                    == crate::library::format::debug_plain(k)
            {
                return Some(at);
            }
        }
        None
    }

    pub fn get(&self, i: &mut Interpreter, k: &Value) -> Result<Option<Value>, Exception> {
        let k = key(k);
        Ok(self
            .find(i, &k)?
            .map(|at| self.entries.borrow()[at].1.clone()))
    }

    pub fn get_plain(&self, k: &Value) -> Option<Value> {
        let k = key(k);
        self.find_plain(&k)
            .map(|at| self.entries.borrow()[at].1.clone())
    }

    pub fn insert(
        &self,
        i: &mut Interpreter,
        k: Value,
        v: Value,
    ) -> Result<Option<Value>, Exception> {
        let k = key(&k);
        if let Some(at) = self.find(i, &k)? {
            let old = std::mem::replace(&mut self.entries.borrow_mut()[at].1, v);
            return Ok(Some(old));
        }
        let at = self.entries.borrow().len();
        self.index
            .borrow_mut()
            .entry(hash(&k))
            .or_default()
            .push(at);
        self.entries.borrow_mut().push((k, v));
        Ok(None)
    }

    pub fn remove(
        &self,
        i: &mut Interpreter,
        k: &Value,
    ) -> Result<Option<(Value, Value)>, Exception> {
        let k = key(k);
        let Some(at) = self.find(i, &k)? else {
            return Ok(None);
        };
        let removed = self.entries.borrow_mut().remove(at);
        self.reindex();
        Ok(Some(removed))
    }

    fn reindex(&self) {
        let mut index: HashMap<u64, Vec<usize>> = HashMap::new();
        for (at, (k, _)) in self.entries.borrow().iter().enumerate() {
            index.entry(hash(k)).or_default().push(at);
        }
        *self.index.borrow_mut() = index;
    }

    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
        self.index.borrow_mut().clear();
    }

    pub fn len(&self) -> usize {
        self.entries.borrow().len()
    }

    /// The entries, in key order.
    pub fn items(&self, i: &mut Interpreter) -> Result<Vec<(Value, Value)>, Exception> {
        let mut items = self.entries.borrow().clone();
        let mut failed = None;
        items.sort_by(|a, b| match compare(i, &a.0, &b.0) {
            Ok(o) => o,
            Err(e) => {
                failed = Some(e);
                std::cmp::Ordering::Equal
            }
        });
        // Keys that do not order keep the order they were added in.
        if failed.is_some() {
            items = self.entries.borrow().clone();
        }
        Ok(items)
    }

    pub fn equal(&self, i: &mut Interpreter, other: &RustMap) -> Result<bool, Exception> {
        if self.len() != other.len() {
            return Ok(false);
        }
        let entries = self.entries.borrow().clone();
        for (k, v) in entries {
            match other.get(i, &k)? {
                Some(w) if equal(i, &v, &w)? => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }

    pub fn copy(&self, i: &mut Interpreter) -> Result<Value, Exception> {
        let copy = new_map(self.set, self.ordered);
        let entries = self.entries.borrow().clone();
        if let Some(m) = copy.opaque::<RustMap>() {
            for (k, v) in entries {
                let v = clone_value(i, &v)?;
                m.insert(i, k, v)?;
            }
        }
        Ok(copy)
    }
}

pub(crate) fn is_set(v: &Value) -> bool {
    deref(v).opaque::<RustMap>().is_some_and(|m| m.set)
}

/// `&a | &b`, `&a & &b`, `&a ^ &b` of sets.
pub(crate) fn set_operator(
    i: &mut Interpreter,
    op: &str,
    a: &Value,
    b: &Value,
) -> Result<Value, Exception> {
    let (a, b) = (deref(a), deref(b));
    let (Some(x), Some(y)) = (a.opaque::<RustMap>(), b.opaque::<RustMap>()) else {
        return Err(wrong(i, "a set operator on values that are not sets"));
    };
    let out = new_map(true, x.ordered);
    let m = out.opaque::<RustMap>().expect("a set");
    let xs = x.items(i)?;
    let ys = y.items(i)?;
    for (k, _) in &xs {
        let in_y = y.get(i, k)?.is_some();
        if match op {
            "|" => true,
            "&" => in_y,
            "^" => !in_y,
            _ => !in_y,
        } {
            m.insert(i, k.clone(), Value::None)?;
        }
    }
    if op == "|" || op == "^" {
        for (k, _) in &ys {
            if x.get(i, k)?.is_none() {
                m.insert(i, k.clone(), Value::None)?;
            }
        }
    }
    Ok(out)
}

pub(crate) fn map_get(container: &Value, k: &Value) -> Option<Value> {
    container.opaque::<RustMap>()?.get_plain(k)
}

/// `container[key] = value`.
pub(crate) fn set_element(
    i: &mut Interpreter,
    container: &Value,
    k: &Value,
    value: Value,
) -> Result<(), Exception> {
    let c = deref(container);
    match &c {
        Value::List(l) => {
            let at = int_of(k).unwrap_or(-1);
            let len = l.borrow().len();
            if at < 0 || at as usize >= len {
                return Err(panic(format!(
                    "index out of bounds: the len is {len} but the index is {at}"
                )));
            }
            l.borrow_mut()[at as usize] = value;
            Ok(())
        }
        _ => match c.opaque::<RustMap>() {
            Some(m) => {
                if m.get(i, k)?.is_none() {
                    return Err(panic("key not found in map"));
                }
                m.insert(i, k.clone(), value)?;
                Ok(())
            }
            None => Err(wrong(
                i,
                format!("setting an element of a {}", c.kind_name()),
            )),
        },
    }
}

/// A range: `start..end`, `start..=end`, `..end`, `start..`.
pub struct RangeValue {
    pub start: Value,
    pub end: Value,
    pub inclusive: bool,
}

pub(crate) fn range(_: &mut Interpreter, a: Arguments) -> Outcome {
    Ok(Value::Opaque(Rc::new(RangeValue {
        start: deref(&arg(&a, 0)),
        end: deref(&arg(&a, 1)),
        inclusive: arg(&a, 2).truthy(),
    })))
}

/// The byte or element range a range value takes of something `len`
/// long.
pub(crate) fn byte_range(v: &Value, len: usize) -> Option<(usize, usize)> {
    let v = deref(v);
    let r = v.opaque::<RangeValue>()?;
    let start = match &r.start {
        Value::None => 0,
        s => int_of(s)? as usize,
    };
    let end = match &r.end {
        Value::None => len,
        e => int_of(e)? as usize + usize::from(r.inclusive),
    };
    Some((start, end))
}

/// `value[at]`: an element, a map's value, or a slice of a vector or
/// string by a range.
pub(crate) fn index(i: &mut Interpreter, a: Arguments) -> Outcome {
    let v = deref(&arg(&a, 0));
    let at = deref(&arg(&a, 1));
    if at.opaque::<RangeValue>().is_some() {
        if let Some(s) = text(&v) {
            let Some((x, y)) = byte_range(&at, s.len()) else {
                return Err(wrong(i, "a bad range"));
            };
            if x > y || y > s.len() || !s.is_char_boundary(x) || !s.is_char_boundary(y) {
                return Err(panic(format!(
                    "byte index {x}..{y} is out of bounds of `{s}`"
                )));
            }
            return Ok(Value::str(&s[x..y]));
        }
        let items = match &v {
            Value::List(l) => l.borrow().clone(),
            Value::Bytes(b) => b.iter().map(|x| Value::Int(*x as i128)).collect(),
            Value::Tuple(t) => t.to_vec(),
            _ => return Err(wrong(i, format!("slicing a {}", v.kind_name()))),
        };
        let Some((x, y)) = byte_range(&at, items.len()) else {
            return Err(wrong(i, "a bad range"));
        };
        if x > y || y > items.len() {
            return Err(panic(format!(
                "range end index {y} out of range for slice of length {}",
                items.len()
            )));
        }
        return Ok(Value::list(items[x..y].to_vec()));
    }
    match &v {
        Value::List(l) => {
            let n = int_of(&at).unwrap_or(-1);
            let len = l.borrow().len();
            if n < 0 || n as usize >= len {
                return Err(panic(format!(
                    "index out of bounds: the len is {len} but the index is {n}"
                )));
            }
            Ok(l.borrow()[n as usize].clone())
        }
        Value::Bytes(b) => {
            let n = int_of(&at).unwrap_or(-1);
            match b.get(n as usize) {
                Some(x) if n >= 0 => Ok(Value::Int(*x as i128)),
                _ => Err(panic(format!(
                    "index out of bounds: the len is {} but the index is {n}",
                    b.len()
                ))),
            }
        }
        Value::Tuple(t) => {
            let n = int_of(&at).unwrap_or(-1);
            t.get(n as usize)
                .cloned()
                .ok_or_else(|| panic("index out of bounds"))
        }
        _ => match v.opaque::<RustMap>() {
            Some(m) => match m.get(i, &at)? {
                Some(found) => Ok(found),
                None => Err(panic("key not found")),
            },
            None => {
                if let Value::Object(_) = &v {
                    let f = i.member(&v, "index")?;
                    return i.call(&f, Arguments::new(vec![at]));
                }
                Err(wrong(i, format!("indexing a {}", v.kind_name())))
            }
        },
    }
}

pub(crate) fn set_index(i: &mut Interpreter, a: Arguments) -> Outcome {
    let (c, k, v) = (arg(&a, 0), arg(&a, 1), arg(&a, 2));
    set_element(i, &c, &k, v)?;
    Ok(Value::None)
}

/// `[value; count]`.
pub(crate) fn repeat(i: &mut Interpreter, a: Arguments) -> Outcome {
    let v = arg(&a, 0);
    let n = int_of(&arg(&a, 1)).unwrap_or(0);
    let mut out = Vec::with_capacity(n as usize);
    for _ in 0..n {
        out.push(clone_value(i, &v)?);
    }
    Ok(Value::list(out))
}

/// The length of a slice, vector, string or tuple.
pub(crate) fn length(v: &Value) -> usize {
    let v = deref(v);
    match &v {
        Value::List(l) => l.borrow().len(),
        Value::Tuple(t) => t.len(),
        Value::Bytes(b) => b.len(),
        _ => text(&v).map_or(0, |s| s.len()),
    }
}

/// Calls the `Vec`/slice method `name` of list `receiver`.
pub(crate) fn list_method(
    i: &mut Interpreter,
    receiver: &Value,
    name: &str,
    a: Arguments,
) -> Outcome {
    let v = deref(receiver);
    let list = match &v {
        Value::List(l) => l.clone(),
        Value::Bytes(b) => Rc::new(RefCell::new(
            b.iter().map(|x| Value::Int(*x as i128)).collect(),
        )),
        Value::Tuple(t) => Rc::new(RefCell::new(t.to_vec())),
        _ => return Err(wrong(i, "a list method of something else")),
    };
    let items = || list.borrow().clone();
    let a0 = arg(&a, 0);
    Ok(match name {
        "len" => Value::Int(list.borrow().len() as i128),
        "is_empty" => Value::Bool(list.borrow().is_empty()),
        "push" | "push_back" => {
            list.borrow_mut().push(a0);
            Value::None
        }
        "push_front" => {
            list.borrow_mut().insert(0, a0);
            Value::None
        }
        "pop" | "pop_back" => {
            let popped = list.borrow_mut().pop();
            option(i, popped)
        }
        "pop_front" => {
            let popped = if list.borrow().is_empty() {
                None
            } else {
                Some(list.borrow_mut().remove(0))
            };
            option(i, popped)
        }
        "insert" => {
            let at = int_of(&a0).unwrap_or(0) as usize;
            let len = list.borrow().len();
            if at > len {
                return Err(panic(format!(
                    "insertion index (is {at}) should be <= len (is {len})"
                )));
            }
            list.borrow_mut().insert(at, arg(&a, 1));
            Value::None
        }
        "remove" | "swap_remove" => {
            let at = int_of(&a0).unwrap_or(0) as usize;
            let len = list.borrow().len();
            if at >= len {
                return Err(panic(format!(
                    "removal index (is {at}) should be < len (is {len})"
                )));
            }
            if name == "remove" {
                list.borrow_mut().remove(at)
            } else {
                list.borrow_mut().swap_remove(at)
            }
        }
        "clear" => {
            list.borrow_mut().clear();
            Value::None
        }
        "truncate" => {
            list.borrow_mut()
                .truncate(int_of(&a0).unwrap_or(0) as usize);
            Value::None
        }
        "extend" | "extend_from_slice" | "append" => {
            let added = collect_all(i, &a0)?;
            if name == "append"
                && let Value::List(other) = deref(&a0)
            {
                other.borrow_mut().clear();
            }
            list.borrow_mut().extend(added);
            Value::None
        }
        "get" => {
            let at = deref(&a0);
            if at.opaque::<RangeValue>().is_some() {
                let len = list.borrow().len();
                match byte_range(&at, len) {
                    Some((x, y)) if x <= y && y <= len => {
                        let slice = Value::list(list.borrow()[x..y].to_vec());
                        some(i, slice)
                    }
                    _ => nothing(i),
                }
            } else {
                let n = int_of(&at).unwrap_or(-1);
                let found = if n < 0 {
                    None
                } else {
                    list.borrow().get(n as usize).cloned()
                };
                option(i, found)
            }
        }
        "get_mut" => {
            let n = int_of(&a0).unwrap_or(-1);
            let len = list.borrow().len();
            if n < 0 || n as usize >= len {
                nothing(i)
            } else {
                let r = Value::Opaque(Rc::new(Reference::Element(
                    Value::List(list.clone()),
                    Value::Int(n),
                )));
                some(i, r)
            }
        }
        "first" | "front" => {
            let f = list.borrow().first().cloned();
            option(i, f)
        }
        "last" | "back" => {
            let f = list.borrow().last().cloned();
            option(i, f)
        }
        "first_mut" | "last_mut" => {
            let len = list.borrow().len();
            if len == 0 {
                nothing(i)
            } else {
                let at = if name == "first_mut" { 0 } else { len - 1 };
                let r = Value::Opaque(Rc::new(Reference::Element(
                    Value::List(list.clone()),
                    Value::Int(at as i128),
                )));
                some(i, r)
            }
        }
        "contains" => {
            for x in items() {
                if equal(i, &x, &a0)? {
                    return Ok(Value::Bool(true));
                }
            }
            Value::Bool(false)
        }
        "iter" | "into_iter" | "drain_all" => iter_of(i, items()),
        "iter_mut" => {
            let len = list.borrow().len();
            let refs = (0..len)
                .map(|at| {
                    Value::Opaque(Rc::new(Reference::Element(
                        Value::List(list.clone()),
                        Value::Int(at as i128),
                    )))
                })
                .collect();
            iter_of(i, refs)
        }
        "drain" => {
            let len = list.borrow().len();
            let (x, y) = byte_range(&a0, len).unwrap_or((0, len));
            let drained: Vec<Value> = list.borrow_mut().drain(x..y).collect();
            iter_of(i, drained)
        }
        "join" | "concat" => {
            let separator = if name == "join" {
                text(&a0).unwrap_or_default()
            } else {
                String::new()
            };
            let parts = items();
            if parts.iter().all(is_text) {
                let joined: Vec<String> = parts.iter().filter_map(text).collect();
                string(joined.join(&separator))
            } else {
                let mut out = vec![];
                for (at, p) in parts.iter().enumerate() {
                    if at > 0 && name == "join" {
                        out.extend(collect_all(i, &a0)?);
                    }
                    out.extend(collect_all(i, p)?);
                }
                Value::list(out)
            }
        }
        "to_vec" | "clone" | "to_owned" | "into_vec" | "into_boxed_slice" | "into" => {
            let mut out = vec![];
            for x in items() {
                out.push(if name == "clone" {
                    clone_value(i, &x)?
                } else {
                    x
                });
            }
            Value::list(out)
        }
        "as_slice" | "as_mut_slice" | "as_ref" | "as_mut" | "borrow" | "deref" => {
            Value::List(list.clone())
        }
        "reverse" => {
            list.borrow_mut().reverse();
            Value::None
        }
        "sort" | "sort_unstable" => {
            let mut v = items();
            sort(i, &mut v, compare)?;
            *list.borrow_mut() = v;
            Value::None
        }
        "sort_by" | "sort_unstable_by" => {
            let mut v = items();
            let f = a0.clone();
            sort(i, &mut v, |i, x, y| {
                let r = i.call(&f, Arguments::new(vec![x.clone(), y.clone()]))?;
                Ok(crate::library::compare::ordering_of(&r).unwrap_or(std::cmp::Ordering::Equal))
            })?;
            *list.borrow_mut() = v;
            Value::None
        }
        "sort_by_key" | "sort_unstable_by_key" | "sort_by_cached_key" => {
            let mut v = items();
            let f = a0.clone();
            sort(i, &mut v, |i, x, y| {
                let kx = i.call(&f, Arguments::new(vec![x.clone()]))?;
                let ky = i.call(&f, Arguments::new(vec![y.clone()]))?;
                compare(i, &kx, &ky)
            })?;
            *list.borrow_mut() = v;
            Value::None
        }
        "dedup" => {
            let mut out: Vec<Value> = vec![];
            for x in items() {
                match out.last() {
                    Some(last) if equal(i, last, &x)? => {}
                    _ => out.push(x),
                }
            }
            *list.borrow_mut() = out;
            Value::None
        }
        "retain" | "retain_mut" => {
            let mut out = vec![];
            for x in items() {
                if i.call(&a0, Arguments::new(vec![x.clone()]))?.truthy() {
                    out.push(x);
                }
            }
            *list.borrow_mut() = out;
            Value::None
        }
        "split_at" => {
            let at = int_of(&a0).unwrap_or(0) as usize;
            let v = items();
            Value::tuple(vec![
                Value::list(v[..at].to_vec()),
                Value::list(v[at..].to_vec()),
            ])
        }
        "split_first" | "split_last" => {
            let v = items();
            if v.is_empty() {
                nothing(i)
            } else if name == "split_first" {
                let pair = Value::tuple(vec![v[0].clone(), Value::list(v[1..].to_vec())]);
                some(i, pair)
            } else {
                let pair = Value::tuple(vec![
                    v[v.len() - 1].clone(),
                    Value::list(v[..v.len() - 1].to_vec()),
                ]);
                some(i, pair)
            }
        }
        "windows" | "chunks" | "chunks_exact" => {
            let n = int_of(&a0).unwrap_or(1).max(1) as usize;
            let v = items();
            let parts: Vec<Value> = if name == "windows" {
                if v.len() < n {
                    vec![]
                } else {
                    (0..=v.len() - n)
                        .map(|s| Value::list(v[s..s + n].to_vec()))
                        .collect()
                }
            } else {
                v.chunks(n)
                    .filter(|c| name == "chunks" || c.len() == n)
                    .map(|c| Value::list(c.to_vec()))
                    .collect()
            };
            iter_of(i, parts)
        }
        "starts_with" | "ends_with" => {
            let other = collect_all(i, &a0)?;
            let v = items();
            if other.len() > v.len() {
                return Ok(Value::Bool(false));
            }
            let part = if name == "starts_with" {
                &v[..other.len()]
            } else {
                &v[v.len() - other.len()..]
            };
            for (x, y) in part.iter().zip(&other) {
                if !equal(i, x, y)? {
                    return Ok(Value::Bool(false));
                }
            }
            Value::Bool(true)
        }
        "swap" => {
            let (x, y) = (
                int_of(&a0).unwrap_or(0) as usize,
                int_of(&arg(&a, 1)).unwrap_or(0) as usize,
            );
            list.borrow_mut().swap(x, y);
            Value::None
        }
        "resize" => {
            let n = int_of(&a0).unwrap_or(0) as usize;
            let fill = arg(&a, 1);
            let mut v = items();
            while v.len() < n {
                v.push(clone_value(i, &fill)?);
            }
            v.truncate(n);
            *list.borrow_mut() = v;
            Value::None
        }
        "fill" => {
            let n = list.borrow().len();
            let mut v = vec![];
            for _ in 0..n {
                v.push(clone_value(i, &a0)?);
            }
            *list.borrow_mut() = v;
            Value::None
        }
        "binary_search" => {
            let v = items();
            let mut found = None;
            let mut insert_at = v.len();
            for (at, x) in v.iter().enumerate() {
                let o = compare(i, x, &a0)?;
                if o.is_eq() {
                    found = Some(at);
                    break;
                }
                if o.is_gt() {
                    insert_at = at;
                    break;
                }
            }
            match found {
                Some(at) => ok(i, Value::Int(at as i128)),
                None => err(i, Value::Int(insert_at as i128)),
            }
        }
        "capacity" => Value::Int(list.borrow().len() as i128),
        "reserve" | "shrink_to_fit" | "reserve_exact" => Value::None,
        "to_ascii_lowercase" | "to_ascii_uppercase" => {
            let b = bytes_of(&v).unwrap_or_default();
            let b = if name.ends_with("lowercase") {
                b.to_ascii_lowercase()
            } else {
                b.to_ascii_uppercase()
            };
            byte_list(&b)
        }
        "is_ascii" => Value::Bool(bytes_of(&v).unwrap_or_default().is_ascii()),
        "write_all" | "write" | "write_str" | "extend_from" => {
            let b = bytes_of(&a0).unwrap_or_default();
            list.borrow_mut()
                .extend(b.iter().map(|x| Value::Int(*x as i128)));
            if name == "write" {
                ok(i, Value::Int(b.len() as i128))
            } else {
                ok(i, Value::None)
            }
        }
        "flush" => ok(i, Value::None),
        "hash" => Value::None,
        _ => {
            // An iterator method of the elements.
            let it = iter_of(i, items());
            return crate::library::iterators::method(i, &it, name, a);
        }
    })
}

/// A stable merge sort by `order`, which may run the program.
pub(crate) fn sort(
    i: &mut Interpreter,
    v: &mut Vec<Value>,
    mut order: impl FnMut(&mut Interpreter, &Value, &Value) -> Result<std::cmp::Ordering, Exception>,
) -> Result<(), Exception> {
    // Insertion into a sorted vector by binary search: stable, and every
    // comparison may fail.
    let mut sorted: Vec<Value> = Vec::with_capacity(v.len());
    for x in v.drain(..) {
        let (mut low, mut high) = (0, sorted.len());
        while low < high {
            let mid = (low + high) / 2;
            if order(i, &sorted[mid], &x)?.is_gt() {
                high = mid;
            } else {
                low = mid + 1;
            }
        }
        sorted.insert(low, x);
    }
    *v = sorted;
    Ok(())
}

/// Calls the map or set method `name`.
pub(crate) fn map_method(
    i: &mut Interpreter,
    receiver: &Value,
    name: &str,
    a: Arguments,
) -> Outcome {
    let v = deref(receiver);
    let Some(m) = v.opaque::<RustMap>() else {
        return Err(wrong(i, "a map method of something else"));
    };
    let a0 = arg(&a, 0);
    Ok(match name {
        "len" => Value::Int(m.len() as i128),
        "is_empty" => Value::Bool(m.len() == 0),
        "clear" => {
            m.clear();
            Value::None
        }
        "insert" => {
            if m.set {
                let had = m.get(i, &a0)?.is_some();
                if !had {
                    m.insert(i, a0, Value::None)?;
                }
                Value::Bool(!had)
            } else {
                let old = m.insert(i, a0, arg(&a, 1))?;
                option(i, old)
            }
        }
        "replace" if m.set => {
            let old = m.remove(i, &a0)?;
            m.insert(i, a0, Value::None)?;
            option(i, old.map(|(k, _)| k))
        }
        "get" => {
            if m.set {
                let found = m
                    .find(i, &key(&a0))?
                    .map(|at| m.entries.borrow()[at].0.clone());
                option(i, found)
            } else {
                let found = m.get(i, &a0)?;
                option(i, found)
            }
        }
        "get_mut" => match m.get(i, &a0)? {
            Some(_) => {
                let r = Value::Opaque(Rc::new(Reference::Element(v.clone(), key(&a0))));
                some(i, r)
            }
            None => nothing(i),
        },
        "contains_key" | "contains" => Value::Bool(m.get(i, &a0)?.is_some()),
        "remove" | "take" => {
            let removed = m.remove(i, &a0)?;
            if m.set {
                if name == "take" {
                    option(i, removed.map(|(k, _)| k))
                } else {
                    Value::Bool(removed.is_some())
                }
            } else {
                option(i, removed.map(|(_, v)| v))
            }
        }
        "remove_entry" => {
            let removed = m.remove(i, &a0)?;
            option(i, removed.map(|(k, v)| Value::tuple(vec![k, v])))
        }
        "entry" => Value::Opaque(Rc::new(Entry {
            map: v.clone(),
            key: key(&a0),
        })),
        "keys" | "into_keys" => {
            let items = m.items(i)?.into_iter().map(|(k, _)| k).collect();
            iter_of(i, items)
        }
        "values" | "into_values" => {
            let items = m.items(i)?.into_iter().map(|(_, v)| v).collect();
            iter_of(i, items)
        }
        "values_mut" => {
            let items = m
                .items(i)?
                .into_iter()
                .map(|(k, _)| Value::Opaque(Rc::new(Reference::Element(v.clone(), k))))
                .collect();
            iter_of(i, items)
        }
        "iter" | "into_iter" | "drain" => {
            let items: Vec<Value> = m
                .items(i)?
                .into_iter()
                .map(|(k, x)| if m.set { k } else { Value::tuple(vec![k, x]) })
                .collect();
            if name == "drain" {
                m.clear();
            }
            iter_of(i, items)
        }
        "iter_mut" => {
            let items = m
                .items(i)?
                .into_iter()
                .map(|(k, _)| {
                    let r = Value::Opaque(Rc::new(Reference::Element(v.clone(), k.clone())));
                    Value::tuple(vec![k, r])
                })
                .collect();
            iter_of(i, items)
        }
        "extend" => {
            for x in collect_all(i, &a0)? {
                if m.set {
                    m.insert(i, x, Value::None)?;
                } else {
                    let (k, x) = match deref(&x) {
                        Value::Tuple(t) if t.len() == 2 => (t[0].clone(), t[1].clone()),
                        _ => return Err(wrong(i, "extending a map with something not a pair")),
                    };
                    m.insert(i, k, x)?;
                }
            }
            Value::None
        }
        "retain" => {
            for (k, x) in m.items(i)? {
                let args = if m.set {
                    vec![k.clone()]
                } else {
                    vec![k.clone(), x]
                };
                if !i.call(&a0, Arguments::new(args))?.truthy() {
                    m.remove(i, &k)?;
                }
            }
            Value::None
        }
        "union" | "intersection" | "difference" | "symmetric_difference" => {
            let op = match name {
                "union" => "|",
                "intersection" => "&",
                "difference" => "-",
                _ => "^",
            };
            let r = set_operator(i, op, &v, &a0)?;
            let items = r
                .opaque::<RustMap>()
                .map(|m| m.items(i))
                .transpose()?
                .unwrap_or_default();
            iter_of(i, items.into_iter().map(|(k, _)| k).collect())
        }
        "is_subset" | "is_superset" | "is_disjoint" => {
            let other = deref(&a0);
            let Some(o) = other.opaque::<RustMap>() else {
                return Err(wrong(i, "a set method given something not a set"));
            };
            let (small, big) = if name == "is_superset" {
                (o, m)
            } else {
                (m, o)
            };
            let mut all = true;
            let mut any = false;
            for (k, _) in small.items(i)? {
                if big.get(i, &k)?.is_some() {
                    any = true;
                } else {
                    all = false;
                }
            }
            Value::Bool(if name == "is_disjoint" { !any } else { all })
        }
        "first_key_value" | "last_key_value" | "first" | "last" | "pop_first" | "pop_last" => {
            let items = m.items(i)?;
            let picked = if name.contains("first") {
                items.first().cloned()
            } else {
                items.last().cloned()
            };
            if name.starts_with("pop")
                && let Some((k, _)) = &picked
            {
                m.remove(i, k)?;
            }
            option(
                i,
                picked.map(|(k, x)| if m.set { k } else { Value::tuple(vec![k, x]) }),
            )
        }
        "clone" => m.copy(i)?,
        _ => {
            let items = m
                .items(i)?
                .into_iter()
                .map(|(k, x)| if m.set { k } else { Value::tuple(vec![k, x]) })
                .collect();
            let it = iter_of(i, items);
            return crate::library::iterators::method(i, &it, name, a);
        }
    })
}

/// A map's entry for a key: `map.entry(key)`.
pub struct Entry {
    pub map: Value,
    pub key: Value,
}

pub(crate) fn entry_method(
    i: &mut Interpreter,
    receiver: &Value,
    name: &str,
    a: Arguments,
) -> Outcome {
    let v = deref(receiver);
    let Some(e) = v.opaque::<Entry>() else {
        return Err(wrong(i, "an entry method of something else"));
    };
    let (map, k) = (e.map.clone(), e.key.clone());
    let Some(m) = map.opaque::<RustMap>() else {
        return Err(wrong(i, "an entry of something not a map"));
    };
    let reference = || Value::Opaque(Rc::new(Reference::Element(map.clone(), k.clone())));
    Ok(match name {
        "or_insert" | "or_insert_with" | "or_default" | "or_insert_with_key" => {
            if m.get(i, &k)?.is_none() {
                let value = match name {
                    "or_insert" => arg(&a, 0),
                    "or_insert_with" => i.call(&arg(&a, 0), Arguments::default())?,
                    "or_insert_with_key" => i.call(&arg(&a, 0), Arguments::new(vec![k.clone()]))?,
                    _ => match wanted(&a) {
                        Some(w) => crate::library::numbers::default_of(i, &w)?,
                        None => {
                            return Err(wrong(
                                i,
                                "or_default where the program does not say of what type",
                            ));
                        }
                    },
                };
                m.insert(i, k.clone(), value)?;
            }
            reference()
        }
        "and_modify" => {
            if m.get(i, &k)?.is_some() {
                i.call(&arg(&a, 0), Arguments::new(vec![reference()]))?;
            }
            v.clone()
        }
        "key" => k.clone(),
        _ => return Err(wrong(i, format!("an entry has no method {name}"))),
    })
}
