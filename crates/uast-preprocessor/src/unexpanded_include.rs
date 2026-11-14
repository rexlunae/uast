/// An `#include` left as written because the file it names is not in any
/// directory searched ([`crate::Config::keep_missing_includes`]): a header
/// of a system or SDK the input does not hold. The names it would declare
/// stay undeclared in the unit, for its users to take as external.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnexpandedInclude {
    /// The file name as written, without its `<>` or `""`.
    pub header: String,
    /// Whether it was written `<header>` rather than `"header"`.
    pub angled: bool,
    /// Where the directive was: the file (an index into
    /// [`crate::Preprocessed::files`]) and byte offset of its `#`.
    pub file: u32,
    pub offset: u32,
}
