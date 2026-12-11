use uast_core::{MultiwordToken, Span};

/// Text a [`Realizer`](crate::Realizer) wrote, and where each word of it stands.
///
/// The spans are in the order the words were written, so the result can be
/// indexed, aligned against the analysis it came from, or read back as tokens
/// by a parser: a realized sentence is text like any other, not a special case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Realized {
    pub text: String,
    /// The text each word is written as, in the order it was written. Words a
    /// fusion wrote as one token share that token's span.
    pub spans: Vec<Span>,
    /// The tokens that hold more than one word (*del* holds *de* and *el*),
    /// by their place in the order written.
    pub multiword_tokens: Vec<MultiwordToken>,
}

impl Realized {
    /// The words of the text, in the order they were written.
    ///
    /// Elided words (such as a trailing matrix period absorbed after a quoted
    /// `?` or `!`) keep a zero-width alignment entry in [`Self::spans`] and
    /// are omitted from the written token stream.
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.spans
            .iter()
            .map(|span| &self.text[span.start as usize..span.end as usize])
            .filter(|word| !word.is_empty())
    }
}
