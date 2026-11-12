//! Iterators: lazy, as Rust's are, so a `take` of an endless one ends and
//! a closure runs only for the elements asked for.

use crate::library::collections::{RangeValue, RustMap};
use crate::library::compare::{compare, ordering_of};
use crate::library::helpers::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use uast_eval::{Arguments, Exception, Interpreter, Value};

pub struct Iter(pub RefCell<State>);

pub enum State {
    Items(VecDeque<Value>),
    Count {
        next: i128,
        end: Option<i128>,
        step: i128,
    },
    Chars {
        next: u32,
        end: u32,
    },
    /// The program's own iterator: an object with a `next` method.
    Program(Value),
    Map(Value, Value),
    Filter(Value, Value),
    FilterMap(Value, Value),
    MapWhile(Value, Value, bool),
    FlatMap(Value, Option<Value>, Option<Value>),
    Enumerate(Value, i128),
    Zip(Value, Value),
    Chain(Value, Value, bool),
    Skip(Value, usize),
    Take(Value, usize),
    TakeWhile(Value, Value, bool),
    SkipWhile(Value, Value, bool),
    StepBy(Value, usize, bool),
    Peekable(Value, Option<Option<Value>>),
    Inspect(Value, Value),
    Scan(Value, Value, Value),
    Once(Option<Value>),
    Repeat(Value),
    FromFn(Value),
    Successors(Option<Value>, Value),
    Cycle(Value, Vec<Value>, usize, bool),
}

fn wrap(state: State) -> Value {
    Value::Opaque(Rc::new(Iter(RefCell::new(state))))
}

/// An iterator over `items`.
pub(crate) fn iter_of(_: &mut Interpreter, items: Vec<Value>) -> Value {
    wrap(State::Items(items.into()))
}

/// The iterator `for` and `into_iter` make of a value.
pub(crate) fn into_iter(i: &mut Interpreter, v: &Value) -> Result<Value, Exception> {
    let v = deref(v);
    if v.opaque::<Iter>().is_some() {
        return Ok(v);
    }
    if let Some(r) = v.opaque::<RangeValue>() {
        return range_iter(i, r);
    }
    if let Some(m) = v.opaque::<RustMap>() {
        let items = m
            .items(i)?
            .into_iter()
            .map(|(k, x)| if m.set { k } else { Value::tuple(vec![k, x]) })
            .collect();
        return Ok(iter_of(i, items));
    }
    match &v {
        Value::List(l) => {
            let items = l.borrow().clone();
            Ok(iter_of(i, items))
        }
        Value::Tuple(t) => Ok(iter_of(i, t.to_vec())),
        Value::Bytes(b) => Ok(iter_of(
            i,
            b.iter().map(|x| Value::Int(*x as i128)).collect(),
        )),
        Value::Object(o) => {
            if o.class.member("next").is_some() {
                return Ok(wrap(State::Program(v.clone())));
            }
            let f = i.member(&v, "into_iter")?;
            let made = i.call(&f, Arguments::default())?;
            into_iter(i, &made)
        }
        _ => Err(wrong(i, format!("iterating over a {}", v.kind_name()))),
    }
}

fn range_iter(i: &mut Interpreter, r: &RangeValue) -> Result<Value, Exception> {
    if let (Some(a), Some(b)) = (text(&r.start), text(&r.end)) {
        let (a, b) = (
            a.chars().next().unwrap_or('\0') as u32,
            b.chars().next().unwrap_or('\0') as u32,
        );
        return Ok(wrap(State::Chars {
            next: a,
            end: b + u32::from(r.inclusive),
        }));
    }
    let Some(start) = int_of(&r.start) else {
        return Err(wrong(i, "a range without a start cannot be iterated"));
    };
    let end = int_of(&r.end).map(|e| e + i128::from(r.inclusive));
    Ok(wrap(State::Count {
        next: start,
        end,
        step: 1,
    }))
}

/// The next element of iterator `it`.
pub(crate) fn next(i: &mut Interpreter, it: &Value) -> Result<Option<Value>, Exception> {
    let Some(iter) = it.opaque::<Iter>() else {
        return Err(wrong(i, "next of something not an iterator"));
    };
    // The state is taken out while the program runs, which may read this
    // iterator again (and finds it empty, as Rust would not let it).
    let mut state = std::mem::replace(&mut *iter.0.borrow_mut(), State::Items(VecDeque::new()));
    let result = step(i, &mut state);
    *iter.0.borrow_mut() = state;
    result
}

