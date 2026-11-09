//! What an SDFormat name names.

/// What a name in an SDFormat model names. Links, joints, frames and nested
/// models share one namespace in each model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SdfNameKind {
    Link,
    Joint,
    Frame,
    /// A nested or included model.
    Model,
}
