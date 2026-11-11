//! Reading the language inside string literals and comments.

use uast_core::Tree;

use crate::Content;

/// Reads the text inside a string literal or comment in its own language.
///
/// The shared walker finds each run of literal text, decodes it and calls
/// [`read`](Self::read). A reader that recognises the text returns a tree
/// whose root names the language it read and whose spans are offsets into
/// [`Content::text`]; the walker grafts that tree's body in place of the run,
/// mapping every offset back to the source as written. A reader must cover
/// every byte of the text with exactly one leaf, so the tree still
/// reconstructs the source byte for byte (spec 0001 §6 INV-2); a tree that
/// does not is discarded and the run stays as the grammar gave it.
pub trait ContentReader {
    /// The tree for `content`, or `None` to leave the run as written.
    fn read(&self, content: &Content<'_>) -> Option<Tree>;
}
