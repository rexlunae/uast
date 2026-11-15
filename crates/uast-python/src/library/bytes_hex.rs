//! Bytes written in hexadecimal (`bytes.hex`).

use crate::library::helpers::{Outcome, fail, text};
use crate::library::sys_module::{class_name, index};
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

/// `bytes.hex(sep, bytes_per_sep)`: two digits for each byte, and `sep`,
/// where one is given, between groups of `bytes_per_sep` bytes. The
/// groups are counted from the right, so that the first is the short
/// one; a negative count has them counted from the left.
pub(crate) fn hex(i: &mut Interpreter, bytes: &[u8], a: Arguments) -> Outcome {
    if a.positional.len() > 2 {
        return Err(fail(
            i,
            ErrorKind::Type,
            format!(
                "hex() takes at most 2 arguments ({} given)",
                a.positional.len()
            ),
        ));
    }
    let separator = match a.get(0, "sep").cloned() {
        Some(given) => Some(separator(i, &given)?),
        None => None,
    };
    let group = match a.get(1, "bytes_per_sep").cloned() {
        Some(given) => index(i, &given)?,
        None => 1,
    };
    let digits = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let size = usize::try_from(group.unsigned_abs()).unwrap_or(usize::MAX);
    let Some(separator) = separator.filter(|_| size > 0 && size < bytes.len()) else {
        return Ok(Value::str(digits(bytes)));
    };
    // Counted from the right, what is over is the first group.
    let over = if group > 0 { bytes.len() % size } else { 0 };
    let (first, rest) = bytes.split_at(over);
    let groups: Vec<String> = [first]
        .into_iter()
        .filter(|first| !first.is_empty())
        .chain(rest.chunks(size))
        .map(digits)
        .collect();
    Ok(Value::str(groups.join(&separator.to_string())))
}

/// The character `given` asks to have between groups: one ASCII
/// character, as text or as bytes. Anything else is refused in CPython's
/// words, which ask for its length first.
fn separator(i: &mut Interpreter, given: &Value) -> Result<char, Exception> {
    let one = match given {
        Value::Bytes(bytes) => match &**bytes {
            [byte] => Some(char::from(*byte)),
            _ => None,
        },
        Value::None | Value::Bool(_) | Value::Int(_) | Value::Float(_) => {
            let class = class_name(i, given);
            return Err(fail(
                i,
                ErrorKind::Type,
                format!("object of type '{class}' has no len()"),
            ));
        }
        other => match text(i, other) {
            Ok(text) => {
                let mut characters = text.chars();
                characters.next().filter(|_| characters.next().is_none())
            }
            // Neither text nor bytes: refused for its length when that
            // is not one, and for what it is when it is.
            Err(_) if i.length(other)? == 1 => {
                return Err(fail(i, ErrorKind::Type, "sep must be str or bytes."));
            }
            Err(_) => None,
        },
    };
    match one {
        Some(character) if character.is_ascii() => Ok(character),
        Some(_) => Err(fail(i, ErrorKind::Value, "sep must be ASCII.")),
        None => Err(fail(i, ErrorKind::Value, "sep must be length 1.")),
    }
}
