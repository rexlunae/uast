use crate::{Class, Map};
use std::cell::RefCell;
use std::rc::Rc;

/// An object of a class, with fields of its own.
pub struct Object {
    pub class: Rc<Class>,
    /// Shared, so that `__dict__` is the object's own fields.
    pub fields: Rc<RefCell<Map>>,
}