fn call(i: &mut Interpreter, f: &Value, args: Vec<Value>) -> Result<Value, Exception> {
    i.call(f, Arguments::new(args))
}

fn step(i: &mut Interpreter, state: &mut State) -> Result<Option<Value>, Exception> {
    Ok(match state {
        State::Items(items) => items.pop_front(),
        State::Count { next, end, step } => {
            if end.is_some_and(|e| if *step > 0 { *next >= e } else { *next <= e }) {
                None
            } else {
                let v = *next;
                *next += *step;
                Some(Value::Int(v))
            }
        }
        State::Chars { next, end } => {
            while *next < *end && char::from_u32(*next).is_none() {
                *next += 1;
            }
            if *next >= *end {
                None
            } else {
                let c = char::from_u32(*next).unwrap_or('\0');
                *next += 1;
                Some(Value::str(c.to_string()))
            }
        }
        State::Program(object) => {
            let f = i.member(object, "next")?;
            let r = i.call(&f, Arguments::default())?;
            match option_of(&r) {
                Some(found) => found,
                None => return Err(wrong(i, "a next method that gives no Option")),
            }
        }
        State::Map(inner, f) => match next(i, inner)? {
            Some(x) => Some(call(i, f, vec![x])?),
            None => None,
        },
        State::Filter(inner, f) => loop {
            match next(i, inner)? {
                Some(x) => {
                    if call(i, f, vec![x.clone()])?.truthy() {
                        break Some(x);
                    }
                }
                None => break None,
            }
        },
        State::FilterMap(inner, f) => loop {
            match next(i, inner)? {
                Some(x) => {
                    let r = call(i, f, vec![x])?;
                    if let Some(Some(found)) = option_of(&r) {
                        break Some(found);
                    }
                }
                None => break None,
            }
        },
        State::MapWhile(inner, f, done) => {
            if *done {
                return Ok(None);
            }
            match next(i, inner)? {
                Some(x) => {
                    let r = call(i, f, vec![x])?;
                    match option_of(&r) {
                        Some(Some(found)) => Some(found),
                        _ => {
                            *done = true;
                            None
                        }
                    }
                }
                None => None,
            }
        }
        State::FlatMap(inner, f, current) => loop {
            if let Some(c) = current
                && let Some(x) = next(i, c)?
            {
                break Some(x);
            }
            match next(i, inner)? {
                Some(x) => {
                    let made = match f {
                        Some(f) => call(i, f, vec![x])?,
                        None => x,
                    };
                    let made = if let Some(found) = option_of(&made) {
                        iter_of(i, found.into_iter().collect())
                    } else if let Some(found) = result_of(&made) {
                        iter_of(i, found.ok().into_iter().collect())
                    } else if is_text(&made) {
                        let s = text(&made).unwrap_or_default();
                        iter_of(i, s.chars().map(|c| Value::str(c.to_string())).collect())
                    } else {
                        into_iter(i, &made)?
                    };
                    *current = Some(made);
                }
                None => break None,
            }
        },
        State::Enumerate(inner, n) => match next(i, inner)? {
            Some(x) => {
                let v = Value::tuple(vec![Value::Int(*n), x]);
                *n += 1;
                Some(v)
            }
            None => None,
        },
        State::Zip(a, b) => match next(i, a)? {
            Some(x) => next(i, b)?.map(|y| Value::tuple(vec![x, y])),
            None => None,
        },
        State::Chain(a, b, first_done) => {
            if !*first_done {
                if let Some(x) = next(i, a)? {
                    return Ok(Some(x));
                }
                *first_done = true;
            }
            next(i, b)?
        }
        State::Skip(inner, n) => {
            while *n > 0 {
                *n -= 1;
                if next(i, inner)?.is_none() {
                    return Ok(None);
                }
            }
            next(i, inner)?
        }
        State::Take(inner, n) => {
            if *n == 0 {
                None
            } else {
                *n -= 1;
                next(i, inner)?
            }
        }
        State::TakeWhile(inner, f, done) => {
            if *done {
                return Ok(None);
            }
            match next(i, inner)? {
                Some(x) => {
                    if call(i, f, vec![x.clone()])?.truthy() {
                        Some(x)
                    } else {
                        *done = true;
                        None
                    }
                }
                None => None,
            }
        }
        State::SkipWhile(inner, f, started) => loop {
            match next(i, inner)? {
                Some(x) => {
                    if *started || !call(i, f, vec![x.clone()])?.truthy() {
                        *started = true;
                        break Some(x);
                    }
                }
                None => break None,
            }
        },
        State::StepBy(inner, n, started) => {
            if !*started {
                *started = true;
                next(i, inner)?
            } else {
                for _ in 0..n.saturating_sub(1) {
                    if next(i, inner)?.is_none() {
                        return Ok(None);
                    }
                }
                next(i, inner)?
            }
        }
        State::Peekable(inner, peeked) => match peeked.take() {
            Some(p) => p,
            None => next(i, inner)?,
        },
        State::Inspect(inner, f) => match next(i, inner)? {
            Some(x) => {
                call(i, f, vec![x.clone()])?;
                Some(x)
            }
            None => None,
        },
        State::Scan(inner, acc, f) => match next(i, inner)? {
            Some(x) => {
                let r = Value::Opaque(Rc::new(crate::library::values::Cell(RefCell::new(
                    acc.clone(),
                ))));
                let reference = Value::Opaque(Rc::new(crate::library::values::Reference::Inside(
                    r.clone(),
                )));
                let out = call(i, f, vec![reference, x])?;
                if let Some(c) = r.opaque::<crate::library::values::Cell>() {
                    *acc = c.0.borrow().clone();
                }
                option_of(&out).flatten()
            }
            None => None,
        },
        State::Once(v) => v.take(),
        State::Repeat(v) => Some(v.clone()),
        State::FromFn(f) => {
            let r = call(i, f, vec![])?;
            option_of(&r).flatten()
        }
        State::Successors(current, f) => match current.take() {
            Some(v) => {
                let r = call(i, f, vec![v.clone()])?;
                *current = option_of(&r).flatten();
                Some(v)
            }
            None => None,
        },
        State::Cycle(inner, seen, at, exhausted) => {
            if !*exhausted {
                match next(i, inner)? {
                    Some(x) => {
                        seen.push(x.clone());
                        return Ok(Some(x));
                    }
                    None => *exhausted = true,
                }
            }
            if seen.is_empty() {
                None
            } else {
                let v = seen[*at % seen.len()].clone();
                *at += 1;
                Some(v)
            }
        }
    })
}

