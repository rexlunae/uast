/// Whether an operation goes through a link at its path or acts on the
/// link itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Through {
    /// Follows a link at the path, to what it leads to.
    Follow,
    /// Acts on the entry at the path, a link or not.
    Entry,
}
