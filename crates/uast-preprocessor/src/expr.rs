//! `#if` expressions (C11 6.10.1): integer constant expressions in the
//! widest integer types, after macro expansion and `defined`.
use crate::lexer::{Kind, Token};

/// A value of `intmax_t` or `uintmax_t`.
#[derive(Debug, Clone, Copy)]
struct Value {
    bits: u64,
    unsigned: bool,
}

impl Value {
    fn signed(v: i64) -> Self {
        Value {
            bits: v as u64,
            unsigned: false,
        }
    }
    fn truth(b: bool) -> Self {
        Value::signed(b as i64)
    }
    fn nonzero(self) -> bool {
        self.bits != 0
    }
}

pub(crate) struct Parser<'t> {
    tokens: &'t [Token],
    at: usize,
    cplusplus: bool,
}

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

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }
    fn eat(&mut self, text: &str) -> bool {
        if self.peek().is_some_and(|t| t.punct(text)) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn conditional(&mut self, eval: bool) -> Result<Value, String> {
        let condition = self.binary(0, eval)?;
        if !self.eat("?") {
            return Ok(condition);
        }
        let taken = condition.nonzero();
        let a = self.conditional(eval && taken)?;
        if !self.eat(":") {
            return Err("`?` without `:` in a #if expression".into());
        }
        let b = self.conditional(eval && !taken)?;
        let unsigned = a.unsigned || b.unsigned;
        let mut v = if taken { a } else { b };
        v.unsigned = unsigned;
        Ok(v)
    }

    fn binary(&mut self, level: usize, eval: bool) -> Result<Value, String> {
        const LEVELS: &[&[&str]] = &[
            &["||"],
            &["&&"],
            &["|"],
            &["^"],
            &["&"],
            &["==", "!="],
            &["<", ">", "<=", ">="],
            &["<<", ">>"],
            &["+", "-"],
            &["*", "/", "%"],
        ];
        if level == LEVELS.len() {
            return self.unary(eval);
        }
        let mut left = self.binary(level + 1, eval)?;
        loop {
            let Some(op) = self
                .peek()
                .filter(|t| t.kind == Kind::Punct && LEVELS[level].contains(&&*t.text))
                .map(|t| t.text.clone())
            else {
                return Ok(left);
            };
            self.at += 1;
            let right_eval = match &*op {
                "||" => eval && !left.nonzero(),
                "&&" => eval && left.nonzero(),
                _ => eval,
            };
            let right = self.binary(level + 1, right_eval)?;
            left = apply(&op, left, right, eval)?;
        }
    }

    fn unary(&mut self, eval: bool) -> Result<Value, String> {
        for op in ["+", "-", "~", "!"] {
            if self.eat(op) {
                let v = self.unary(eval)?;
                return Ok(match op {
                    "+" => v,
                    "-" => Value {
                        bits: v.bits.wrapping_neg(),
                        unsigned: v.unsigned,
                    },
                    "~" => Value {
                        bits: !v.bits,
                        unsigned: v.unsigned,
                    },
                    _ => Value::truth(!v.nonzero()),
                });
            }
        }
        self.primary(eval)
    }

    fn primary(&mut self, eval: bool) -> Result<Value, String> {
        let Some(token) = self.peek().cloned() else {
            return Err("a #if expression ends early".into());
        };
        self.at += 1;
        match token.kind {
            Kind::Punct if &*token.text == "(" => {
                let v = self.conditional(eval)?;
                if !self.eat(")") {
                    return Err("`(` without `)` in a #if expression".into());
                }
                Ok(v)
            }
            Kind::Number => number(&token.text),
            Kind::Char => character(&token.text),
            Kind::Ident => Ok(Value::signed(
                (self.cplusplus && &*token.text == "true") as i64,
            )),
            _ => Err(format!("`{}` in a #if expression", token.text)),
        }
    }
}

fn apply(op: &str, a: Value, b: Value, eval: bool) -> Result<Value, String> {
    let unsigned = a.unsigned || b.unsigned;
    let (x, y) = (a.bits, b.bits);
    let (sx, sy) = (x as i64, y as i64);
    let arith = |bits: u64| Value { bits, unsigned };
    Ok(match op {
        "||" => Value::truth(a.nonzero() || b.nonzero()),
        "&&" => Value::truth(a.nonzero() && b.nonzero()),
        "|" => arith(x | y),
        "^" => arith(x ^ y),
        "&" => arith(x & y),
        "==" => Value::truth(x == y),
        "!=" => Value::truth(x != y),
        "<" | ">" | "<=" | ">=" => {
            let ordering = if unsigned { x.cmp(&y) } else { sx.cmp(&sy) };
            Value::truth(match op {
                "<" => ordering.is_lt(),
                ">" => ordering.is_gt(),
                "<=" => ordering.is_le(),
                _ => ordering.is_ge(),
            })
        }
        "<<" => Value {
            bits: x.wrapping_shl(y as u32),
            unsigned: a.unsigned,
        },
        ">>" => Value {
            bits: if a.unsigned {
                x.wrapping_shr(y as u32)
            } else {
                sx.wrapping_shr(y as u32) as u64
            },
            unsigned: a.unsigned,
        },
        "+" => arith(x.wrapping_add(y)),
        "-" => arith(x.wrapping_sub(y)),
        "*" => arith(x.wrapping_mul(y)),
        "/" | "%" => {
            if y == 0 {
                if eval {
                    return Err("division by zero in a #if expression".into());
                }
                return Ok(arith(0));
            }
            let bits = match (op, unsigned) {
                ("/", true) => x / y,
                ("/", false) => sx.wrapping_div(sy) as u64,
                (_, true) => x % y,
                _ => sx.wrapping_rem(sy) as u64,
            };
            arith(bits)
        }
        _ => unreachable!("operator {op}"),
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
