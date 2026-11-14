//! Why `printf` formatting failed.

/// What formatting `format` with `arguments` failed on.
#[derive(Debug)]
pub(crate) enum FormatError {
    /// A conversion with no argument left for it.
    Missing,
    /// A conversion this formatting does not do (`%n`, or one unknown).
    Unsupported(String),
    /// A `%s` string that could not be read.
    String(String),
}
