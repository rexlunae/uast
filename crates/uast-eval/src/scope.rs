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
    /// Whether it holds a namespace's members, which functions defined in
    /// it do not see as variables.
    pub(crate) members: bool,
    /// Whether it is a function call's own scope.
    pub(crate) call: bool,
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
            members: false,
            call: false,
        })
    }

    /// The scope of a call of a function that closed over `parent`.
    pub(crate) fn call(parent: &Rc<Scope>) -> Rc<Scope> {
        Rc::new(Scope {
            vars: RefCell::default(),
            order: RefCell::default(),
            parent: Some(parent.clone()),
            members: false,
            call: true,
        })
    }

    /// A scope for a namespace's members, nested in `parent`.
    pub(crate) fn members(parent: &Rc<Scope>) -> Rc<Scope> {
        Rc::new(Scope {
            vars: RefCell::default(),
            order: RefCell::default(),
            parent: Some(parent.clone()),
            members: true,
            call: false,
        })
    }

    /// The value of `name` here or in an enclosing scope.
    ///
    /// Code in a function does not see the members of a namespace the
    /// function was defined in (a class body's): those are read through
    /// the class or its objects.
    pub fn lookup(&self, name: &str) -> Option<Value> {
        self.find(name, false)
    }

    fn find(&self, name: &str, in_function: bool) -> Option<Value> {
        if !(self.members && in_function)
            && let Some(v) = self.vars.borrow().get(name)
        {
            return Some(v.clone());
        }
        self.parent.as_ref()?.find(name, in_function || self.call)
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
        self.set(name, value, false)
    }

    fn set(&self, name: &str, value: Value, in_function: bool) -> bool {
        if !(self.members && in_function)
            && let Some(slot) = self.vars.borrow_mut().get_mut(name)
        {
            *slot = value;
            return true;
        }
        match &self.parent {
            Some(parent) => parent.set(name, value, in_function || self.call),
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
