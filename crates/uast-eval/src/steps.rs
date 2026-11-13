//! How a loop goes through what it iterates.

use crate::{Generator, Value};
use std::rc::Rc;

/// How a for loop goes through what it iterates: a list of elements known
/// up front, or a generator or iterator object asked for each in turn.
pub enum Steps {
    Elements(std::vec::IntoIter<Value>),
    Generator(Rc<Generator>),
    Iterator(Value),
    /// The sequence protocol: integer indices starting at zero.
    Sequence {
        value: Value,
        index: i128,
    },
}
