//! The builtin type a method such as `object.__new__` is bound to.

use std::rc::{Rc, Weak};
use uast_eval::{Class, Native, Value};

/// The builtin type a method is bound to, held weakly: the type holds its
/// own method, and a strong reference back would be a cycle that outlives
/// the interpreter.
pub(crate) enum BuiltinOwner {
    /// A type that is a class, as `object` is.
    Class(Weak<Class>),
    /// A type that is a native, as `tuple` is.
    Native(Weak<Native>),
}

impl BuiltinOwner {
    /// The owner `value` is, when it is a class or a native.
    pub(crate) fn of(value: &Value) -> Option<Self> {
        match value {
            Value::Class(class) => Some(Self::Class(Rc::downgrade(class))),
            Value::Native(native) => Some(Self::Native(Rc::downgrade(native))),
            _ => None,
        }
    }

    /// The type, while it lives.
    pub(crate) fn get(&self) -> Option<Value> {
        match self {
            Self::Class(class) => class.upgrade().map(Value::Class),
            Self::Native(native) => native.upgrade().map(Value::Native),
        }
    }
}
