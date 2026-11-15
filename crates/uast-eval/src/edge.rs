use crate::tracked::Tracked;
use crate::{Class, Host, Scope, Value};
use std::rc::Rc;

/// A reference a watched value holds, as the collector follows it.
pub(crate) enum Edge<'a> {
    Value(&'a Value),
    Scope(&'a Rc<Scope>),
    Class(&'a Rc<Class>),
}

impl Edge<'_> {
    /// The address of the allocation referred to; `None` for a value that
    /// is no allocation of its own to follow (a number, a string).
    pub fn address(&self) -> Option<usize> {
        Some(match self {
            Edge::Value(v) => match v {
                Value::List(r) => Rc::as_ptr(r) as *const () as usize,
                Value::Map(r) => Rc::as_ptr(r) as *const () as usize,
                Value::Tuple(r) => Rc::as_ptr(r) as *const () as usize,
                Value::Object(r) => Rc::as_ptr(r) as *const () as usize,
                Value::Class(r) => Rc::as_ptr(r) as *const () as usize,
                Value::Function(r) => Rc::as_ptr(r) as *const () as usize,
                Value::Method(r) => Rc::as_ptr(r) as *const () as usize,
                Value::Native(r) => Rc::as_ptr(r) as *const () as usize,
                Value::Opaque(r) => Rc::as_ptr(r) as *const () as usize,
                _ => return None,
            },
            Edge::Scope(s) => Rc::as_ptr(s) as *const () as usize,
            Edge::Class(c) => Rc::as_ptr(c) as *const () as usize,
        })
    }

    /// What is referred to, to be watched from now on, if it can hold
    /// references itself.
    pub fn tracked(&self, host: &mut dyn Host) -> Option<Tracked> {
        match self {
            Edge::Value(v) => Tracked::of(v).or_else(|| match v {
                Value::Opaque(o) if host.holds(v) => Some(Tracked::Opaque(Rc::downgrade(o))),
                _ => None,
            }),
            Edge::Scope(s) => Some(Tracked::Scope(Rc::downgrade(s))),
            Edge::Class(c) => Some(Tracked::Class(Rc::downgrade(c))),
        }
    }
}
