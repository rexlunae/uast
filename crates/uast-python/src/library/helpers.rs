//! Argument handling for the library's native functions.

use crate::library::exception_class::ExceptionClass;
use crate::library::hidden_member::HiddenMember;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Native, Value};

pub(crate) type Outcome = Result<Value, Exception>;

pub(crate) fn native(
    name: &str,
    body: impl Fn(&mut Interpreter, Arguments) -> Outcome + 'static,
) -> Value {
    Native::value(name, body)
}

/// Binds the intrinsic `which` in `m` to a native of `body`, under the
/// name the lowering calls it by.
pub(crate) fn intrinsic(
    m: &mut uast_eval::Map,
    which: crate::intrinsic::Intrinsic,
    body: impl Fn(&mut Interpreter, Arguments) -> Outcome + 'static,
) {
    let symbol = which.symbol();
    m.insert_str(symbol, Native::value(symbol, body));
}

/// `method`, a native function, as a method of the builtin type `owner`
/// that Python binds to the type (`object.__new__`): its `__self__` is
/// that type, which the pickler makes it again from, as
/// `getattr(type, name)`. The type is held weakly, so that a type holding
/// its own method is no cycle that outlives the interpreter.
pub(crate) fn owned_by(method: Value, owner: &Value) -> Value {
    if let (Value::Native(native), Some(owner)) = (
        &method,
        crate::library::builtin_owner::BuiltinOwner::of(owner),
    ) {
        native
            .fields
            .borrow_mut()
            .insert_str(HiddenMember::Owner.key(), Value::Opaque(Rc::new(owner)));
    }
    method
}

/// A native function bound to `receiver`, which it gets first.
pub(crate) fn method(
    name: &str,
    receiver: &Value,
    body: impl Fn(&mut Interpreter, &Value, Arguments) -> Outcome + 'static,
) -> Value {
    // The receiver is the function's to hand to its body, where the
    // collector sees it.
    Native::holding(name, receiver.clone(), body)
}

pub(crate) fn fail(i: &mut Interpreter, kind: ErrorKind, message: impl AsRef<str>) -> Exception {
    i.error(kind, message.as_ref())
}

/// The argument at `at` or named `name`, which must be given.
pub(crate) fn arg(i: &mut Interpreter, a: &Arguments, at: usize, name: &str) -> Outcome {
    match a.get(at, name) {
        Some(v) => Ok(v.clone()),
        None => Err(fail(i, ErrorKind::Type, format!("missing argument {name}"))),
    }
}

/// The one argument of `function`, which takes it by position and nothing
/// else, as CPython's own functions of one object do: a `TypeError` in
/// CPython's words for a keyword or any other count.
pub(crate) fn only(i: &mut Interpreter, a: &Arguments, function: &str) -> Outcome {
    let message = match a.positional.as_slice() {
        _ if !a.keywords.is_empty() => format!("{function}() takes no keyword arguments"),
        [value] => return Ok(value.clone()),
        given => format!(
            "{function}() takes exactly one argument ({} given)",
            given.len()
        ),
    };
    Err(crate::library::builtins::raise(
        i,
        ExceptionClass::TypeError,
        vec![Value::str(message)],
    ))
}

/// The argument at `at` or named `name`, unless it is absent or `None`.
pub(crate) fn opt(a: &Arguments, at: usize, name: &str) -> Option<Value> {
    match a.get(at, name) {
        None | Some(Value::None) => None,
        Some(v) => Some(v.clone()),
    }
}

pub(crate) fn text(i: &mut Interpreter, v: &Value) -> Result<Rc<str>, Exception> {
    // An object of a class deriving from `str` is its string.
    if let Value::Object(_) = v
        && let Some(Value::Str(s)) = i.host().unwrap(v)
    {
        return Ok(s);
    }
    match v {
        Value::Str(s) => Ok(s.clone()),
        other => Err(fail(
            i,
            ErrorKind::Type,
            format!("expected a string, not {}", other.kind_name()),
        )),
    }
}

