//! The terms of a row being parsed.

use super::Term;

/// The terms of a row, last first, so the next one is popped from the end.
pub(super) struct TermParser {
    pub(super) terms: Vec<Term>,
    /// Inside a function's argument written without brackets (`sin 2x`), where
    /// another function name starts a new factor (`sin x cos x`).
    pub(super) in_argument: bool,
}
