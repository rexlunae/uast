use std::ops::Range;

/// One line of a text protocol: where its text is, and where the line, its
/// end-of-line bytes included, ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    /// The line's text, without its end of line.
    pub(crate) text: Range<usize>,
    /// Where the next line begins.
    pub(crate) next: usize,
}

impl Line {
    /// The line starting at `at`, ended by CRLF or a bare LF (which the
    /// standards forbid and implementations accept); `None` when no end of
    /// line follows, as in a segment cut mid-line.
    pub(crate) fn at(bytes: &[u8], at: usize) -> Option<Self> {
        let offset = bytes.get(at..)?.iter().position(|&byte| byte == b'\n')?;
        let newline = at + offset;
        let end = if newline > at && bytes[newline - 1] == b'\r' {
            newline - 1
        } else {
            newline
        };
        Some(Self {
            text: at..end,
            next: newline + 1,
        })
    }

    /// The whole line, end of line included.
    pub(crate) fn whole(&self) -> Range<usize> {
        self.text.start..self.next
    }

    /// Whether the line has no text.
    pub(crate) fn is_blank(&self) -> bool {
        self.text.is_empty()
    }
}
