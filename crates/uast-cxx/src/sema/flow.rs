use super::Value;

/// How a statement of a constant function ended.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Flow {
    /// It ran to its end.
    Normal,
    /// `return`, with the value.
    Return(Value),
    Break,
    Continue,
}
