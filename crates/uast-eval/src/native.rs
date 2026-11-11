use crate::{Arguments, Exception, Interpreter, Value};
use std::rc::Rc;

/// The body of a host function.
pub type NativeBody = dyn Fn(&mut Interpreter, Arguments) -> Result<Value, Exception>;

/// A function the host supplies.
pub struct Native {
    pub name: Rc<str>,
    pub body: Rc<NativeBody>,
}

impl Native {
    pub fn value(
        name: &str,
        body: impl Fn(&mut Interpreter, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Value::Native(Rc::new(Native {
            name: Rc::from(name),
            body: Rc::new(body),
        }))
    }
}
