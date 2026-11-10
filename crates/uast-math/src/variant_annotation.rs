//! The `uast1.mathvariant` annotation the XML writers attach to a variable.

use uast_core::MathVariant;

/// What a `uast1.mathvariant` annotation says of the variable beside it,
/// whose name is then read exactly as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VariantAnnotation {
    /// The variable has no style, though its bare name would read as styled
    /// or would lose white space.
    Unstyled,
    /// The variable is written in this style, which its name cannot carry.
    Styled(MathVariant),
}

impl VariantAnnotation {
    /// The label written for an unstyled variable.
    const UNSTYLED: &'static str = "none";

    /// The annotation's text in XML.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Unstyled => Self::UNSTYLED,
            Self::Styled(variant) => variant.name(),
        }
    }

    /// The annotation an XML label names, if any.
    pub(crate) fn from_label(label: &str) -> Option<Self> {
        let label = label.trim();
        if label == Self::UNSTYLED {
            return Some(Self::Unstyled);
        }
        MathVariant::from_name(label).map(Self::Styled)
    }
}
