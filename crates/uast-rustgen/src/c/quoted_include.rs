/// A quoted header a file includes: the header's name and the C++ namespace
/// the include sits in, so the header's `static` declarations apply only to
/// that namespace's names.
pub(crate) struct QuotedInclude {
    pub(crate) name: String,
    pub(crate) namespace: Vec<String>,
    /// The declaration order where the include appears, so a prototype's
    /// tags resolve against declarations visible at the include, not later.
    pub(crate) order: usize,
}
