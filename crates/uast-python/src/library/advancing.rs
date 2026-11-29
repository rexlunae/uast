//! How a pattern searches after an empty match, where Python (3.7 on)
//! takes the first way the pattern matches that is not empty there.

use crate::library::py_regex::Spans;
use crate::library::taking::Taking;
use fancy_regex::{Assertion, Expr, Regex};

/// The search after an empty match, made for one pattern.
pub(crate) enum Advancing {
    /// A pattern the engine runs without going back into it: the first
    /// way it takes something at the place, found on its own automaton.
    Taking(Box<Taking>),
    /// A pattern the engine backtracks through anyway: the pattern
    /// followed by `(?!\G)`. The engine's `\G` holds only where the search
    /// started, so a match that ends there started there and took nothing.
    Backtracking(Regex),
}

impl Advancing {
    /// The search for `pattern` (the engine's syntax, its flags first);
    /// `backtracking` makes the engine's regex for it followed by `(?!\G)`.
    pub(crate) fn new(
        pattern: &str,
        backtracking: impl FnOnce(&str) -> Result<Regex, String>,
    ) -> Result<Advancing, String> {
        let tree = Expr::parse_tree(pattern).map_err(|e| e.to_string())?;
        if !easy(&tree.expr) {
            return backtracking(&format!("{pattern}(?!\\G)")).map(Advancing::Backtracking);
        }
        // The pattern as the engine hands it to regex-automata.
        let mut cooked = String::new();
        tree.expr.to_str(&mut cooked, 0);
        Ok(Advancing::Taking(Box::new(Taking::new(&cooked)?)))
    }

    /// For a pattern run without going back into it, the first way it
    /// matches at byte `pos` of `haystack` that takes something there.
    pub(crate) fn taking_at(&self, haystack: &str, pos: usize) -> Result<Option<Spans>, String> {
        match self {
            Advancing::Taking(taking) => taking.at(haystack, pos),
            Advancing::Backtracking(_) => Ok(None),
        }
    }
}

/// Whether the engine hands `expr` whole to regex-automata, which never
/// goes back into a pattern. Anything else is taken as backtracked.
fn easy(expr: &Expr) -> bool {
    match expr {
        Expr::Empty | Expr::Any { .. } | Expr::Literal { .. } | Expr::Delegate { .. } => true,
        Expr::Assertion(assertion) => matches!(
            assertion,
            Assertion::StartText
                | Assertion::EndText
                | Assertion::StartLine { .. }
                | Assertion::EndLine { .. }
        ),
        Expr::Concat(children) | Expr::Alt(children) => children.iter().all(easy),
        Expr::Group(child) => easy(child),
        Expr::Repeat { child, .. } => easy(child),
        _ => false,
    }
}
