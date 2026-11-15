//! Constructors a class inherits through `using Base::Base;`: chosen as
//! its own are, each made as a function taking the base constructor's
//! arguments, which makes the base with them and the rest of the object
//! as its default constructor does.

use std::collections::HashMap;

use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind as K, Function, Literal, Parameter, Statement, ValueType,
};

use super::body::{Result, Returns, THIS};
use super::{Body, Init, LowerError, Lvalue, Pending, ProgramLowering};
use crate::sema::{Context, EntityId, EntityKind, TypeId};
use crate::syntax::{TypeName, UnqualifiedName};

impl<'p, 's> Body<'p, 's> {
    /// The constructors class `def` inherits, each with the direct base
    /// it comes through: that base's own and those it inherits in turn,
    /// less those with the parameters of one `def` declares.
    pub(crate) fn inherited_constructors(&mut self, def: EntityId) -> Vec<(EntityId, EntityId)> {
        let mut out = vec![];
        let bases: Vec<EntityId> = self
            .p
            .sema
            .bases(def)
            .iter()
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|b| self.class_definition(b))
            .collect();
        for u in self.p.sema.entity(def).children.clone() {
            if !crate::sema::inherits_constructors(self.p.sema, u) {
                continue;
            }
            let EntityKind::Using(d) = self.p.sema.entity(u).kind.clone() else {
                continue;
            };
            let Some(UnqualifiedName::Identifier(named)) =
                d.name.parts.last().map(|p| p.name.clone())
            else {
                continue;
            };
            let Some(via) = bases
                .iter()
                .copied()
                .find(|b| self.p.sema.entity(*b).name == named)
            else {
                continue;
            };
            for f in self.constructors(via) {
                out.push((f, via));
            }
            for (f, _) in self.inherited_constructors(via) {
                out.push((f, via));
            }
        }
        // A constructor declared with the same parameters hides one
        // inherited.
        let own: Vec<Option<Vec<TypeId>>> = self
            .constructors(def)
            .into_iter()
            .map(|c| self.parameter_types(c))
            .collect();
        out.retain(|(f, _)| {
            let p = self.parameter_types(*f);
            p.is_none() || !own.contains(&p)
        });
        out
    }

    /// Lowers the constructor `class` inherits from base constructor
    /// `pending.definition` through its base `via`.
    pub(crate) fn inheriting_constructor(
        p: &'p mut ProgramLowering<'s>,
        pending: &Pending,
        class: EntityId,
        via: EntityId,
    ) -> Result<Function> {
        let f = pending.definition;
        let at = p.sema.entity(class).at.unwrap_or(0);
        let class_type = p.sema.type_of_entity(class);
        let class_env = p.sema.env_of(class);
        let mut body = Body::new(
            p,
            Context::new(class, class_env),
            Some(class_type),
            Returns::Nothing,
        );
        let def = body.p.sema.with_body(f).unwrap_or(f);
        let env = body.definition_env(f, def, pending.env.clone());
        // A base's constructor, or the one the base itself inherits.
        let function = if body.p.sema.entity(f).parent == Some(via) {
            match body.p.sema.with_body(f) {
                Some(_) => body.p.function(def, env.clone())?,
                None => body.p.linked_function(f)?.ok_or_else(|| {
                    let spelled = body.p.sema.qualified_spelling(f);
                    let mut e = LowerError::at(
                        at,
                        format!("calls `{spelled}`, which is declared but not defined here"),
                    );
                    e.undefined = Some(spelled);
                    e
                })?,
            }
        } else {
            let next = body
                .inherited_constructors(via)
                .into_iter()
                .find(|(g, _)| *g == f)
                .map(|(_, v)| v)
                .ok_or_else(|| LowerError::at(at, "an inherited constructor no base has"))?;
            body.p.inheriting(via, next, f, pending.env.clone())
        };
        let EntityKind::Function(func) = body.p.sema.entity(def).kind.clone() else {
            return Err(LowerError::at(
                at,
                "an inherited constructor that is not a function",
            ));
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return Err(LowerError::at(at, "a function without a function type"));
        };
        if ft.variadic {
            return Err(LowerError::at(at, "a variadic inherited constructor"));
        }
        // Its parameters are the base constructor's, passed on as they
        // come.
        let callee = Context::new(def, env);
        let mut parameters = vec![Parameter::new(THIS, ValueType::Pointer, Span::EMPTY)];
        let mut arguments = vec![];
        for (t, _, _) in body.expanded_parameters(&ft.parameters, &callee) {
            let binding = body.binding("inherited");
            let (_, _, vt) = body.parameter_kind(t, at)?;
            parameters.push(Parameter::new(binding.clone(), vt, Span::EMPTY));
            arguments.push(super::conversions::name(&binding));
        }
        body.forwarded = Some((via, function, arguments));
        let mut statements = vec![];
        body.member_initializations(class, &HashMap::new(), &mut statements)?;
        statements.push(Statement::Return {
            value: Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
        });
        Ok(Function {
            name: pending.name.clone(),
            parameters,
            return_type: ValueType::Unit,
            body: statements,
            span: Span::EMPTY,
        })
    }

    /// Initializes base `bdef`, of type `b`, of the object being made at
    /// `place`: by the constructor arguments are passed on to, in a
    /// constructor inherited through it; otherwise from `init`.
    pub(crate) fn initialize_base(
        &mut self,
        place: &Lvalue,
        bdef: EntityId,
        b: TypeId,
        init: Init,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let Some((_, function, arguments)) = self.forwarded.take_if(|(via, _, _)| *via == bdef)
        else {
            return self.initialize(place, b, init, at, out);
        };
        let address = self.address(place);
        // Its tag, as `construct` would store it.
        if self.has_virtual_bases(bdef) {
            let tag = match self.subobject_tag.take() {
                Some(tag) => tag,
                None => super::conversions::constant(0, super::conversions::address_integer(), at)?,
            };
            let store = self.store_tag(address.clone(), tag);
            out.push(store);
        }
        let mut all = vec![address];
        all.extend(arguments);
        out.push(Statement::Evaluate {
            value: Expression::new(
                K::Call {
                    function,
                    arguments: all,
                },
                self.span(at),
            ),
        });
        Ok(())
    }
}
