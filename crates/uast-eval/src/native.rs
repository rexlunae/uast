use crate::{Arguments, Exception, Interpreter, Value};
use std::rc::Rc;

/// The body of a host function.
pub type NativeBody = dyn Fn(&mut Interpreter, Arguments) -> Result<Value, Exception>;

/// A function the host supplies.
///
/// What it does, `body`, is held in the function itself: making one is one
/// allocation.
pub struct Native<B: ?Sized = NativeBody> {
    /// Its name, the one string held for it (see `interned`).
    pub name: Rc<str>,
    /// Whether, as a class's member read through an object, it is bound to
    /// the object (which it then receives first) like the program's
    /// functions. A plain host function is not.
    pub binds: bool,
    /// Whether, read through a class or one of its objects, it is bound to
    /// the class (a class method), which it then receives first.
    pub binds_class: bool,
    /// Attributes the program set on it (`__doc__`, and the like).
    pub fields: std::cell::RefCell<crate::Map>,
    /// The program's value its body works with (the list a bound `append`
    /// adds to, the function a static method calls), which the body is
    /// handed when it runs rather than keeping a reference of its own:
    /// the cycle collector follows this one, and a function whose body
    /// kept a value out of its sight would hold a cycle through it for
    /// good.
    pub held: Option<Value>,
    pub body: B,
}

impl Native {
    /// A host function, called with the arguments it is given.
    pub fn value(
        name: &str,
        body: impl Fn(&mut Interpreter, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Self::made(name, false, false, None, body)
    }

    /// A host function for a class's members, which receives the object it
    /// is read through first.
    pub fn method(
        name: &str,
        body: impl Fn(&mut Interpreter, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Self::made(name, true, false, None, body)
    }

    /// A host function for a class's members that receives the class it
    /// is read through (or the object's class) first.
    pub fn class_method(
        name: &str,
        body: impl Fn(&mut Interpreter, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Self::made(name, false, true, None, body)
    }

    /// A host function that works with `held`, a value of the program's
    /// that it is handed each time it is called (see [`Native::held`]).
    pub fn holding(
        name: &str,
        held: Value,
        body: impl Fn(&mut Interpreter, &Value, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Self::made_holding(name, false, held, body)
    }

    /// As [`holding`](Self::holding), for a class's members: it receives
    /// the class it is read through first.
    pub fn class_method_holding(
        name: &str,
        held: Value,
        body: impl Fn(&mut Interpreter, &Value, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Self::made_holding(name, true, held, body)
    }

    fn made_holding(
        name: &str,
        binds_class: bool,
        held: Value,
        body: impl Fn(&mut Interpreter, &Value, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        // The interpreter says which function it is calling, and the
        // value is read from that.
        Self::made(name, false, binds_class, Some(held), move |i, a| {
            let called = i.called.take();
            match called.as_ref().and_then(|native| native.held.as_ref()) {
                Some(held) => body(i, held, a),
                None => Err(i.error(
                    crate::ErrorKind::Runtime,
                    "a host function was run without the value it holds",
                )),
            }
        })
    }

    fn made(
        name: &str,
        binds: bool,
        binds_class: bool,
        held: Option<Value>,
        body: impl Fn(&mut Interpreter, Arguments) -> Result<Value, Exception> + 'static,
    ) -> Value {
        Value::Native(Rc::new(Native {
            name: crate::interned::interned(name),
            binds,
            binds_class,
            fields: Default::default(),
            held,
            body,
        }))
    }
}