/// Every remaining element of whatever `v` iterates over.
pub(crate) fn collect_all(i: &mut Interpreter, v: &Value) -> Result<Vec<Value>, Exception> {
    let d = deref(v);
    if is_text(&d) {
        // `extend` of a string's characters, or of strings.
        return Ok(text(&d)
            .unwrap_or_default()
            .chars()
            .map(|c| Value::str(c.to_string()))
            .collect());
    }
    if let Some(found) = option_of(&d) {
        return Ok(found.into_iter().collect());
    }
    let it = into_iter(i, &d)?;
    let mut out = vec![];
    while let Some(x) = next(i, &it)? {
        out.push(x);
    }
    Ok(out)
}

/// The kind of collection a type written by the program names.
fn collection(wanted: Option<&str>) -> &'static str {
    let Some(w) = wanted else { return "Vec" };
    let w = w.trim();
    for (name, kind) in [
        ("Result", "Result"),
        ("Option", "Option"),
        ("HashMap", "HashMap"),
        ("BTreeMap", "BTreeMap"),
        ("HashSet", "HashSet"),
        ("BTreeSet", "BTreeSet"),
        ("IndexMap", "HashMap"),
        ("String", "String"),
        ("PathBuf", "PathBuf"),
        ("OsString", "String"),
        ("Box<str>", "String"),
        ("Vec", "Vec"),
        ("VecDeque", "Vec"),
        ("Box", "Vec"),
    ] {
        if w.starts_with(name) {
            return kind;
        }
    }
    "Vec"
}

