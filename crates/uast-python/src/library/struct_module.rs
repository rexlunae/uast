//! `_struct`, what the `struct` module (lib/struct.py) does its work
//! with: values packed into bytes and back, by format string (`<L`,
//! `>2hq`, `@ix?`).

use crate::library::bytes_methods::buffer_bytes;
use crate::library::exceptions::Exceptions;
use crate::library::helpers::{Outcome, arg, fail, float, int_value, integer, native, text};
use crate::library::modules::module_of;
use crate::library::struct_code::StructCode;
use crate::library::struct_field::StructField;
use crate::library::struct_format::StructFormat;
use crate::library::struct_iter::StructIter;
use crate::library::sys_module::class_name;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, Class, ErrorKind, Exception, Interpreter, Map, Value};

pub(crate) fn module(exceptions: &Exceptions) -> Map {
    let error = Rc::new(Class {
        name: "error".into(),
        bases: vec![exceptions.classes["Exception"].clone()],
        members: RefCell::new(Map::new()),
        constructor: "__init__".into(),
        resolution: Default::default(),
    });
    let (e1, e2, e3, e4, e5, e6) = (
        error.clone(),
        error.clone(),
        error.clone(),
        error.clone(),
        error.clone(),
        error.clone(),
    );
    module_of(
        "_struct",
        vec![
            ("error", Value::Class(error)),
            (
                "pack",
                native("pack", move |i, a| {
                    if a.positional.is_empty() || !a.keywords.is_empty() {
                        return Err(fail(
                            i,
                            ErrorKind::Type,
                            "pack() takes the format and its values by position",
                        ));
                    }
                    let format = format_arg(i, &a, &e1)?;
                    let values = a.positional[1..].to_vec();
                    Ok(Value::bytes(pack(i, &format, &values, &e1)?))
                }),
            ),
            (
                "unpack",
                native("unpack", move |i, a| {
                    let format = format_arg(i, &a, &e2)?;
                    let data = arg(i, &a, 1, "buffer")?;
                    unpack(&format, &bytes_of(i, &data)?, &e2)
                }),
            ),
            (
                "unpack_from",
                native("unpack_from", move |i, a| {
                    let format = format_arg(i, &a, &e3)?;
                    let data = arg(i, &a, 1, "buffer")?;
                    let offset = match a.get(2, "offset") {
                        Some(v) => integer(i, &v.clone())?,
                        None => 0,
                    };
                    let data = bytes_of(i, &data)?;
                    unpack_from(&format, &data, offset, &e3)
                }),
            ),
            (
                "iter_unpack",
                native("iter_unpack", move |i, a| {
                    let format = format_arg(i, &a, &e5)?;
                    let data = arg(i, &a, 1, "buffer")?;
                    let data = bytes_of(i, &data)?;
                    iter_unpack(format, data, &e5)
                }),
            ),
            // A format read once, for `Struct` to keep: every function
            // here takes it where it takes a format's text.
            (
                "read_format",
                native("read_format", move |i, a| {
                    let format = format_arg(i, &a, &e6)?;
                    Ok(Value::Opaque(format))
                }),
            ),
            (
                "calcsize",
                native("calcsize", move |i, a| {
                    let format = format_arg(i, &a, &e4)?;
                    Ok(Value::Int(format.size as i128))
                }),
            ),
        ],
    )
}

fn raise(class: &Rc<Class>, message: impl Into<String>) -> Exception {
    let message = message.into();
    let mut e = Exception::raised(Exceptions::make(class, vec![Value::str(&message)]));
    e.message = message;
    e
}

/// The number a float code packs, which the module's own error refuses
/// when it is none.
fn real(i: &mut Interpreter, v: &Value, error: &Rc<Class>) -> Result<f64, Exception> {
    float(i, v).map_err(|_| raise(error, "required argument is not a float"))
}

