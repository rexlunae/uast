//! A `const` integer a function body declares with a constant value
//! (`const size_type n = sizeof(T) * 2;`), which constant expressions
//! read, a template argument among them.

use std::rc::Rc;

use super::{Entity, EntityId, EntityKind, Sema, Value, Variable};
use crate::syntax::TypeName;

impl Sema {
    /// A constant named `name` with value `value`, declared at token `at`
    /// in `scope`, of the type `declared` (a reference to a constant) or
    /// else the value's, `const`: a scope of its own inside `scope`, as a local alias is,
    /// so that it is seen only after it in its block. Each lowering of a
    /// body makes its own, as a template's instances give it values of
    /// their own.
    pub(crate) fn local_constant(
        &mut self,
        at: usize,
        name: Rc<str>,
        value: Value,
        declared: Option<super::TypeId>,
        scope: EntityId,
    ) -> EntityId {
        let id = self.push(Entity {
            kind: EntityKind::Variable(Box::new(Variable {
                // The value's type, `const` as `constexpr` makes it.
                ty: Rc::new(match (value, declared) {
                    (_, Some(t)) | (Value::Integer(_, t), None) => TypeName::Resolved(t),
                    _ => TypeName::Auto,
                }),
                initializer: None,
                constexpr: true,
                is_static: false,
                is_extern: false,
                is_inline: false,
                defined_outside: None,
                parameters: None,
                written_arguments: None,
            })),
            name: name.clone(),
            parent: Some(scope),
            at: Some(at),
            attributes: Rc::from(Vec::new()),
            children: vec![],
            pattern: None,
        });
        self.scopes.entry(id).or_default().add(&name, id);
        self.values.insert(id, Some(value));
        id
    }

    /// A local a constant function declares at token `at` in `scope`, of
    /// the type `declared`, whose value the interpreter keeps: a scope of
    /// its own, so that a name after it finds it, its type as declared,
    /// rather than a parameter or a name outside of the same name, and an
    /// alias declared before it does not. The same declaration run again
    /// with the same type (a loop's body) is the same local; it holds no
    /// value, so a recursive call sharing it changes nothing.
    pub(crate) fn local_variable(
        &mut self,
        at: usize,
        name: Rc<str>,
        declared: super::TypeId,
        scope: EntityId,
    ) -> EntityId {
        if let Some(id) = self.local_variables.get(&(scope, at, declared)) {
            return *id;
        }
        let id = self.push(Entity {
            kind: EntityKind::Variable(Box::new(Variable {
                ty: Rc::new(TypeName::Resolved(declared)),
                initializer: None,
                constexpr: false,
                is_static: false,
                is_extern: false,
                is_inline: false,
                defined_outside: None,
                parameters: None,
                written_arguments: None,
            })),
            name: name.clone(),
            parent: Some(scope),
            at: Some(at),
            attributes: Rc::from(Vec::new()),
            children: vec![],
            pattern: None,
        });
        self.scopes.entry(id).or_default().add(&name, id);
        self.local_variables.insert((scope, at, declared), id);
        id
    }
}
