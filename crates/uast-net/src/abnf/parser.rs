use super::AbnfError;
use super::combinator::Combinator;
use super::element::Element;
use super::numeric::Numeric;
use super::rule::Rule;
use std::ops::Range;

/// How deep groups and options may nest before the reader gives up: the
/// limit bounds the call stack, not the language.
const DEPTH_LIMIT: usize = 64;

/// A cursor over a rule list, collecting its rules and comments.
///
/// Lines end in CRLF as RFC 5234 says, or in a bare LF as rule lists
/// copied out of RFCs usually do.
pub(super) struct Parser<'a> {
    bytes: &'a [u8],
    offset: usize,
    pub(super) comments: Vec<Range<usize>>,
}

impl<'a> Parser<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        Self {
            bytes: source.as_bytes(),
            offset: 0,
            comments: Vec::new(),
        }
    }

    /// Every rule, in order. A rule list holds at least one rule or
    /// ended line.
    pub(super) fn rules(&mut self) -> Result<Vec<Rule>, AbnfError> {
        let mut rules = Vec::new();
        let mut lines = 0;
        while self.offset < self.bytes.len() {
            // Blank lines and comment lines between rules.
            while matches!(self.peek(), Some(b' ' | b'\t')) {
                self.offset += 1;
            }
            match self.peek() {
                None => break,
                Some(b';' | b'\r' | b'\n') => {
                    self.newline()?;
                    lines += 1;
                }
                Some(byte) if byte.is_ascii_alphabetic() => {
                    let mut rule = self.rule()?;
                    if self.offset < self.bytes.len() {
                        let seen = self.comments.len();
                        self.newline()?;
                        // A comment ending the rule's last line is the rule's.
                        if let Some(comment) = self.comments.get(seen) {
                            rule.span.end = comment.end;
                        }
                    }
                    rules.push(rule);
                }
                Some(_) => return Err(self.unexpected()),
            }
        }
        if rules.is_empty() && lines == 0 {
            return Err(AbnfError::Empty);
        }
        Ok(rules)
    }

    fn rule(&mut self) -> Result<Rule, AbnfError> {
        let start = self.offset;
        while matches!(self.peek(), Some(byte) if byte.is_ascii_alphanumeric() || byte == b'-') {
            self.offset += 1;
        }
        let name_span = start..self.offset;
        let name = self.text(name_span.clone());
        self.whitespace();
        if self.peek() != Some(b'=') {
            return Err(self.unexpected());
        }
        self.offset += 1;
        let incremental = self.peek() == Some(b'/');
        if incremental {
            self.offset += 1;
        }
        self.whitespace();
        let elements = self.alternation(0)?;
        self.whitespace();
        // Comments on the lines that continue the rule are the rule's.
        let end = self
            .comments
            .last()
            .map(|comment| comment.end)
            .filter(|&end| end > elements.span().end)
            .unwrap_or(elements.span().end);
        let span = start..end;
        Ok(Rule {
            name,
            name_span,
            incremental,
            elements,
            span,
        })
    }

    /// `concatenation *(*c-wsp "/" *c-wsp concatenation)`.
    fn alternation(&mut self, depth: usize) -> Result<Element, AbnfError> {
        if depth > DEPTH_LIMIT {
            return Err(self.unexpected());
        }
        let mut parts = vec![self.concatenation(depth)?];
        loop {
            let mark = self.mark();
            self.whitespace();
            if self.peek() != Some(b'/') {
                self.reset(mark);
                break;
            }
            self.offset += 1;
            self.whitespace();
            parts.push(self.concatenation(depth)?);
        }
        Ok(combined(Combinator::Alternation, parts))
    }

    /// `repetition *(1*c-wsp repetition)`.
    fn concatenation(&mut self, depth: usize) -> Result<Element, AbnfError> {
        let mut parts = vec![self.repetition(depth)?];
        loop {
            let mark = self.mark();
            if !self.whitespace() || !self.peek().is_some_and(starts_element) {
                self.reset(mark);
                break;
            }
            parts.push(self.repetition(depth)?);
        }
        Ok(combined(Combinator::Concatenation, parts))
    }

    /// `[repeat] element`, where `repeat` is `n` or `[min]*[max]`.
    fn repetition(&mut self, depth: usize) -> Result<Element, AbnfError> {
        let start = self.offset;
        let min = self.decimal()?;
        let (min, max) = if self.peek() == Some(b'*') {
            self.offset += 1;
            (min.unwrap_or(0), self.decimal()?)
        } else if let Some(count) = min {
            (count, Some(count))
        } else {
            return self.element(depth);
        };
        if max.is_some_and(|max| max < min) {
            return Err(AbnfError::InvalidRepeat { offset: start });
        }
        let inner = self.element(depth)?;
        let span = start..inner.span().end;
        Ok(Element::Repetition {
            min,
            max,
            inner: Box::new(inner),
            span,
        })
    }

    fn element(&mut self, depth: usize) -> Result<Element, AbnfError> {
        let start = self.offset;
        match self.peek() {
            Some(byte) if byte.is_ascii_alphabetic() => {
                while matches!(self.peek(), Some(byte) if byte.is_ascii_alphanumeric() || byte == b'-')
                {
                    self.offset += 1;
                }
                let span = start..self.offset;
                Ok(Element::Reference {
                    name: self.text(span.clone()),
                    span,
                })
            }
            Some(open @ (b'(' | b'[')) => {
                self.offset += 1;
                self.whitespace();
                let inner = self.alternation(depth + 1)?;
                self.whitespace();
                let close = if open == b'(' { b')' } else { b']' };
                if self.peek() != Some(close) {
                    return Err(self.unexpected());
                }
                self.offset += 1;
                let span = start..self.offset;
                Ok(if open == b'(' {
                    Element::Group {
                        inner: Box::new(inner),
                        span,
                    }
                } else {
                    Element::Repetition {
                        min: 0,
                        max: Some(1),
                        inner: Box::new(inner),
                        span,
                    }
                })
            }
            Some(b'"') => self.quoted(start, false),
            Some(b'%') => {
                self.offset += 1;
                match self.peek().map(|byte| byte.to_ascii_lowercase()) {
                    Some(b's') if self.bytes.get(self.offset + 1) == Some(&b'"') => {
                        self.offset += 1;
                        self.quoted(start, true)
                    }
                    Some(b'i') if self.bytes.get(self.offset + 1) == Some(&b'"') => {
                        self.offset += 1;
                        self.quoted(start, false)
                    }
                    Some(b'b') => self.number(start, 2),
                    Some(b'd') => self.number(start, 10),
                    Some(b'x') => self.number(start, 16),
                    _ => Err(self.unexpected()),
                }
            }
            Some(b'<') => {
                self.offset += 1;
                while matches!(self.peek(), Some(0x20..=0x3D | 0x3F..=0x7E)) {
                    self.offset += 1;
                }
                if self.peek() != Some(b'>') {
                    return Err(self.unexpected());
                }
                self.offset += 1;
                Ok(Element::Prose {
                    span: start..self.offset,
                })
            }
            _ => Err(self.unexpected()),
        }
    }

    /// A string from the opening quote at the cursor.
    fn quoted(&mut self, start: usize, case_sensitive: bool) -> Result<Element, AbnfError> {
        self.offset += 1;
        while matches!(self.peek(), Some(0x20..=0x21 | 0x23..=0x7E)) {
            self.offset += 1;
        }
        if self.peek() != Some(b'"') {
            return Err(self.unexpected());
        }
        self.offset += 1;
        Ok(Element::Text {
            case_sensitive,
            span: start..self.offset,
        })
    }

    /// A numeric value from its radix letter at the cursor.
    fn number(&mut self, start: usize, radix: u32) -> Result<Element, AbnfError> {
        self.offset += 1;
        let (first, first_span) = self.digits(radix)?;
        let value = if self.peek() == Some(b'-') {
            self.offset += 1;
            let (last, _) = self.digits(radix)?;
            if last < first {
                return Err(AbnfError::InvalidNumber { offset: start });
            }
            Numeric::Range { first, last }
        } else {
            let mut values = vec![(first, first_span)];
            while self.peek() == Some(b'.') {
                self.offset += 1;
                values.push(self.digits(radix)?);
            }
            Numeric::Values(values)
        };
        Ok(Element::Number {
            radix,
            value,
            span: start..self.offset,
        })
    }

    /// One or more digits in `radix`, their value and span.
    fn digits(&mut self, radix: u32) -> Result<(u32, Range<usize>), AbnfError> {
        let start = self.offset;
        while self
            .peek()
            .is_some_and(|byte| char::from(byte).is_digit(radix))
        {
            self.offset += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.offset]).unwrap_or_default();
        let value = u32::from_str_radix(text, radix)
            .map_err(|_| AbnfError::InvalidNumber { offset: start })?;
        Ok((value, start..self.offset))
    }

    /// A decimal repeat count at the cursor, when there is one; digits
    /// that do not fit 32 bits are an invalid number, not an absent one.
    fn decimal(&mut self) -> Result<Option<u32>, AbnfError> {
        let start = self.offset;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.offset += 1;
        }
        if self.offset == start {
            return Ok(None);
        }
        let text = std::str::from_utf8(&self.bytes[start..self.offset]).unwrap_or_default();
        text.parse()
            .map(Some)
            .map_err(|_| AbnfError::InvalidNumber { offset: start })
    }

    /// `*c-wsp`: spaces, tabs, and line breaks or comments that a
    /// whitespace character continues. Whether it consumed anything.
    fn whitespace(&mut self) -> bool {
        let start = self.offset;
        loop {
            match self.peek() {
                Some(b' ' | b'\t') => self.offset += 1,
                Some(b';' | b'\r' | b'\n') => {
                    let mark = self.mark();
                    if self.newline().is_ok() && matches!(self.peek(), Some(b' ' | b'\t')) {
                        continue;
                    }
                    self.reset(mark);
                    break;
                }
                _ => break,
            }
        }
        self.offset > start
    }

    /// `c-nl`: a comment and its line break, or a line break. A comment
    /// on the last line may end the text instead.
    fn newline(&mut self) -> Result<(), AbnfError> {
        if self.peek() == Some(b';') {
            let start = self.offset;
            // `";" *(WSP / VCHAR)`.
            self.offset += 1;
            while let Some(byte) = self.peek().filter(|&byte| byte != b'\r' && byte != b'\n') {
                if !(byte == b' ' || byte == b'\t' || byte.is_ascii_graphic()) {
                    return Err(self.unexpected());
                }
                self.offset += 1;
            }
            self.comments.push(start..self.offset);
            if self.peek().is_none() {
                return Ok(());
            }
        }
        if self.peek() == Some(b'\r') {
            self.offset += 1;
        }
        if self.peek() != Some(b'\n') {
            return Err(self.unexpected());
        }
        self.offset += 1;
        Ok(())
    }

    /// Where the cursor stands and how many comments it has seen, to go
    /// back to when whitespace turns out not to separate what was hoped.
    fn mark(&self) -> (usize, usize) {
        (self.offset, self.comments.len())
    }

    fn reset(&mut self, (offset, comments): (usize, usize)) {
        self.offset = offset;
        self.comments.truncate(comments);
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.offset).copied()
    }

    fn text(&self, span: Range<usize>) -> String {
        String::from_utf8_lossy(&self.bytes[span]).into_owned()
    }

    fn unexpected(&self) -> AbnfError {
        match self.peek() {
            Some(byte) => AbnfError::UnexpectedByte {
                offset: self.offset,
                byte,
            },
            None => AbnfError::UnexpectedEnd,
        }
    }
}

/// Whether `byte` can begin a repetition.
fn starts_element(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'*' | b'(' | b'[' | b'"' | b'%' | b'<')
}

/// `parts` combined, or the one part alone.
fn combined(combinator: Combinator, mut parts: Vec<Element>) -> Element {
    if parts.len() == 1 {
        return parts.pop().expect("one part");
    }
    let span = parts[0].span().start..parts[parts.len() - 1].span().end;
    Element::Combined {
        combinator,
        parts,
        span,
    }
}
