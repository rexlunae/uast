//! The cursor a JSON document is read with.

use uast_core::{AttributeValue, NodeId, NodeType, Span, TreeBuilder};

use crate::JsonError;

/// How deep containers may nest before the reader gives up.
///
/// The limit bounds the call stack, not the language: a checkpoint's
/// `config.json` nests five levels, and a document that nests hundreds is one
/// this reader refuses rather than overflows on.
const DEPTH_LIMIT: usize = 128;

/// A cursor over the source and the tree it is building.
pub(crate) struct Reader<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) offset: usize,
    pub(crate) builder: TreeBuilder,
}

impl Reader<'_> {
    pub(crate) fn peek(&self) -> Option<u8> {
        self.bytes.get(self.offset).copied()
    }

    pub(crate) fn skip_whitespace(&mut self) {
        while let Some(byte) = self.peek() {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.offset += 1;
            } else {
                break;
            }
        }
    }

    /// The span of the bytes consumed since `start`.
    pub(crate) fn span_from(&self, start: usize) -> Span {
        Span::new(start as u64, self.offset as u64).unwrap_or(Span::EMPTY)
    }

    /// One value, at the byte the cursor stands on.
    pub(crate) fn value(&mut self, depth: usize) -> Result<NodeId, JsonError> {
        match self.peek() {
            None => Err(JsonError::UnexpectedEnd),
            Some(b'{') => self.object(depth + 1),
            Some(b'[') => self.array(depth + 1),
            Some(b'"') => self.string(),
            Some(b't') | Some(b'f') => self.boolean(),
            Some(b'n') => self.null(),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(byte) => Err(JsonError::UnexpectedByte {
                offset: self.offset,
                byte,
            }),
        }
    }

    pub(crate) fn object(&mut self, depth: usize) -> Result<NodeId, JsonError> {
        self.guard(depth)?;
        let start = self.offset;
        self.offset += 1; // '{'

        let mut members = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.offset += 1;
            return self.pushed(NodeType::OBJECT, start, Vec::new());
        }

        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(self.unexpected());
            }
            let key_start = self.offset;
            let key = self.string()?;
            self.skip_whitespace();
            if self.peek() != Some(b':') {
                return Err(self.unexpected());
            }
            self.offset += 1; // ':'
            self.skip_whitespace();
            let value = self.value(depth)?;
            // A member spans its key through its value, so its text is the
            // member as it was written.
            members.push(self.builder.push(
                NodeType::MEMBER,
                self.span_from(key_start),
                Vec::new(),
                &[key, value],
            )?);

            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.offset += 1;
                    self.skip_whitespace();
                    if self.peek() == Some(b'}') {
                        return Err(JsonError::TrailingComma {
                            offset: self.offset,
                        });
                    }
                }
                Some(b'}') => {
                    self.offset += 1;
                    break;
                }
                None => return Err(JsonError::UnexpectedEnd),
                Some(_) => return Err(self.unexpected()),
            }
        }

        self.pushed(NodeType::OBJECT, start, members)
    }

    pub(crate) fn array(&mut self, depth: usize) -> Result<NodeId, JsonError> {
        self.guard(depth)?;
        let start = self.offset;
        self.offset += 1; // '['

        let mut elements = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.offset += 1;
            return self.pushed(NodeType::ARRAY, start, Vec::new());
        }

        loop {
            self.skip_whitespace();
            elements.push(self.value(depth)?);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.offset += 1;
                    self.skip_whitespace();
                    if self.peek() == Some(b']') {
                        return Err(JsonError::TrailingComma {
                            offset: self.offset,
                        });
                    }
                }
                Some(b']') => {
                    self.offset += 1;
                    break;
                }
                None => return Err(JsonError::UnexpectedEnd),
                Some(_) => return Err(self.unexpected()),
            }
        }

        self.pushed(NodeType::ARRAY, start, elements)
    }

    fn guard(&self, depth: usize) -> Result<(), JsonError> {
        if depth > DEPTH_LIMIT {
            return Err(JsonError::DepthLimit { depth: DEPTH_LIMIT });
        }
        Ok(())
    }

    /// The error for a byte that does not belong where the cursor stands.
    fn unexpected(&self) -> JsonError {
        match self.peek() {
            Some(byte) => JsonError::UnexpectedByte {
                offset: self.offset,
                byte,
            },
            None => JsonError::UnexpectedEnd,
        }
    }

    /// A leaf that starts at `start` and ends where the cursor now stands.
    pub(crate) fn pushed(
        &mut self,
        node_type: NodeType,
        start: usize,
        children: Vec<NodeId>,
    ) -> Result<NodeId, JsonError> {
        Ok(self
            .builder
            .push(node_type, self.span_from(start), Vec::new(), &children)?)
    }

    /// A string literal, including its quotes in the span.
    ///
    /// The escape sequences are checked against the grammar but not decoded:
    /// the bytes are all in the source, so the text of the leaf is the literal
    /// and a caller that wants the value decodes it from the span.
    pub(crate) fn string(&mut self) -> Result<NodeId, JsonError> {
        let start = self.offset;
        self.offset += 1; // the opening quote

        loop {
            let byte = match self.peek() {
                None => return Err(JsonError::UnexpectedEnd),
                Some(byte) => byte,
            };

            match byte {
                b'"' => {
                    self.offset += 1;
                    return self.pushed(NodeType::STRING, start, Vec::new());
                }
                b'\\' => {
                    let escape = self.offset;
                    self.offset += 1;
                    match self.peek() {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {
                            self.offset += 1;
                        }
                        Some(b'u') => {
                            self.offset += 1;
                            for _ in 0..4 {
                                match self.peek() {
                                    Some(digit) if digit.is_ascii_hexdigit() => self.offset += 1,
                                    _ => return Err(JsonError::InvalidEscape { offset: escape }),
                                }
                            }
                        }
                        _ => return Err(JsonError::InvalidEscape { offset: escape }),
                    }
                }
                byte if byte < 0x20 => {
                    return Err(JsonError::ControlInString {
                        offset: self.offset,
                    });
                }
                _ => self.offset += 1,
            }
        }
    }

    /// A number literal: `-`, an integer part, a fraction and an exponent, in
    /// that order and no other.
    pub(crate) fn number(&mut self) -> Result<NodeId, JsonError> {
        let start = self.offset;

        if self.peek() == Some(b'-') {
            self.offset += 1;
        }

        match self.peek() {
            Some(b'0') => self.offset += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.offset += 1;
                }
            }
            _ => return Err(JsonError::InvalidNumber { offset: start }),
        }

        if self.peek() == Some(b'.') {
            self.offset += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::InvalidNumber { offset: start });
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.offset += 1;
            }
        }

        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.offset += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.offset += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::InvalidNumber { offset: start });
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.offset += 1;
            }
        }

        self.pushed(NodeType::NUMBER, start, Vec::new())
    }

    /// `true` or `false`. The boolean's value is an attribute, because it is one
    /// of the few leaves whose meaning is not in its spelling alone: `true` and
    /// `"true"` are different values with the same text.
    pub(crate) fn boolean(&mut self) -> Result<NodeId, JsonError> {
        let start = self.offset;
        let value = if self.consume(b"true") {
            true
        } else if self.consume(b"false") {
            false
        } else {
            return Err(self.unexpected());
        };

        Ok(self.builder.push_leaf(
            NodeType::BOOLEAN,
            self.span_from(start),
            vec![("value".to_string(), AttributeValue::Flag(value))],
        )?)
    }

    /// `null`.
    pub(crate) fn null(&mut self) -> Result<NodeId, JsonError> {
        let start = self.offset;
        if !self.consume(b"null") {
            return Err(self.unexpected());
        }
        self.pushed(NodeType::NULL, start, Vec::new())
    }

    /// Consumes `word` when the cursor stands on it.
    pub(crate) fn consume(&mut self, word: &[u8]) -> bool {
        if self.bytes[self.offset..].starts_with(word) {
            self.offset += word.len();
            true
        } else {
            false
        }
    }
}
