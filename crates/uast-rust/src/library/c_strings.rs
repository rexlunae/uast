//! `CStr` and `CString`: bytes with no NUL among them.

use crate::library::helpers::*;
use crate::library::values::CStrValue;
use std::rc::Rc;
use uast_eval::{Arguments, Interpreter, Value};

type Outcome = Result<Value, uast_eval::Exception>;

/// A `CStr` of `bytes`, which hold no NUL.
pub(crate) fn c_str(bytes: &[u8]) -> Value {
    Value::Opaque(Rc::new(CStrValue(Rc::from(bytes))))
}

/// `CString::new(bytes)`: an error when a NUL is among them.
pub(crate) fn new(i: &mut Interpreter, a: &Arguments) -> Outcome {
    let bytes = bytes_of(&arg(a, 0)).unwrap_or_default();
    Ok(match bytes.iter().position(|b| *b == 0) {
        Some(at) => {
            let e = Value::str(format!("nul byte found in provided data at position: {at}"));
            err(i, e)
        }
        None => ok(i, c_str(&bytes)),
    })
}

/// `CStr::from_bytes_with_nul(bytes)`: bytes ending in their one NUL.
pub(crate) fn from_bytes_with_nul(i: &mut Interpreter, a: &Arguments) -> Outcome {
    let bytes = bytes_of(&arg(a, 0)).unwrap_or_default();
    Ok(match bytes.iter().position(|b| *b == 0) {
        Some(at) if at + 1 == bytes.len() => ok(i, c_str(&bytes[..at])),
        Some(at) => err(
            i,
            Value::str(format!(
                "data provided contains an interior nul byte at byte pos {at}"
            )),
        ),
        None => err(i, Value::str("data provided is not nul terminated")),
    })
}

/// `CStr::from_bytes_until_nul(bytes)`: the bytes before the first NUL.
pub(crate) fn from_bytes_until_nul(i: &mut Interpreter, a: &Arguments) -> Outcome {
    let bytes = bytes_of(&arg(a, 0)).unwrap_or_default();
    Ok(match bytes.iter().position(|b| *b == 0) {
        Some(at) => ok(i, c_str(&bytes[..at])),
        None => err(i, Value::str("data provided does not contain a nul")),
    })
}

/// A method of a `CStr` or `CString`.
pub(crate) fn method(i: &mut Interpreter, s: &CStrValue, v: &Value, name: &str) -> Outcome {
    let bytes = |b: &[u8]| Value::Bytes(Rc::from(b));
    Ok(match name {
        "to_bytes" | "as_bytes" | "into_bytes" => bytes(&s.0),
        "to_bytes_with_nul" | "as_bytes_with_nul" | "into_bytes_with_nul" => {
            let mut b = s.0.to_vec();
            b.push(0);
            bytes(&b)
        }
        "count_bytes" | "len" => Value::Int(s.0.len() as i128),
        "is_empty" => Value::Bool(s.0.is_empty()),
        "as_c_str" | "clone" | "to_owned" | "into_c_string" | "as_ref" => v.clone(),
        "to_str" => match std::str::from_utf8(&s.0) {
            Ok(t) => ok(i, Value::str(t)),
            Err(e) => err(i, Value::str(e.to_string())),
        },
        "to_string_lossy" => Value::str(String::from_utf8_lossy(&s.0)),
        _ => return Err(wrong(i, format!("a CStr has no method {name}"))),
    })
}

/// How `{:?}` shows a `CStr`, as Rust shows it: quoted, an ASCII byte
/// escaped as `escape_ascii` escapes it, other characters as they are,
/// and a byte that is no UTF-8 as `\xNN`.
pub(crate) fn debug(s: &CStrValue) -> String {
    let mut out = String::from("\"");
    for chunk in s.0.utf8_chunks() {
        for c in chunk.valid().chars() {
            if c.is_ascii() {
                out.extend(std::ascii::escape_default(c as u8).map(char::from));
            } else {
                out.push(c);
            }
        }
        for b in chunk.invalid() {
            out.push_str(&format!("\\x{b:02x}"));
        }
    }
    out.push('"');
    out
}
