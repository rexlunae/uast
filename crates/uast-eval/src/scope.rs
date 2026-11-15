use crate::interned::interned;
use crate::vars::Vars;
use crate::{Binding, Map, Value};
use rustc_hash::FxHashSet as HashSet;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The variables of one block, and the scope it is nested in.
#[derive(Default)]
pub struct Scope {
    pub(crate) vars: RefCell<Vars>,
    /// The variables of this scope that have no value now: reading one is
    /// an error, and assigning one binds it here again.
    unbound: RefCell<HashSet<Rc<str>>>,
    pub(crate) parent: Option<Rc<Scope>>,
    /// Whether it holds a namespace's members, which functions defined in
    /// it do not see as variables.
    pub(crate) members: bool,
    /// Whether it is a function call's own scope.
    pub(crate) call: bool,
    /// The map standing for this scope's variables (a module's `globals()`),
    /// while one is held: kept in step with them, as they are with it.
    namespace: RefCell<Option<Weak<RefCell<Map>>>>,
    /// Whether a reference to it was handed out of the evaluator, to a
    /// host that may have kept it where the collector does not look.
    lent: Cell<bool>,
}

impl Scope {
    pub fn root() -> Rc<Scope> {
        Rc::new(Scope::default())
    }

    pub fn child(parent: &Rc<Scope>) -> Rc<Scope> {
        Rc::new(Scope {
            vars: RefCell::default(),
            unbound: RefCell::default(),
            parent: Some(parent.clone()),
            members: false,
            call: false,
            namespace: RefCell::default(),
            lent: Cell::new(false),
        })
    }

    /// Notes that a reference to it is handed out of the evaluator.
    pub(crate) fn lend(&self) {
        self.lent.set(true);
    }

    /// Whether a reference to it was ever handed out of the evaluator.
    pub(crate) fn lent(&self) -> bool {
        self.lent.get()
    }

    /// A scope nested in `parent` for one turn of a loop, holding the
    /// loop's variable `name` when it has one: the scope `last` that a turn
    /// before left [`spent`](Self::spent), or a new one.
    pub(crate) fn turn(
        parent: &Rc<Scope>,
        last: Option<Rc<Scope>>,
        variable: Option<(&str, Value)>,
    ) -> Rc<Scope> {
        let scope = last.unwrap_or_else(|| Scope::child(parent));
        match variable {
            Some((name, value)) => scope.vars.borrow_mut().only(name, value),
            None => scope.vars.borrow_mut().only_nothing(),
        }
        scope
    }

    /// The scope of a loop's turn that is over, for the next turn to use,
    /// when nothing else holds it (no closure made in the turn, no map
    /// standing for its variables): what it held is dropped here, as it
    /// would be with the scope.
    pub(crate) fn spent(mut scope: Rc<Scope>) -> Option<Rc<Scope>> {
        let own = Rc::get_mut(&mut scope)?;
        own.vars.get_mut().spend();
        own.unbound.get_mut().clear();
        own.namespace.get_mut().take();
        Some(scope)
    }

    /// The scope of a call of a function that closed over `parent`.
    pub(crate) fn call(parent: &Rc<Scope>) -> Rc<Scope> {
        Rc::new(Scope {
            vars: RefCell::default(),
            unbound: RefCell::default(),
            parent: Some(parent.clone()),
            members: false,
            call: true,
            namespace: RefCell::default(),
            lent: Cell::new(false),
        })
    }

    /// A scope for a namespace's members, nested in `parent`.
    pub fn members(parent: &Rc<Scope>) -> Rc<Scope> {
        Rc::new(Scope {
            vars: RefCell::default(),
            unbound: RefCell::default(),
            parent: Some(parent.clone()),
            members: true,
            call: false,
            namespace: RefCell::default(),
            lent: Cell::new(false),
        })
    }

    /// The value of `name` here or in an enclosing scope.
    ///
    /// Code in a function does not see the members of a namespace the
    /// function was defined in (a class body's): those are read through
    /// the class or its objects.
    /// The outermost scope this one is nested in: its module's.
    pub fn outermost(&self) -> &Scope {
        let mut scope = self;
        while let Some(parent) = &scope.parent {
            scope = parent;
        }
        scope
    }

    pub fn lookup(&self, name: &str) -> Option<Value> {
        self.binding(name).and_then(Binding::value)
    }

    /// Like [`Scope::lookup`], but telling a variable of a function that
    /// has no value now ([`Binding::Unbound`] in the running function,
    /// [`Binding::UnboundFree`] in an enclosing one): reading it is an
    /// error, and nothing outside, the host's globals included, is read in
    /// its place. Outside functions such a variable lets the host's globals
    /// be read (`None`).
    pub fn binding(&self, name: &str) -> Option<Binding> {
        self.find(name, false)
    }

