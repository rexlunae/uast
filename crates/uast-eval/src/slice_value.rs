//! A slice as a value: the bounds of a slice expression, given to a
//! program's own indexing when it is what is sliced.

use crate::Value;

/// `start:stop:step`, each `None` when left out.
#[derive(Debug, Clone)]
pub struct SliceValue {
    pub start: Value,
    pub stop: Value,
    pub step: Value,
}
