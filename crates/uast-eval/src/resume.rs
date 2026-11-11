//! How a generator is resumed.

use crate::{Exception, Value};

/// How a generator is resumed: with a value for the expression it stopped
/// at, or with an exception raised there.
pub enum Resume {
    Send(Value),
    Throw(Exception),
}
