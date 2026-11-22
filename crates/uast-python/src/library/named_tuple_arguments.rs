//! How a named tuple type takes what it is called with: its fields by
//! place or by name, the last of them with defaults, and what it refuses
//! worded as CPython words it, where the type's `__new__` is what is
//! called and the class it is given counts as its first argument.

use crate::library::helpers::fail;
use crate::library::named_tuple_shape::Shape;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

/// The values of the fields of `shape` that `a` gives, with `defaults`
/// for the last fields it leaves out.
pub(crate) fn bound(
    i: &mut Interpreter,
    shape: &Shape,
    defaults: &[Value],
    a: Arguments,
) -> Result<Vec<Value>, Exception> {
    let (name, count) = (&shape.name, shape.fields.len());
    let first_default = count - defaults.len();
    if a.positional.len() > count {
        let takes = if first_default == count {
            let plural = if count == 0 { "" } else { "s" };
            format!("{} positional argument{plural}", count + 1)
        } else {
            let (least, most) = (first_default + 1, count + 1);
            format!("from {least} to {most} positional arguments")
        };
        let given = a.positional.len() + 1;
        let message = format!("{name}.__new__() takes {takes} but {given} were given");
        return Err(fail(i, ErrorKind::Type, message));
    }
    let mut items: Vec<Option<Value>> = a.positional.into_iter().map(Some).collect();
    items.resize(count, None);
    for (k, v) in a.keywords {
        let message = match shape.fields.iter().position(|f| *f == k) {
            Some(at) if items[at].is_none() => {
                items[at] = Some(v);
                continue;
            }
            Some(_) => format!("{name}.__new__() got multiple values for argument '{k}'"),
            None => format!("{name}.__new__() got an unexpected keyword argument '{k}'"),
        };
        return Err(fail(i, ErrorKind::Type, message));
    }
    let missing: Vec<&str> = (0..first_default)
        .filter(|&at| items[at].is_none())
        .map(|at| &*shape.fields[at])
        .collect();
    if !missing.is_empty() {
        return Err(fail(i, ErrorKind::Type, lacking(name, &missing)));
    }
    let filled = |(at, item): (usize, Option<Value>)| match item {
        Some(value) => value,
        None => defaults[at - first_default].clone(),
    };
    Ok(items.into_iter().enumerate().map(filled).collect())
}

/// What the `__new__` of the type `name` says of the arguments `missing`
/// that it needs and was not given.
pub(crate) fn lacking(name: &str, missing: &[&str]) -> String {
    let quoted: Vec<String> = missing.iter().map(|m| format!("'{m}'")).collect();
    let listed = match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [one, other] => format!("{one} and {other}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    };
    let plural = if missing.len() == 1 { "" } else { "s" };
    let count = missing.len();
    format!("{name}.__new__() missing {count} required positional argument{plural}: {listed}")
}
