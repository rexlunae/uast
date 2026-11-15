//! The constructors a class inherits through `using Base::Base;`, found
//! for overload resolution, conversions and lowering alike.

use super::{EntityId, EntityKind, FunctionKind, Sema, Type, TypeId};
use crate::syntax::{TypeName, UnqualifiedName};

impl Sema {
    /// The class type `t` is, defined, with its members made.
    fn defined_class(&mut self, t: TypeId) -> Option<EntityId> {
        let c = self.canonical(t);
        let u = self.unqualified(c);
        let r = self.record_of(u)?;
        let def = self.definition(r)?;
        self.instantiate_members(def);
        Some(def)
    }

    /// The constructors class `def` declares.
    pub(crate) fn declared_constructor_functions(&mut self, def: EntityId) -> Vec<EntityId> {
        self.instantiate_members(def);
        self.entity(def)
            .children
            .clone()
            .into_iter()
            .filter(|c| {
                matches!(&self.entity(*c).kind,
                    EntityKind::Function(f) if f.kind == FunctionKind::Constructor)
            })
            .collect()
    }

    /// The constructors class `def` inherits, each with the direct base
    /// it comes through: that base's own and those it inherits in turn,
    /// less those a constructor `def` declares hides.
    pub(crate) fn inherited_constructors(&mut self, def: EntityId) -> Vec<(EntityId, EntityId)> {
        self.instantiate_members(def);
        let mut out = vec![];
        let bases: Vec<EntityId> = self
            .bases(def)
            .iter()
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|b| self.defined_class(b))
            .collect();
        for u in self.entity(def).children.clone() {
            if !super::inherits_constructors(self, u) {
                continue;
            }
            let Some(via) = self.inherited_base(u, &bases) else {
                continue;
            };
            for f in self.declared_constructor_functions(via) {
                out.push((f, via));
            }
            for (f, _) in self.inherited_constructors(via) {
                out.push((f, via));
            }
        }
        // A constructor declared with the same parameters hides one
        // inherited, both templates or neither.
        let own: Vec<(bool, Option<Vec<TypeId>>)> = self
            .declared_constructor_functions(def)
            .into_iter()
            .map(|c| self.constructor_signature(c))
            .collect();
        out.retain(|(f, _)| {
            let s = self.constructor_signature(*f);
            s.1.is_none() || !own.contains(&s)
        });
        out
    }

    /// Whether constructor `f` is a template, and the types of its
    /// parameters without their top-level qualifiers.
    fn constructor_signature(&mut self, f: EntityId) -> (bool, Option<Vec<TypeId>>) {
        let template = self.parameters_of(f).is_some_and(|p| !p.is_empty());
        let EntityKind::Function(func) = self.entity(f).kind.clone() else {
            return (template, None);
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return (template, None);
        };
        let ctx = self.context_of(f);
        let mut types = vec![];
        for p in &ft.parameters {
            let t = self.resolve_type(&p.ty, &ctx);
            let c = self.canonical(t);
            types.push(self.unqualified(c));
        }
        (template, Some(types))
    }

    /// Whether constructor `f`, inherited by class `class`, takes one
    /// argument that is a reference to a class `P` that is or derives
    /// from `f`'s own and that `class` is or derives from: not a
    /// candidate for one argument, as the class's own copy or move
    /// constructor takes it.
    pub(crate) fn inherited_copies(&mut self, f: EntityId, class: EntityId) -> bool {
        let Some(owner) = self.entity(f).parent else {
            return false;
        };
        let EntityKind::Function(func) = self.entity(f).kind.clone() else {
            return false;
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return false;
        };
        let required = ft.parameters.iter().filter(|p| p.default.is_none()).count();
        if ft.parameters.is_empty() || required > 1 {
            return false;
        }
        let ctx = self.context_of(f);
        let t = self.resolve_type(&ft.parameters[0].ty, &ctx);
        let c = self.canonical(t);
        let referee = match self.ty(c).clone() {
            Type::LValueReference(r) | Type::RValueReference(r) => r,
            _ => return false,
        };
        let Some(p) = self.defined_class(referee) else {
            return false;
        };
        self.derives_from(p, owner) && self.derives_from(class, p)
    }

    /// The direct base of `bases` that `using Base::Base;` declaration `u`
    /// names: its qualifier resolved where it is declared, through
    /// aliases, to the class it is.
    fn inherited_base(&mut self, u: EntityId, bases: &[EntityId]) -> Option<EntityId> {
        let EntityKind::Using(d) = self.entity(u).kind.clone() else {
            return None;
        };
        let mut qualifier = d.name.clone();
        qualifier.parts.pop();
        if qualifier.parts.is_empty() {
            return None;
        }
        let ctx = self.context_of(u);
        let t = self.resolve_type(&TypeName::Named(qualifier.clone()), &ctx);
        if let Some(b) = self.defined_class(t)
            && bases.contains(&b)
        {
            return Some(b);
        }
        // A dependent qualifier the class's own context did not resolve:
        // the one base its name names.
        let UnqualifiedName::Identifier(named) = &qualifier.last().name else {
            return None;
        };
        let named: Vec<EntityId> = bases
            .iter()
            .copied()
            .filter(|b| self.entity(*b).name == *named)
            .collect();
        match named.as_slice() {
            [b] => Some(*b),
            _ => None,
        }
    }
}
