//! `int()` and `float()`: a number made from another number, from text,
//! or from bytes that hold its text.
//!
//! Text is read as CPython reads it: whitespace around it, a sign, single
//! underscores between digits, and for a whole number the base it is
//! written in, given or told by its prefix. Text that is not bytes may
//! write its digits in any script, and be spaced with any whitespace.

use crate::library::builtins::raise;
use crate::library::bytes_methods::{buffer_bytes, is_bytearray};
use crate::library::exception_class::ExceptionClass;
use crate::library::format::{py_repr, quote};
use crate::library::helpers::Outcome;
use crate::library::sys_module::{class_name, index, whole};
use uast_eval::{Arguments, Exception, Interpreter, Value, bytes_repr};
use uast_semantic::ValueType;
use unicode_general_category::{GeneralCategory, get_general_category};

/// ASCII's whitespace, which is what may stand around a number's text.
fn space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// `text` without the whitespace around it.
fn unspaced(text: &[u8]) -> &[u8] {
    let start = text.iter().position(|b| !space(*b)).unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|b| !space(*b))
        .map_or(start, |e| e + 1);
    &text[start..end]
}

/// Which of the ten digits `c` is, in whatever script it is a decimal
/// digit of. Unicode has each script's digits next to each other, zero
/// first, so a digit is as many places into its run as it counts.
fn decimal_digit(c: char) -> Option<u32> {
    let digit = |c: char| get_general_category(c) == GeneralCategory::DecimalNumber;
    if !digit(c) {
        return None;
    }
    let before = (1..=u32::from(c))
        .map_while(|back| char::from_u32(u32::from(c) - back))
        .take_while(|c| digit(*c))
        .count();
    Some(before as u32 % 10)
}

/// `text` as the ASCII a number is read from: a digit of any script is
/// the ASCII digit it counts, whitespace beyond ASCII is a space, and
/// any other character beyond ASCII ends it with one no number has.
fn plain(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c as u8);
        } else if let Some(digit) = decimal_digit(c) {
            out.push(b'0' + digit as u8);
        } else if c.is_whitespace() {
            out.push(b' ');
        } else {
            out.push(b'?');
            break;
        }
    }
    out
}

/// The whole number `text` writes in `base` (2 to 36, or 0 for the base
/// its prefix tells), as `int` reads one; `None` when it writes none.
///
/// A number may have whitespace around it, a sign, the prefix of its
/// base (`0x`, `0o`, `0b`), and one underscore between two digits or
/// after the prefix. In base 0, a number that starts with `0` and has no
/// prefix is zero or nothing.
fn parse_whole(text: &[u8], base: u32) -> Option<i128> {
    let mut rest = unspaced(text);
    let negative = match rest.first() {
        Some(b'-') => {
            rest = &rest[1..];
            true
        }
        Some(b'+') => {
            rest = &rest[1..];
            false
        }
        _ => false,
    };
    let prefix = match rest {
        [b'0', b'x' | b'X', ..] => Some(16),
        [b'0', b'o' | b'O', ..] => Some(8),
        [b'0', b'b' | b'B', ..] => Some(2),
        _ => None,
    };
    let only_zero = base == 0 && prefix.is_none() && rest.first() == Some(&b'0');
    let base = match base {
        0 => prefix.unwrap_or(10),
        base => base,
    };
    if prefix == Some(base) {
        rest = &rest[2..];
        if let [b'_', ..] = rest {
            rest = &rest[1..];
        }
    }
    let mut value: i128 = 0;
    let mut after_digit = false;
    for (at, byte) in rest.iter().enumerate() {
        if *byte == b'_' {
            // Between two digits only.
            if !after_digit || at + 1 == rest.len() {
                return None;
            }
            after_digit = false;
            continue;
        }
        let digit = char::from(*byte).to_digit(base)?;
        value = value.checked_mul(i128::from(base))?;
        value = if negative {
            value.checked_sub(i128::from(digit))?
        } else {
            value.checked_add(i128::from(digit))?
        };
        after_digit = true;
    }
    (after_digit && !(only_zero && value != 0)).then_some(value)
}

/// The number `text` writes, as `float` reads one; `None` when it writes
/// none. A number may have whitespace around it, and one underscore
/// between two digits; it is written in decimal, with or without a
/// point and an exponent, or is `inf`, `infinity` or `nan`.
fn parse_real(text: &[u8]) -> Option<f64> {
    let text = unspaced(text);
    let mut digits = String::with_capacity(text.len());
    for (at, byte) in text.iter().enumerate() {
        match byte {
            b'_' => {
                let between = at > 0
                    && text[at - 1].is_ascii_digit()
                    && text.get(at + 1).is_some_and(u8::is_ascii_digit);
                if !between {
                    return None;
                }
            }
            byte if byte.is_ascii() => digits.push(char::from(*byte)),
            _ => return None,
        }
    }
    // What is left is read as Rust reads a float, which is as Python
    // does: the same numbers and the same three names, in any case.
    digits.parse().ok()
}