/// The bytes a buffer holds: bytes themselves, or what a bytearray or
/// an array holds now.
fn bytes_of(i: &mut Interpreter, v: &Value) -> Result<Rc<[u8]>, Exception> {
    if let Some(held) = buffer_bytes(i, v)? {
        return Ok(held);
    }
    match v {
        Value::Bytes(b) => Ok(b.clone()),
        other => {
            let class = class_name(i, other);
            Err(fail(
                i,
                ErrorKind::Type,
                format!("a bytes-like object is required, not '{class}'"),
            ))
        }
    }
}

/// The format a function is given first: one read before
/// (`read_format`), or its text, read now.
fn format_arg(
    i: &mut Interpreter,
    a: &Arguments,
    error: &Rc<Class>,
) -> Result<Rc<StructFormat>, Exception> {
    let f = arg(i, a, 0, "format")?;
    if let Value::Opaque(read) = &f
        && let Ok(format) = read.clone().downcast::<StructFormat>()
    {
        return Ok(format);
    }
    let f = match &f {
        Value::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        other => text(i, other)?.to_string(),
    };
    parse(&f, error).map(Rc::new)
}

fn parse(format: &str, error: &Rc<Class>) -> Result<StructFormat, Exception> {
    let too_long = || raise(error, "total struct size too long");
    let mut chars = format.chars().peekable();
    let (little, native) = match chars.peek() {
        Some('<') => (true, false),
        Some('>' | '!') => (false, false),
        Some('=') => (cfg!(target_endian = "little"), false),
        _ => (cfg!(target_endian = "little"), true),
    };
    if matches!(chars.peek(), Some('<' | '>' | '!' | '=' | '@')) {
        chars.next();
    }
    let mut fields = vec![];
    let mut offset: usize = 0;
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        let (count, c) = if c.is_ascii_digit() {
            let mut n = c.to_digit(10).unwrap_or(0) as usize;
            loop {
                match chars.next() {
                    Some(d) if d.is_ascii_digit() => {
                        n = n
                            .checked_mul(10)
                            .and_then(|n| n.checked_add(d.to_digit(10).unwrap_or(0) as usize))
                            .ok_or_else(too_long)?;
                    }
                    Some(c) => break (n, c),
                    None => {
                        return Err(raise(error, "repeat count given without format specifier"));
                    }
                }
            }
        } else {
            (1, c)
        };
        let Some((code, size)) = StructCode::of(c, native) else {
            return Err(raise(error, "bad char in struct format"));
        };
        if native && size > 1 {
            offset = offset
                .div_ceil(size)
                .checked_mul(size)
                .ok_or_else(too_long)?;
        }
        let end = size
            .checked_mul(count)
            .and_then(|bytes| offset.checked_add(bytes))
            .ok_or_else(too_long)?;
        fields.push(StructField {
            code,
            written: c,
            count,
            size,
            offset,
        });
        offset = end;
    }
    Ok(StructFormat {
        little,
        fields,
        size: offset,
    })
}

