//! Where a run of items ends.

/// Where a run of items ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stop {
    /// The end of the formula.
    End,
    /// A closing brace.
    Brace,
    /// The `]` that closes a radical's index.
    Bracket,
    /// `\right`.
    Right,
    /// The end of a table cell: `&`, `\\` or `\end`.
    Cell,
    /// `\end`.
    Environment,
}
