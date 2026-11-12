//! What the parser knows of the names declared so far: enough to tell a
//! type from a value and a template's `<` from less-than, as C++ needs.

use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateKind {
    /// A class or alias template: `X<int>` is a type.
    Type,
    /// A function or variable template: `f<int>` is a value.
    Value,
    Concept,
}

/// What a name declared in a scope is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Meaning {
    pub ty: bool,
    pub value: bool,
    pub template: Option<TemplateKind>,
    pub namespace: bool,
}

impl Meaning {
    pub fn is_type(&self) -> bool {
        (self.ty && !self.value) || self.template == Some(TemplateKind::Type)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeKind {
    Namespace,
    Class,
    /// A template's parameters.
    Template,
    Enum,
    /// A function's parameters.
    Function,
}

pub type ScopeId = usize;

#[derive(Debug)]
pub struct Scope {
    pub kind: ScopeKind,
    pub parent: Option<ScopeId>,
    pub names: HashMap<Rc<str>, Meaning>,
    /// Named namespaces and classes declared in it.
    pub children: HashMap<Rc<str>, ScopeId>,
    /// Namespaces whose names it sees (`using namespace`, inline
    /// namespaces).
    pub using: Vec<ScopeId>,
    /// Inline namespaces, whose members are also its members.
    pub inline: Vec<ScopeId>,
    /// The scopes of a class's bases, as far as they are known.
    pub bases: Vec<ScopeId>,
    /// A class whose bases include one not known (a template parameter):
    /// a name not found in it may still be one of its members.
    pub open: bool,
}

pub struct Scopes {
    pub scopes: Vec<Scope>,
    pub current: ScopeId,
    /// Scopes whose names are still seen after the current one's: where a
    /// member declared out of its class (`template <class A> void X<T>::f(A)`)
    /// is written, whose template parameters its class's scope does not
    /// reach.
    pub fallback: Vec<ScopeId>,
}

impl Default for Scopes {
    fn default() -> Self {
        Self::new()
    }
}

impl Scopes {
    pub fn new() -> Self {
        Self {
            scopes: vec![Scope::new(ScopeKind::Namespace, None)],
            current: 0,
            fallback: vec![],
        }
    }

    /// Enters a new scope inside the current one.
    pub fn push(&mut self, kind: ScopeKind) -> ScopeId {
        let id = self.scopes.len();
        self.scopes.push(Scope::new(kind, Some(self.current)));
        self.current = id;
        id
    }

    /// Enters the named namespace or class `name` of the current scope,
    /// making it when it is new.
    pub fn enter_named(&mut self, name: &Rc<str>, kind: ScopeKind) -> ScopeId {
        let id = match self.scopes[self.current].children.get(name) {
            Some(&id) => id,
            None => {
                let id = self.scopes.len();
                self.scopes.push(Scope::new(kind, Some(self.current)));
                self.scopes[self.current].children.insert(name.clone(), id);
                id
            }
        };
        self.current = id;
        id
    }

    /// Enters an existing scope (a class's, to declare its members out of
    /// line).
    pub fn enter(&mut self, id: ScopeId) -> ScopeId {
        let before = self.current;
        self.current = id;
        before
    }

    pub fn pop(&mut self) {
        if let Some(parent) = self.scopes[self.current].parent {
            self.current = parent;
        }
    }

    pub fn declare(&mut self, name: &Rc<str>, update: impl FnOnce(&mut Meaning)) {
        let target = self.declaring_scope();
        self.declare_in(target, name, update);
    }

    /// Where a declaration in the current scope goes: past a template's
    /// parameter scope to the scope the template is declared in.
    pub fn declaring_scope(&self) -> ScopeId {
        let mut s = self.current;
        while matches!(
            self.scopes[s].kind,
            ScopeKind::Template | ScopeKind::Function
        ) {
            match self.scopes[s].parent {
                Some(p) => s = p,
                None => break,
            }
        }
        s
    }

    /// Declares `name` in the scope `in`.
    pub fn declare_in(&mut self, in_: ScopeId, name: &Rc<str>, update: impl FnOnce(&mut Meaning)) {
        update(self.scopes[in_].names.entry(name.clone()).or_default());
    }

    /// The meaning of `name` in scope `id` alone, with its inline
    /// namespaces and (for a class) its bases.
    pub fn find_in(&self, id: ScopeId, name: &str) -> Option<Meaning> {
        self.find_in_seen(id, name, &mut vec![])
    }

    fn find_in_seen(&self, id: ScopeId, name: &str, seen: &mut Vec<ScopeId>) -> Option<Meaning> {
        if seen.contains(&id) {
            return None;
        }
        seen.push(id);
        let scope = &self.scopes[id];
        if let Some(m) = scope.names.get(name) {
            return Some(*m);
        }
        if let Some(&child) = scope.children.get(name) {
            return Some(Meaning {
                namespace: self.scopes[child].kind == ScopeKind::Namespace,
                ty: self.scopes[child].kind == ScopeKind::Class,
                ..Meaning::default()
            });
        }
        for &inner in scope.inline.iter().chain(&scope.bases) {
            if let Some(m) = self.find_in_seen(inner, name, seen) {
                return Some(m);
            }
        }
        None
    }

    /// The scope named `name` (a namespace or class) seen from `id`, as
    /// `find_in` looks.
    pub fn child_in(&self, id: ScopeId, name: &str) -> Option<ScopeId> {
        self.child_in_seen(id, name, &mut vec![])
    }

    fn child_in_seen(&self, id: ScopeId, name: &str, seen: &mut Vec<ScopeId>) -> Option<ScopeId> {
        if seen.contains(&id) {
            return None;
        }
        seen.push(id);
        let scope = &self.scopes[id];
        if let Some(&child) = scope.children.get(name) {
            return Some(child);
        }
        for &inner in scope.inline.iter().chain(&scope.bases) {
            if let Some(c) = self.child_in_seen(inner, name, seen) {
                return Some(c);
            }
        }
        None
    }

    /// Unqualified lookup of `name` from the current scope outwards,
    /// through the namespaces each scope uses.
    pub fn lookup(&self, name: &str) -> Option<(ScopeId, Meaning)> {
        for id in self.chain() {
            if let Some(m) = self.find_in(id, name) {
                return Some((id, m));
            }
            for &used in &self.scopes[id].using {
                if let Some(m) = self.find_in(used, name) {
                    return Some((used, m));
                }
            }
        }
        None
    }

    /// The scopes unqualified lookup goes through, innermost first: the
    /// current one and those around it, then each fallback's.
    fn chain(&self) -> impl Iterator<Item = ScopeId> + '_ {
        std::iter::once(self.current)
            .chain(self.fallback.iter().rev().copied())
            .flat_map(|start| std::iter::successors(Some(start), |&id| self.scopes[id].parent))
    }

    /// Unqualified lookup of a namespace or class named `name`.
    pub fn lookup_scope(&self, name: &str) -> Option<ScopeId> {
        for id in self.chain() {
            if let Some(c) = self.child_in(id, name) {
                return Some(c);
            }
            if self.scopes[id].names.get(name).is_some_and(|m| m.ty) {
                // Declared here as a type that is not a known scope (a
                // template parameter, a typedef of one): not known. A
                // value of the name is passed over, as lookup before `::`
                // does.
                return None;
            }
            for &used in &self.scopes[id].using {
                if let Some(c) = self.child_in(used, name) {
                    return Some(c);
                }
            }
        }
        None
    }

    /// Whether the current scope, or one around it, is a class whose bases
    /// are not all known: a name not found may be one of their members.
    pub fn in_open_class(&self) -> bool {
        self.chain().any(|id| self.scopes[id].open)
    }
}

impl Scope {
    fn new(kind: ScopeKind, parent: Option<ScopeId>) -> Self {
        Self {
            kind,
            parent,
            names: HashMap::new(),
            children: HashMap::new(),
            using: vec![],
            inline: vec![],
            bases: vec![],
            open: false,
        }
    }
}
