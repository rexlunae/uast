use crate::live::Live;
use crate::{
    Accessor, BoundMethod, Class, Closure, Cursor, Generator, Map, Native, Object, Scope, Value,
};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// A value the evaluator made that can hold references, watched so that
/// reference cycles among such values can be collected.
pub(crate) enum Tracked {
    List(Weak<RefCell<Vec<Value>>>),
    Map(Weak<RefCell<Map>>),
    Tuple(Weak<[Value]>),
    Object(Weak<Object>),
    Class(Weak<Class>),
    Closure(Weak<Closure>),
    Scope(Weak<Scope>),
    Method(Weak<BoundMethod>),
    /// A host function the program set attributes on.
    Native(Weak<Native>),
    /// A host value holding the program's values (see [`Host::held`]).
    ///
    /// [`Host::held`]: crate::Host::held
    Opaque(Weak<dyn std::any::Any>),
}

impl Tracked {
    /// The tracked form of `value`, if it is one that can hold references.
    pub fn of(value: &Value) -> Option<Tracked> {
        Some(match value {
            Value::List(l) => Tracked::List(Rc::downgrade(l)),
            Value::Map(m) => Tracked::Map(Rc::downgrade(m)),
            Value::Tuple(t) if !t.is_empty() => Tracked::Tuple(Rc::downgrade(t)),
            Value::Object(o) => Tracked::Object(Rc::downgrade(o)),
            Value::Class(c) => Tracked::Class(Rc::downgrade(c)),
            Value::Function(c) => Tracked::Closure(Rc::downgrade(c)),
            Value::Method(m) => Tracked::Method(Rc::downgrade(m)),
            // Its attributes and what it is handed hold the program's
            // values; its body holds none.
            Value::Native(n)
                if n.held.is_some() || n.fields.try_borrow().is_ok_and(|f| !f.is_empty()) =>
            {
                Tracked::Native(Rc::downgrade(n))
            }
            // A property holds the functions it reads and writes through,
            // a generator the function it runs and its calls' scopes, and
            // an iterator over a list the list.
            Value::Opaque(o)
                if o.is::<Accessor>()
                    || o.is::<Generator>()
                    || o.is::<Cursor>()
                    || o.is::<crate::Lazy>() =>
            {
                Tracked::Opaque(Rc::downgrade(o))
            }
            _ => return None,
        })
    }

    /// The address of the allocation it watches, alive or not.
    pub fn address(&self) -> usize {
        match self {
            Tracked::List(w) => w.as_ptr() as *const () as usize,
            Tracked::Map(w) => w.as_ptr() as *const () as usize,
            Tracked::Tuple(w) => w.as_ptr() as *const () as usize,
            Tracked::Object(w) => w.as_ptr() as *const () as usize,
            Tracked::Class(w) => w.as_ptr() as *const () as usize,
            Tracked::Closure(w) => w.as_ptr() as *const () as usize,
            Tracked::Scope(w) => w.as_ptr() as *const () as usize,
            Tracked::Method(w) => w.as_ptr() as *const () as usize,
            Tracked::Native(w) => w.as_ptr() as *const () as usize,
            Tracked::Opaque(w) => w.as_ptr() as *const () as usize,
        }
    }

    pub fn alive(&self) -> bool {
        match self {
            Tracked::List(w) => w.strong_count() > 0,
            Tracked::Map(w) => w.strong_count() > 0,
            Tracked::Tuple(w) => w.strong_count() > 0,
            Tracked::Object(w) => w.strong_count() > 0,
            Tracked::Class(w) => w.strong_count() > 0,
            Tracked::Closure(w) => w.strong_count() > 0,
            Tracked::Scope(w) => w.strong_count() > 0,
            Tracked::Method(w) => w.strong_count() > 0,
            Tracked::Native(w) => w.strong_count() > 0,
            Tracked::Opaque(w) => w.strong_count() > 0,
        }
    }

    pub fn upgrade(&self) -> Option<Live> {
        Some(match self {
            Tracked::List(w) => Live::List(w.upgrade()?),
            Tracked::Map(w) => Live::Map(w.upgrade()?),
            Tracked::Tuple(w) => Live::Tuple(w.upgrade()?),
            Tracked::Object(w) => Live::Object(w.upgrade()?),
            Tracked::Class(w) => Live::Class(w.upgrade()?),
            Tracked::Closure(w) => Live::Closure(w.upgrade()?),
            Tracked::Scope(w) => Live::Scope(w.upgrade()?),
            Tracked::Method(w) => Live::Method(w.upgrade()?),
            Tracked::Native(w) => Live::Native(w.upgrade()?),
            Tracked::Opaque(w) => Live::Opaque(w.upgrade()?),
        })
    }
}
