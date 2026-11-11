//! The markers around a comment's text.

/// A comment's opening and closing markers.
pub(crate) struct Markers<'a> {
    pub(crate) open: &'a str,
    pub(crate) close: &'a str,
    /// Whether continuation lines carry a `*` margin to set aside.
    pub(crate) margins: bool,
    pub(crate) documentation: bool,
}
