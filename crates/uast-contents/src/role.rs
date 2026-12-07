//! What a node of a reader's tree is.

/// A reader's closed vocabulary for the `role` attribute of the tokens and
/// groups it builds. The attribute is text in the tree; each reader names its
/// roles with an enum and writes them through [`Role::as_str`].
pub(crate) trait Role: Copy {
    /// The role as it is written in the `role` attribute.
    fn as_str(self) -> &'static str;
}
