//! How a scalar global's initializer sets its value.

/// How a scalar global's initializer sets its value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Initial {
    /// No initializer, or an empty one: zero.
    Zero,
    /// A constant.
    Constant(i128),
    /// A constant address, set before any other initializer runs.
    Address,
    /// Worked out when the program starts.
    Dynamic,
}
