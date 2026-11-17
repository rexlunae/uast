//! How a loop goes through what it iterates.

use crate::edge::Edge;
use crate::{Cursor, Generator, Lazy, Value};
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
    /// An iterator that makes each element when it is asked for.
    Lazy(Rc<Lazy>),
    Iterator(Value),
    /// The sequence protocol: integer indices starting at zero.
    Sequence {
        value: Value,
        index: i128,
    },
}

impl Steps {
    /// What the steps hold that the collector can follow, each given to
    /// `out`: the elements yet to come, or what gives them.
    pub(crate) fn edges(&self, out: &mut dyn FnMut(Edge)) {
        match self {
            Steps::Elements(rest) => {
                for element in rest.as_slice() {
                    out(Edge::Value(element));
                }
            }
            Steps::List(cursor) => out(Edge::Value(&Value::Opaque(cursor.clone()))),
            Steps::Generator(generator) => out(Edge::Value(&Value::Opaque(generator.clone()))),
            Steps::Lazy(lazy) => out(Edge::Value(&Value::Opaque(lazy.clone()))),
            Steps::Iterator(value) | Steps::Sequence { value, .. } => out(Edge::Value(value)),
        }
    }
}
