//! Where a token was written: what `__builtin_FILE()`, `__builtin_LINE()`
//! and `__builtin_COLUMN()` give at the place they are read for.

use std::rc::Rc;

use super::Sema;

impl Sema {
    /// The path of the file the token at `at` was written in, as the
    /// preprocessor found it, and its line and column there, from 1: for
    /// a token a macro made, where the macro was used.
    pub(crate) fn source_position(&self, at: usize) -> Option<(Rc<str>, usize, usize)> {
        let token = self.tokens.get(at)?;
        let file = self.files.get(token.file.0 as usize)?;
        let (line, column) = file.position(token.at as usize);
        Some((file.path.clone(), line, column))
    }
}
