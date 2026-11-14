//! Functions defined out of the class or namespace that declares them:
//! each definition's body, parameter names and template headers go to
//! the declaration it defines, so that a call of the declaration, and of
//! the declaration's copy in a class template's specialization, runs it.

use std::rc::Rc;

use super::{EntityId, EntityKind, Sema};
use crate::syntax::{Definition, TypeName};

impl Sema {
    /// Gives each function defined out of its scope's declarations its
    /// definition, or makes the definition a member when nothing declares
    /// it there.
    pub(crate) fn attach_definitions(&mut self) {
        for def in std::mem::take(&mut self.out_of_class) {
            let owner = self.entity(def).parent.expect("a scope");
            let name = self.entity(def).name.clone();
            let key = self.scope_key(owner);
            let declared: Vec<EntityId> = self
                .scopes
                .get(&key)
                .and_then(|t| t.names.get(&name))
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|g| match &self.entity(*g).kind {
                    EntityKind::Function(f) => !matches!(f.definition, Definition::Body(_)),
                    _ => false,
                })
                .collect();
            let signature = self.signature(def);
            let mut found = None;
            for g in &declared {
                if self.signature(*g) == signature {
                    found = Some(*g);
                    break;
                }
            }
            match found {
                Some(decl) => self.attach(def, decl),
                None => {
                    // Declared nowhere else: the definition is the member.
                    self.entity_mut(owner).children.push(def);
                    if let Some(t) = self.scopes.get_mut(&key) {
                        t.add(&name, def);
                    }
                }
            }
        }
    }

    /// Gives declaration `decl` the definition `def`: its body, its
    /// parameters' names (the declaration's default arguments kept) and
    /// its template headers.
    fn attach(&mut self, def: EntityId, decl: EntityId) {
        let EntityKind::Function(given) = self.entity(def).kind.clone() else {
            return;
        };
        let EntityKind::Function(mut f) = self.entity(decl).kind.clone() else {
            return;
        };
        let ty = match (&*given.ty, &*f.ty) {
            (TypeName::Function(written), TypeName::Function(declared)) => {
                let mut ft = written.clone();
                for (p, q) in ft.parameters.iter_mut().zip(declared.parameters.iter()) {
                    if p.default.is_none() {
                        p.default = q.default.clone();
                    }
                }
                TypeName::Function(ft)
            }
            _ => (*given.ty).clone(),
        };
        f.ty = Rc::new(ty);
        f.definition = given.definition.clone();
        f.parameters = given.parameters.clone();
        for q in given.parameters.iter().flatten() {
            self.entity_mut(*q).parent = Some(decl);
        }
        if let Some(header) = self.outer_parameters.remove(&def) {
            self.outer_parameters.insert(decl, header);
        }
        if let Some(written_in) = self.lexical.remove(&def) {
            self.lexical.insert(decl, written_in);
        }
        self.entity_mut(decl).kind = EntityKind::Function(f);
    }
}

impl Sema {
    /// The alias a function body declares at token `at`, made once and
    /// found in the function's scope from then on.
    pub(crate) fn local_alias(
        &mut self,
        at: usize,
        name: Rc<str>,
        ty: TypeName,
        scope: EntityId,
    ) -> EntityId {
        if let Some(id) = self
            .scopes
            .get(&scope)
            .and_then(|t| t.names.get(&name))
            .and_then(|ids| ids.iter().copied().find(|i| self.entity(*i).at == Some(at)))
        {
            return id;
        }
        let id = self.push(super::Entity {
            kind: EntityKind::Alias(Box::new(super::Alias {
                ty: Rc::new(ty),
                using: true,
                parameters: None,
            })),
            name: name.clone(),
            parent: Some(scope),
            at: Some(at),
            attributes: Rc::from(Vec::new()),
            children: vec![],
            pattern: None,
        });
        self.scopes.entry(scope).or_default().add(&name, id);
        id
    }
}
