//! The methods `namedtuple` gives its tuples, `_make`, `_replace` and
//! `_asdict`, read from the type or from one of its tuples. CPython
//! writes them in Python: `_replace` is `self._make` of the tuple's
//! values with those named put in their places, so a tuple that has not
//! as many elements as its type has fields (one made by another type's
//! `__new__`) is refused there, and never read past its end.

use crate::library::format::py_repr;
use crate::library::helpers::{Outcome, fail, method};
use crate::library::named_tuple_arguments::Signature;
use crate::library::named_tuple_shape::Shape;
use crate::library::named_tuples::{make, shape_of};
use crate::library::python_host::PythonHost;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Map, Native, Value};

/// What `_replace` was given by name.
type Changes = Vec<(Rc<str>, Value)>;

/// What a method read from the type does with the type, its fields and
/// what it was called with.
type OfType = fn(&mut Interpreter, &Rc<Native>, &Rc<Shape>, Arguments) -> Outcome;

/// What a method read from a tuple does with the tuple's type, its
/// fields, the tuple's values and what it was called with.
type OfTuple = fn(&mut Interpreter, &Rc<Native>, &Rc<Shape>, &[Value], Arguments) -> Outcome;

/// The method `name` of the named tuple type `kind`, read from the type:
/// `_make` is of the type, the others take the tuple first. Each holds
/// the type where the collector sees it.
pub(crate) fn of_type(kind: &Value, name: &str) -> Option<Value> {
    let body: OfType = match name {
        "_make" => |i, kind, shape, a| {
            let source = signature(shape, "_make", 1, &["iterable"])
                .bind(i, a)?
                .swap_remove(0);
            let items = i.elements(&source)?;
            counted(i, kind, shape, items)
        },
        // What makes the tuple anew is its own `_make`: the tuple may be
        // of a class deriving from the type.
        "_replace" => |i, _, shape, mut a| {
            let by_place = Arguments::new(std::mem::take(&mut a.positional));
            let tuple = signature(shape, "_replace", 0, &["self"])
                .bind(i, by_place)?
                .swap_remove(0);
            let items = changed(shape, i.elements(&tuple)?, &mut a.keywords);
            let make = i.member(&tuple, "_make")?;
            let result = i.call(&make, Arguments::new(vec![Value::list(items)]))?;
            known(i, a.keywords)?;
            Ok(result)
        },
        "_asdict" => |i, _, shape, a| {
            let tuple = signature(shape, "_asdict", 0, &["self"])
                .bind(i, a)?
                .swap_remove(0);
            Ok(as_dict(shape, i.elements(&tuple)?))
        },
        _ => return None,
    };
    Some(method(name, kind, move |i, kind, a| match kind {
        Value::Native(native) => match shape_of(native) {
            Some(shape) => body(i, native, &shape, a),
            None => Err(fail(i, ErrorKind::Type, "not a named tuple type")),
        },
        _ => Err(fail(i, ErrorKind::Type, "not a named tuple type")),
    }))
}

/// The method `name` of `tuple`, a named tuple of the type `kind`. It
/// holds the tuple, and finds the tuple's type and fields through it when
/// it is called: a method that kept the type itself would keep it out of
/// the collector's sight.
pub(crate) fn of_tuple(tuple: &Value, kind: &Rc<Native>, name: &str) -> Option<Value> {
    let body: OfTuple = match name {
        "_make" => return of_type(&Value::Native(kind.clone()), name),
        "_replace" => |i, kind, shape, values, mut a| {
            let by_place = Arguments::new(std::mem::take(&mut a.positional));
            signature(shape, "_replace", 1, &[]).bind(i, by_place)?;
            let items = changed(shape, values.to_vec(), &mut a.keywords);
            let result = counted(i, kind, shape, items)?;
            known(i, a.keywords)?;
            Ok(result)
        },
        "_asdict" => |i, _, shape, values, a| {
            signature(shape, "_asdict", 1, &[]).bind(i, a)?;
            Ok(as_dict(shape, values.to_vec()))
        },
        _ => return None,
    };
    Some(method(name, tuple, move |i, tuple, a| {
        let named = match tuple {
            Value::Tuple(values) => i
                .host_as::<PythonHost>()
                .and_then(|host| host.named.entry(values))
                .map(|entry| (values, entry)),
            _ => None,
        };
        match named {
            Some((values, (shape, Some(kind)))) => body(i, &kind, &shape, values, a),
            _ => Err(fail(i, ErrorKind::Type, "not a named tuple")),
        }
    }))
}

fn signature<'a>(
    shape: &'a Shape,
    function: &'a str,
    taken: usize,
    names: &'a [&'a str],
) -> Signature<'a, &'a str> {
    Signature {
        of: &shape.name,
        function,
        taken,
        names,
        defaults: &[],
    }
}

/// A tuple of the type `kind` with `items` as its elements, which must be
/// as many as its fields: what `P._make(items)` gives.
fn counted(
    i: &mut Interpreter,
    kind: &Rc<Native>,
    shape: &Rc<Shape>,
    items: Vec<Value>,
) -> Outcome {
    let (wanted, given) = (shape.fields.len(), items.len());
    if given != wanted {
        let message = format!("Expected {wanted} arguments, got {given}");
        return Err(fail(i, ErrorKind::Type, message));
    }
    make(i, items, shape.clone(), Some(kind.clone()))
}

/// What `_replace` hands `_make`: `values` as far as the fields go, with
/// those named in `changes` in their places, which are taken out of it.
fn changed(shape: &Shape, values: Vec<Value>, changes: &mut Changes) -> Vec<Value> {
    let replaced = |(field, value): (&Rc<str>, Value)| match changes
        .iter()
        .position(|(name, _)| name == field)
    {
        Some(at) => changes.remove(at).1,
        None => value,
    };
    shape.fields.iter().zip(values).map(replaced).collect()
}

/// Refuses the names `_replace` was given that are no fields, `unknown`,
/// once the tuple is made, as CPython does.
fn known(i: &mut Interpreter, unknown: Changes) -> Result<(), Exception> {
    if unknown.is_empty() {
        return Ok(());
    }
    let names = Value::list(
        unknown
            .into_iter()
            .map(|(name, _)| Value::Str(name))
            .collect(),
    );
    let message = format!("Got unexpected field names: {}", py_repr(i, &names)?);
    Err(fail(i, ErrorKind::Type, message))
}

/// `tuple._asdict()`: its values by its fields' names, as far as both go.
fn as_dict(shape: &Shape, values: Vec<Value>) -> Value {
    let mut by_name = Map::data();
    for (field, value) in shape.fields.iter().zip(values) {
        by_name.insert_str(field, value);
    }
    Value::map(by_name)
}
