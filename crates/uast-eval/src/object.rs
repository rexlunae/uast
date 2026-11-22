use crate::{Class, Key, Map};
use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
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
    /// The key of the host value the object extends, once it was used as a
    /// key and its class gives it no hash of its own: it is then a key as
    /// that value is (see [`Interpreter::prepare_key`]). The value an
    /// object extends does not change, nor does this.
    ///
    /// [`Interpreter::prepare_key`]: crate::Interpreter::prepare_key
    pub keyed_as: OnceCell<Key>,
    /// What the host keeps with the object where the program does not
    /// reach. It is no field, so it is no attribute, nothing the object's
    /// class or a class deriving from it can name, and nothing that is
    /// saved or copied with the object. The host sets it once and knows
    /// what it is; it holds no value the collector has to see.
    pub kept: OnceCell<Rc<dyn Any>>,
}
