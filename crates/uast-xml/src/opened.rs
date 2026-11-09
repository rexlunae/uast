use crate::open_element::OpenElement;
use uast_core::NodeId;

/// What a tag at the cursor turned out to be.
pub(crate) enum Opened {
    /// An empty-element tag: the whole element.
    Empty(NodeId),
    /// A start tag: an element whose content follows.
    Open(OpenElement),
}
