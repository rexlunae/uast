//! The `struct` module: values packed into bytes and back, by format
//! string (`<L`, `>2hq`, `@ix?`).

use crate::library::exceptions::Exceptions;
use crate::library::helpers::{Outcome, arg, float, integer, native, text};
use crate::library::modules::module_of;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, Class, Exception, Interpreter, Map, Value};

pub(crate) fn module(exceptions: &Exceptions) -> Map {
    let error = Rc::new(Class {
        name: "error".into(),
        bases: vec![exceptions.classes["Exception"].clone()],
        members: RefCell::new(Map::new()),
        constructor: "__init__".into(),
    });
    let (e1, e2, e3, e4) = (error.clone(), error.clone(), error.clone(), error.clone());
    module_of(
        "struct",
        vec![
            ("error", Value::Class(error)),
            (
                "pack",
                native("pack", move |i, a| {
                    let fields = format_arg(i, &a, &e1)?;
                    let values = a.positional[1..].to_vec();
                    Ok(Value::bytes(pack(i, &fields, &values, &e1)?))
                }),
            ),
            (
                "unpack",
                native("unpack", move |i, a| {
                    let fields = format_arg(i, &a, &e2)?;
                    let data = arg(i, &a, 1, "buffer")?;
                    unpack(&fields, &bytes_of(&data, &e2)?, &e2)
                }),
            ),
            (
                "unpack_from",
                native("unpack_from", move |i, a| {
                    let fields = format_arg(i, &a, &e3)?;
                    let data = arg(i, &a, 1, "buffer")?;
                    let offset = match a.get(2, "offset") {
                        Some(v) => usize::try_from(integer(i, &v.clone())?).unwrap_or(0),
                        None => 0,
                    };
                    let data = bytes_of(&data, &e3)?;
                    let size = fields.size;
                    match data.get(offset..offset + size) {
                        Some(slice) => unpack(&fields, slice, &e3),
                        None => Err(raise(
                            &e3,
                            format!(
                                "unpack_from requires a buffer of at least {} bytes",
                                offset + size
                            ),
                        )),
                    }
                }),
            ),
            (
                "calcsize",
                native("calcsize", move |i, a| {
                    let fields = format_arg(i, &a, &e4)?;
                    Ok(Value::Int(fields.size as i128))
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

fn bytes_of(v: &Value, error: &Rc<Class>) -> Result<Rc<[u8]>, Exception> {
    match v {
        Value::Bytes(b) => Ok(b.clone()),
        other => Err(raise(
            error,
            format!(
                "a bytes-like object is required, not '{}'",
                other.kind_name()
            ),
        )),
    }
}

/// One field of a format: its code, how many (or, for `s` and `p`, the
/// length), its size in bytes each, and where it starts.
struct Field {
    code: char,
    count: usize,
    size: usize,
    offset: usize,
}

struct Format {
    little: bool,
    fields: Vec<Field>,
    size: usize,
}

fn format_arg(i: &mut Interpreter, a: &Arguments, error: &Rc<Class>) -> Result<Format, Exception> {
    let f = arg(i, a, 0, "format")?;
    let f = match &f {
        Value::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        other => text(i, other)?.to_string(),
    };
    parse(&f, error)
}

fn parse(format: &str, error: &Rc<Class>) -> Result<Format, Exception> {
    let mut chars = format.chars().peekable();
    let (little, native) = match chars.peek() {
        Some('<') => (true, false),
        Some('>' | '!') => (false, false),
        Some('=') => (cfg!(target_endian = "little"), false),
        Some('@') => (cfg!(target_endian = "little"), true),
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
        let (count, code) = if c.is_ascii_digit() {
            let mut n = c.to_digit(10).unwrap_or(0) as usize;
            loop {
                match chars.next() {
                    Some(d) if d.is_ascii_digit() => {
                        n = n * 10 + d.to_digit(10).unwrap_or(0) as usize
                    }
                    Some(code) => break (n, code),
                    None => {
                        return Err(raise(error, "repeat count given without format specifier"));
                    }
                }
            }
        } else {
            (1, c)
        };
        let size = match code {
            'x' | 'c' | 'b' | 'B' | '?' | 's' | 'p' => 1,
            'h' | 'H' | 'e' => 2,
            'i' | 'I' | 'f' => 4,
            'l' | 'L' => {
                if native {
                    8
                } else {
                    4
                }
            }
            'q' | 'Q' | 'd' => 8,
            'n' | 'N' | 'P' if native => 8,
            other => return Err(raise(error, format!("bad char in struct format: {other}"))),
        };
        if native && size > 1 {
            offset = offset.div_ceil(size) * size;
        }
        fields.push(Field {
            code,
            count,
            size,
            offset,
        });
        offset += size * count;
    }
    Ok(Format {
        little,
        fields,
        size: offset,
    })
}

/// How many values the format takes.
fn arity(format: &Format) -> usize {
    format
        .fields
        .iter()
        .map(|f| match f.code {
            'x' => 0,
            's' | 'p' => 1,
            _ => f.count,
        })
        .sum()
}

fn pack(
    i: &mut Interpreter,
    format: &Format,
    values: &[Value],
    error: &Rc<Class>,
) -> Result<Vec<u8>, Exception> {
    let wanted = arity(format);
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
            'x' => {}
            's' | 'p' => {
                let v = next.next().expect("counted");
                let b = bytes_of(v, error)
                    .map_err(|_| raise(error, "argument for 's' must be a bytes object"))?;
                let room = if f.code == 'p' {
                    f.count.saturating_sub(1)
                } else {
                    f.count
                };
                let n = b.len().min(room);
                let start = f.offset + usize::from(f.code == 'p');
                out[start..start + n].copy_from_slice(&b[..n]);
                if f.code == 'p' && f.count > 0 {
                    out[f.offset] = n.min(255) as u8;
                }
            }
            code => {
                for k in 0..f.count {
                    let v = next.next().expect("counted");
                    let at = f.offset + k * f.size;
                    let raw: u64 = match code {
                        'c' => match v {
                            Value::Bytes(b) if b.len() == 1 => u64::from(b[0]),
                            _ => {
                                return Err(raise(
                                    error,
                                    "char format requires a bytes object of length 1",
                                ));
                            }
                        },
                        '?' => u64::from(v.truthy()),
                        'f' => u64::from((float(i, v)? as f32).to_bits()),
                        'd' => float(i, v)?.to_bits(),
                        'e' => return Err(raise(error, "the 'e' format is not supported")),
                        _ => {
                            let n = integer(i, v)?;
                            let bits = f.size as u32 * 8;
                            let signed = code.is_ascii_lowercase();
                            let (lo, hi) = if signed {
                                (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
                            } else {
                                (0, (1i128 << bits) - 1)
                            };
                            if n < lo || n > hi {
                                return Err(raise(
                                    error,
                                    format!("'{code}' format requires {lo} <= number <= {hi}"),
                                ));
                            }
                            n as u64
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

fn unpack(format: &Format, data: &[u8], error: &Rc<Class>) -> Outcome {
    if data.len() != format.size {
        return Err(raise(
            error,
            format!("unpack requires a buffer of {} bytes", format.size),
        ));
    }
    let mut out = vec![];
    for f in &format.fields {
        match f.code {
            'x' => {}
            's' => out.push(Value::bytes(&data[f.offset..f.offset + f.count])),
            'p' => {
                let n =
                    usize::from(*data.get(f.offset).unwrap_or(&0)).min(f.count.saturating_sub(1));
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
                        'c' => Value::bytes([field[0]]),
                        '?' => Value::Bool(raw != 0),
                        'f' => Value::Float(f64::from(f32::from_bits(raw as u32))),
                        'd' => Value::Float(f64::from_bits(raw)),
                        'e' => return Err(raise(error, "the 'e' format is not supported")),
                        _ if code.is_ascii_lowercase() => {
                            let bits = f.size as u32 * 8;
                            let shift = 64 - bits;
                            Value::Int(i128::from(((raw << shift) as i64) >> shift))
                        }
                        _ => Value::Int(i128::from(raw)),
                    });
                }
            }
        }
    }
    Ok(Value::tuple(out))
}
