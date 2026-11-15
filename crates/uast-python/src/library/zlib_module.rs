//! `_zlib`, what `zlib` builds on: deflate and inflate (zlib-wrapped, raw
//! or gzip-wrapped, as `wbits` says) and the checksums, from stdpython's
//! `zlib`. Its errors are raised as `ValueError`; `zlib.py` makes them
//! `zlib.error`.

use crate::library::bytes_methods::bytes_required;
use crate::library::helpers::{Outcome, arg, fail, integer, native, opt};
use crate::library::modules::module_of;
use std::rc::Rc;
use stdpython::PyException;
use stdpython::stdlib::zlib;
use uast_eval::{Arguments, ErrorKind, Interpreter, Map, Value};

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
