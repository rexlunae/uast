use crate::tracked::Tracked;
use crate::{Class, Host, Map, Scope, Value};
use std::cell::RefCell;
use std::rc::Rc;

/// A reference a watched value holds, as the collector follows it.
pub(crate) enum Edge<'a> {
    Value(&'a Value),
    Scope(&'a Rc<Scope>),
    /// The scope of a call a stopped generator is in the middle of. The
    /// generator's own stack refers to it too, and nothing else does that
    /// is not a watched value, so it is kept only by what reaches it;
    /// unless a reference to it was handed to the host, which may hold it.
    Frame(&'a Rc<Scope>),
    Class(&'a Rc<Class>),
    /// The map an object or a function keeps its fields in. The program
    /// can hold the map itself (Python's `__dict__`), and then it is a
    /// value of its own that its owner refers to; while only the owner
    /// holds it, its entries are the owner's.
    Fields(&'a Rc<RefCell<Map>>),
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
            Edge::Scope(s) | Edge::Frame(s) => Rc::as_ptr(s) as *const () as usize,
            Edge::Class(c) => Rc::as_ptr(c) as *const () as usize,
            Edge::Fields(m) => Rc::as_ptr(m) as *const () as usize,
        })
    }

    /// What is referred to, to be watched from now on, if it can hold
    /// references itself.
    pub fn tracked(&self, host: &mut dyn Host) -> Option<Tracked> {
        match self {
            Edge::Value(v) => Tracked::of(v).or_else(|| match v {
                Value::Opaque(o) if host.holds(v) => Some(Tracked::Opaque(Rc::downgrade(o))),
                // An empty tuple the host keeps something with.
                Value::Tuple(t) if host.kept_with(t).is_some() => {
                    Some(Tracked::Tuple(Rc::downgrade(t)))
                }
                _ => None,
            }),
            Edge::Scope(s) | Edge::Frame(s) => Some(Tracked::Scope(Rc::downgrade(s))),
            Edge::Class(c) => Some(Tracked::Class(Rc::downgrade(c))),
            Edge::Fields(m) => Some(Tracked::Map(Rc::downgrade(m))),
        }
    }
}