fn type_error(i: &mut Interpreter, message: String) -> Exception {
    raise(i, ExceptionClass::TypeError, vec![Value::str(message)])
}

fn value_error(i: &mut Interpreter, message: String) -> Exception {
    raise(i, ExceptionClass::ValueError, vec![Value::str(message)])
}

/// What a value that was given is shown as where it is refused: asked
/// for only then, since showing an object may run its class's `__repr__`,
/// which a number that is read has no business running.
type Shown<'a> = &'a dyn Fn(&mut Interpreter) -> Result<String, Exception>;

/// The whole number `text` writes in `base`, or the `ValueError` that
/// shows what was given (`shown`, no more than its first 200 characters)
/// and the base asked for.
fn whole_of_text(i: &mut Interpreter, text: &[u8], base: u32, shown: Shown) -> Outcome {
    match parse_whole(text, base) {
        Some(n) => Ok(Value::Int(n)),
        None => {
            let shown: String = shown(i)?.chars().take(200).collect();
            Err(value_error(
                i,
                format!("invalid literal for int() with base {base}: {shown}"),
            ))
        }
    }
}

/// The number `text` writes, or the `ValueError` that shows what was
/// given.
fn real_of_text(i: &mut Interpreter, text: &[u8], shown: Shown) -> Outcome {
    match parse_real(text) {
        Some(f) => Ok(Value::Float(f)),
        None => {
            let shown = shown(i)?;
            Err(value_error(
                i,
                format!("could not convert string to float: {shown}"),
            ))
        }
    }
}

/// `int(x)`, and `int(x, base)` for text.
pub(crate) fn int(i: &mut Interpreter, a: Arguments) -> Outcome {
    if let Some((name, _)) = a.keywords.iter().find(|(name, _)| &**name != "base") {
        let message = format!("int() got an unexpected keyword argument '{name}'");
        return Err(type_error(i, message));
    }
    let given = a.positional.len() + a.keywords.len();
    if given > 2 {
        let message = format!("int expected at most 2 arguments, got {given}");
        return Err(type_error(i, message));
    }
    let base = match a.get(1, "base").cloned() {
        Some(base) => Some(index(i, &base)?),
        None => None,
    };
    let Some(v) = a.positional.first().cloned() else {
        return match base {
            None => Ok(Value::Int(0)),
            Some(_) => Err(type_error(i, "int() missing string argument".into())),
        };
    };
    let Some(base) = base else {
        return whole_of(i, &v);
    };
    let Some(base) = u32::try_from(base)
        .ok()
        .filter(|base| matches!(base, 0 | 2..=36))
    else {
        return Err(value_error(
            i,
            "int() base must be >= 2 and <= 36, or 0".into(),
        ));
    };
    // In a base, only text is read: a string, bytes, a bytearray, or an
    // object of a class deriving from one of them.
    let kept = match &v {
        Value::Object(_) => i.host().unwrap(&v),
        _ => None,
    };
    match kept.as_ref().unwrap_or(&v) {
        // Text of a class deriving from `str` is shown as its class
        // shows it; bytes always as the bytes they are.
        Value::Str(text) if kept.is_some() => {
            whole_of_text(i, &plain(text), base, &|i| py_repr(i, &v))
        }
        Value::Str(text) => whole_of_text(i, &plain(text), base, &|_| Ok(quote(text))),
        Value::Bytes(bytes) => whole_of_text(i, bytes, base, &|_| Ok(bytes_repr(bytes))),
        other => match buffer_bytes(i, other)? {
            Some(bytes) if is_bytearray(other) => {
                whole_of_text(i, &bytes, base, &|_| Ok(bytes_repr(&bytes)))
            }
            _ => Err(type_error(
                i,
                "int() can't convert non-string with explicit base".into(),
            )),
        },
    }
}

