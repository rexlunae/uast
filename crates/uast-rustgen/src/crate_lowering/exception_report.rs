use std::collections::BTreeSet;
use uast_semantic::ValueType;

/// The implicit exceptions a lowered crate's functions can raise or
/// propagate, reported so the workspace linker can describe every crate's
/// `__UastException` to the others.
#[derive(Debug, Clone, Default)]
pub struct ExceptionReport {
    /// Payload types carried by this crate's `__UastException`.
    pub types: Vec<ValueType>,
    /// Foreign crates whose `__UastException` this crate's error nests.
    pub foreign: BTreeSet<String>,
}
