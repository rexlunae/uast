use uast_core::Span;

/// Text a [`Realizer`](crate::Realizer) wrote, and where each word of it stands.
///
/// The spans are in the order the words were written, so the result can be
/// indexed, aligned against the analysis it came from, or read back as tokens
/// by a parser: a realized sentence is text like any other, not a special case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Realized {
    pub text: String,
    pub spans: Vec<Span>,
}

impl Realized {
    /// The words of the text, in the order they were written.
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.spans
            .iter()
            .map(|span| &self.text[span.start as usize..span.end as usize])
    }
}
