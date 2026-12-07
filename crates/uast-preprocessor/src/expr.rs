//! `#if` expressions (C11 6.10.1): integer constant expressions in the
//! widest integer types, after macro expansion and `defined`.
mod binary_op;
mod parser;
mod unary_op;
mod value;

use crate::lexer::Token;
use binary_op::BinaryOp;
use parser::Parser;
use unary_op::UnaryOp;
use value::Value;

/// Evaluates an expanded `#if` line. Identifiers left are 0 (`true` is 1
/// in C++).
pub(crate) fn evaluate(tokens: &[Token], cplusplus: bool) -> Result<bool, String> {
    let mut parser = Parser {
        tokens,
        at: 0,
        cplusplus,
    };
    let value = parser.conditional(true)?;
    match parser.tokens.get(parser.at) {
        None => Ok(value.nonzero()),
        Some(t) => Err(format!("unexpected `{}` in a #if expression", t.text)),
    }
}

fn apply(op: BinaryOp, a: Value, b: Value, eval: bool) -> Result<Value, String> {
    let unsigned = a.unsigned || b.unsigned;
    let (x, y) = (a.bits, b.bits);
    let (sx, sy) = (x as i64, y as i64);
    let arith = |bits: u64| Value { bits, unsigned };
    let ordering = || if unsigned { x.cmp(&y) } else { sx.cmp(&sy) };
    Ok(match op {
        BinaryOp::LogicalOr => Value::truth(a.nonzero() || b.nonzero()),
        BinaryOp::LogicalAnd => Value::truth(a.nonzero() && b.nonzero()),
        BinaryOp::BitOr => arith(x | y),
        BinaryOp::BitXor => arith(x ^ y),
        BinaryOp::BitAnd => arith(x & y),
        BinaryOp::Eq => Value::truth(x == y),
        BinaryOp::Ne => Value::truth(x != y),
        BinaryOp::Lt => Value::truth(ordering().is_lt()),
        BinaryOp::Gt => Value::truth(ordering().is_gt()),
        BinaryOp::Le => Value::truth(ordering().is_le()),
        BinaryOp::Ge => Value::truth(ordering().is_ge()),
        BinaryOp::Shl => Value {
            bits: x.wrapping_shl(y as u32),
            unsigned: a.unsigned,
        },
        BinaryOp::Shr => Value {
            bits: if a.unsigned {
                x.wrapping_shr(y as u32)
            } else {
                sx.wrapping_shr(y as u32) as u64
            },
            unsigned: a.unsigned,
        },
        BinaryOp::Add => arith(x.wrapping_add(y)),
        BinaryOp::Sub => arith(x.wrapping_sub(y)),
        BinaryOp::Mul => arith(x.wrapping_mul(y)),
        BinaryOp::Div | BinaryOp::Rem => {
            if y == 0 {
                if eval {
                    return Err("division by zero in a #if expression".into());
                }
                return Ok(arith(0));
            }
            let bits = match (op == BinaryOp::Div, unsigned) {
                (true, true) => x / y,
                (true, false) => sx.wrapping_div(sy) as u64,
                (false, true) => x % y,
                (false, false) => sx.wrapping_rem(sy) as u64,
            };
            arith(bits)
        }
    })
}

fn number(text: &str) -> Result<Value, String> {
    let digits: String = text.chars().filter(|&c| c != '\'').collect();
    let lower = digits.to_ascii_lowercase();
    let end = lower.trim_end_matches(['u', 'l', 'z']).len();
    let (body, suffix) = lower.split_at(end);
    let unsigned_suffix = suffix.contains('u');
    let (radix, body) = if let Some(rest) = body.strip_prefix("0x") {
        (16, rest)
    } else if let Some(rest) = body.strip_prefix("0b") {
        (2, rest)
    } else if body.len() > 1 && body.starts_with('0') {
        (8, &body[1..])
    } else {
        (10, body)
    };
    let value = u64::from_str_radix(body, radix)
        .map_err(|_| format!("`{text}` is not an integer a #if expression can use"))?;
    Ok(Value {
        bits: value,
        unsigned: unsigned_suffix || value > i64::MAX as u64,
    })
}

fn character(text: &str) -> Result<Value, String> {
    let quote = text.find('\'').ok_or("character literal")?;
    let prefixed = quote > 0;
    let inner = &text.as_bytes()[quote + 1..text.len() - 1];
    let mut values = vec![];
    let mut i = 0;
    while i < inner.len() {
        if inner[i] != b'\\' {
            // A UTF-8 character counts as its code point.
            let rest = std::str::from_utf8(&inner[i..]).map_err(|e| e.to_string())?;
            let c = rest.chars().next().unwrap_or('\0');
            values.push(if prefixed || c.is_ascii() {
                c as u64
            } else {
                inner[i] as u64
            });
            i += if prefixed || c.is_ascii() {
                c.len_utf8()
            } else {
                1
            };
            continue;
        }
        i += 1;
        let c = *inner.get(i).ok_or("escape at the end of a character")?;
        i += 1;
        values.push(match c {
            b'n' => 10,
            b't' => 9,
            b'r' => 13,
            b'a' => 7,
            b'b' => 8,
            b'f' => 12,
            b'v' => 11,
            b'x' => {
                let start = i;
                while i < inner.len() && inner[i].is_ascii_hexdigit() {
                    i += 1;
                }
                u64::from_str_radix(std::str::from_utf8(&inner[start..i]).unwrap(), 16)
                    .map_err(|e| e.to_string())?
            }
            b'0'..=b'7' => {
                let start = i - 1;
                while i < inner.len() && i < start + 3 && (b'0'..=b'7').contains(&inner[i]) {
                    i += 1;
                }
                u64::from_str_radix(std::str::from_utf8(&inner[start..i]).unwrap(), 8)
                    .map_err(|e| e.to_string())?
            }
            other => other as u64,
        });
    }
    // A plain character is a `char` (signed) widened to int; several make
    // an int of their bytes, as GCC and Clang do.
    let value = match values.as_slice() {
        [one] if !prefixed => (*one as u8 as i8) as i64,
        [one] => *one as i64,
        many => many.iter().fold(0i64, |v, &c| (v << 8) | (c as i64 & 0xff)) as i32 as i64,
    };
    Ok(Value::signed(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn eval(text: &str) -> Result<bool, String> {
        evaluate(&lex(text.as_bytes(), 0), true)
    }

    #[test]
    fn arithmetic_and_logic() {
        assert_eq!(eval("1 + 2 * 3 == 7"), Ok(true));
        assert_eq!(eval("(1 ? 2 : 3) == 2 && !0"), Ok(true));
        assert_eq!(eval("-1 < 0"), Ok(true));
        assert_eq!(eval("-1 < 0u"), Ok(false));
        assert_eq!(
            eval("0x10 == 16 && 010 == 8 && 0b11 == 3 && 1'000 == 1000"),
            Ok(true)
        );
        assert_eq!(eval("'A' == 65 && '\\n' == 10 && '\\377' < 0"), Ok(true));
        assert_eq!(eval("0 && 1 / 0"), Ok(false));
        assert!(eval("1 / 0").is_err());
        assert_eq!(eval("undefined_name || true"), Ok(true));
        assert_eq!(eval("201703L >= 201402L"), Ok(true));
    }
}
