//! C's `printf` formatting, for the C library calls a program on machine
//! memory makes (`printf`, `snprintf`).

/// One argument a C variadic call passed, as the machine holds it.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Argument {
    Int(i128),
    Float(f64),
}

/// What formatting `format` with `arguments` failed on.
#[derive(Debug)]
pub(crate) enum FormatError {
    /// A conversion with no argument left for it.
    Missing,
    /// A conversion this formatting does not do (`%n`, or one unknown).
    Unsupported(String),
    /// A `%s` string that could not be read.
    String(String),
}

/// `format` with `arguments` put in, as C's `printf` does; `string` reads
/// the zero-terminated string at an address, for `%s`.
pub(crate) fn format(
    format: &[u8],
    arguments: &[Argument],
    string: &mut dyn FnMut(u64) -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, FormatError> {
    let mut out = vec![];
    let mut next = arguments.iter().copied();
    let mut i = 0;
    while i < format.len() {
        let c = format[i];
        i += 1;
        if c != b'%' {
            out.push(c);
            continue;
        }
        let mut spec = Spec::default();
        while let Some(&f) = format.get(i) {
            match f {
                b'-' => spec.left = true,
                b'+' => spec.plus = true,
                b' ' => spec.space = true,
                b'#' => spec.alternate = true,
                b'0' => spec.zero = true,
                _ => break,
            }
            i += 1;
        }
        if format.get(i) == Some(&b'*') {
            i += 1;
            let w = int(next.next())?;
            if w < 0 {
                spec.left = true;
            }
            spec.width = w.unsigned_abs() as usize;
        } else {
            spec.width = number(format, &mut i);
        }
        if format.get(i) == Some(&b'.') {
            i += 1;
            if format.get(i) == Some(&b'*') {
                i += 1;
                let p = int(next.next())?;
                spec.precision = (p >= 0).then_some(p as usize);
            } else {
                spec.precision = Some(number(format, &mut i));
            }
        }
        let mut bits = 32;
        loop {
            match format.get(i) {
                Some(b'h') if format.get(i + 1) == Some(&b'h') => {
                    bits = 8;
                    i += 2;
                }
                Some(b'h') => {
                    bits = 16;
                    i += 1;
                }
                Some(b'l' | b'j' | b'z' | b't' | b'q' | b'L') => {
                    bits = 64;
                    i += 1;
                }
                _ => break,
            }
        }
        let Some(&conversion) = format.get(i) else {
            return Err(FormatError::Unsupported("a `%` at the end".into()));
        };
        i += 1;
        let body: Vec<u8> = match conversion {
            b'%' => {
                out.push(b'%');
                continue;
            }
            b'd' | b'i' => {
                let v = signed(int(next.next())?, bits);
                let digits = with_precision(v.unsigned_abs().to_string(), spec.precision);
                let sign = if v < 0 {
                    "-"
                } else if spec.plus {
                    "+"
                } else if spec.space {
                    " "
                } else {
                    ""
                };
                spec.pad_number(sign, "", &digits)
            }
            b'u' | b'x' | b'X' | b'o' => {
                let v = unsigned(int(next.next())?, bits);
                let digits = match conversion {
                    b'u' => v.to_string(),
                    b'x' => format!("{v:x}"),
                    b'X' => format!("{v:X}"),
                    _ => format!("{v:o}"),
                };
                let digits = with_precision(digits, spec.precision);
                let prefix = match conversion {
                    b'x' if spec.alternate && v != 0 => "0x",
                    b'X' if spec.alternate && v != 0 => "0X",
                    b'o' if spec.alternate && !digits.starts_with('0') => "0",
                    _ => "",
                };
                spec.pad_number("", prefix, &digits)
            }
            b'p' => {
                let v = unsigned(int(next.next())?, 64);
                if v == 0 {
                    spec.pad(b"(nil)".to_vec())
                } else {
                    spec.pad_number("", "0x", &format!("{v:x}"))
                }
            }
            b'c' => spec.pad(vec![int(next.next())? as u8]),
            b's' => {
                let at = unsigned(int(next.next())?, 64) as u64;
                let mut s = if at == 0 {
                    b"(null)".to_vec()
                } else {
                    string(at).map_err(FormatError::String)?
                };
                if let Some(p) = spec.precision {
                    s.truncate(p);
                }
                spec.pad(s)
            }
            b'f' | b'F' | b'e' | b'E' | b'g' | b'G' => {
                let v = match next.next() {
                    Some(Argument::Float(f)) => f,
                    Some(Argument::Int(n)) => n as f64,
                    None => return Err(FormatError::Missing),
                };
                let upper = conversion.is_ascii_uppercase();
                let text = if v.is_nan() {
                    "nan".to_string()
                } else if v.is_infinite() {
                    "inf".to_string()
                } else {
                    let p = spec.precision.unwrap_or(6);
                    match conversion.to_ascii_lowercase() {
                        b'f' => fixed(v.abs(), p, spec.alternate),
                        b'e' => scientific(v.abs(), p, spec.alternate),
                        _ => general(v.abs(), p, spec.alternate),
                    }
                };
                let text = if upper {
                    text.to_ascii_uppercase()
                } else {
                    text
                };
                let sign = if v.is_sign_negative() && !v.is_nan() {
                    "-"
                } else if spec.plus {
                    "+"
                } else if spec.space {
                    " "
                } else {
                    ""
                };
                if !v.is_finite() {
                    spec.zero = false;
                }
                spec.precision = None;
                spec.pad_number(sign, "", &text)
            }
            other => {
                return Err(FormatError::Unsupported(format!(
                    "the conversion `%{}`",
                    other as char
                )));
            }
        };
        out.extend(body);
    }
    Ok(out)
}

#[derive(Default)]
struct Spec {
    left: bool,
    plus: bool,
    space: bool,
    alternate: bool,
    zero: bool,
    width: usize,
    precision: Option<usize>,
}

impl Spec {
    /// `text` padded to the width with spaces.
    fn pad(&self, text: Vec<u8>) -> Vec<u8> {
        let fill = self.width.saturating_sub(text.len());
        let spaces = vec![b' '; fill];
        if self.left {
            [text, spaces].concat()
        } else {
            [spaces, text].concat()
        }
    }

    /// A number's sign, prefix and digits padded to the width: with zeros
    /// after the sign when `0` is given (and no precision for an
    /// integer), else with spaces.
    fn pad_number(&self, sign: &str, prefix: &str, digits: &str) -> Vec<u8> {
        let length = sign.len() + prefix.len() + digits.len();
        let fill = self.width.saturating_sub(length);
        if self.zero && !self.left && self.precision.is_none() {
            format!("{sign}{prefix}{}{digits}", "0".repeat(fill)).into_bytes()
        } else {
            self.pad(format!("{sign}{prefix}{digits}").into_bytes())
        }
    }
}

fn number(format: &[u8], i: &mut usize) -> usize {
    let mut n = 0usize;
    while let Some(d) = format.get(*i).filter(|d| d.is_ascii_digit()) {
        n = n.saturating_mul(10).saturating_add(usize::from(d - b'0'));
        *i += 1;
    }
    n
}

fn int(a: Option<Argument>) -> Result<i128, FormatError> {
    match a {
        Some(Argument::Int(n)) => Ok(n),
        Some(Argument::Float(f)) => Ok(f as i128),
        None => Err(FormatError::Missing),
    }
}

fn signed(v: i128, bits: u32) -> i128 {
    let shift = 128 - bits;
    (v << shift) >> shift
}

fn unsigned(v: i128, bits: u32) -> u128 {
    (v as u128) & (u128::MAX >> (128 - bits))
}

/// Digits with at least `precision` of them; none for a zero of precision 0.
fn with_precision(digits: String, precision: Option<usize>) -> String {
    match precision {
        Some(0) if digits == "0" => String::new(),
        Some(p) if digits.len() < p => format!("{}{digits}", "0".repeat(p - digits.len())),
        _ => digits,
    }
}

fn fixed(v: f64, p: usize, alternate: bool) -> String {
    let mut s = format!("{v:.p$}");
    if alternate && p == 0 {
        s.push('.');
    }
    s
}

fn scientific(v: f64, p: usize, alternate: bool) -> String {
    let s = format!("{v:.p$e}");
    let (mantissa, exponent) = s.split_once('e').expect("an exponent");
    let exponent: i32 = exponent.parse().expect("a number");
    let mut mantissa = mantissa.to_string();
    if alternate && p == 0 {
        mantissa.push('.');
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.abs())
}

fn general(v: f64, p: usize, alternate: bool) -> String {
    let p = p.max(1);
    let exponent = if v == 0.0 {
        0
    } else {
        // The exponent `%e` would give at this precision, after rounding.
        let s = format!("{v:.*e}", p - 1);
        s.split_once('e')
            .expect("an exponent")
            .1
            .parse::<i32>()
            .expect("a number")
    };
    let mut s = if exponent < -4 || exponent >= p as i32 {
        scientific(v, p - 1, alternate)
    } else {
        fixed(v, (p as i32 - 1 - exponent) as usize, alternate)
    };
    if !alternate {
        // Trailing zeros of the fraction, and a point left alone, go.
        let (number, tail) = match s.find('e') {
            Some(e) => (s[..e].to_string(), s[e..].to_string()),
            None => (s.clone(), String::new()),
        };
        let number = if number.contains('.') {
            number
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        } else {
            number
        };
        s = number + &tail;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::{Argument as A, format};

    fn f(fmt: &str, args: &[A]) -> String {
        let mut none = |_: u64| -> Result<Vec<u8>, String> { Ok(b"str".to_vec()) };
        String::from_utf8(format(fmt.as_bytes(), args, &mut none).unwrap()).unwrap()
    }

    #[test]
    fn formats_as_c_does() {
        assert_eq!(
            f(
                "%d|%5d|%-5d|%05d|%+d",
                &[A::Int(-3), A::Int(42), A::Int(7), A::Int(-42), A::Int(1)]
            ),
            "-3|   42|7    |-0042|+1"
        );
        assert_eq!(
            f(
                "%u %x %X %#x %o %#o",
                &[
                    A::Int(-1),
                    A::Int(255),
                    A::Int(255),
                    A::Int(255),
                    A::Int(8),
                    A::Int(8)
                ]
            ),
            "4294967295 ff FF 0xff 10 010"
        );
        assert_eq!(
            f(
                "%lu %hhd %.3d %.0d|",
                &[A::Int(-1), A::Int(300), A::Int(5), A::Int(0)]
            ),
            "18446744073709551615 44 005 |"
        );
        assert_eq!(
            f(
                "%s|%5s|%-5s|%.2s|%c%%",
                &[A::Int(1), A::Int(1), A::Int(1), A::Int(1), A::Int(65)]
            ),
            "str|  str|str  |st|A%"
        );
        assert_eq!(
            f(
                "%f %.2f %8.3f %e %.0e %E",
                &[
                    A::Float(1.5),
                    A::Float(-2.345),
                    A::Float(3.25),
                    A::Float(12345.678),
                    A::Float(5.0),
                    A::Float(0.00012)
                ]
            ),
            "1.500000 -2.35    3.250 1.234568e+04 5e+00 1.200000E-04"
        );
        assert_eq!(
            f(
                "%g %g %g %g %.3g %#g",
                &[
                    A::Float(100000.0),
                    A::Float(1e6),
                    A::Float(0.0001),
                    A::Float(0.00001),
                    A::Float(3.25),
                    A::Float(1.0)
                ]
            ),
            "100000 1e+06 0.0001 1e-05 3.25 1.00000"
        );
        assert_eq!(
            f(
                "%*d|%-*d|%.*f|%p|%p",
                &[
                    A::Int(4),
                    A::Int(1),
                    A::Int(3),
                    A::Int(2),
                    A::Int(1),
                    A::Float(2.25),
                    A::Int(0),
                    A::Int(4096)
                ]
            ),
            "   1|2  |2.2|(nil)|0x1000"
        );
    }
}
