use super::element::Element;
use std::ops::Range;

/// One rule as parsed: `name = elements` or `name =/ elements`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Rule {
    pub(super) name: String,
    pub(super) name_span: Range<usize>,
    /// `=/`: alternatives added to a rule defined earlier.
    pub(super) incremental: bool,
    pub(super) elements: Element,
    /// From the name through the last element.
    pub(super) span: Range<usize>,
}
