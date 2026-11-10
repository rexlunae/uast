use super::combinator::Combinator;
use super::numeric::Numeric;
use std::ops::Range;

/// One piece of a rule's definition, as parsed, with the span it was
/// written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Element {
    /// Alternatives or a sequence.
    Combined {
        combinator: Combinator,
        parts: Vec<Element>,
        span: Range<usize>,
    },
    /// `min*max element`, or `[ element ]` as `0*1`; no maximum is
    /// unbounded.
    Repetition {
        min: u32,
        max: Option<u32>,
        inner: Box<Element>,
        span: Range<usize>,
    },
    /// `( alternation )`.
    Group {
        inner: Box<Element>,
        span: Range<usize>,
    },
    /// A rule's name.
    Reference { name: String, span: Range<usize> },
    /// A quoted string, case-insensitive unless `%s` marks it.
    Text {
        case_sensitive: bool,
        span: Range<usize>,
    },
    /// `%b`, `%d` or `%x` and its value.
    Number {
        radix: u32,
        value: Numeric,
        span: Range<usize>,
    },
    /// `< prose >`.
    Prose { span: Range<usize> },
}

impl Element {
    /// The bytes this element was written in.
    pub(super) fn span(&self) -> Range<usize> {
        match self {
            Self::Combined { span, .. }
            | Self::Repetition { span, .. }
            | Self::Group { span, .. }
            | Self::Reference { span, .. }
            | Self::Text { span, .. }
            | Self::Number { span, .. }
            | Self::Prose { span } => span.clone(),
        }
    }
}
