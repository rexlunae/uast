//! The names of a kind of named tuple.

use std::rc::Rc;
use uast_eval::Value;

/// The names of a kind of named tuple: one for each element, in order,
/// and members that are not elements.
pub(crate) struct Shape {
    pub(crate) name: Rc<str>,
    pub(crate) fields: Rc<[Rc<str>]>,
    pub(crate) extra: Vec<(Rc<str>, Value)>,
}

impl Shape {
    pub(crate) fn new(name: &str, fields: &[&str]) -> Self {
        Shape {
            name: name.into(),
            fields: fields.iter().map(|f| Rc::from(*f)).collect(),
            extra: vec![],
        }
    }
}
