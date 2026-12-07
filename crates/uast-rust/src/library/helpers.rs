//! Small conversions between the evaluator's values and Rust's.

use crate::intrinsic_keyword::IntrinsicKeyword;
use crate::library::RustHost;
use crate::library::values::*;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

pub(crate) type Outcome = Result<Value, Exception>;

pub(crate) fn arg(a: &Arguments, i: usize) -> Value {
    a.positional.get(i).cloned().unwrap_or(Value::None)
}

pub(crate) fn host(i: &mut Interpreter) -> &mut RustHost {
    i.host_as::<RustHost>()
        .expect("a Rust program runs with the Rust host")
}

pub(crate) fn wrong(i: &mut Interpreter, message: impl AsRef<str>) -> Exception {
    i.error(ErrorKind::Type, message.as_ref())
}

/// A panic with `message`, unwinding.
pub(crate) fn panic(message: impl Into<String>) -> Exception {
    Exception::raised(Value::Opaque(Rc::new(Panic(message.into(), None))))
}

/// A panic with `message` raised at `place` (`file:line:column`).
pub(crate) fn panic_at(message: impl Into<String>, place: Option<String>) -> Exception {
    Exception::raised(Value::Opaque(Rc::new(Panic(message.into(), place))))
}

/// The value a reference reaches, or the value itself.
pub(crate) fn deref(v: &Value) -> Value {
    let mut v = v.clone();
    for _ in 0..64 {
        let next = match v.opaque::<Reference>() {
            Some(Reference::Variable(scope, name)) => scope.lookup(name).unwrap_or(Value::None),
            Some(Reference::Field(object, field)) => {
                read_field(object, field).unwrap_or(Value::None)
            }
            Some(Reference::Element(container, key)) => {
                element(container, key).unwrap_or(Value::None)
            }
            Some(Reference::Inside(cell)) => match cell.opaque::<Cell>() {
                Some(c) => c.0.borrow().clone(),
                None => Value::None,
            },
            None => match v.opaque::<Shared>() {
                Some(Shared(inner)) => inner.clone(),
                None => return v,
            },
        };
        v = next;
    }
    v
}

/// Writes `value` where the reference `r` reaches.
pub(crate) fn write_through(i: &mut Interpreter, r: &Value, value: Value) -> Result<(), Exception> {
    match r.opaque::<Reference>() {
        Some(Reference::Variable(scope, name)) => {
            if !scope.assign(name, value.clone()) {
                scope.define(name, value);
            }
            Ok(())
        }
        Some(Reference::Field(object, field)) => {
            let object = object.clone();
            set_field(i, &object, field, value)
        }
        Some(Reference::Element(container, key)) => {
            let (container, key) = (container.clone(), key.clone());
            crate::library::collections::set_element(i, &container, &key, value)
        }
        Some(Reference::Inside(cell)) => match cell.opaque::<Cell>() {
            Some(c) => {
                *c.0.borrow_mut() = value;
                Ok(())
            }
            None => Err(wrong(i, "a reference to nothing")),
        },
        None => Err(wrong(
            i,
            "writing through a value that is not a mutable reference",
        )),
    }
}

pub(crate) fn read_field(object: &Value, field: &str) -> Option<Value> {
    match deref(object) {
        Value::Object(o) => o.fields.borrow().get_str(field),
        Value::Tuple(t) => field
            .parse::<usize>()
            .ok()
            .and_then(|at| t.get(at).cloned()),
        Value::Map(m) => m.borrow().get_str(field),
        _ => None,
    }
}

pub(crate) fn set_field(
    i: &mut Interpreter,
    object: &Value,
    field: &str,
    value: Value,
) -> Result<(), Exception> {
    let target = deref(object);
    match &target {
        Value::Object(o) => {
            o.fields.borrow_mut().insert_str(field, value);
            Ok(())
        }
        _ => i.set_member(&target, field, value),
    }
}

pub(crate) fn element(container: &Value, key: &Value) -> Option<Value> {
    match deref(container) {
        Value::List(l) => {
            let at = usize::try_from(int_of(key)?).ok()?;
            l.borrow().get(at).cloned()
        }
        other => crate::library::collections::map_get(&other, key),
    }
}

pub(crate) fn int_of(v: &Value) -> Option<i128> {
    match deref(v) {
        Value::Int(n) => Some(n),
        Value::Bool(b) => Some(b as i128),
        _ => None,
    }
}

pub(crate) fn float_of(v: &Value) -> Option<f64> {
    match deref(v) {
        Value::Float(f) => Some(f),
        Value::Int(n) => Some(n as f64),
        _ => None,
    }
}

