/// Where the value of an expression lowered into statements goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// Nowhere: the expression runs for what it does.
    Discard,
    /// Into this name, already bound.
    Assign(String),
    /// Out of the function.
    Return,
}
