//! The built-ins a lowered `match` statement calls to test its patterns.

use crate::library::builtins::{WRAPPED, class_check};
use crate::library::helpers::{Outcome, arg, fail, integer, native};
use uast_eval::{Arguments, ErrorKind, Interpreter, Map, Value};
use uast_semantic::BinaryOp;

/// Binds the built-ins `match` statements use in `m`.
pub(crate) fn insert(m: &mut Map) {
    m.insert_str("$match_sequence", native("$match_sequence", sequence));
    m.insert_str("$match_mapping", native("$match_mapping", mapping));
    m.insert_str("$match_rest", native("$match_rest", rest));
    m.insert_str("$match_class", native("$match_class", class));
}

/// The value a program's object made from a built-in type keeps, or the
/// value itself.
pub(crate) fn unwrapped(v: &Value) -> Value {
    match v {
        Value::Object(o) => o
            .fields
            .borrow()
            .get_str(WRAPPED)
            .unwrap_or_else(|| v.clone()),
        _ => v.clone(),
    }
}

/// `$match_sequence(value, count, starred)`: the elements of `value` when it
/// is a sequence (not text or bytes) of `count` elements, or at least that
/// many when the pattern has a starred item; None otherwise.
fn sequence(i: &mut Interpreter, a: Arguments) -> Outcome {
    let value = arg(i, &a, 0, "value")?;
    let count = arg(i, &a, 1, "count")?;
    let count = integer(i, &count)?;
    let starred = arg(i, &a, 2, "starred")?;
    let starred = i.truth(&starred)?;
    let elements = match unwrapped(&value) {
        Value::List(l) => l.borrow().clone(),
        Value::Tuple(t) => t.to_vec(),
        _ => return Ok(Value::None),
    };
    let fits = if starred {
        elements.len() as i128 >= count
    } else {
        elements.len() as i128 == count
    };
    Ok(if fits {
        Value::list(elements)
    } else {
        Value::None
    })
}

/// Whether `value` is a mapping a mapping pattern can match.
fn is_mapping(value: &Value) -> bool {
    match unwrapped(value) {
        Value::Map(m) => !m.borrow().is_namespace(),
        _ => false,
    }
}

/// `$match_mapping(value, keys)`: the values of `keys` in `value` when it is
/// a mapping that has them all; None otherwise.
fn mapping(i: &mut Interpreter, a: Arguments) -> Outcome {
    let value = arg(i, &a, 0, "value")?;
    let keys = arg(i, &a, 1, "keys")?;
    if !is_mapping(&value) {
        return Ok(Value::None);
    }
    let mut out = vec![];
    for key in i.elements(&keys)? {
        let present = i.binary(BinaryOp::In, &key, &value)?;
        if !i.truth(&present)? {
            return Ok(Value::None);
        }
        out.push(i.index(&value, &key)?);
    }
    Ok(Value::list(out))
}

/// `$match_rest(value, keys)`: a dict of what `value` maps besides `keys`.
fn rest(i: &mut Interpreter, a: Arguments) -> Outcome {
    let value = arg(i, &a, 0, "value")?;
    let keys = arg(i, &a, 1, "keys")?;
    let keys = i.elements(&keys)?;
    let mut out = Map::data();
    let Value::Map(source) = unwrapped(&value) else {
        return Ok(Value::map(out));
    };
    let entries: Vec<(Value, Value)> = source
        .borrow()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    'entries: for (k, v) in entries {
        for key in &keys {
            let same = i.binary(BinaryOp::Equal, &k, key)?;
            if i.truth(&same)? {
                continue 'entries;
            }
        }
        let k = i.key_for(&k, &out)?;
        out.insert(k, v).ok();
    }
    Ok(Value::map(out))
}

/// Built-in types a class pattern with one positional pattern matches
/// against the value itself.
const SELF_MATCHING: [&str; 11] = [
    "bool",
    "bytearray",
    "bytes",
    "dict",
    "float",
    "frozenset",
    "int",
    "list",
    "set",
    "str",
    "tuple",
];

/// `$match_class(value, class, positional, keywords)`: when `value` is an
/// instance of `class`, its attributes the patterns match (the first
/// `positional` named by the class's `__match_args__`, then `keywords`);
/// None when it is not or lacks one of them.
fn class(i: &mut Interpreter, a: Arguments) -> Outcome {
    let value = arg(i, &a, 0, "value")?;
    let class = arg(i, &a, 1, "class")?;
    let positional = arg(i, &a, 2, "positional")?;
    let positional = integer(i, &positional)?;
    let keywords = arg(i, &a, 3, "keywords")?;
    let keywords = i.elements(&keywords)?;
    if !matches!(class, Value::Class(_) | Value::Native(_) | Value::Tuple(_)) {
        return Err(fail(
            i,
            ErrorKind::Type,
            "called match pattern must be a class",
        ));
    }
    if !class_check(i, &value, &class, "__instancecheck__")? {
        return Ok(Value::None);
    }
    let class_name = match &class {
        Value::Class(c) => c.name.to_string(),
        Value::Native(n) => n.name.to_string(),
        _ => String::new(),
    };
    let mut names: Vec<Value> = vec![];
    let mut out = vec![];
    if positional > 0 {
        if SELF_MATCHING.contains(&class_name.as_str())
            && !matches!(value, Value::Object(_) if class_name != "bytearray")
        {
            if positional > 1 {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("{class_name}() accepts 1 positional sub-pattern ({positional} given)"),
                ));
            }
            out.push(value.clone());
        } else {
            let args = match i.member(&class, "__match_args__") {
                Ok(args) => i.elements(&args)?,
                Err(_) => vec![],
            };
            if positional as usize > args.len() {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!(
                        "{class_name}() accepts {} positional sub-patterns ({positional} given)",
                        args.len()
                    ),
                ));
            }
            names.extend(args.into_iter().take(positional as usize));
        }
    }
    names.extend(keywords);
    for n in names {
        let Value::Str(n) = n else {
            return Err(fail(
                i,
                ErrorKind::Type,
                "__match_args__ elements must be strings",
            ));
        };
        match i.member(&value, &n) {
            Ok(v) => out.push(v),
            Err(_) => return Ok(Value::None),
        }
    }
    Ok(Value::list(out))
}
