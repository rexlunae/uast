use super::Tokens;

/// How a declared function ends: `= 0`, `= default`, `= delete`, a body.
#[derive(Debug, Clone, PartialEq)]
pub enum Definition {
    None,
    Pure,
    Default,
    Delete,
    /// The body's tokens, braces included (with a function-try-block's
    /// handlers, and a constructor's initializers before it).
    Body(Tokens),
}
