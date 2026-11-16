//! How a loop goes through what it iterates.

use crate::{Cursor, Generator, Value};
use std::rc::Rc;

/// How a for loop goes through what it iterates: elements known up
/// front, a list read as it is at each turn, or a generator or iterator
/// object asked for each in turn.
pub enum Steps {
    Elements(std::vec::IntoIter<Value>),
    /// A list, read at each turn as it then is: what the loop's body adds
    /// to it, takes from it or changes in it is what later turns meet.
    List(Rc<Cursor>),
    Generator(Rc<Generator>),
    Iterator(Value),
    /// The sequence protocol: integer indices starting at zero.
    Sequence {
        value: Value,
        index: i128,
    },
}