    ///
    /// A variable of a function or block that has no value hides any of the
    /// same name outside it, so reading it is an error; one of a namespace
    /// that has none yet lets the enclosing scope's be read.
    fn find(&self, name: &str, mut in_function: bool) -> Option<Binding> {
        // Scope by scope outward, in a loop: blocks nest as deeply as the
        // program does, and each has a scope.
        let mut scope = self;
        loop {
            if !(scope.members && in_function)
                && let Some(v) = scope.vars.borrow().get(name)
            {
                if !scope.unbound.borrow().contains(name) {
                    return Some(Binding::Value(v.clone()));
                }
                if !scope.members {
                    return scope.in_call().then_some(if in_function {
                        Binding::UnboundFree
                    } else {
                        Binding::Unbound
                    });
                }
            }
            in_function = in_function || scope.call;
            scope = scope.parent.as_deref()?;
        }
    }

    /// Whether this scope is a function call's or nested in one.
    fn in_call(&self) -> bool {
        let mut scope = self;
        loop {
            if scope.call {
                return true;
            }
            match scope.parent.as_deref() {
                Some(parent) => scope = parent,
                None => return false,
            }
        }
    }

    /// Binds `name` in this scope.
    pub fn define(&self, name: &str, value: Value) {
        self.rebound(name);
        // Only a scope a map stands for needs the value twice.
        let mirrored = self.namespace.borrow().is_some().then(|| value.clone());
        let mut vars = self.vars.borrow_mut();
        match vars.get_mut(name) {
            Some(slot) => *slot = value,
            None => vars.add(interned(name), value),
        }
        drop(vars);
        if mirrored.is_some() {
            self.mirror(name, mirrored);
        }
    }

    /// `name` has a value here again. Few scopes ever hold a variable
    /// without one, so the usual case is settled without hashing the name.
    fn rebound(&self, name: &str) {
        let mut unbound = self.unbound.borrow_mut();
        if !unbound.is_empty() {
            unbound.remove(name);
        }
    }

    /// The map that stands for this scope's variables, as a module's
    /// `globals()` does: the same map while it is held, and kept in step
    /// both ways (what is bound here is set there, and what is set there
    /// is bound here).
    pub fn namespace(self: &Rc<Self>) -> Rc<RefCell<Map>> {
        if let Some(map) = self.namespace.borrow().as_ref().and_then(Weak::upgrade) {
            return map;
        }
        let mut map = Map::new();
        for (name, value) in self.bindings() {
            if !name.starts_with('$') {
                map.insert_str(&name, value);
            }
        }
        map.link(self);
        let map = Rc::new(RefCell::new(map));
        *self.namespace.borrow_mut() = Some(Rc::downgrade(&map));
        map
    }

    /// Makes `map` the map standing for this scope's variables, as a
    /// module's namespace stands for the scope its code runs in: what is
    /// bound here from then on, by the module's code or by a function's
    /// `global`, is set there too.
    pub(crate) fn keep_namespace(&self, map: &Rc<RefCell<Map>>) {
        *self.namespace.borrow_mut() = Some(Rc::downgrade(map));
    }

    /// Sets (or, given no value, removes) `name` in the map standing for
    /// this scope, when one is held and is not being changed itself (which
    /// is what bound the name here).
    fn mirror(&self, name: &str, value: Option<Value>) {
        if name.starts_with('$') {
            return;
        }
        let Some(map) = self.namespace.borrow().as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let Ok(mut map) = map.try_borrow_mut() else {
            return;
        };
        map.set_unlinked(name, value);
    }

    /// Sets `name` where it is bound, or binds it in this scope when it is
    /// bound nowhere.
    pub fn bind(&self, name: &str, value: Value) {
        if let Some(value) = self.put(name, value) {
            self.define(name, value);
        }
    }

    /// Sets `name` where it is bound; false when it is bound nowhere.
    pub fn assign(&self, name: &str, value: Value) -> bool {
        self.put(name, value).is_none()
    }

    /// Sets `name` where it is bound, giving `value` back when it is bound
    /// nowhere.
    fn put(&self, name: &str, value: Value) -> Option<Value> {
        let mut in_function = false;
        let mut scope = self;
        loop {
            if !(scope.members && in_function)
                && let Some(slot) = scope.vars.borrow_mut().get_mut(name)
            {
                // Only a scope a map stands for needs the value twice.
                let mirrored = scope.namespace.borrow().is_some().then(|| value.clone());
                *slot = value;
                scope.rebound(name);
                if mirrored.is_some() {
                    scope.mirror(name, mirrored);
                }
                return None;
            }
            in_function = in_function || scope.call;
            match scope.parent.as_deref() {
                Some(parent) => scope = parent,
                None => return Some(value),
            }
        }
    }

    /// Leaves `name` without a value where an assignment would find it, or
    /// as a new variable of this scope when it is bound nowhere.
    pub fn unbind(&self, name: &str) {
        if !self.release(name, false) {
            self.define(name, Value::None);
            self.unbound.borrow_mut().insert(interned(name));
        }
    }

