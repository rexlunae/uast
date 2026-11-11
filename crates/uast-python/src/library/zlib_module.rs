//! `_zlib`, what `zlib` builds on: deflate and inflate (zlib-wrapped, raw
//! or gzip-wrapped, as `wbits` says) and the checksums.

use crate::library::helpers::{Outcome, arg, fail, integer, native, opt};
use crate::library::modules::module_of;
use miniz_oxide::deflate::compress_to_vec;
use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{self, DecompressorOxide, inflate_flags};
use uast_eval::{Arguments, ErrorKind, Interpreter, Map, Value};

/// The bytes a bytes-like argument holds.
fn data(i: &mut Interpreter, a: &Arguments, at: usize) -> Result<Vec<u8>, uast_eval::Exception> {
    let value = arg(i, a, at, "data")?;
    let value = i.host().unwrap(&value).unwrap_or(value);
    match value {
        Value::Bytes(b) => Ok(b.to_vec()),
        Value::List(_) => {
            let mut out = vec![];
            for v in i.elements(&value)? {
                out.push(integer(i, &v)? as u8);
            }
            Ok(out)
        }
        other => Err(fail(
            i,
            ErrorKind::Type,
            format!("a bytes-like object is required, not {}", other.kind_name()),
        )),
    }
}

/// The CRC-32 of `bytes`, continuing from `crc`.
pub(crate) fn crc32(bytes: &[u8], crc: u32) -> u32 {
    let mut crc = !crc;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(bytes: &[u8], start: u32) -> u32 {
    let (mut a, mut b) = (start & 0xffff, start >> 16);
    for &x in bytes {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// The framing `wbits` asks for: zlib's (9 to 15), none (-9 to -15) or
/// gzip's (25 to 31).
enum Framing {
    Zlib,
    Raw,
    Gzip,
    /// Inflating only (40 to 47): zlib's or gzip's, whichever it is.
    Either,
}

fn framing(i: &mut Interpreter, wbits: i128) -> Result<Framing, uast_eval::Exception> {
    Ok(match wbits {
        9..=15 => Framing::Zlib,
        -15..=-9 => Framing::Raw,
        25..=31 => Framing::Gzip,
        40..=47 => Framing::Either,
        _ => return Err(fail(i, ErrorKind::Value, "Invalid initialization option")),
    })
}

fn wbits(i: &mut Interpreter, a: &Arguments, at: usize) -> Result<i128, uast_eval::Exception> {
    match opt(a, at, "wbits") {
        Some(v) => integer(i, &v),
        None => Ok(15),
    }
}

fn compress(i: &mut Interpreter, a: Arguments) -> Outcome {
    let bytes = data(i, &a, 0)?;
    let level = match opt(&a, 1, "level") {
        Some(v) => integer(i, &v)?,
        None => -1,
    };
    let level = if level < 0 { 6 } else { level.min(10) as u8 };
    let deflated = compress_to_vec(&bytes, level);
    let bits = wbits(i, &a, 2)?;
    let framing = framing(i, bits)?;
    let out = match framing {
        Framing::Raw => deflated,
        Framing::Zlib | Framing::Either => {
            let mut out = vec![0x78, 0x9c];
            out.extend(deflated);
            out.extend(adler32(&bytes, 1).to_be_bytes());
            out
        }
        Framing::Gzip => {
            let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
            out.extend(deflated);
            out.extend(crc32(&bytes, 0).to_le_bytes());
            out.extend((bytes.len() as u32).to_le_bytes());
            out
        }
    };
    Ok(Value::bytes(out))
}

/// Where the deflate stream of gzip-framed `bytes` starts.
fn gzip_body(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 10 || bytes[0] != 0x1f || bytes[1] != 0x8b {
        return None;
    }
    let flags = bytes[3];
    let mut at = 10;
    if flags & 4 != 0 {
        let extra = usize::from(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        at += 2 + extra;
    }
    for bit in [8, 16] {
        if flags & bit != 0 {
            at += bytes.get(at..)?.iter().position(|&b| b == 0)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    Some(at)
}

/// The DEFLATE stream at the start of `input` inflated, and how many bytes
/// of `input` it took.
fn inflate(mut input: &[u8]) -> Result<(Vec<u8>, usize), TINFLStatus> {
    let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let mut out = vec![0; input.len().saturating_mul(2).max(64)];
    let mut decompressor = Box::<DecompressorOxide>::default();
    let (mut at, mut taken) = (0, 0);
    loop {
        let (status, consumed, written) =
            core::decompress(&mut decompressor, input, &mut out, at, flags);
        at += written;
        taken += consumed;
        match status {
            TINFLStatus::Done => {
                out.truncate(at);
                return Ok((out, taken));
            }
            TINFLStatus::HasMoreOutput => {
                input = &input[consumed.min(input.len())..];
                let grown = out.len().saturating_mul(2);
                out.resize(grown, 0);
            }
            status => return Err(status),
        }
    }
}

/// The error for a stream that is not what its framing says.
fn corrupt(i: &mut Interpreter, what: &str) -> uast_eval::Exception {
    fail(
        i,
        ErrorKind::Value,
        format!("Error -3 while decompressing data: {what}"),
    )
}

fn decompress(i: &mut Interpreter, a: Arguments) -> Outcome {
    let bytes = data(i, &a, 0)?;
    let bits = wbits(i, &a, 1)?;
    let (out, _) = inflate_framed(i, &bytes, bits)?;
    Ok(Value::bytes(out))
}

/// `_zlib.decompress_stream(data, wbits)`: the first stream of `data`
/// inflated, and how many bytes of `data` it took, its trailer included:
/// what follows is not part of it.
fn decompress_stream(i: &mut Interpreter, a: Arguments) -> Outcome {
    let bytes = data(i, &a, 0)?;
    let bits = wbits(i, &a, 1)?;
    let (out, used) = inflate_framed(i, &bytes, bits)?;
    Ok(Value::tuple(vec![
        Value::bytes(out),
        Value::Int(used as i128),
    ]))
}

/// The stream at the start of `bytes`, framed as `bits` says, inflated
/// and checked; and how many bytes it took.
fn inflate_framed(
    i: &mut Interpreter,
    bytes: &[u8],
    bits: i128,
) -> Result<(Vec<u8>, usize), uast_eval::Exception> {
    let framing = framing(i, bits)?;
    let gzip = bytes.starts_with(&[0x1f, 0x8b]);
    let gzip = match (framing, gzip) {
        (Framing::Raw, _) => None,
        (Framing::Gzip, _) | (Framing::Either, true) => Some(true),
        (Framing::Zlib, _) | (Framing::Either, false) => Some(false),
    };
    let start = match gzip {
        None => Some(0),
        Some(true) => gzip_body(bytes),
        Some(false) => match bytes.get(..2) {
            Some(&[cmf, flg])
                if cmf & 0x0f == 8 && (u16::from(cmf) << 8 | u16::from(flg)) % 31 == 0 =>
            {
                // A preset dictionary is not given here.
                (flg & 0x20 == 0).then_some(2)
            }
            _ => None,
        },
    };
    let Some(start) = start else {
        return Err(corrupt(i, "incorrect header check"));
    };
    let (out, taken) = match inflate(&bytes[start..]) {
        Ok(inflated) => inflated,
        Err(TINFLStatus::FailedCannotMakeProgress) => {
            return Err(fail(
                i,
                ErrorKind::Value,
                "Error -5 while decompressing data: incomplete or truncated stream",
            ));
        }
        Err(status) => return Err(corrupt(i, &format!("{status:?}"))),
    };
    let trailer = &bytes[start + taken..];
    let wanted = match gzip {
        None => 0,
        Some(true) => 8,
        Some(false) => 4,
    };
    if trailer.len() < wanted {
        return Err(fail(
            i,
            ErrorKind::Value,
            "Error -5 while decompressing data: incomplete or truncated stream",
        ));
    }
    // The trailer is there: gzip's CRC-32 and length, or zlib's Adler-32.
    let checked = match gzip {
        None => true,
        Some(true) => {
            trailer[..4] == crc32(&out, 0).to_le_bytes()
                && trailer[4..8] == (out.len() as u32).to_le_bytes()
        }
        Some(false) => trailer[..4] == adler32(&out, 1).to_be_bytes(),
    };
    if !checked {
        return Err(corrupt(i, "incorrect data check"));
    }
    Ok((out, start + taken + wanted))
}

pub(crate) fn module() -> Map {
    module_of(
        "_zlib",
        vec![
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
                    Ok(Value::Int(crc32(&bytes, start).into()))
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
                    Ok(Value::Int(adler32(&bytes, start).into()))
                }),
            ),
        ],
    )
}
