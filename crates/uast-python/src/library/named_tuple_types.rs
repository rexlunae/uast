//! What a named tuple type has beyond a tuple's members: its `__new__`,
//! what subscripting it gives, and the methods of its tuples.

use crate::library::helpers::{Outcome, fail, method};
use crate::library::hidden_member::HiddenMember;
use crate::library::named_tuple_arguments::Signature;
use crate::library::named_tuple_shape::Shape;
use crate::library::named_tuples::{make, shape_of};
use crate::library::python_host::PythonHost;
use std::rc::Rc;
use uast_eval::{Arguments, Class, ErrorKind, Interpreter, Native, Value};

/// The member `name` of the named tuple type `kind` that works on the type
/// it is read from. It holds the type where the collector sees it, so it
/// can be called when nothing else holds the type any more, and kept on
/// the type without keeping the type for good.
pub(crate) fn member(kind: &Value, name: &str) -> Option<Value> {
    match name {
        // `P[int]` means the type itself, as `tuple[int]` does.
        "__class_getitem__" => Some(method(name, kind, |_, kind, _| Ok(kind.clone()))),
        _ => crate::library::named_tuple_methods::of_type(kind, name),
    }
}

/// What a named tuple type has under the name of the field at `at`, made
/// once with the type: a property that reads the element at the field's
/// place from a tuple, and refuses to set or delete it in the words of
/// CPython's `_tuplegetter`.
pub(crate) fn field(at: usize) -> Value {
    let get = Native::value("_tuplegetter", move |i, a| {
        let Some(tuple) = a.positional.first() else {
            return Err(fail(i, ErrorKind::Type, "expected 1 argument, got 0"));
        };
        match i.elements(tuple)?.into_iter().nth(at) {
            Some(value) => Ok(value),
            None => Err(fail(i, ErrorKind::Index, "tuple index out of range")),
        }
    });
    let refuse = |what: &'static str| {
        Native::value("_tuplegetter", move |i, _| {
            Err(fail(
                i,
                ErrorKind::Attribute,
                format!("can't {what} attribute"),
            ))
        })
    };
    Value::Opaque(Rc::new(uast_eval::Accessor {
        get: Some(get),
        set: Some(refuse("set")),
        delete: Some(refuse("delete")),
        doc: Value::str(format!("Alias for field number {at}")),
        doc_of_get: false,
    }))
}

/// Whether `name` is a field of the named tuple `value`: what CPython
/// refuses to set or delete on it with `can't set attribute`.
pub(crate) fn is_field(i: &mut Interpreter, value: &Value, name: &str) -> bool {
    let Some(kind) = crate::library::named_tuples::factory_of(i, value) else {
        return false;
    };
    shape_of(&kind).is_some_and(|shape| shape.fields.iter().any(|field| &**field == name))
}

/// `P.__new__(_cls, ...)` of a named tuple type whose tuples have `shape`
/// and `defaults` for their last fields. It is what CPython writes for
/// the type, `tuple.__new__(_cls, (fields...))`: the fields are taken as
/// a call of the type takes them, the class comes first or by its name,
/// and the tuple is of that class, whichever it is.
pub(crate) fn new(
    i: &mut Interpreter,
    shape: &Shape,
    defaults: &[Value],
    mut a: Arguments,
) -> Outcome {
    let name = &shape.name;
    let signature = Signature {
        of: name,
        function: "__new__",
        taken: 1,
        names: &shape.fields,
        defaults,
    };
    let by_name = a.keywords.iter().position(|(k, _)| &**k == "_cls");
    let class = match (a.positional.is_empty(), by_name) {
        (false, Some(_)) => {
            let message = format!("{name}.__new__() got multiple values for argument '_cls'");
            return Err(fail(i, ErrorKind::Type, message));
        }
        (false, None) => a.positional.remove(0),
        (true, Some(at)) => a.keywords.remove(at).1,
        (true, None) => {
            let known = |k: &str| shape.fields.iter().any(|field| &**field == k);
            if let Some((k, _)) = a.keywords.iter().find(|(k, _)| !known(k)) {
                let message = format!("{name}.__new__() got an unexpected keyword argument '{k}'");
                return Err(fail(i, ErrorKind::Type, message));
            }
            let required = &shape.fields[..shape.fields.len().saturating_sub(defaults.len())];
            let mut missing = vec!["_cls"];
            missing.extend(
                required
                    .iter()
                    .map(|field| &**field)
                    .filter(|field| a.keyword(field).is_none()),
            );
            return Err(fail(i, ErrorKind::Type, signature.lacking(&missing)));
        }
    };
    let items = signature.bind(i, a)?;
    of_class(i, &class, items)
}

/// `tuple.__new__(class, items)`: the tuple of `items` that is of `class`,
/// which is `tuple`, a named tuple type (this one or another, whose names
/// the elements then go by), or a class deriving from either.
pub(crate) fn of_class(i: &mut Interpreter, class: &Value, items: Vec<Value>) -> Outcome {
    let no_subtype = match class {
        Value::Native(given) if is_tuple(i, given) => return Ok(Value::tuple(items)),
        Value::Native(given) => match shape_of(given) {
            Some(shape) => return make(i, items, shape, Some(given.clone())),
            None if crate::library::builtins::is_builtin_type(given) => Some(given.name.clone()),
            None => None,
        },
        Value::Class(given) if of_tuples(i, given) => {
            let Some(tuple) = own_tuple(i) else {
                return Err(fail(i, ErrorKind::Type, "tuples need the Python host"));
            };
            let new = i.member(&tuple, "__new__")?;
            let arguments = Arguments::new(vec![class.clone(), Value::tuple(items)]);
            return i.call(&new, arguments);
        }
        Value::Class(given) => Some(given.name.clone()),
        _ => None,
    };
    let message = match no_subtype {
        Some(name) => format!("tuple.__new__({name}): {name} is not a subtype of tuple"),
        None => {
            let kind = crate::library::sys_module::class_name(i, class);
            format!("tuple.__new__(X): X is not a type object ({kind})")
        }
    };
    Err(fail(i, ErrorKind::Type, message))
}

/// Python's own `tuple`, which no name tells: a named tuple type may be
/// called `tuple` too.
pub(crate) fn own_tuple(i: &mut Interpreter) -> Option<Value> {
    i.host_as::<PythonHost>()?.own_classes.tuple()
}

fn is_tuple(i: &mut Interpreter, native: &Rc<Native>) -> bool {
    i.host_as::<PythonHost>()
        .is_some_and(|host| host.own_classes.is_tuple(native))
}

/// Whether `class` is a class of tuples: one deriving from `tuple`.
fn of_tuples(i: &mut Interpreter, class: &Class) -> bool {
    matches!(class.member(HiddenMember::Builtin.key()), Some(Value::Native(of)) if is_tuple(i, &of))
}
