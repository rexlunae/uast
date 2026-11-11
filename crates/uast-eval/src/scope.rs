use crate::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The variables of one block, and the scope it is nested in.
#[derive(Default)]
pub struct Scope {
    pub(crate) vars: RefCell<HashMap<Rc<str>, Value>>,
    /// The names bound here, in the order they were first bound.
    order: RefCell<Vec<Rc<str>>>,
    pub(crate) parent: Option<Rc<Scope>>,
}

impl Scope {
    pub fn root() -> Rc<Scope> {
        Rc::new(Scope::default())
    }

    pub fn child(parent: &Rc<Scope>) -> Rc<Scope> {
        Rc::new(Scope {
            vars: RefCell::default(),
            order: RefCell::default(),
            parent: Some(parent.clone()),
        })
    }

    /// The value of `name` here or in an enclosing scope.
    pub fn lookup(&self, name: &str) -> Option<Value> {
        if let Some(v) = self.vars.borrow().get(name) {
            return Some(v.clone());
        }
        self.parent.as_ref()?.lookup(name)
    }

    /// Binds `name` in this scope.
    pub fn define(&self, name: &str, value: Value) {
        let mut vars = self.vars.borrow_mut();
        match vars.get_mut(name) {
            Some(slot) => *slot = value,
            None => {
                let name: Rc<str> = Rc::from(name);
                self.order.borrow_mut().push(name.clone());
                vars.insert(name, value);
            }
        }
    }

    /// Sets `name` where it is bound; false when it is bound nowhere.
    pub fn assign(&self, name: &str, value: Value) -> bool {
        if let Some(slot) = self.vars.borrow_mut().get_mut(name) {
            *slot = value;
            return true;
        }
        match &self.parent {
            Some(parent) => parent.assign(name, value),
            None => false,
        }
    }

    /// The variables bound in this scope itself, in the order they were
    /// first bound.
    pub fn bindings(&self) -> Vec<(Rc<str>, Value)> {
        let vars = self.vars.borrow();
        self.order
            .borrow()
            .iter()
            .map(|name| (name.clone(), vars[name].clone()))
            .collect()
    }

    /// Drops every variable, breaking cycles through closures made here.
    pub(crate) fn clear(&self) {
        let vars = std::mem::take(&mut *self.vars.borrow_mut());
        self.order.borrow_mut().clear();
        drop(vars);
    }
}
