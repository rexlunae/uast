use super::*;

/// An error with context added to it (as anyhow's `context` does): the
/// context, then what caused it.
pub struct ContextError {
    pub context: Value,
    pub cause: Value,
}