/// `int(v)`: a number truncated, or the whole number text writes in
/// decimal.
fn whole_of(i: &mut Interpreter, v: &Value) -> Outcome {
    match v {
        Value::Float(f) if f.is_nan() => {
            Err(value_error(i, "cannot convert float NaN to integer".into()))
        }
        Value::Float(f) if f.is_infinite() => Err(raise(
            i,
            ExceptionClass::OverflowError,
            vec![Value::str("cannot convert float infinity to integer")],
        )),
        Value::Str(text) => whole_of_text(i, &plain(text), 10, &|_| Ok(quote(text))),
        Value::Bytes(bytes) => whole_of_text(i, bytes, 10, &|_| Ok(bytes_repr(bytes))),
        Value::Object(_) => {
            // The class's `__int__`; then the number an object of a class
            // deriving from a number keeps; then `__index__`; then the
            // text one deriving from `str` or `bytes` keeps; then the
            // bytes a buffer holds. What either member gives must be an
            // int.
            if let Some(method) = i.special_member(v, "__int__")? {
                let got = i.call(&method, Arguments::default())?;
                return Ok(Value::Int(whole(i, &got, "__int__")?));
            }
            let kept = i.host().unwrap(v);
            if let Some(number @ (Value::Int(_) | Value::Bool(_) | Value::Float(_))) = &kept {
                return whole_of(i, number);
            }
            if let Some(method) = i.special_member(v, "__index__")? {
                let got = i.call(&method, Arguments::default())?;
                return Ok(Value::Int(whole(i, &got, "__index__")?));
            }
            // Text of a class deriving from `str` is shown as its class
            // shows it; bytes always as the bytes they are.
            match &kept {
                Some(Value::Str(text)) => {
                    return whole_of_text(i, &plain(text), 10, &|i| py_repr(i, v));
                }
                Some(bytes @ Value::Bytes(_)) => return whole_of(i, bytes),
                _ => {}
            }
            // A buffer that cannot be read as one run of bytes is no
            // number's text.
            if let Ok(Some(bytes)) = buffer_bytes(i, v) {
                return whole_of_text(i, &bytes, 10, &|_| Ok(bytes_repr(&bytes)));
            }
            let class = class_name(i, v);
            Err(type_error(
                i,
                format!(
                    "int() argument must be a string, a bytes-like object or a real number, \
                     not '{class}'"
                ),
            ))
        }
        other => i.convert(ValueType::Integer, other.clone()),
    }
}

/// `float(x)`.
pub(crate) fn float(i: &mut Interpreter, a: Arguments) -> Outcome {
    if !a.keywords.is_empty() {
        return Err(type_error(i, "float() takes no keyword arguments".into()));
    }
    match a.positional.as_slice() {
        [] => Ok(Value::Float(0.0)),
        [v] => real_of(i, v),
        more => {
            let message = format!("float expected at most 1 argument, got {}", more.len());
            Err(type_error(i, message))
        }
    }
}

/// `float(v)`: a number as a float, or the number text writes.
fn real_of(i: &mut Interpreter, v: &Value) -> Outcome {
    match v {
        Value::Float(_) => Ok(v.clone()),
        Value::Int(n) => Ok(Value::Float(*n as f64)),
        Value::Bool(b) => Ok(Value::Float(f64::from(u8::from(*b)))),
        Value::Str(text) => real_of_text(i, &plain(text), &|_| Ok(quote(text))),
        Value::Bytes(bytes) => real_of_text(i, bytes, &|_| Ok(bytes_repr(bytes))),
        Value::Object(_) => {
            // The class's `__float__`, which must give a float; then the
            // number an object of a class deriving from a number keeps;
            // then `__index__`; then the text one deriving from `str` or
            // `bytes` keeps; then the bytes a buffer holds.
            if let Some(method) = i.special_member(v, "__float__")? {
                let got = i.call(&method, Arguments::default())?;
                let kept = match &got {
                    Value::Object(_) => i.host().unwrap(&got),
                    _ => None,
                };
                return match kept.as_ref().unwrap_or(&got) {
                    Value::Float(f) => Ok(Value::Float(*f)),
                    _ => {
                        let (class, given) = (class_name(i, v), class_name(i, &got));
                        Err(type_error(
                            i,
                            format!("{class}.__float__ returned non-float (type {given})"),
                        ))
                    }
                };
            }
            let kept = i.host().unwrap(v);
            if let Some(number @ (Value::Int(_) | Value::Bool(_) | Value::Float(_))) = &kept {
                return real_of(i, number);
            }
            if let Some(method) = i.special_member(v, "__index__")? {
                let got = i.call(&method, Arguments::default())?;
                return Ok(Value::Float(whole(i, &got, "__index__")? as f64));
            }
            // An object is shown as its class shows it, and only when
            // it is refused.
            let shown: Shown = &|i| py_repr(i, v);
            match &kept {
                Some(Value::Str(text)) => return real_of_text(i, &plain(text), shown),
                Some(Value::Bytes(bytes)) => return real_of_text(i, bytes, shown),
                _ => {}
            }
            if let Ok(Some(bytes)) = buffer_bytes(i, v) {
                return real_of_text(i, &bytes, shown);
            }
            Err(no_real(i, v))
        }
        other => Err(no_real(i, other)),
    }
}

