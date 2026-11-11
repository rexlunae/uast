use crate::{Arguments, Exception, Interpreter, Value};
use std::rc::Rc;

/// The body of a host function.
pub type NativeBody = dyn Fn(&mut Interpreter, Arguments) -> Result<Value, Exception>;

/// A function the host supplies.
pub struct Native {
    pub name: Rc<str>,
    pub body: Rc<NativeBody>,
    /// Whether, as a class's member read through an object, it is bound to
    /// the object (which it then receives first) like the program's
    /// functions. A plain host function is not.
    pub binds: bool,
    /// Whether, read through a class or one of its objects, it is bound to
    /// the class (a class method), which it then receives first.
    pub binds_class: bool,
    /// Attributes the program set on it (`__doc__`, and the like).
    pub fields: std::cell::RefCell<crate::Map>,
}

impl Native {
    /// A host function, called with the arguments it is given.
    pub fn value(
        name: &str,
        body: impl Fn(&mut Interpreter, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Value::Native(Rc::new(Native {
            name: Rc::from(name),
            body: Rc::new(body),
            binds: false,
            binds_class: false,
            fields: Default::default(),
        }))
    }

    /// A host function for a class's members, which receives the object it
    /// is read through first.
    pub fn method(
        name: &str,
        body: impl Fn(&mut Interpreter, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Value::Native(Rc::new(Native {
            name: Rc::from(name),
            body: Rc::new(body),
            binds: true,
            binds_class: false,
            fields: Default::default(),
        }))
    }

    /// A host function for a class's members that receives the class it
    /// is read through (or the object's class) first.
    pub fn class_method(
        name: &str,
        body: impl Fn(&mut Interpreter, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Value::Native(Rc::new(Native {
            name: Rc::from(name),
            body: Rc::new(body),
            binds: false,
            binds_class: true,
            fields: Default::default(),
        }))
    }
}
