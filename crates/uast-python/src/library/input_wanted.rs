//! How much of standard input a read asks for.

/// How much of standard input a read asks the environment for, so that a
/// program reading a line from a pipe its writer keeps open gets that line
/// without waiting for the pipe to close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputWanted {
    /// Up to and including the next newline, or what is left.
    Line,
    /// This many bytes, or what is left when fewer are.
    Bytes(usize),
    /// Everything up to the end.
    All,
}
