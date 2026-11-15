//! Lambdas' closure types: each lambda-expression, where it is read for
//! a set of template arguments, is a class of its own, holding its
//! captures as members, with a function call operator whose body is the
//! lambda's.

use std::rc::Rc;

use super::{
    Context, Entity, EntityId, EntityKind, Field, Function, FunctionKind, Record, ScopeTable, Sema,
    TypeId,
};
use crate::syntax::{Attribute, Definition, Lambda, RecordKind, TypeName};

impl Sema {
    /// The closure class of the lambda at `at`, read in `ctx`, whose
    /// members hold `captures` (each a name and the member's type): its
    /// definition, made once for the lambda and the arguments `ctx`
    /// gives its template parameters.
    /// Whether record `r` is a lambda's closure class.
    pub(crate) fn is_closure(&self, r: EntityId) -> bool {
        self.closures.values().any(|c| *c == r)
    }

    pub(crate) fn closure(
        &mut self,
        at: usize,
        lambda: &Lambda,
        ctx: &Context,
        captures: &[(Rc<str>, TypeId)],
    ) -> EntityId {
        let key = (at, ctx.scope, self.env_spelling(ctx.env.as_deref()));
        if let Some(&c) = self.closures.get(&key) {
            return c;
        }
        let no_attributes = || Rc::from(Vec::<Attribute>::new());
        let id = EntityId(self.entities.len() as u32);
        let record = self.push(Entity {
            kind: EntityKind::Record(Box::new(Record {
                kind: RecordKind::Class,
                bases: Rc::from(vec![]),
                defined: true,
                pack: None,
                parameters: None,
                written_arguments: None,
                template: None,
                arguments: None,
                instance_of: None,
                env: ctx.env.clone(),
                instantiated: true,
                first: id,
                final_: false,
            })),
            name: Rc::from(""),
            parent: Some(ctx.scope),
            at: Some(at),
            attributes: no_attributes(),
            children: vec![],
            pattern: None,
        });
        // Each closure is a type of its own, and its name says which, so
        // that what is made for it (a template's specialization, a
        // deduced result) is not taken for another lambda's.
        self.unnamed
            .insert(record, Rc::from(format!("(lambda {})", record.0).as_str()));
        let mut table = ScopeTable::default();
        let mut children = vec![];
        for (name, t) in captures {
            let field = self.push(Entity {
                kind: EntityKind::Field(Box::new(Field {
                    ty: Rc::new(TypeName::Resolved(*t)),
                    bit_width: None,
                    mutable: false,
                    default: None,
                })),
                name: name.clone(),
                parent: Some(record),
                at: Some(at),
                attributes: no_attributes(),
                children: vec![],
                pattern: None,
            });
            table.add(name, field);
            children.push(field);
        }
        let call: Rc<str> = Rc::from("operator()");
        let function = self.push(Entity {
            kind: EntityKind::Function(Box::new(Function {
                kind: FunctionKind::Method,
                ty: Rc::new(TypeName::Function(Box::new(lambda.ty.clone()))),
                definition: Definition::Body(lambda.body.clone()),
                is_static: lambda.is_static,
                is_virtual: false,
                constexpr: false,
                parameters: None,
            })),
            name: call.clone(),
            parent: Some(record),
            at: Some(at),
            attributes: no_attributes(),
            children: vec![],
            pattern: None,
        });
        table.add(&call, function);
        children.push(function);
        self.entity_mut(record).children = children;
        self.scopes.insert(record, table);
        self.closures.insert(key, record);
        record
    }
}
