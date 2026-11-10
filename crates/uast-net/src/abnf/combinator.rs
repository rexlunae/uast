/// How a `Group` combines its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Combinator {
    /// One of the children: `a / b`.
    Alternation,
    /// Each child in turn: `a b`.
    Concatenation,
}

impl Combinator {
    /// The attribute value naming this combinator.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Alternation => "alternation",
            Self::Concatenation => "concatenation",
        }
    }
}
