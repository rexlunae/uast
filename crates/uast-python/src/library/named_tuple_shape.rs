//! The names of a kind of named tuple.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use uast_eval::{Native, Value};

/// The names of a kind of named tuple: one for each element, in order,
/// and members that are not elements, which are read before the elements'
/// names (a stat result's `st_mtime` is a float, its element an integer).
pub(crate) struct Shape {
    pub(crate) name: Rc<str>,
    pub(crate) fields: Rc<[Rc<str>]>,
    pub(crate) extra: Vec<(Rc<str>, Value)>,
    /// The function that makes this kind (`collections.namedtuple`'s), which
    /// is the kind's type for `type()` and `isinstance`. Held weakly: the
    /// function holds the shape.
    pub(crate) factory: RefCell<Weak<Native>>,
}

impl Shape {
    pub(crate) fn new(name: &str, fields: &[&str]) -> Self {
        Shape {
            name: name.into(),
            fields: fields.iter().map(|f| Rc::from(*f)).collect(),
            extra: vec![],
            factory: RefCell::new(Weak::new()),
        }
    }
}
