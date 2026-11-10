//! Finding and reading the parts of a text written in another language.

use std::ops::Range;

use uast_core::Tree;

/// Finds the parts of a human-language text written in another language — a
/// formula inside a sentence, a snippet of code — and reads each one, so
/// [`DiscourseParser::parse_embedding`](crate::DiscourseParser::parse_embedding)
/// can place its tree where it is written.
pub trait Embedder {
    /// The byte ranges of `source` written in another language, in order,
    /// not overlapping, each starting and ending on a character boundary.
    fn find(&self, source: &str) -> Vec<Range<usize>>;

    /// `text` read in its language: a tree whose root names that language
    /// and whose body becomes the embedded subtree, with spans relative to
    /// `text`. `None` leaves the text as the words around it are read.
    fn read(&self, text: &str) -> Option<Tree>;
}
