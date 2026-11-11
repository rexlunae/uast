//! What a generator did when it was resumed.

use crate::Value;

/// What a generator did when resumed: gave a value and stopped, or
/// finished, returning a value.
pub enum Resumed {
    Yielded(Value),
    Returned(Value),
}
