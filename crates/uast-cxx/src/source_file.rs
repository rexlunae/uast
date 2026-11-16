//! A file a unit's tokens were read from.

use std::rc::Rc;

/// A file a unit's tokens were read from: its path as the preprocessor
/// found it, which `__FILE__` names, its text, whose lines a token's
/// offset is counted in, and the `#line` directives and line markers in
/// it, which renumber and rename the lines after them.
#[derive(Debug, Clone)]
pub struct SourceFile {
    pub path: Rc<str>,
    pub bytes: Rc<[u8]>,
    /// The file's `#line` directives and line markers, in the order read
    /// (the marks' `file` is this file's).
    pub line_marks: Rc<[uast_preprocessor::LineMark]>,
}

impl SourceFile {
    /// The line and column, from 1, of the byte at `offset`.
    pub fn position(&self, offset: usize) -> (usize, usize) {
        let before = &self.bytes[..offset.min(self.bytes.len())];
        let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
        let column = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(before.len(), |n| before.len() - n - 1)
            + 1;
        (line, column)
    }

    /// The name, line and column, from 1, the byte at `offset` has as the
    /// `#line` directives before it give them: its presumed position
    /// ([cpp.line]). The column is the physical one.
    pub fn presumed(&self, offset: usize) -> (Rc<str>, usize, usize) {
        let (line, column) = self.position(offset);
        let Some(first) = self.line_marks.first() else {
            return (self.path.clone(), line, column);
        };
        let (line, name) =
            uast_preprocessor::LineMark::presumed(&self.line_marks, first.file, line as u32);
        (
            name.unwrap_or_else(|| self.path.clone()),
            line as usize,
            column,
        )
    }
}
