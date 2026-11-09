//! An SBML equation's target as read.

/// An equation's target as read, before it is checked.
pub(crate) struct Target {
    pub(crate) name: String,
    pub(crate) offset: u64,
    pub(crate) ok: bool,
}
