//! Reading a unit expression in either notation.

use super::{Prefix, UnitAtom, UnitError, UnitNotation, UnitTerm};

/// A recursive-descent reader over one unit expression. The grammar is:
///
/// ```text
/// expression := ["/"] component (operator component)*
/// component  := "(" expression ")" [exponent] | number [exponent]
///             | symbol [exponent] [annotation] | annotation
/// ```
///
/// Division applies to the single component after it, so `a/b/c` is
/// `a·b⁻¹·c⁻¹` as UCUM defines; in print notation a multiplication straight
/// after a divided component is refused as ambiguous.
pub(crate) struct UnitParser<'a> {
    text: &'a str,
    position: usize,
    notation: UnitNotation,
}

/// Characters that end a symbol in either notation.
fn is_structural(character: char) -> bool {
    matches!(character, '.' | '/' | '(' | ')' | '{' | '}' | '^' | '*')
        || is_print_operator(character)
        || character.is_whitespace()
}

fn is_print_operator(character: char) -> bool {
    matches!(character, '·' | '⋅' | '×' | '∙')
}

fn superscript_digit(character: char) -> Option<u32> {
    Some(match character {
        '⁰' => 0,
        '¹' => 1,
        '²' => 2,
        '³' => 3,
        '⁴' => 4,
        '⁵' => 5,
        '⁶' => 6,
        '⁷' => 7,
        '⁸' => 8,
        '⁹' => 9,
        _ => return None,
    })
}

impl<'a> UnitParser<'a> {
    pub(crate) fn new(text: &'a str, notation: UnitNotation) -> Self {
        Self {
            text,
            position: 0,
            notation,
        }
    }

    fn error(&self, message: impl std::fmt::Display) -> UnitError {
        UnitError::new(format!(
            "{:?} at byte {}: {message}",
            self.text, self.position
        ))
    }

