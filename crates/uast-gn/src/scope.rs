use crate::{
    scope_data::ScopeData,
    template::Template,
    value::{Members, Value},
};
use std::{cell::RefCell, rc::Rc};

/// A scope that code runs in: its variables, templates and target defaults,
/// and the scope it is nested in.
#[derive(Clone, Default)]
pub(crate) struct Scope(pub Rc<RefCell<ScopeData>>);

impl Scope {
    pub fn new(parent: Option<Scope>) -> Self {
        Self(Rc::new(RefCell::new(ScopeData {
            parent,
            ..ScopeData::default()
        })))
    }

    /// A child of this scope.
    pub fn child(&self) -> Self {
        Self::new(Some(self.clone()))
    }

    /// The value of `name` here or in an enclosing scope.
    pub fn get(&self, name: &str) -> Option<Value> {
        let mut scope = self.clone();
        loop {
            let next = {
                let data = scope.0.borrow();
                if let Some(value) = data.vars.get(name) {
                    return Some(value.clone());
                }
                data.parent.clone()
            };
            scope = next?;
        }
    }

    /// The value of `name` in this scope itself.
    pub fn get_own(&self, name: &str) -> Option<Value> {
        self.0.borrow().vars.get(name).cloned()
    }

    pub fn set(&self, name: &str, value: Value) {
        self.0.borrow_mut().vars.insert(Rc::from(name), value);
    }

    pub fn remove(&self, name: &str) -> Option<Value> {
        self.0.borrow_mut().vars.remove(name)
    }

    pub fn template(&self, name: &str) -> Option<Rc<Template>> {
        let mut scope = self.clone();
        loop {
            let next = {
                let data = scope.0.borrow();
                if let Some(t) = data.templates.get(name) {
                    return Some(t.clone());
                }
                data.parent.clone()
            };
            scope = next?;
        }
    }

    pub fn defaults(&self, name: &str) -> Option<Rc<Members>> {
        let mut scope = self.clone();
        loop {
            let next = {
                let data = scope.0.borrow();
                if let Some(d) = data.defaults.get(name) {
                    return Some(d.clone());
                }
                data.parent.clone()
            };
            scope = next?;
        }
    }

    /// The variables of this scope itself, as a scope value.
    pub fn members(&self) -> Members {
        self.0
            .borrow()
            .vars
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}