/// The text of a string, `String`, path or character.
pub(crate) fn text(v: &Value) -> Option<String> {
    match deref(v) {
        Value::Str(s) => Some(s.to_string()),
        Value::Opaque(o) => {
            if let Some(s) = o.downcast_ref::<RustString>() {
                Some(s.0.borrow().clone())
            } else if let Some(p) = o.downcast_ref::<PathValue>() {
                Some(p.0.borrow().to_string_lossy().into_owned())
            } else if let Some(c) = o.downcast_ref::<Cell>() {
                text(&c.0.borrow())
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(crate) fn is_text(v: &Value) -> bool {
    match deref(v) {
        Value::Str(_) => true,
        Value::Opaque(o) => o.is::<RustString>(),
        _ => false,
    }
}

/// A new `String`.
pub(crate) fn string(s: impl Into<String>) -> Value {
    Value::Opaque(Rc::new(RustString(RefCell::new(s.into()))))
}

pub(crate) fn path_value(p: impl Into<std::path::PathBuf>) -> Value {
    Value::Opaque(Rc::new(PathValue(RefCell::new(p.into()))))
}

/// The bytes of a byte string, `Vec<u8>`, `&[u8]` or text.
pub(crate) fn bytes_of(v: &Value) -> Option<Vec<u8>> {
    match deref(v) {
        Value::Bytes(b) => Some(b.to_vec()),
        Value::List(l) => l
            .borrow()
            .iter()
            .map(|x| int_of(x).map(|n| n as u8))
            .collect(),
        other => text(&other).map(String::into_bytes),
    }
}

pub(crate) fn byte_list(bytes: &[u8]) -> Value {
    Value::list(bytes.iter().map(|b| Value::Int(*b as i128)).collect())
}

/// The name of the class of an object (a struct, or an enum's variant).
pub(crate) fn class_name(v: &Value) -> Option<String> {
    match deref(v) {
        Value::Object(o) => Some(o.class.name.to_string()),
        _ => None,
    }
}

/// The enum an object's variant belongs to, or its struct.
pub(crate) fn type_name(v: &Value) -> Option<String> {
    match deref(v) {
        Value::Object(o) => Some(match o.class.bases.first() {
            Some(base) => base.name.to_string(),
            None => o.class.name.to_string(),
        }),
        _ => None,
    }
}

pub(crate) fn some(i: &mut Interpreter, v: Value) -> Value {
    variant(i, "Some", vec![v])
}

pub(crate) fn nothing(i: &mut Interpreter) -> Value {
    host(i).none.clone()
}

pub(crate) fn ok(i: &mut Interpreter, v: Value) -> Value {
    variant(i, "Ok", vec![v])
}

pub(crate) fn err(i: &mut Interpreter, v: Value) -> Value {
    variant(i, "Err", vec![v])
}

pub(crate) fn option(i: &mut Interpreter, v: Option<Value>) -> Value {
    match v {
        Some(v) => some(i, v),
        None => nothing(i),
    }
}

/// `Ok(())` or the `io::Error`.
pub(crate) fn io_result(i: &mut Interpreter, r: std::io::Result<Value>) -> Value {
    match r {
        Ok(v) => ok(i, v),
        Err(e) => {
            let e = Value::Opaque(Rc::new(IoError::of(&e)));
            err(i, e)
        }
    }
}

/// An object of the prelude's variant class `name`.
pub(crate) fn variant(i: &mut Interpreter, name: &str, fields: Vec<Value>) -> Value {
    let class = host(i).prelude_class(name);
    let Some(class) = class else {
        return Value::None;
    };
    let object = i.allocate(&class);
    if let Value::Object(o) = &object {
        let mut f = o.fields.borrow_mut();
        for (at, v) in fields.into_iter().enumerate() {
            f.insert_str(&at.to_string(), v);
        }
    }
    object
}

/// What an `Option` holds, `Some(Some(v))` or `Some(None)`; `None` when
/// the value is no `Option`.
pub(crate) fn option_of(v: &Value) -> Option<Option<Value>> {
    let v = deref(v);
    match class_name(&v)?.as_str() {
        "Some" if type_name(&v).as_deref() == Some("Option") => Some(read_field(&v, "0")),
        "None" if type_name(&v).as_deref() == Some("Option") => Some(None),
        _ => None,
    }
}

/// What a `Result` holds: `Ok(v)` as `Ok`, `Err(e)` as `Err`.
pub(crate) fn result_of(v: &Value) -> Option<Result<Value, Value>> {
    let v = deref(v);
    if type_name(&v).as_deref() != Some("Result") {
        return None;
    }
    let inner = read_field(&v, "0").unwrap_or(Value::None);
    match class_name(&v)?.as_str() {
        "Ok" => Some(Ok(inner)),
        "Err" => Some(Err(inner)),
        _ => None,
    }
}

/// A native bound to `receiver`, as a method of it.
pub(crate) fn method(
    receiver: &Value,
    name: &str,
    body: impl Fn(&mut Interpreter, Arguments) -> Outcome + 'static,
) -> Value {
    Value::Method(Rc::new(uast_eval::BoundMethod {
        receiver: receiver.clone(),
        function: uast_eval::Native::value(name, body),
    }))
}

/// The type wanted of a result, given as the keyword argument [`IntrinsicKeyword::Type`].
pub(crate) fn wanted(a: &Arguments) -> Option<String> {
    a.keyword(IntrinsicKeyword::Type.as_str()).and_then(text)
}
