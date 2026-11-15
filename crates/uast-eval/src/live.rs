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
    /// what a host value holds, pushed onto `out`. `None` when its
    /// contents are borrowed for changing now, so that they cannot be read.
    pub fn edges(
        &self,
        held: &mut dyn FnMut(&Value) -> Vec<Value>,
        out: &mut Vec<usize>,
    ) -> Option<()> {
        let mut value = |v: &Value| {
            if let Some(a) = address(v) {
                out.push(a);
            }
        };
        match self {
            Live::List(l) => l.try_borrow().ok()?.iter().for_each(&mut value),
            Live::Map(m) => m.try_borrow().ok()?.iter().for_each(|(k, v)| {
                value(k);
                value(v);
            }),
            Live::Tuple(t) => t.iter().for_each(&mut value),
            Live::Object(o) => {
                o.fields.try_borrow().ok()?.iter().for_each(|(k, v)| {
                    value(k);
                    value(v);
                });
                out.push(Rc::as_ptr(&o.class) as *const () as usize);
            }
            Live::Class(c) => {
                c.members.try_borrow().ok()?.iter().for_each(|(k, v)| {
                    value(k);
                    value(v);
                });
                for base in &c.bases {
                    out.push(Rc::as_ptr(base) as *const () as usize);
                }
            }
            Live::Closure(c) => {
                let fields = c.fields.try_borrow().ok()?;
                let kept = c.kept.try_borrow().ok()?;
                fields.iter().chain(kept.iter()).for_each(|(k, v)| {
                    value(k);
                    value(v);
                });
                out.push(Rc::as_ptr(&c.scope) as *const () as usize);
            }
            Live::Scope(s) => {
                s.vars.try_borrow().ok()?.values().for_each(&mut value);
                if let Some(parent) = &s.parent {
                    out.push(Rc::as_ptr(parent) as *const () as usize);
                }
            }
            Live::Method(m) => {
                value(&m.receiver);
                value(&m.function);
            }
            Live::Native(n) => n.fields.try_borrow().ok()?.iter().for_each(|(k, v)| {
                value(k);
                value(v);
            }),
            Live::Opaque(o) => held(&Value::Opaque(o.clone())).iter().for_each(&mut value),
        }
        Some(())
    }

    /// Empties it, dropping its references; one whose contents are
    /// borrowed now is left as it is.
    pub fn clear(&self) {
        match self {
            Live::List(l) => drop(l.try_borrow_mut().map(|mut l| std::mem::take(&mut *l))),
            Live::Map(m) => drop(m.try_borrow_mut().map(|mut m| std::mem::take(&mut *m))),
            Live::Object(o) => drop(
                o.fields
                    .try_borrow_mut()
                    .map(|mut f| std::mem::take(&mut *f)),
            ),
            Live::Class(c) => drop(
                c.members
                    .try_borrow_mut()
                    .map(|mut m| std::mem::take(&mut *m)),
            ),
            Live::Scope(s) => s.clear(),
            Live::Native(n) => drop(
                n.fields
                    .try_borrow_mut()
                    .map(|mut f| std::mem::take(&mut *f)),
            ),
            Live::Closure(c) => {
                drop(
                    c.fields
                        .try_borrow_mut()
                        .map(|mut f| std::mem::take(&mut *f)),
                );
                drop(c.kept.try_borrow_mut().map(|mut k| std::mem::take(&mut *k)));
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