    fn release(&self, name: &str, mut in_function: bool) -> bool {
        let mut scope = self;
        loop {
            if !(scope.members && in_function)
                && let Some(slot) = scope.vars.borrow_mut().get_mut(name)
            {
                *slot = Value::None;
                scope.unbound.borrow_mut().insert(interned(name));
                scope.mirror(name, None);
                return true;
            }
            in_function = in_function || scope.call;
            match scope.parent.as_deref() {
                Some(parent) => scope = parent,
                None => return false,
            }
        }
    }

    /// The variables the code running in this scope has as its own, as
    /// Python's `locals()` gives them: this scope's and those of the
    /// scopes around it up to the function call (or module) it is in,
    /// innermost first where a name is in more than one.
    pub fn locals(&self) -> Vec<(Rc<str>, Value)> {
        let mut out: Vec<(Rc<str>, Value)> = vec![];
        let mut seen = std::collections::HashSet::new();
        let mut at = Some(self);
        let mut layers = vec![];
        while let Some(scope) = at {
            layers.push(scope.bindings());
            if scope.call || scope.members {
                break;
            }
            at = scope.parent.as_deref();
        }
        // Outermost first, so names come in the order they were bound.
        for layer in layers.into_iter().rev() {
            for (name, value) in layer {
                if seen.insert(name.clone()) {
                    out.push((name, value));
                } else if let Some(slot) = out.iter_mut().find(|(n, _)| *n == name) {
                    slot.1 = value;
                }
            }
        }
        out
    }

    /// The outermost scope it is in: its module's, wherever it runs.
    pub fn module_scope(self: &Rc<Self>) -> Rc<Scope> {
        let mut at = self.clone();
        while let Some(parent) = at.parent.clone() {
            at = parent;
        }
        at
    }

    /// The module's top-level scope, when code running in this scope runs
    /// at module level (not in a function call or a class body, perhaps in
    /// a scope of its own under the module's, as `eval` code does).
    pub fn module_level(self: &Rc<Self>) -> Option<Rc<Scope>> {
        let mut at = self.clone();
        loop {
            if at.call || at.members {
                return None;
            }
            match at.parent.clone() {
                Some(parent) => at = parent,
                None => return Some(at),
            }
        }
    }

    /// Whether this scope holds a namespace's members (a class body's).
    pub fn is_members(&self) -> bool {
        self.members
    }

    /// The scope holding the members of the namespace (class body) this
    /// scope runs in: itself, or the nearest one around it with no
    /// function between.
    pub fn members_scope(&self) -> Option<&Scope> {
        let mut scope = self;
        loop {
            if scope.members {
                return Some(scope);
            }
            if scope.call {
                return None;
            }
            scope = scope.parent.as_deref()?;
        }
    }

    /// Unbinds `name` in the nearest scope outside the namespace (class
    /// body) this scope is in that is not itself a namespace, as `del` of a
    /// name a class body declares `nonlocal` does. False, changing nothing,
    /// when no such scope has it with a value.
    pub fn unbind_outside_members(self: &Rc<Self>, name: &str) -> bool {
        let mut at = Some(self.clone());
        let mut outside = false;
        while let Some(scope) = at {
            if scope.members {
                outside = true;
            } else if outside && scope.holds(name) {
                // The nearest variable of that name is the one, bound or not.
                if !scope.bound_here(name) {
                    return false;
                }
                if let Some(slot) = scope.vars.borrow_mut().get_mut(name) {
                    *slot = Value::None;
                }
                scope.unbound.borrow_mut().insert(interned(name));
                return true;
            }
            at = scope.parent.clone();
        }
        false
    }

    /// Whether `name` is a variable of this scope itself with a value.
    pub fn bound_here(&self, name: &str) -> bool {
        self.vars.borrow().contains(name) && !self.unbound.borrow().contains(name)
    }

    /// Whether `name` is a variable of this scope itself, bound or not.
    pub fn holds(&self, name: &str) -> bool {
        self.vars.borrow().contains(name)
    }

    /// The variables bound in this scope itself, in the order they were
    /// first bound.
    pub fn bindings(&self) -> Vec<(Rc<str>, Value)> {
        let vars = self.vars.borrow();
        let unbound = self.unbound.borrow();
        vars.iter()
            .filter(|(name, _)| !unbound.contains(*name))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    }

    /// Drops every variable, breaking cycles through closures made here.
    pub(crate) fn clear(&self) {
        let vars = match self.vars.try_borrow_mut() {
            Ok(mut vars) => std::mem::take(&mut *vars),
            Err(_) => return,
        };
        if let Ok(mut unbound) = self.unbound.try_borrow_mut() {
            unbound.clear();
        }
        drop(vars);
    }
}
