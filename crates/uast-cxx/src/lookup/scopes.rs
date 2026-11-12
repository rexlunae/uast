use super::{Meaning, Scope, ScopeId, ScopeKind};
use std::rc::Rc;

pub struct Scopes {
    scopes: Vec<Scope>,
    pub current: ScopeId,
    /// Scopes whose names are still seen after the current one's: where a
    /// member declared out of its class (`template <class A> void X<T>::f(A)`)
    /// is written, whose template parameters its class's scope does not
    /// reach.
    pub fallback: Vec<ScopeId>,
}

impl std::ops::Index<ScopeId> for Scopes {
    type Output = Scope;

    fn index(&self, id: ScopeId) -> &Scope {
        &self.scopes[id.0]
    }
}

impl std::ops::IndexMut<ScopeId> for Scopes {
    fn index_mut(&mut self, id: ScopeId) -> &mut Scope {
        &mut self.scopes[id.0]
    }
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
            current: ScopeId::GLOBAL,
            fallback: vec![],
        }
    }

    /// Enters a new scope inside the current one.
    pub fn push(&mut self, kind: ScopeKind) -> ScopeId {
        let id = ScopeId(self.scopes.len());
        self.scopes.push(Scope::new(kind, Some(self.current)));
        self.current = id;
        id
    }

    /// Enters the named namespace or class `name` of the current scope,
    /// making it when it is new.
    pub fn enter_named(&mut self, name: &Rc<str>, kind: ScopeKind) -> ScopeId {
        let id = match self[self.current].children.get(name) {
            Some(&id) => id,
            None => {
                let id = ScopeId(self.scopes.len());
                self.scopes.push(Scope::new(kind, Some(self.current)));
                let current = self.current;
                self[current].children.insert(name.clone(), id);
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
        if let Some(parent) = self[self.current].parent {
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
        while matches!(self[s].kind, ScopeKind::Template | ScopeKind::Function) {
            match self[s].parent {
                Some(p) => s = p,
                None => break,
            }
        }
        s
    }

    /// Declares `name` in the scope `in`.
    pub fn declare_in(&mut self, in_: ScopeId, name: &Rc<str>, update: impl FnOnce(&mut Meaning)) {
        update(self[in_].names.entry(name.clone()).or_default());
    }

    /// The meaning of `name` in scope `id`, with its inline namespaces,
    /// (for a class) its bases, and, when it has no member of the name, the
    /// namespaces it uses, transitively.
    pub fn find_in(&self, id: ScopeId, name: &str) -> Option<Meaning> {
        self.find_in_seen(id, name, &mut vec![])
    }

    fn find_in_seen(&self, id: ScopeId, name: &str, seen: &mut Vec<ScopeId>) -> Option<Meaning> {
        if seen.contains(&id) {
            return None;
        }
        seen.push(id);
        let scope = &self[id];
        if let Some(m) = scope.names.get(name) {
            return Some(*m);
        }
        if let Some(&child) = scope.children.get(name) {
            return Some(Meaning {
                namespace: self[child].kind == ScopeKind::Namespace,
                ty: self[child].kind == ScopeKind::Class,
                ..Meaning::default()
            });
        }
        for &inner in scope.inline.iter().chain(&scope.bases) {
            if let Some(m) = self.find_in_seen(inner, name, seen) {
                return Some(m);
            }
        }
        // Not a member: the namespaces it uses, and those they use.
        for &used in &scope.using {
            if let Some(m) = self.find_in_seen(used, name, seen) {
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
        let scope = &self[id];
        if let Some(&child) = scope.children.get(name) {
            return Some(child);
        }
        for &inner in scope.inline.iter().chain(&scope.bases) {
            if let Some(c) = self.child_in_seen(inner, name, seen) {
                return Some(c);
            }
        }
        // A type it declares that is not a scope hides those of the
        // namespaces it uses; a value does not, as names before `::` are
        // only types and namespaces.
        if scope.names.get(name).is_some_and(|m| m.ty) {
            return None;
        }
        for &used in &scope.using {
            if let Some(c) = self.child_in_seen(used, name, seen) {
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
            for &used in &self[id].using {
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
            .flat_map(|start| std::iter::successors(Some(start), |&id| self[id].parent))
    }

    /// Unqualified lookup of a namespace or class named `name`.
    pub fn lookup_scope(&self, name: &str) -> Option<ScopeId> {
        for id in self.chain() {
            if let Some(c) = self.child_in(id, name) {
                return Some(c);
            }
            if self[id].names.get(name).is_some_and(|m| m.ty) {
                // Declared here as a type that is not a known scope (a
                // template parameter, a typedef of one): not known. A
                // value of the name is passed over, as lookup before `::`
                // does.
                return None;
            }
            for &used in &self[id].using {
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
        self.chain().any(|id| self[id].open)
    }
}
