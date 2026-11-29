//! `_zlib`, what `zlib` builds on: deflate and inflate (zlib-wrapped, raw
//! or gzip-wrapped, as `wbits` says) and the checksums, from stdpython's
//! `zlib`. Its errors are raised as `ValueError`; `zlib.py` makes them
//! `zlib.error`.

use crate::library::array_code::ArrayCode;
use crate::library::buffer_state::BufferState;
use crate::library::bytes_methods::bytes_required;
use crate::library::exports::exports;
use crate::library::helpers::{Outcome, arg, fail, integer, native, opt, text};
use crate::library::modules::module_of;
use crate::library::view_hold::ViewHold;
use std::rc::Rc;
use stdpython::PyException;
use stdpython::stdlib::zlib;
use uast_eval::{Arguments, ErrorKind, Interpreter, Map, Value};

/// The error for what keeps no items of a buffer where `items` and
/// `set_items` look for them.
fn not_a_buffer(i: &mut Interpreter, value: &Value) -> uast_eval::Exception {
    fail(
        i,
        ErrorKind::Type,
        format!("a {} keeps no buffer's items", value.kind_name()),
    )
}

/// The bytes the bytes-like argument at `at` holds.
fn data(i: &mut Interpreter, a: &Arguments, at: usize) -> Result<Rc<[u8]>, uast_eval::Exception> {
    let value = arg(i, a, at, "data")?;
    bytes_required(i, &value)
}

/// An integer option as zlib's C `int` takes it. One that does not fit is
/// an `OverflowError`, as in CPython, rather than wrapping into a value that
/// may be valid.
fn c_int(i: &mut Interpreter, v: &Value) -> Result<i64, uast_eval::Exception> {
    let n = integer(i, v)?;
    match i32::try_from(n) {
        Ok(n) => Ok(i64::from(n)),
        Err(_) => Err(fail(
            i,
            ErrorKind::Overflow,
            "Python int too large to convert to C int",
        )),
    }
}

fn wbits(i: &mut Interpreter, a: &Arguments, at: usize) -> Result<i64, uast_eval::Exception> {
    match opt(a, at, "wbits") {
        Some(v) => c_int(i, &v),
        None => Ok(15),
    }
}

/// stdpython's error raised here.
fn raise(i: &mut Interpreter, e: PyException) -> uast_eval::Exception {
    fail(i, ErrorKind::Value, e.message)
}

fn compress(i: &mut Interpreter, a: Arguments) -> Outcome {
    let bytes = data(i, &a, 0)?;
    let level = match opt(&a, 1, "level") {
        Some(v) => c_int(i, &v)?,
        None => -1,
    };
    let bits = wbits(i, &a, 2)?;
    let out = zlib::compress(&bytes, level, bits).map_err(|e| raise(i, e))?;
    Ok(Value::bytes(out))
}

fn decompress(i: &mut Interpreter, a: Arguments) -> Outcome {
    let bytes = data(i, &a, 0)?;
    let bits = wbits(i, &a, 1)?;
    let out = zlib::decompress(&bytes, bits).map_err(|e| raise(i, e))?;
    Ok(Value::bytes(out))
}

/// `_zlib.decompress_stream(data, wbits)`: the first stream of `data`
/// inflated, and how many bytes of `data` it took, its trailer included:
/// what follows is not part of it.
fn decompress_stream(i: &mut Interpreter, a: Arguments) -> Outcome {
    let bytes = data(i, &a, 0)?;
    let bits = wbits(i, &a, 1)?;
    let (out, used) = zlib::decompress_stream(&bytes, bits).map_err(|e| raise(i, e))?;
    Ok(Value::tuple(vec![
        Value::bytes(out),
        Value::Int(used as i128),
    ]))
}

