use super::Operand;
use crate::syntax::Tokens;

/// How an object is initialized, as written.
#[derive(Debug, Clone)]
pub(crate) enum Init {
    /// No initializer: default-initialization.
    Default,
    /// `= e`: copy-initialization from an expression, not yet read.
    Expression(Tokens),
    /// Copy-initialization from an expression already lowered, and the
    /// token it starts at.
    Operand(Operand, usize),
    /// `(a, b)`: direct-initialization; `()` value-initializes.
    Parenthesized(Vec<Tokens>),
    /// `{a, b}` or `= {a, b}`: list-initialization; `{}` value-initializes.
    Braced(Vec<Tokens>),
}
