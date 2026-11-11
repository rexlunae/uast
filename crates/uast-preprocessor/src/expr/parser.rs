use super::{Value, apply, character, number};
use crate::lexer::{Kind, Token};

pub(super) struct Parser<'t> {
    pub(super) tokens: &'t [Token],
    pub(super) at: usize,
    pub(super) cplusplus: bool,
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

    pub(super) fn conditional(&mut self, eval: bool) -> Result<Value, String> {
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