pub(crate) fn module() -> Map {
    module_of(
        "_zlib",
        vec![
            // The bytes a bytes-like object holds, for the modules
            // written in Python that take one.
            (
                "held",
                native("held", |i, a| Ok(Value::Bytes(data(i, &a, 0)?))),
            ),
            // The bytes of a buffer written in Python were set or
            // changed: said where each change is made, and kept where
            // the program does not reach.
            (
                "changed",
                native("changed", |i, a| {
                    if let Value::Object(object) = arg(i, &a, 0, "buffer")? {
                        BufferState::changed(&object);
                    }
                    Ok(Value::None)
                }),
            ),
            // The list of a buffer's items, kept where the program does
            // not reach, and a new list put in its place.
            (
                "items",
                native("items", |i, a| {
                    let buffer = arg(i, &a, 0, "buffer")?;
                    match &buffer {
                        Value::Object(object) => BufferState::items(object),
                        _ => None,
                    }
                    .ok_or_else(|| not_a_buffer(i, &buffer))
                }),
            ),
            // How many hold the bytes of a buffer or a view (a view, a
            // search going through them): a buffer may not change its
            // size while any do, nor a view be released.
            (
                "exports",
                native("exports", |i, a| {
                    let buffer = arg(i, &a, 0, "buffer")?;
                    Ok(Value::Int(exports(&buffer) as i128))
                }),
            ),
            // A view holds the bytes of the buffer it is of (a bytearray,
            // an array; `None` for bytes, which never change), until it
            // is released or freed.
            (
                "hold",
                native("hold", |i, a| {
                    let view = arg(i, &a, 0, "view")?;
                    let buffer = arg(i, &a, 1, "buffer")?;
                    let hold = match &view {
                        Value::Object(object) => object
                            .host_state
                            .get_or_init(|| Box::new(ViewHold::default()))
                            .as_any()
                            .downcast_ref::<ViewHold>(),
                        _ => None,
                    };
                    let Some(hold) = hold else {
                        return Err(fail(
                            i,
                            ErrorKind::Type,
                            format!("a {} holds no buffer", view.kind_name()),
                        ));
                    };
                    // What keeps no count (bytes) is held by nothing, and
                    // what was held before is let go of.
                    match buffer {
                        Value::Object(_) => hold.hold(buffer),
                        _ => hold.let_go(),
                    }
                    Ok(Value::None)
                }),
            ),
            (
                "let_go",
                native("let_go", |i, a| {
                    if let Value::Object(object) = arg(i, &a, 0, "view")?
                        && let Some(state) = object.host_state.get()
                        && let Some(hold) = state.as_any().downcast_ref::<ViewHold>()
                    {
                        hold.let_go();
                    }
                    Ok(Value::None)
                }),
            ),
            // An array's type code, kept where the program does not
            // reach: `None` before its class gave it one.
            (
                "code",
                native("code", |i, a| {
                    let buffer = arg(i, &a, 0, "buffer")?;
                    match &buffer {
                        Value::Object(object) => BufferState::code(object),
                        _ => None,
                    }
                    .map(|code| code.map_or(Value::None, |c| Value::str(c.letter())))
                    .ok_or_else(|| not_a_buffer(i, &buffer))
                }),
            ),
            (
                "set_code",
                native("set_code", |i, a| {
                    let buffer = arg(i, &a, 0, "buffer")?;
                    let given = arg(i, &a, 1, "code")?;
                    // A `str` or an object of a class deriving from it.
                    let code = text(i, &given)
                        .ok()
                        .and_then(|letter| ArrayCode::from_letter(&letter));
                    let Some(code) = code else {
                        let named = match &given {
                            Value::Str(text) => format!("{:?}", &**text),
                            other => format!("a {}", other.kind_name()),
                        };
                        return Err(fail(
                            i,
                            ErrorKind::Value,
                            format!("{named} is no type code of an array"),
                        ));
                    };
                    match &buffer {
                        Value::Object(object) if BufferState::set_code(object, code) => {
                            Ok(Value::None)
                        }
                        _ => Err(not_a_buffer(i, &buffer)),
                    }
                }),
            ),
            (
                "set_items",
                native("set_items", |i, a| {
                    let buffer = arg(i, &a, 0, "buffer")?;
                    let items = arg(i, &a, 1, "items")?;
                    match &buffer {
                        Value::Object(object) if BufferState::set_items(object, items) => {
                            Ok(Value::None)
                        }
                        _ => Err(not_a_buffer(i, &buffer)),
                    }
                }),
            ),
            ("compress", native("compress", compress)),
            ("decompress", native("decompress", decompress)),
            (
                "decompress_stream",
                native("decompress_stream", decompress_stream),
            ),
            (
                "crc32",
                native("crc32", |i, a| {
                    let bytes = data(i, &a, 0)?;
                    let start = match opt(&a, 1, "value") {
                        Some(v) => integer(i, &v)? as u32,
                        None => 0,
                    };
                    Ok(Value::Int(zlib::crc32(&bytes, start).into()))
                }),
            ),
            (
                "adler32",
                native("adler32", |i, a| {
                    let bytes = data(i, &a, 0)?;
                    let start = match opt(&a, 1, "value") {
                        Some(v) => integer(i, &v)? as u32,
                        None => 1,
                    };
                    Ok(Value::Int(zlib::adler32(&bytes, start).into()))
                }),
            ),
        ],
    )
}
