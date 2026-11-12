use crate::{BoundMethod, Class, Closure, Map, Native, Object, Scope, Value};
use std::cell::RefCell;
use std::rc::Rc;

/// A tracked value, held while the collector looks at it.
pub(crate) enum Live {
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<Map>>),
    Tuple(Rc<[Value]>),
    Object(Rc<Object>),
    Class(Rc<Class>),
    Closure(Rc<Closure>),
    Scope(Rc<Scope>),
    Method(Rc<BoundMethod>),
    Native(Rc<Native>),
    Opaque(Rc<dyn std::any::Any>),
}

impl Live {
    /// The value's identity.
    pub fn address(&self) -> usize {
        match self {
            Live::List(r) => Rc::as_ptr(r) as *const () as usize,
            Live::Map(r) => Rc::as_ptr(r) as *const () as usize,
            Live::Tuple(r) => Rc::as_ptr(r) as *const () as usize,
            Live::Object(r) => Rc::as_ptr(r) as *const () as usize,
            Live::Class(r) => Rc::as_ptr(r) as *const () as usize,
            Live::Closure(r) => Rc::as_ptr(r) as *const () as usize,
            Live::Scope(r) => Rc::as_ptr(r) as *const () as usize,
            Live::Method(r) => Rc::as_ptr(r) as *const () as usize,
            Live::Native(r) => Rc::as_ptr(r) as *const () as usize,
            Live::Opaque(r) => Rc::as_ptr(r) as *const () as usize,
        }
    }

    /// How many references to it there are, besides the collector's own.
    pub fn references(&self) -> usize {
        let count = match self {
            Live::List(r) => Rc::strong_count(r),
            Live::Map(r) => Rc::strong_count(r),
            Live::Tuple(r) => Rc::strong_count(r),
            Live::Object(r) => Rc::strong_count(r),
            Live::Class(r) => Rc::strong_count(r),
            Live::Closure(r) => Rc::strong_count(r),
            Live::Scope(r) => Rc::strong_count(r),
            Live::Method(r) => Rc::strong_count(r),
            Live::Native(r) => Rc::strong_count(r),
            Live::Opaque(r) => Rc::strong_count(r),
        };
        count - 1
    }

    /// The identities of what it refers to, once per reference; `held` is
    /// what a host value holds.
    pub fn edges(&self, held: &mut dyn FnMut(&Value) -> Vec<Value>) -> Vec<usize> {
        let mut out = vec![];
        let mut value = |v: &Value| {
            if let Some(a) = address(v) {
                out.push(a);
            }
        };
        match self {
            Live::List(l) => l.borrow().iter().for_each(&mut value),
            Live::Map(m) => m.borrow().iter().for_each(|(k, v)| {
                value(k);
                value(v);
            }),
            Live::Tuple(t) => t.iter().for_each(&mut value),
            Live::Object(o) => {
                o.fields.borrow().iter().for_each(|(k, v)| {
                    value(k);
                    value(v);
                });
                out.push(Rc::as_ptr(&o.class) as *const () as usize);
            }
            Live::Class(c) => {
                c.members.borrow().iter().for_each(|(k, v)| {
                    value(k);
                    value(v);
                });
                for base in &c.bases {
                    out.push(Rc::as_ptr(base) as *const () as usize);
                }
            }
            Live::Closure(c) => {
                c.fields.borrow().iter().for_each(|(k, v)| {
                    value(k);
                    value(v);
                });
                c.kept.borrow().iter().for_each(|(k, v)| {
                    value(k);
                    value(v);
                });
                out.push(Rc::as_ptr(&c.scope) as *const () as usize);
            }
            Live::Scope(s) => {
                s.vars.borrow().values().for_each(&mut value);
                if let Some(parent) = &s.parent {
                    out.push(Rc::as_ptr(parent) as *const () as usize);
                }
            }
            Live::Method(m) => {
                value(&m.receiver);
                value(&m.function);
            }
            Live::Native(n) => n.fields.borrow().iter().for_each(|(k, v)| {
                value(k);
                value(v);
            }),
            Live::Opaque(o) => held(&Value::Opaque(o.clone())).iter().for_each(&mut value),
        }
        out
    }

    /// Empties it, dropping its references.
    pub fn clear(&self) {
        match self {
            Live::List(l) => drop(std::mem::take(&mut *l.borrow_mut())),
            Live::Map(m) => drop(std::mem::take(&mut *m.borrow_mut())),
            Live::Object(o) => drop(std::mem::take(&mut *o.fields.borrow_mut())),
            Live::Class(c) => drop(std::mem::take(&mut *c.members.borrow_mut())),
            Live::Scope(s) => s.clear(),
            Live::Native(n) => drop(std::mem::take(&mut *n.fields.borrow_mut())),
            Live::Closure(c) => {
                drop(std::mem::take(&mut *c.fields.borrow_mut()));
                drop(std::mem::take(&mut *c.kept.borrow_mut()));
            }
            // Immutable; a cycle through one also runs through something
            // that is cleared.
            // A host value: what it holds is emptied through what else
            // the cycle runs through.
            Live::Tuple(_) | Live::Method(_) | Live::Opaque(_) => {}
        }
    }
}

fn address(v: &Value) -> Option<usize> {
    Some(match v {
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
    })
}
