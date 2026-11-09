//! Splits a text mesh into lines of lexemes.

use crate::lexeme::Lexeme;
use crate::lexeme_kind::LexemeKind;

/// A cursor that reads a text mesh one line at a time.
///
/// Every byte goes into exactly one lexeme, so the lexemes of every line, in
/// order, are the source.
pub(crate) struct LineLexer<'a> {
    source: &'a [u8],
    offset: usize,
    /// The byte that starts a comment, `#` for OBJ and OFF.
    comment: Option<u8>,
    /// Whether `\` before a line end continues the line, as in OBJ.
    continuation: bool,
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\x0C' | b'\x0B')
}

impl<'a> LineLexer<'a> {
    pub(crate) fn new(source: &'a [u8], offset: usize) -> Self {
        Self {
            source,
            offset,
            comment: None,
            continuation: false,
        }
    }

    pub(crate) fn with_comments(mut self, marker: u8) -> Self {
        self.comment = Some(marker);
        self
    }

    pub(crate) fn with_continuation(mut self) -> Self {
        self.continuation = true;
        self
    }

    /// Where the next line starts.
    pub(crate) fn offset(&self) -> usize {
        self.offset
    }

    /// The length of the line end at `at`, if one is there.
    fn newline_at(&self, at: usize) -> usize {
        match self.source.get(at) {
            Some(b'\n') => 1,
            Some(b'\r') if self.source.get(at + 1) == Some(&b'\n') => 2,
            Some(b'\r') => 1,
            _ => 0,
        }
    }

    /// The next lexeme, or `None` at the end of the source.
    pub(crate) fn lexeme(&mut self) -> Option<Lexeme> {
        let start = self.offset;
        let first = *self.source.get(start)?;
        let newline = self.newline_at(start);
        let kind = if newline > 0 {
            self.offset += newline;
            LexemeKind::Newline
        } else if is_space(first) || (self.continuation && self.is_continuation(start)) {
            while let Some(&byte) = self.source.get(self.offset) {
                if is_space(byte) {
                    self.offset += 1;
                } else if self.continuation && self.is_continuation(self.offset) {
                    self.offset += 1;
                    self.offset += self.newline_at(self.offset);
                } else {
                    break;
                }
            }
            LexemeKind::Space
        } else if Some(first) == self.comment {
            while self.offset < self.source.len() && self.newline_at(self.offset) == 0 {
                self.offset += 1;
            }
            LexemeKind::Comment
        } else {
            while let Some(&byte) = self.source.get(self.offset) {
                if is_space(byte)
                    || self.newline_at(self.offset) > 0
                    || Some(byte) == self.comment
                    || (self.continuation && self.is_continuation(self.offset))
                {
                    break;
                }
                self.offset += 1;
            }
            LexemeKind::Word
        };
        Some(Lexeme {
            kind,
            start,
            end: self.offset,
        })
    }

    /// Whether `at` holds a `\` directly before a line end.
    fn is_continuation(&self, at: usize) -> bool {
        self.source.get(at) == Some(&b'\\') && self.newline_at(at + 1) > 0
    }

    /// The next line's lexemes, through its line end, or `None` at the end of
    /// the source.
    pub(crate) fn line(&mut self) -> Option<Vec<Lexeme>> {
        let mut line = Vec::new();
        while let Some(lexeme) = self.lexeme() {
            line.push(lexeme);
            if lexeme.kind == LexemeKind::Newline {
                break;
            }
        }
        (!line.is_empty()).then_some(line)
    }
}