fn pack(
    i: &mut Interpreter,
    format: &StructFormat,
    values: &[Value],
    error: &Rc<Class>,
) -> Result<Vec<u8>, Exception> {
    let wanted: usize = format.fields.iter().map(|f| f.code.values(f.count)).sum();
    if values.len() != wanted {
        return Err(raise(
            error,
            format!(
                "pack expected {wanted} items for packing (got {})",
                values.len()
            ),
        ));
    }
    let mut out = vec![0u8; format.size];
    let mut next = values.iter();
    for f in &format.fields {
        match f.code {
            StructCode::Pad => {}
            StructCode::Bytes | StructCode::Pascal => {
                let v = next.next().expect("counted");
                let b = bytes_of(i, v)
                    .map_err(|_| raise(error, "argument for 's' must be a bytes object"))?;
                // A Pascal string's first byte is its length; a zero-width
                // one has room for nothing, not even that.
                let pascal = f.code == StructCode::Pascal && f.count > 0;
                let room = if pascal { f.count - 1 } else { f.count };
                let n = b.len().min(room);
                let start = f.offset + usize::from(pascal);
                out[start..start + n].copy_from_slice(&b[..n]);
                if pascal {
                    out[f.offset] = n.min(255) as u8;
                }
            }
            code => {
                for k in 0..f.count {
                    let v = next.next().expect("counted");
                    let at = f.offset + k * f.size;
                    let raw: u64 = match code {
                        StructCode::Char => match v {
                            Value::Bytes(b) if b.len() == 1 => u64::from(b[0]),
                            _ => {
                                return Err(raise(
                                    error,
                                    "char format requires a bytes object of length 1",
                                ));
                            }
                        },
                        StructCode::Bool => u64::from(v.truthy()),
                        StructCode::Half => {
                            let x = real(i, v, error)?;
                            let bits = f16_bits(x);
                            if x.is_finite() && bits & 0x7fff == 0x7c00 {
                                return Err(fail(
                                    i,
                                    ErrorKind::Overflow,
                                    "float too large to pack with e format",
                                ));
                            }
                            u64::from(bits)
                        }
                        StructCode::Float => u64::from((real(i, v, error)? as f32).to_bits()),
                        StructCode::Double => real(i, v, error)?.to_bits(),
                        StructCode::Integer { signed } => {
                            let Some(n) = int_value(i, v) else {
                                return Err(raise(error, "required argument is not an integer"));
                            };
                            let bits = f.size as u32 * 8;
                            let (lo, hi) = if signed {
                                (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
                            } else {
                                (0, (1i128 << bits) - 1)
                            };
                            if n < lo || n > hi {
                                return Err(raise(
                                    error,
                                    format!(
                                        "'{}' format requires {lo} <= number <= {hi}",
                                        f.written
                                    ),
                                ));
                            }
                            n as u64
                        }
                        StructCode::Pad | StructCode::Bytes | StructCode::Pascal => {
                            unreachable!("handled above")
                        }
                    };
                    let bytes = raw.to_le_bytes();
                    let field = &mut out[at..at + f.size];
                    field.copy_from_slice(&bytes[..f.size]);
                    if !format.little {
                        field.reverse();
                    }
                }
            }
        }
    }
    Ok(out)
}

/// `unpack_from`: the format's values at `offset` in `data`, a negative
/// offset counting from the end.
fn unpack_from(format: &StructFormat, data: &[u8], offset: i128, error: &Rc<Class>) -> Outcome {
    let size = format.size;
    let start = if offset < 0 {
        let back = usize::try_from(offset.unsigned_abs()).unwrap_or(usize::MAX);
        match data.len().checked_sub(back) {
            Some(start) => start,
            None => {
                return Err(raise(
                    error,
                    format!(
                        "offset {offset} out of range for {}-byte buffer",
                        data.len()
                    ),
                ));
            }
        }
    } else {
        usize::try_from(offset).unwrap_or(usize::MAX)
    };
    match start.checked_add(size).and_then(|end| data.get(start..end)) {
        Some(slice) => unpack(format, slice, error),
        None => Err(raise(
            error,
            format!(
                "unpack_from requires a buffer of at least {size} bytes at offset {offset} (actual buffer size is {})",
                data.len()
            ),
        )),
    }
}

/// `iter_unpack`: the buffer read as a run of `format`s, one tuple each,
/// as an iterator that reads each when it is asked for.
fn iter_unpack(format: Rc<StructFormat>, data: Rc<[u8]>, error: &Rc<Class>) -> Outcome {
    let size = format.size;
    if size == 0 {
        return Err(raise(
            error,
            "cannot iteratively unpack with a struct of length 0",
        ));
    }
    if !data.len().is_multiple_of(size) {
        return Err(raise(
            error,
            format!("iterative unpacking requires a buffer of a multiple of {size} bytes"),
        ));
    }
    Ok(Value::Opaque(Rc::new(StructIter {
        format,
        data,
        at: std::cell::Cell::new(0),
        error: error.clone(),
    })))
}

pub(crate) fn unpack(format: &StructFormat, data: &[u8], error: &Rc<Class>) -> Outcome {
    if data.len() != format.size {
        return Err(raise(
            error,
            format!("unpack requires a buffer of {} bytes", format.size),
        ));
    }
    let mut out = vec![];
    for f in &format.fields {
        match f.code {
            StructCode::Pad => {}
            StructCode::Bytes => out.push(Value::bytes(&data[f.offset..f.offset + f.count])),
            StructCode::Pascal if f.count == 0 => out.push(Value::bytes([])),
            StructCode::Pascal => {
                let n = usize::from(data[f.offset]).min(f.count - 1);
                out.push(Value::bytes(&data[f.offset + 1..f.offset + 1 + n]));
            }
            code => {
                for k in 0..f.count {
                    let at = f.offset + k * f.size;
                    let mut field = data[at..at + f.size].to_vec();
                    if !format.little {
                        field.reverse();
                    }
                    let mut bytes = [0u8; 8];
                    bytes[..f.size].copy_from_slice(&field);
                    let raw = u64::from_le_bytes(bytes);
                    out.push(match code {
                        StructCode::Char => Value::bytes([field[0]]),
                        StructCode::Bool => Value::Bool(raw != 0),
                        StructCode::Half => Value::Float(f16_value(raw as u16)),
                        StructCode::Float => Value::Float(f64::from(f32::from_bits(raw as u32))),
                        StructCode::Double => Value::Float(f64::from_bits(raw)),
                        StructCode::Integer { signed: true } => {
                            let shift = 64 - f.size as u32 * 8;
                            Value::Int(i128::from(((raw << shift) as i64) >> shift))
                        }
                        StructCode::Integer { signed: false } => Value::Int(i128::from(raw)),
                        StructCode::Pad | StructCode::Bytes | StructCode::Pascal => {
                            unreachable!("handled above")
                        }
                    });
                }
            }
        }
    }
    Ok(Value::tuple(out))
}

/// The IEEE 754 half-precision bits nearest `x`, ties to even, rounded
/// once from the double's own bits.
fn f16_bits(x: f64) -> u16 {
    let bits = x.to_bits();
    let sign = ((bits >> 48) & 0x8000) as u16;
    let exponent = ((bits >> 52) & 0x7ff) as i64;
    let mantissa = bits & ((1u64 << 52) - 1);
    if exponent == 0x7ff {
        return sign | 0x7c00 | if mantissa != 0 { 0x200 } else { 0 };
    }
    let round = |value: u64, shift: u32| -> u64 {
        if shift >= 64 {
            return 0;
        }
        let half = 1u64 << (shift - 1);
        let rest = value & ((1u64 << shift) - 1);
        let out = value >> shift;
        if rest > half || (rest == half && out & 1 == 1) {
            out + 1
        } else {
            out
        }
    };
    let e = exponent - 1023 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if exponent == 0 {
            // A double subnormal is far below half precision's smallest.
            return sign;
        }
        // Subnormal: the implicit bit made explicit, shifted into place;
        // rounding up may reach the smallest normal, as it should.
        return sign | round(mantissa | (1u64 << 52), (43 - e) as u32) as u16;
    }
    // Rounding may carry into the exponent, up to infinity, as it should.
    sign | (((e as u64) << 10) + round(mantissa, 42)) as u16
}

/// The value of IEEE 754 half-precision bits.
fn f16_value(h: u16) -> f64 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = i32::from((h >> 10) & 0x1f);
    let mantissa = f64::from(h & 0x3ff);
    sign * match exponent {
        0 => mantissa * 2f64.powi(-24),
        0x1f if mantissa == 0.0 => f64::INFINITY,
        0x1f => f64::NAN,
        _ => (1.0 + mantissa / 1024.0) * 2f64.powi(exponent - 15),
    }
}
