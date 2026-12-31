/// The assignment operator a Make variable line uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssignOp {
    /// `=`: expanded when the variable is used.
    Recursive,
    /// `:=` or `::=`: expanded when the line is read.
    Simple,
    /// `?=`: assigned only when the variable is not defined yet.
    Conditional,
    /// `+=`: appended to the variable's current value.
    Append,
}
