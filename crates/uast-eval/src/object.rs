use crate::{Class, Map};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// An object of a class, with fields of its own.
pub struct Object {
    pub class: Rc<Class>,
    /// Shared, so that `__dict__` is the object's own fields.
    pub fields: Rc<RefCell<Map>>,
    /// What the class's own hash gave when the object was last used as a
    /// key, and which of the objects with that hash it equals, by which it
    /// is then a key (see [`Interpreter::prepare_key`]).
    ///
    /// [`Interpreter::prepare_key`]: crate::Interpreter::prepare_key
    pub hash: Cell<Option<(i128, usize)>>,
}
