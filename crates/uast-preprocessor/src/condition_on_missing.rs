/// A `#if`, `#ifdef` or `#elif` condition decided without a file the input
/// does not hold ([`crate::Config::keep_missing_includes`]): one that asks
/// about a header that is not there, or about a macro that is not defined
/// after an `#include` was left unexpanded, which that header may define.
/// The branch taken is the one for its absence; whether the system's
/// header would choose the same one is not known here.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConditionOnMissing {
    /// The macro's name, or the header's as written, without its `<>`
    /// or `""`.
    pub name: String,
    /// Whether `name` is a header (`__has_include`) rather than a macro.
    pub header: bool,
    /// Where the condition was: the file (an index into
    /// [`crate::Preprocessed::files`]) and byte offset of the name: a
    /// macro's, or a header name's from its `<` or `"`.
    pub file: u32,
    pub offset: u32,
}