    fn peek(&self) -> Option<char> {
        self.text[self.position..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += character.len_utf8();
        Some(character)
    }

    fn skip_spaces(&mut self) -> bool {
        let start = self.position;
        if self.notation == UnitNotation::Print {
            while self.peek().is_some_and(char::is_whitespace) {
                self.bump();
            }
        }
        self.position > start
    }

    /// Reads the whole text as one unit.
    pub(crate) fn parse(mut self) -> Result<Vec<UnitTerm>, UnitError> {
        self.skip_spaces();
        if self.text.trim().is_empty() {
            return Err(self.error("a unit cannot be empty; write 1 for a pure number"));
        }
        let terms = self.expression()?;
        self.skip_spaces();
        if self.position != self.text.len() {
            return Err(self.error("unexpected text"));
        }
        Ok(terms)
    }

    fn expression(&mut self) -> Result<Vec<UnitTerm>, UnitError> {
        let mut terms = Vec::new();
        let mut divide = false;
        if self.peek() == Some('/') {
            self.bump();
            self.skip_spaces();
            divide = true;
        }
        let mut divided_last = divide;
        Self::append(&mut terms, self.component()?, divide)?;
        loop {
            let spaced = self.skip_spaces();
            let Some(next) = self.peek() else { break };
            let operator = match (self.notation, next) {
                (_, '/') => Some(true),
                (UnitNotation::Ucum, '.') => Some(false),
                (UnitNotation::Print, '.' | '*') => Some(false),
                (UnitNotation::Print, character) if is_print_operator(character) => Some(false),
                _ => None,
            };
            let divide = match operator {
                Some(divide) => {
                    self.bump();
                    self.skip_spaces();
                    divide
                }
                // A space between two components multiplies in print notation.
                None if spaced && next != ')' => false,
                None => break,
            };
            if self.notation == UnitNotation::Print && divided_last && !divide {
                return Err(self.error(
                    "a product after `/` is ambiguous; parenthesize the denominator, as in J/(kg·K)",
                ));
            }
            divided_last = divide;
            Self::append(&mut terms, self.component()?, divide)?;
        }
        Ok(terms)
    }

    fn append(
        terms: &mut Vec<UnitTerm>,
        component: Vec<UnitTerm>,
        divide: bool,
    ) -> Result<(), UnitError> {
        for term in component {
            let exponent = term.exponent();
            let exponent = if divide && !matches!(term, UnitTerm::Annotation(_)) {
                exponent
                    .checked_neg()
                    .ok_or_else(|| UnitError::new("exponent out of range"))?
            } else {
                exponent
            };
            terms.push(term.with_exponent(exponent));
        }
        Ok(())
    }

    fn component(&mut self) -> Result<Vec<UnitTerm>, UnitError> {
        match self.peek() {
            Some('(') => {
                self.bump();
                self.skip_spaces();
                let inner = self.expression()?;
                self.skip_spaces();
                if self.bump() != Some(')') {
                    return Err(self.error("expected `)`"));
                }
                let power = self.exponent()?.unwrap_or(1);
                inner
                    .into_iter()
                    .map(|term| {
                        let exponent = term.exponent();
                        match term {
                            UnitTerm::Annotation(_) => Ok(term),
                            _ => exponent
                                .checked_mul(power)
                                .map(|exponent| term.with_exponent(exponent))
                                .ok_or_else(|| self.error("exponent out of range")),
                        }
                    })
                    .collect()
            }
            Some('{') => Ok(vec![self.annotation()?]),
            Some(character) if character.is_ascii_digit() => self.number(),
            Some(_) => self.symbol(),
            None => Err(self.error("expected a unit")),
        }
    }

    fn annotation(&mut self) -> Result<UnitTerm, UnitError> {
        self.bump();
        let start = self.position;
        while let Some(character) = self.bump() {
            if character == '}' {
                let text = &self.text[start..self.position - 1];
                return Ok(UnitTerm::Annotation(text.to_string()));
            }
            if character == '{' {
                break;
            }
        }
        Err(self.error("unterminated annotation"))
    }

    fn digits(&mut self) -> Option<u64> {
        let start = self.position;
        while self
            .peek()
            .is_some_and(|character| character.is_ascii_digit())
        {
            self.bump();
        }
        self.text[start..self.position].parse().ok()
    }

    fn number(&mut self) -> Result<Vec<UnitTerm>, UnitError> {
        let value = self
            .digits()
            .ok_or_else(|| self.error("number too large"))?;
        // UCUM's `10*3` and `10^3`, and print's `10^3` or `10³`, are powers of ten.
        // `10*` is a power of ten only when an integer follows; otherwise the
        // `*` is print notation's multiplication.
        let after = &self.text[self.position..];
        let power_of_ten = value == 10
            && (after.starts_with('*') || after.starts_with('^'))
            && after[1..]
                .trim_start_matches(['+', '-'])
                .starts_with(|character: char| character.is_ascii_digit());
        let exponent = if power_of_ten {
            self.bump();
            Some(self.signed_integer()?)
        } else {
            self.exponent()?
        };
        let exponent = exponent.unwrap_or(1);
        if value == 0 {
            return Err(self.error("a unit cannot be scaled by zero"));
        }
        let mut terms = Vec::new();
        if value != 1 {
            terms.push(UnitTerm::Number { value, exponent });
        }
        if self.peek() == Some('{') {
            terms.push(self.annotation()?);
        }
        Ok(terms)
    }

    fn signed_integer(&mut self) -> Result<i8, UnitError> {
        let negative = match self.peek() {
            Some('-' | '−') => {
                self.bump();
                true
            }
            Some('+') => {
                self.bump();
                false
            }
            _ => false,
        };
        let digits = self
            .digits()
            .ok_or_else(|| self.error("expected an exponent"))?;
        let value = i8::try_from(digits).map_err(|_| self.error("exponent out of range"))?;
        Ok(if negative { -value } else { value })
    }

    /// An exponent after a symbol, number or group: `^n`, `**n`, superscript
    /// digits, or (directly) a signed integer.
    fn exponent(&mut self) -> Result<Option<i8>, UnitError> {
        // UCUM writes a power only as a signed integer straight after a code.
        if self.notation == UnitNotation::Ucum {
            let signed = matches!(self.peek(), Some('-' | '+'))
                && self.text[self.position..]
                    .chars()
                    .nth(1)
                    .is_some_and(|character| character.is_ascii_digit());
            return if signed
                || self
                    .peek()
                    .is_some_and(|character| character.is_ascii_digit())
            {
                self.signed_integer().map(Some)
            } else {
                Ok(None)
            };
        }
        match self.peek() {
            Some('^') => {
                self.bump();
                Ok(Some(self.signed_integer()?))
            }
            Some('*')
                if self.notation == UnitNotation::Print
                    && self.text[self.position..].starts_with("**") =>
            {
                self.position += 2;
                Ok(Some(self.signed_integer()?))
            }
            Some('⁻' | '⁺' | '⁰'..='⁹' | '¹' | '²' | '³') => {
                let negative = match self.peek() {
                    Some('⁻') => {
                        self.bump();
                        true
                    }
                    Some('⁺') => {
                        self.bump();
                        false
                    }
                    _ => false,
                };
                let mut value: i32 = 0;
                let mut any = false;
                while let Some(digit) = self.peek().and_then(superscript_digit) {
                    self.bump();
                    any = true;
                    value = value * 10 + digit as i32;
                    if value > 128 {
                        return Err(self.error("exponent out of range"));
                    }
                }
                if !any {
                    return Err(self.error("expected a superscript exponent"));
                }
                let value = if negative { -value } else { value };
                i8::try_from(value)
                    .map(Some)
                    .map_err(|_| self.error("exponent out of range"))
            }
            Some('0'..='9') => Ok(Some(self.signed_integer()?)),
            Some('-' | '+' | '−')
                if self.text[self.position..]
                    .chars()
                    .nth(1)
                    .is_some_and(|character| character.is_ascii_digit()) =>
            {
                Ok(Some(self.signed_integer()?))
            }
            _ => Ok(None),
        }
    }

    fn symbol(&mut self) -> Result<Vec<UnitTerm>, UnitError> {
        let start = self.position;
        let mut depth = 0usize;
        while let Some(character) = self.peek() {
            if character == '[' {
                depth += 1;
            } else if character == ']' {
                depth = depth.saturating_sub(1);
            } else if depth == 0 {
                let exponent_start = character.is_ascii_digit()
                    || superscript_digit(character).is_some()
                    || matches!(character, '⁻' | '⁺')
                    || (matches!(character, '-' | '+' | '−')
                        && self.text[self.position..]
                            .chars()
                            .nth(1)
                            .is_some_and(|next| next.is_ascii_digit()));
                if exponent_start || is_structural(character) {
                    break;
                }
            }
            self.bump();
        }
        let symbol = &self.text[start..self.position];
        if symbol.is_empty() {
            return Err(self.error("expected a unit symbol"));
        }
        let (prefix, atom) = self.resolve(symbol)?;
        let exponent = self.exponent()?.unwrap_or(1);
        let mut terms = vec![UnitTerm::Atom {
            prefix,
            atom,
            exponent,
        }];
        if self.peek() == Some('{') {
            terms.push(self.annotation()?);
        }
        Ok(terms)
    }

    /// Splits a symbol into an optional prefix and a catalog atom. A whole
    /// symbol that names an atom wins (`cd` is the candela, not a centi-day;
    /// `Pa` the pascal, not a peta-year), and only metric atoms take prefixes.
    fn resolve(&self, symbol: &str) -> Result<(Option<Prefix>, UnitAtom), UnitError> {
        let lookup = |text: &str| match self.notation {
            UnitNotation::Ucum => UnitAtom::from_ucum(text),
            UnitNotation::Print => UnitAtom::from_symbol(text),
        };
        if let Some(atom) = lookup(symbol) {
            return Ok((None, atom));
        }
        let mut candidates: Vec<(Prefix, &str)> = Vec::new();
        for prefix in Prefix::ALL {
            let spellings: &[&str] = match self.notation {
                UnitNotation::Ucum => &[prefix.ucum()],
                UnitNotation::Print if prefix == Prefix::Micro => &["µ", "μ", "u"],
                UnitNotation::Print => &[prefix.symbol()],
            };
            for spelling in spellings {
                if let Some(rest) = symbol.strip_prefix(spelling) {
                    candidates.push((prefix, rest));
                }
            }
        }
        // Prefer the longest prefix (`da` over `d`) that leaves a metric atom.
        candidates.sort_by_key(|(_, rest)| rest.len());
        for (prefix, rest) in candidates {
            if let Some(atom) = lookup(rest).filter(|atom| atom.is_metric()) {
                return Ok((Some(prefix), atom));
            }
        }
        Err(self.error(format_args!("{symbol:?} is not a known unit")))
    }
}
