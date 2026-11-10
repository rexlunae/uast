use super::{Storage, UseKind};

/// A use or definition an instruction makes, in order.
pub(crate) enum FlowStep {
    Use(Storage, UseKind),
    /// A definition, which keeps part of the old value when `partial`.
    Define(Storage, bool),
    /// A call's definition of something it may change, which keeps the old value
    /// when the call is guarded.
    Clobber(Storage, bool),
}
