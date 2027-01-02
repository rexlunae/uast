//! One name in a lexical scope during static lowering.

use uast_semantic::ValueType;

/// A name in scope with its static type and, at module level, the source
/// position where the binding executes. A function parameter or local has no
/// position and shadows module-level names throughout the function body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScopeEntry {
    pub(crate) value_type: ValueType,
    pub(crate) position: Option<usize>,
}