/// A path given as a string or as what stands for one (`os.PathLike`):
/// what its `__fspath__` gives.
pub(crate) fn path_text(i: &mut Interpreter, v: &Value) -> Result<Rc<str>, Exception> {
    if let Value::Object(o) = v
        && o.class.member("__fspath__").is_some()
    {
        let fspath = i.member(v, "__fspath__")?;
        let path = i.call(&fspath, Arguments::default())?;
        return text(i, &path);
    }
    text(i, v)
}

/// The whole number `v` is: an int or a bool, or an object of a class
/// deriving from int or with an `__index__`, as CPython takes an integer
/// argument (an `IntEnum` member is one).
pub(crate) fn integer(i: &mut Interpreter, v: &Value) -> Result<i128, Exception> {
    match v {
        Value::Int(n) => Ok(*n),
        Value::Bool(b) => Ok(i128::from(*b)),
        _ => crate::library::sys_module::index(i, v),
    }
}

pub(crate) fn float(i: &mut Interpreter, v: &Value) -> Result<f64, Exception> {
    match v {
        Value::Int(n) => Ok(*n as f64),
        Value::Bool(b) => Ok(f64::from(u8::from(*b))),
        Value::Float(f) => Ok(*f),
        other => Err(fail(
            i,
            ErrorKind::Type,
            format!("expected a number, not {}", other.kind_name()),
        )),
    }
}

/// A position from a possibly negative index, clamped to `0..=length`.
pub(crate) fn clamp(index: i128, length: usize) -> usize {
    let length = length as i128;
    let at = if index < 0 { index + length } else { index };
    at.clamp(0, length) as usize
}

/// Whether `name` is a Python identifier: Unicode's XID_Start (or `_`)
/// followed by XID_Continue, as Python's parser takes them.
pub(crate) fn identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || unicode_ident::is_xid_start(c))
        && chars.all(unicode_ident::is_xid_continue)
}

/// A bound of a slice given as an argument: none for `None`, and
/// otherwise the whole number it is as an index (an int, an object of a
/// class deriving from int, or what its `__index__` gives).
pub(crate) fn slice_bound(i: &mut Interpreter, v: &Value) -> Result<Option<i128>, Exception> {
    if matches!(v, Value::None) {
        return Ok(None);
    }
    if !indexes(i, v) {
        let message = "slice indices must be integers or None or have an __index__ method";
        return Err(fail(i, ErrorKind::Type, message));
    }
    crate::library::sys_module::index(i, v).map(Some)
}

/// Whether `e` is a `TypeError` or of a class deriving from it, raised
/// by the program or by the host.
pub(crate) fn is_type_error(i: &mut Interpreter, e: &Exception) -> bool {
    if e.kind == Some(ErrorKind::Type) {
        return true;
    }
    match (&e.value, i.host().global(ExceptionClass::TypeError.name())) {
        (Value::Object(o), Some(Value::Class(c))) => o.class.derives(&c),
        _ => false,
    }
}

/// Whether `v` is a whole number as an index is one: an int, a bool, an
/// object of a class deriving from int, or an object whose class has an
/// `__index__`. The class is only asked whether it has one: the member
/// is not read here, so one that is computed when it is read is computed
/// once, by what then asks the object which number it is.
pub(crate) fn indexes(i: &mut Interpreter, v: &Value) -> bool {
    int_value(i, v).is_some()
        || matches!(v, Value::Object(o) if o.class.member("__index__").is_some())
}

/// The whole number `v` is, without asking it to be one: an int, a bool,
/// or an object of a class deriving from int (the int it keeps).
pub(crate) fn int_value(i: &mut Interpreter, v: &Value) -> Option<i128> {
    match v {
        Value::Int(n) => Some(*n),
        Value::Bool(b) => Some(i128::from(*b)),
        Value::Object(o) => {
            let int_class = matches!(
                o.class.member(HiddenMember::Builtin.key()),
                Some(Value::Native(n)) if crate::library::builtin_type::BuiltinType::Int.is(&n)
            );
            match i.host().unwrap(v) {
                Some(Value::Int(n)) if int_class => Some(n),
                Some(Value::Bool(b)) if int_class => Some(i128::from(b)),
                _ => None,
            }
        }
        _ => None,
    }
}
