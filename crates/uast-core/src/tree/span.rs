use serde::{Deserialize, Serialize};

/// A half-open byte range `[start, end)` into the source text a tree was
/// parsed from (spec 0001 §4.1).
///
/// Synthesized nodes — holes and barriers that are not in the source —
/// carry the empty span and are exempt from span containment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub start: u64,
    pub end: u64,
}

impl Span {
    /// The span of a synthesized node.
    pub const EMPTY: Span = Span { start: 0, end: 0 };

    /// Builds a span, requiring `start <= end`.
    #[cfg_attr(check_capabilities, cap::forbid_ambient_effects)]
    pub fn new(start: u64, end: u64) -> Option<Self> {
        if start <= end {
            Some(Self { start, end })
        } else {
            None
        }
    }

    /// Whether the span covers no bytes.
    #[cfg_attr(check_capabilities, cap::forbid_ambient_effects)]
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Whether the span covers `offset`.
    pub const fn contains(self, offset: u64) -> bool {
        self.start <= offset && offset < self.end
    }

    /// Whether `other` lies fully inside `self`. Empty spans are
    /// contained in everything.
    pub const fn contains_span(self, other: Span) -> bool {
        if other.is_empty() {
            return true;
        }
        self.start <= other.start && other.end <= self.end
    }

    /// The number of bytes covered.
    #[cfg_attr(check_capabilities, cap::forbid_ambient_effects)]
    pub const fn len(self) -> u64 {
        self.end - self.start
    }
}

#[cfg(test)]
mod tests {
    use super::Span;

    #[test]
    fn rejects_inverted_ranges() {
        assert!(Span::new(5, 3).is_none());
        assert!(Span::new(3, 3).is_some());
    }

    #[test]
    fn empty_span_is_contained_everywhere() {
        let span = Span::new(2, 9).expect("ordered");
        assert!(span.contains_span(Span::EMPTY));
        assert!(span.contains_span(Span::new(2, 9).expect("ordered")));
        assert!(!span.contains_span(Span::new(1, 9).expect("ordered")));
    }
}
