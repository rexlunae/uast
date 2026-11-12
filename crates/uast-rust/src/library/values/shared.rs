use super::*;

/// What an `Rc` or `Arc` points to: cloning it shares the value.
pub struct Shared(pub Value);
