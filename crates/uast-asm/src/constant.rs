//! Constant expressions in operands: `$288+0+32`, `-128+32(%rsp)`, `$~15`, `$(1<<3)|1`.

use crate::reading::integer;

/// The value of an integer constant expression, as GNU `as` and LLVM's assembler
/// evaluate it, or `None` when `text` is not one (it names a symbol, divides by zero,
/// or shifts by 64 or more).
///
/// Operators, from loosest to tightest: `+ -`; `| ^ & !` (the last is or-not); and
/// `* / % << >>`; with unary `- + ~` and parentheses. Each level associates to the
/// left, and the arithmetic wraps at 64 bits as the assembler's does.
pub(crate) fn constant(text: &str) -> Option<i64> {
    if let Some(value) = integer(text.trim()) {
        return Some(value);
    }
    let mut parser = Parser {
        text: text.as_bytes(),
        at: 0,
    };
    let value = parser.sum()?;
    parser.skip_space();
    (parser.at == parser.text.len()).then_some(value)
}

struct Parser<'t> {
    text: &'t [u8],
    at: usize,
}

impl Parser<'_> {
    fn skip_space(&mut self) {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    /// The operator at the cursor, if it is one of `operators`, consumed.
    fn operator(&mut self, operators: &[&'static str]) -> Option<&'static str> {
        self.skip_space();
        let rest = &self.text[self.at..];
        let found = operators
            .iter()
            .find(|operator| rest.starts_with(operator.as_bytes()))?;
        self.at += found.len();
        Some(found)
    }

    fn sum(&mut self) -> Option<i64> {
        let mut value = self.bitwise()?;
        while let Some(operator) = self.operator(&["+", "-"]) {
            let right = self.bitwise()?;
            value = match operator {
                "+" => value.wrapping_add(right),
                _ => value.wrapping_sub(right),
            };
        }
        Some(value)
    }

    fn bitwise(&mut self) -> Option<i64> {
        let mut value = self.product()?;
        // `||` and `&&` are logical operators, which constants here never use.
        while !self.at_logical()
            && let Some(operator) = self.operator(&["|", "^", "&", "!"])
        {
            let right = self.product()?;
            value = match operator {
                "|" => value | right,
                "^" => value ^ right,
                "&" => value & right,
                _ => value | !right,
            };
        }
        Some(value)
    }

    fn at_logical(&mut self) -> bool {
        self.skip_space();
        let rest = &self.text[self.at..];
        rest.starts_with(b"||") || rest.starts_with(b"&&") || rest.starts_with(b"!=")
    }

    fn product(&mut self) -> Option<i64> {
        let mut value = self.unary()?;
        while let Some(operator) = self.operator(&["*", "/", "%", "<<", ">>"]) {
            let right = self.unary()?;
            value = match operator {
                "*" => value.wrapping_mul(right),
                "/" => value.checked_div(right)?,
                "%" => value.checked_rem(right)?,
                "<<" => value.checked_shl(u32::try_from(right).ok()?)?,
                _ => value.checked_shr(u32::try_from(right).ok()?)?,
            };
        }
        Some(value)
    }

    fn unary(&mut self) -> Option<i64> {
        match self.operator(&["-", "+", "~", "("]) {
            Some("-") => Some(self.unary()?.wrapping_neg()),
            Some("+") => self.unary(),
            Some("~") => Some(!self.unary()?),
            Some(_) => {
                let value = self.sum()?;
                self.operator(&[")"])?;
                Some(value)
            }
            None => self.literal(),
        }
    }

    fn literal(&mut self) -> Option<i64> {
        self.skip_space();
        let start = self.at;
        while self
            .text
            .get(self.at)
            .is_some_and(|b| b.is_ascii_alphanumeric())
        {
            self.at += 1;
        }
        let word = std::str::from_utf8(&self.text[start..self.at]).ok()?;
        // A number starts with a digit; a word that does not is a symbol.
        if !word.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        integer(word)
    }
}

#[cfg(test)]
mod tests {
    use super::constant;

    #[test]
    fn constant_expressions_are_evaluated() {
        assert_eq!(constant("288+0+32"), Some(320));
        assert_eq!(constant("-128+32"), Some(-96));
        assert_eq!(constant("~15"), Some(-16));
        assert_eq!(constant("3+2"), Some(5));
        assert_eq!(constant("(1<<3)|1"), Some(9));
        assert_eq!(constant("16*4 - 8"), Some(56));
        assert_eq!(constant("2+3*4"), Some(14));
        assert_eq!(constant("1|2+4"), Some(7));
        assert_eq!(constant("0x10 >> 2"), Some(4));
        assert_eq!(constant("-(4+4)"), Some(-8));
        assert_eq!(constant("0 ! 0"), Some(-1));
        assert_eq!(constant("42"), Some(42));
    }

    #[test]
    fn what_is_not_a_constant_is_left_alone() {
        assert_eq!(constant("foo+8"), None);
        assert_eq!(constant(".Lend-.Lstart"), None);
        assert_eq!(constant("8/0"), None);
        assert_eq!(constant("1<<64"), None);
        assert_eq!(constant("(1+2"), None);
        assert_eq!(constant("1 && 2"), None);
        assert_eq!(constant(""), None);
    }
}
