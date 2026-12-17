//! Class template argument deduction: `span(argv, n)`, `std::pair(a, b)`.
//! A class template's name without arguments, initialized, names the
//! specialization its deduction guides deduce: those written
//! (`span(It, End) -> span<...>;`) and one made from each constructor.

use std::rc::Rc;

use super::{Category, Entity, EntityId, EntityKind, Function, FunctionKind, Sema, Type, TypeId};
use crate::syntax::{Definition, FunctionType, Name, NamePart, TypeName, UnqualifiedName};

/// The name a class template's written deduction guides are declared
/// under, which no name written in the source can be.
pub(crate) fn guide_name(template: &str) -> Rc<str> {
    Rc::from(format!("$guide.{template}"))
}

impl Sema {
    /// The class template `t` names, when it names one without its
    /// arguments, as an initialized type's name does.
    pub(crate) fn deducible_template(&mut self, t: TypeId) -> Option<EntityId> {
        let mut t = t;
        while let Type::Elaborated { named, .. } = *self.ty(t) {
            t = named;
        }
        let Type::Record(e) = *self.ty(t) else {
            return None;
        };
        let r = self.record(e)?;
        (r.parameters.is_some() && r.template.is_none() && r.written_arguments.is_none())
            .then_some(r.first)
    }

    /// The specialization of the class template `template` an object
    /// initialized with arguments of types `args` is of.
    pub(crate) fn deduce_class(
        &mut self,
        template: EntityId,
        args: &[(TypeId, Category)],
    ) -> Option<TypeId> {
        // The copy deduction candidate: a single argument of a
        // specialization of the template deduces its own type.
        if let [(t, _)] = args {
            let c = self.canonical(*t);
            let u = self.unqualified(c);
            if let Type::Record(r) = *self.ty(u) {
                let first = self.record(template).map(|t| t.first);
                let of = self.record(r).and_then(|r| r.template);
                if of.is_some() && (of == Some(template) || of == first) {
                    return Some(u);
                }
            }
        }
        let mut guides = self.written_guides(template);
        guides.extend(self.constructor_guides(template).iter().copied());
        let (t, _) = self.call(&guides, None, args).ok()?;
        let t = self.canonical(t);
        if self.is_dependent(t) {
            return None;
        }
        Some(t)
    }

    /// The deduction guides written for `template`, in the scope that
    /// declares it.
    fn written_guides(&mut self, template: EntityId) -> Vec<EntityId> {
        let name = guide_name(&self.entity(template).name);
        let Some(scope) = self.entity(template).parent else {
            return vec![];
        };
        let scope = match self.entity(scope).kind {
            EntityKind::Namespace { first, .. } => first,
            _ => scope,
        };
        self.scopes
            .get(&scope)
            .and_then(|table| table.names.get(&name))
            .cloned()
            .unwrap_or_default()
    }

    /// A guide for each constructor of `template`: the constructor's
    /// parameters, the template's parameters and the constructor's own,
    /// deducing the class's name as the template's specialization with
    /// the arguments deduced.
    fn constructor_guides(&mut self, template: EntityId) -> Rc<[EntityId]> {
        if let Some(made) = self.implicit_guides.get(&template) {
            return made.clone();
        }
        let mut made = vec![];
        let class_parameters = self
            .record(template)
            .and_then(|r| r.parameters.clone())
            .unwrap_or_default();
        if let Some(def) = self.definition(template) {
            let name = self.entity(template).name.clone();
            for c in self.entity(def).children.clone() {
                let EntityKind::Function(f) = self.entity(c).kind.clone() else {
                    continue;
                };
                if f.kind != FunctionKind::Constructor {
                    continue;
                }
                let TypeName::Function(ft) = &*f.ty else {
                    continue;
                };
                let mut ft: FunctionType = (**ft).clone();
                // The class's name, inside the class: its specialization
                // with the parameters' values.
                ft.result = TypeName::Named(Name {
                    global: false,
                    parts: vec![NamePart {
                        name: UnqualifiedName::Identifier(name.clone()),
                        arguments: None,
                        template_keyword: false,
                        at: self.entity(c).at.unwrap_or(0),
                    }],
                });
                let mut parameters = class_parameters.clone();
                parameters.extend(f.parameters.clone().unwrap_or_default());
                let at = self.entity(c).at;
                let guide = self.push(Entity {
                    kind: EntityKind::Function(Box::new(Function {
                        kind: FunctionKind::Free,
                        ty: Rc::new(TypeName::Function(Box::new(ft))),
                        definition: Definition::None,
                        is_static: false,
                        is_virtual: false,
                        constexpr: false,
                        parameters: Some(parameters),
                        asm_label: None,
                        trailing_requires: None,
                    })),
                    name: Rc::from(format!("$constructor-guide.{name}")),
                    parent: Some(c),
                    at,
                    attributes: Rc::from(Vec::new()),
                    children: vec![],
                    pattern: None,
                });
                made.push(guide);
            }
        }
        let made: Rc<[EntityId]> = Rc::from(made);
        self.implicit_guides.insert(template, made.clone());
        made
    }
}
