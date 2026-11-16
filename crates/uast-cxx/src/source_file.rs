//! A file a unit's tokens were read from.

use std::rc::Rc;

/// A file a unit's tokens were read from: its path as the preprocessor
/// found it, which `__FILE__` names, and its text, whose lines a token's
/// offset is counted in.
#[derive(Debug, Clone)]
pub struct SourceFile {
    pub path: Rc<str>,
    pub bytes: Rc<[u8]>,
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
}
