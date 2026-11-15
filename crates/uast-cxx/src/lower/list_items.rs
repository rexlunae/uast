use super::expansion::Expansion;
use crate::syntax::Tokens;

/// A braced list's items, a pack expansion's elements each an item of
/// their own, read one at a time so that each initializes its element
/// or member before the next runs.
pub(crate) struct ListItems {
    pub(crate) items: Vec<Tokens>,
    /// The next of `items` to read.
    pub(crate) next: usize,
    /// The expansion being read: its pattern, its packs and its next
    /// element.
    pub(crate) expanding: Option<(Tokens, Expansion, usize)>,
    /// How many items are left to read.
    pub(crate) left: u64,
}