/// What `float` says of a value that is no number and no text.
fn no_real(i: &mut Interpreter, v: &Value) -> Exception {
    let class = class_name(i, v);
    type_error(
        i,
        format!("float() argument must be a string or a real number, not '{class}'"),
    )
}

#[cfg(test)]
mod tests {
    use super::{decimal_digit, parse_real, parse_whole, plain};
    use crate::library::bytes_methods::latin1;

    /// The bytes of `text`, one for each character below 256.
    fn bytes(text: &str) -> Vec<u8> {
        text.chars().map(|c| c as u32 as u8).collect()
    }

    #[test]
    fn a_whole_number_is_read_in_its_base() {
        let whole = |text: &str, base| parse_whole(&bytes(text), base);
        assert_eq!(whole("12", 10), Some(12));
        assert_eq!(whole(" \t-12\n", 10), Some(-12));
        assert_eq!(whole("+7", 10), Some(7));
        assert_eq!(whole("1_000", 10), Some(1000));
        assert_eq!(whole("ff", 16), Some(255));
        assert_eq!(whole("0xFF", 16), Some(255));
        assert_eq!(whole("0x_ff", 16), Some(255));
        assert_eq!(whole("-0b11", 2), Some(-3));
        assert_eq!(whole("0o17", 8), Some(15));
        assert_eq!(whole("z", 36), Some(35));
        // The base its prefix tells.
        assert_eq!(whole("0x1f", 0), Some(31));
        assert_eq!(whole("0b11", 0), Some(3));
        assert_eq!(whole("0o7", 0), Some(7));
        assert_eq!(whole("12", 0), Some(12));
        assert_eq!(whole("0", 0), Some(0));
        assert_eq!(whole("0_0", 0), Some(0));
        assert_eq!(whole("010", 0), None);
        // A prefix of another base is digits, or nothing.
        assert_eq!(whole("0x1f", 10), None);
        assert_eq!(whole("0b1", 16), Some(0xb1));
        for none in [
            "", " ", "-", "+", "1 2", "1__0", "_1", "1_", "0x", "0x__1", "8", "1.5", "1e3", "--1",
            "1\u{0}",
        ] {
            assert_eq!(whole(none, 8), None, "{none:?}");
        }
        assert_eq!(whole(&"9".repeat(60), 10), None);
        assert_eq!(
            whole("-170141183460469231731687303715884105728", 10),
            Some(i128::MIN)
        );
    }

    #[test]
    fn a_real_number_is_read_with_its_point_and_exponent() {
        let real = |text: &str| parse_real(&bytes(text));
        assert_eq!(real("1.5"), Some(1.5));
        assert_eq!(real(" 12\n"), Some(12.0));
        assert_eq!(real("-.5"), Some(-0.5));
        assert_eq!(real("5."), Some(5.0));
        assert_eq!(real("1e3"), Some(1000.0));
        assert_eq!(real("1E-2"), Some(0.01));
        assert_eq!(real("1_0.5_0"), Some(10.5));
        assert_eq!(real("Infinity"), Some(f64::INFINITY));
        assert_eq!(real("-INF"), Some(f64::NEG_INFINITY));
        assert!(real("nan").is_some_and(f64::is_nan));
        assert!(real("+NaN").is_some_and(f64::is_nan));
        for none in [
            "", " ", ".", "1e", "e5", "1 2", "0x10", "1_", "_1", "1_.5", "1._5", "1e_5", "1__0",
            "in", "nan1", "\u{e9}",
        ] {
            assert_eq!(real(none), None, "{none:?}");
        }
    }

    #[test]
    fn digits_of_any_script_are_the_digits_they_count() {
        assert_eq!(decimal_digit('7'), Some(7));
        assert_eq!(decimal_digit('\u{663}'), Some(3));
        assert_eq!(decimal_digit('\u{966}'), Some(0));
        assert_eq!(decimal_digit('\u{ff15}'), Some(5));
        // The mathematical digits are five runs of ten, one after another.
        assert_eq!(decimal_digit('\u{1d7d8}'), Some(0));
        assert_eq!(decimal_digit('\u{1d7ff}'), Some(9));
        assert_eq!(decimal_digit('a'), None);
        // A superscript two is a digit, and no decimal one.
        assert_eq!(decimal_digit('\u{b2}'), None);
        assert_eq!(latin1(&plain("\u{967}\u{968}\u{a0}")), "12 ");
        assert_eq!(latin1(&plain("1\u{e9}2")), "1?");
        assert_eq!(latin1(&plain(" 1_0 ")), " 1_0 ");
    }
}
