use crate::Value;

/// A function bound to the object it was read through, which it receives as
/// its first argument.
pub struct BoundMethod {
    pub receiver: Value,
    pub function: Value,
}
