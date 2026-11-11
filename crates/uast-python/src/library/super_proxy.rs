use std::rc::Rc;
use uast_eval::{Class, Value};

/// `super(class, object)`: members found after `class` in the object's
/// class, bound to the object.
pub(crate) struct SuperProxy {
    pub class: Rc<Class>,
    pub object: Value,
}
