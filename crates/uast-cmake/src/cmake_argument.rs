/// One argument of a CMake command invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CmakeArgument {
    /// The argument text, with quotes, escapes and line continuations removed.
    pub text: String,
    /// Whether the argument was written as a quoted argument.
    pub quoted: bool,
}

impl CmakeArgument {
    /// An unquoted argument with text `text`.
    pub(crate) fn unquoted(text: String) -> Self {
        Self {
            text,
            quoted: false,
        }
    }

    /// A quoted argument with text `text`.
    pub(crate) fn quoted(text: String) -> Self {
        Self { text, quoted: true }
    }
}