/// The type inside `Result<...>` or `Option<...>`.
fn inner_type(wanted: &str) -> String {
    let w = wanted.trim();
    let open = w.find('<').map_or(w.len(), |a| a + 1);
    let inside = &w[open..w.len().saturating_sub(1).max(open)];
    crate::library::numbers::split_top(inside)
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// `collect()` into the collection `wanted` names.
pub(crate) fn collect(
    i: &mut Interpreter,
    it: &Value,
    wanted: Option<&str>,
) -> Result<Value, Exception> {
    let kind = collection(wanted);
    if kind == "Result" || kind == "Option" {
        let inner = inner_type(wanted.unwrap_or(""));
        let mut good = vec![];
        while let Some(x) = next(i, it)? {
            if kind == "Result" {
                match result_of(&x) {
                    Some(Ok(v)) => good.push(v),
                    Some(Err(e)) => return Ok(err(i, e)),
                    None => good.push(x),
                }
            } else {
                match option_of(&x) {
                    Some(Some(v)) => good.push(v),
                    Some(None) => return Ok(nothing(i)),
                    None => good.push(x),
                }
            }
        }
        let gathered = iter_of(i, good);
        let made = collect(i, &gathered, Some(&inner))?;
        return Ok(if kind == "Result" {
            ok(i, made)
        } else {
            some(i, made)
        });
    }
    let items = collect_all(i, it)?;
    Ok(match kind {
        "String" => {
            let mut s = String::new();
            for x in &items {
                s.push_str(&text(x).unwrap_or_default());
            }
            string(s)
        }
        "PathBuf" => {
            let mut p = std::path::PathBuf::new();
            for x in &items {
                p.push(text(x).unwrap_or_default());
            }
            path_value(p)
        }
        "HashMap" | "BTreeMap" | "HashSet" | "BTreeSet" => {
            let set = kind.ends_with("Set");
            let m = crate::library::collections::new_map(set, kind.starts_with("BTree"));
            if let Some(map) = m.opaque::<RustMap>() {
                for x in items {
                    if set {
                        map.insert(i, x, Value::None)?;
                    } else {
                        match deref(&x) {
                            Value::Tuple(t) if t.len() == 2 => {
                                map.insert(i, t[0].clone(), t[1].clone())?;
                            }
                            _ => return Err(wrong(i, "collecting a map from something not pairs")),
                        }
                    }
                }
            }
            m
        }
        _ => Value::list(items),
    })
}

/// Calls the iterator method `name` of `it`.
pub(crate) fn method(i: &mut Interpreter, receiver: &Value, name: &str, a: Arguments) -> Outcome {
    let it = into_iter(i, receiver)?;
    let a0 = arg(&a, 0);
    let a1 = arg(&a, 1);
    Ok(match name {
        "next" => {
            let n = next(i, &it)?;
            option(i, n)
        }
        "next_back" => {
            let mut items = collect_all(i, &it)?;
            let last = items.pop();
            if let Some(iter) = it.opaque::<Iter>() {
                *iter.0.borrow_mut() = State::Items(items.into());
            }
            option(i, last)
        }
        "map" => wrap(State::Map(it, a0)),
        "filter" => wrap(State::Filter(it, a0)),
        "filter_map" => wrap(State::FilterMap(it, a0)),
        "map_while" => wrap(State::MapWhile(it, a0, false)),
        "flat_map" => wrap(State::FlatMap(it, Some(a0), None)),
        "flatten" => wrap(State::FlatMap(it, None, None)),
        "enumerate" => wrap(State::Enumerate(it, 0)),
        "zip" => {
            let other = into_iter(i, &a0)?;
            wrap(State::Zip(it, other))
        }
        "chain" => {
            let other = into_iter(i, &a0)?;
            wrap(State::Chain(it, other, false))
        }
        "skip" => wrap(State::Skip(it, int_of(&a0).unwrap_or(0) as usize)),
        "take" => wrap(State::Take(it, int_of(&a0).unwrap_or(0) as usize)),
        "take_while" => wrap(State::TakeWhile(it, a0, false)),
        "skip_while" => wrap(State::SkipWhile(it, a0, false)),
        "step_by" => wrap(State::StepBy(
            it,
            int_of(&a0).unwrap_or(1).max(1) as usize,
            false,
        )),
        "peekable" => wrap(State::Peekable(it, None)),
        "peek" | "peek_mut" => {
            let Some(iter) = it.opaque::<Iter>() else {
                unreachable!()
            };
            let peeked = {
                let state = iter.0.borrow();
                match &*state {
                    State::Peekable(_, Some(p)) => Some(p.clone()),
                    _ => None,
                }
            };
            let found = match peeked {
                Some(p) => p,
                None => {
                    let n = next(i, &it)?;
                    let mut state = iter.0.borrow_mut();
                    match &mut *state {
                        State::Peekable(_, slot) => *slot = Some(n.clone()),
                        other => {
                            let old = std::mem::replace(other, State::Items(VecDeque::new()));
                            let inner = wrap(old);
                            *other = State::Peekable(inner, Some(n.clone()));
                        }
                    }
                    n
                }
            };
            option(i, found)
        }
        "next_if" | "next_if_eq" => {
            let peeked = method(i, &it, "peek", Arguments::default())?;
            match option_of(&peeked).flatten() {
                Some(x) => {
                    let take = if name == "next_if" {
                        call(i, &a0, vec![x.clone()])?.truthy()
                    } else {
                        crate::library::compare::equal(i, &x, &a0)?
                    };
                    if take {
                        let n = next(i, &it)?;
                        option(i, n)
                    } else {
                        nothing(i)
                    }
                }
                None => nothing(i),
            }
        }
        "inspect" => wrap(State::Inspect(it, a0)),
        "scan" => wrap(State::Scan(it, a0, a1)),
        "cycle" => wrap(State::Cycle(it, vec![], 0, false)),
        "cloned" | "copied" | "by_ref" | "fuse" | "into_iter" | "iter" => it,
        "rev" => {
            let mut items = collect_all(i, &it)?;
            items.reverse();
            iter_of(i, items)
        }
        "collect" => collect(i, &it, wanted(&a).as_deref())?,
        "count" => Value::Int(collect_all(i, &it)?.len() as i128),
        "last" => {
            let last = collect_all(i, &it)?.pop();
            option(i, last)
        }
        "nth" => {
            let mut n = int_of(&a0).unwrap_or(0);
            loop {
                let x = next(i, &it)?;
                if n == 0 || x.is_none() {
                    break option(i, x);
                }
                n -= 1;
            }
        }
        "sum" | "product" => {
            let items = collect_all(i, &it)?;
            let float = items.iter().any(|x| matches!(deref(x), Value::Float(_)))
                || wanted(&a).is_some_and(|w| w.contains("f64") || w.contains("f32"));
            if float {
                let mut acc = if name == "sum" { 0.0 } else { 1.0 };
                for x in items {
                    let f = float_of(&x).unwrap_or(0.0);
                    if name == "sum" { acc += f } else { acc *= f }
                }
                Value::Float(acc)
            } else {
                let mut acc: i128 = if name == "sum" { 0 } else { 1 };
                for x in items {
                    let n = int_of(&x).unwrap_or(0);
                    if name == "sum" { acc += n } else { acc *= n }
                }
                Value::Int(acc)
            }
        }
        "max" | "min" | "max_by_key" | "min_by_key" | "max_by" | "min_by" => {
            let items = collect_all(i, &it)?;
            let mut best: Option<(Value, Value)> = None;
            for x in items {
                let k = if name.ends_with("_key") {
                    call(i, &a0, vec![x.clone()])?
                } else {
                    x.clone()
                };
                best = Some(match best {
                    None => (k, x),
                    Some((bk, bx)) => {
                        let o = if name.ends_with("_by") {
                            let r = call(i, &a0, vec![k.clone(), bk.clone()])?;
                            ordering_of(&r).unwrap_or(std::cmp::Ordering::Equal)
                        } else {
                            compare(i, &k, &bk)?
                        };
                        let replace = if name.starts_with("max") {
                            o.is_ge()
                        } else {
                            o.is_lt()
                        };
                        if replace { (k, x) } else { (bk, bx) }
                    }
                });
            }
            option(i, best.map(|(_, x)| x))
        }
        "any" | "all" => loop {
            match next(i, &it)? {
                Some(x) => {
                    let hit = call(i, &a0, vec![x])?.truthy();
                    if name == "any" && hit {
                        break Value::Bool(true);
                    }
                    if name == "all" && !hit {
                        break Value::Bool(false);
                    }
                }
                None => break Value::Bool(name == "all"),
            }
        },
        "find" | "position" | "find_map" => {
            let mut at = 0;
            loop {
                match next(i, &it)? {
                    Some(x) => {
                        let r = call(i, &a0, vec![x.clone()])?;
                        match name {
                            "find" if r.truthy() => break some(i, x),
                            "position" if r.truthy() => break some(i, Value::Int(at)),
                            "find_map" => {
                                if let Some(Some(found)) = option_of(&r) {
                                    break some(i, found);
                                }
                            }
                            _ => {}
                        }
                        at += 1;
                    }
                    None => break nothing(i),
                }
            }
        }
        "rposition" => {
            let items = collect_all(i, &it)?;
            let mut found = None;
            for (at, x) in items.into_iter().enumerate().rev() {
                if call(i, &a0, vec![x])?.truthy() {
                    found = Some(at);
                    break;
                }
            }
            option(i, found.map(|a| Value::Int(a as i128)))
        }
        "fold" => {
            let mut acc = a0;
            while let Some(x) = next(i, &it)? {
                acc = call(i, &a1, vec![acc, x])?;
            }
            acc
        }
        "try_fold" => {
            let mut acc = a0;
            while let Some(x) = next(i, &it)? {
                let r = call(i, &a1, vec![acc, x])?;
                match (result_of(&r), option_of(&r)) {
                    (Some(Ok(v)), _) | (_, Some(Some(v))) => acc = v,
                    _ => return Ok(r),
                }
            }
            if wanted(&a).is_some_and(|w| w.starts_with("Option")) {
                some(i, acc)
            } else {
                ok(i, acc)
            }
        }
        "reduce" => {
            let mut acc = next(i, &it)?;
            while let Some(x) = next(i, &it)? {
                let current = acc.take().unwrap_or(Value::None);
                acc = Some(call(i, &a0, vec![current, x])?);
            }
            option(i, acc)
        }
        "for_each" => {
            while let Some(x) = next(i, &it)? {
                call(i, &a0, vec![x])?;
            }
            Value::None
        }
        "try_for_each" => {
            while let Some(x) = next(i, &it)? {
                let r = call(i, &a0, vec![x])?;
                if matches!(result_of(&r), Some(Err(_))) || matches!(option_of(&r), Some(None)) {
                    return Ok(r);
                }
            }
            ok(i, Value::None)
        }
        "partition" => {
            let (mut yes, mut no) = (vec![], vec![]);
            while let Some(x) = next(i, &it)? {
                if call(i, &a0, vec![x.clone()])?.truthy() {
                    yes.push(x);
                } else {
                    no.push(x);
                }
            }
            Value::tuple(vec![Value::list(yes), Value::list(no)])
        }
        "unzip" => {
            let (mut left, mut right) = (vec![], vec![]);
            while let Some(x) = next(i, &it)? {
                if let Value::Tuple(t) = deref(&x)
                    && t.len() == 2
                {
                    left.push(t[0].clone());
                    right.push(t[1].clone());
                }
            }
            Value::tuple(vec![Value::list(left), Value::list(right)])
        }
        "size_hint" => Value::tuple(vec![Value::Int(0), Value::None]),
        "len" => Value::Int(collect_all(i, &it)?.len() as i128),
        "is_empty" => Value::Bool(collect_all(i, &it)?.is_empty()),
        "eq" => {
            let x = collect_all(i, &it)?;
            let y = collect_all(i, &a0)?;
            Value::Bool(crate::library::compare::equal(
                i,
                &Value::list(x),
                &Value::list(y),
            )?)
        }
        "sorted" => {
            let mut items = collect_all(i, &it)?;
            crate::library::collections::sort(i, &mut items, compare)?;
            iter_of(i, items)
        }
        "join" => {
            let items = collect_all(i, &it)?;
            let separator = text(&a0).unwrap_or_default();
            let mut parts = vec![];
            for x in items {
                parts.push(crate::library::format::display(i, &x)?);
            }
            string(parts.join(&separator))
        }
        "contains" => {
            let r = deref(receiver);
            if let Some(range) = r.opaque::<RangeValue>() {
                let low = range.start.clone();
                let high = range.end.clone();
                let above = matches!(low, Value::None) || compare(i, &a0, &low)?.is_ge();
                let below = matches!(high, Value::None)
                    || if range.inclusive {
                        compare(i, &a0, &high)?.is_le()
                    } else {
                        compare(i, &a0, &high)?.is_lt()
                    };
                Value::Bool(above && below)
            } else {
                let items = collect_all(i, &it)?;
                let mut found = false;
                for x in items {
                    if crate::library::compare::equal(i, &x, &a0)? {
                        found = true;
                        break;
                    }
                }
                Value::Bool(found)
            }
        }
        _ => return Err(wrong(i, format!("an iterator has no method {name}"))),
    })
}

pub(crate) fn once(v: Value) -> Value {
    wrap(State::Once(Some(v)))
}

pub(crate) fn repeat(v: Value) -> Value {
    wrap(State::Repeat(v))
}

pub(crate) fn from_fn(f: Value) -> Value {
    wrap(State::FromFn(f))
}

pub(crate) fn successors(first: Option<Value>, f: Value) -> Value {
    wrap(State::Successors(first, f))
}

pub(crate) fn empty() -> Value {
    wrap(State::Items(VecDeque::new()))
}
