use crate::edge::Edge;
use crate::{
    Accessor, BoundMethod, Class, Closure, Cursor, Generator, Host, Map, Native, Object, Scope,
    Value,
};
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

    /// What it refers to, each reference given to `out` once; what a host
    /// value holds is asked of `host`. `out` answers whether what is
    /// referred to is a value the collector watches: a map of fields that
    /// is not has its entries given as its owner's. `None` when its
    /// contents are borrowed for changing now, so that they cannot be read.
    pub fn edges(
        &self,
        host: &mut dyn Host,
        out: &mut dyn FnMut(&mut dyn Host, Edge) -> bool,
    ) -> Option<()> {
        match self {
            Live::List(l) => {
                for v in l.try_borrow().ok()?.iter() {
                    out(host, Edge::Value(v));
                }
            }
            Live::Map(m) => {
                for (k, v) in m.try_borrow().ok()?.iter() {
                    out(host, Edge::Value(k));
                    out(host, Edge::Value(v));
                }
            }
            Live::Tuple(t) => {
                for v in t.iter() {
                    out(host, Edge::Value(v));
                }
                if let Some(kept) = host.kept_with(t) {
                    out(host, Edge::Value(&kept));
                }
            }
            Live::Object(o) => {
                if !out(host, Edge::Fields(&o.fields)) {
                    for (k, v) in o.fields.try_borrow().ok()?.iter() {
                        out(host, Edge::Value(k));
                        out(host, Edge::Value(v));
                    }
                }
                if let Some(state) = o.host_state.get() {
                    state.values(&mut |v| {
                        out(host, Edge::Value(v));
                    });
                }
                out(host, Edge::Class(&o.class));
            }
            Live::Class(c) => {
                for (k, v) in c.members.try_borrow().ok()?.iter() {
                    out(host, Edge::Value(k));
                    out(host, Edge::Value(v));
                }
                for base in &c.bases {
                    out(host, Edge::Class(base));
                }
            }
            Live::Closure(c) => {
                if !out(host, Edge::Fields(&c.fields)) {
                    for (k, v) in c.fields.try_borrow().ok()?.iter() {
                        out(host, Edge::Value(k));
                        out(host, Edge::Value(v));
                    }
                }
                for (k, v) in c.kept.try_borrow().ok()?.iter() {
                    out(host, Edge::Value(k));
                    out(host, Edge::Value(v));
                }
                out(host, Edge::Scope(&c.scope));
            }
            Live::Scope(s) => {
                for v in s.vars.try_borrow().ok()?.values() {
                    out(host, Edge::Value(v));
                }
                if let Some(parent) = &s.parent {
                    out(host, Edge::Scope(parent));
                }
            }
            Live::Method(m) => {
                out(host, Edge::Value(&m.receiver));
                out(host, Edge::Value(&m.function));
            }
            Live::Native(n) => {
                for (k, v) in n.fields.try_borrow().ok()?.iter() {
                    out(host, Edge::Value(k));
                    out(host, Edge::Value(v));
                }
                if let Some(held) = &n.held {
                    out(host, Edge::Value(held));
                }
            }
            Live::Opaque(o) => {
                if let Some(accessor) = o.downcast_ref::<Accessor>() {
                    for v in [&accessor.get, &accessor.set, &accessor.delete]
                        .into_iter()
                        .flatten()
                    {
                        out(host, Edge::Value(v));
                    }
                    out(host, Edge::Value(&accessor.doc));
                    return Some(());
                }
                if let Some(generator) = o.downcast_ref::<Generator>() {
                    return generator.edges(&mut |edge| {
                        out(host, edge);
                    });
                }
                if let Some(lazy) = o.downcast_ref::<crate::Lazy>() {
                    lazy.held(&mut |value| {
                        out(host, Edge::Value(value));
                    });
                    return Some(());
                }
                if let Some(cursor) = o.downcast_ref::<Cursor>() {
                    if let Some(list) = cursor.list() {
                        out(host, Edge::Value(&Value::List(list)));
                    }
                    return Some(());
                }
                let held = host.held(&Value::Opaque(o.clone())).unwrap_or_default();
                for v in &held {
                    out(host, Edge::Value(v));
                }
            }
        }
        Some(())
    }

    /// Empties it, dropping its references; one whose contents are
    /// borrowed now is left as it is.
    pub fn clear(&self) {
        match self {
            Live::List(l) => drop(l.try_borrow_mut().map(|mut l| std::mem::take(&mut *l))),
            Live::Map(m) => drop(m.try_borrow_mut().map(|mut m| std::mem::take(&mut *m))),
            Live::Object(o) => {
                drop(
                    o.fields
                        .try_borrow_mut()
                        .map(|mut f| std::mem::take(&mut *f)),
                );
                if let Some(state) = o.host_state.get() {
                    state.clear();
                }
            }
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
            // A stopped generator nothing reaches is never resumed: the
            // loops its body is in can hold the generator itself with
            // nothing between that is cleared (the rest of a tuple).
            Live::Opaque(o) if o.is::<Generator>() => {
                if let Some(generator) = o.downcast_ref::<Generator>() {
                    generator.end_loop(0);
                }
            }
            // Immutable; a cycle through one also runs through something
            // that is cleared.
            // A host value: what it holds is emptied through what else
            // the cycle runs through.
            Live::Tuple(_) | Live::Method(_) | Live::Opaque(_) => {}
        }
    }
}
