//! A run of literal text handed to a [`ContentReader`](crate::ContentReader).

use uast_core::SourceLanguage;

use crate::ContentRole;

/// One run of text inside a program: the decoded value of a string literal
/// (or of one literal part of an interpolated string), or the text of a
/// comment without its markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Content<'a> {
    /// What the text is in the host program.
    pub role: ContentRole,
    /// The text as the program sees it: escape sequences decoded, comment
    /// markers and the `*` that continues a block comment line removed.
    pub text: &'a str,
    /// The language of the program that holds the text.
    pub host: &'a SourceLanguage,
    /// The function a string is passed to, as written (`re.compile`,
    /// `Regex::new`), when the string is a direct argument of a call. A
    /// regular expression or a query is recognised by where it goes, not by
    /// guessing from its text.
    pub callee: Option<&'a str>,
    /// Whether the string interpolates code (an f-string, a template
    /// literal), so `text` is only one literal part of it.
    pub interpolated: bool,
}
