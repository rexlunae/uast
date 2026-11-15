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
use crate::syntax::TypeName;

impl<'p, 's> Body<'p, 's> {
    /// The constructors class `def` inherits, each with the direct base
    /// it comes through.
    pub(crate) fn inherited_constructors(&mut self, def: EntityId) -> Vec<(EntityId, EntityId)> {
        self.p.sema.inherited_constructors(def)
    }

    /// The classes a constructor `f` that `class` inherits passes through,
    /// from its direct base to `f`'s own class, each with whether it is a
    /// virtual base of the one before.
    pub(crate) fn inheritance_chain(
        &mut self,
        class: EntityId,
        f: EntityId,
    ) -> Option<Vec<(EntityId, bool)>> {
        let owner = self.p.sema.entity(f).parent?;
        let mut chain = vec![];
        let mut at = class;
        while at != owner {
            let via = self
                .inherited_constructors(at)
                .into_iter()
                .find(|(g, _)| *g == f)
                .map(|(_, v)| v)?;
            let bases = self.p.sema.bases(at).iter().copied().collect::<Vec<_>>();
            let flags = self.p.sema.virtual_flags(at);
            let mut virtual_edge = false;
            for (i, b) in bases.into_iter().enumerate() {
                if self.class_definition(b) == Some(via) {
                    virtual_edge = flags.get(i).copied().unwrap_or(false);
                }
            }
            chain.push((via, virtual_edge));
            at = via;
        }
        Some(chain)
    }

    /// Whether a constructor `class` inherits as `f` reaches its own
    /// class through a virtual base: made as a subobject, `class` then
    /// leaves that base to the complete object, and the constructor's
    /// arguments are not evaluated.
    pub(crate) fn inherited_through_virtual_base(&mut self, class: EntityId, f: EntityId) -> bool {
        self.inheritance_chain(class, f)
            .is_some_and(|chain| chain.iter().any(|(_, v)| *v))
    }

    /// Lowers the constructor `class` inherits from base constructor
    /// `pending.definition`: the class made as its default constructor
    /// makes it, except that the base the constructor belongs to is made
    /// by it. Through a virtual base, the complete object makes the last
    /// virtual base on the way with the arguments, and the bases between
    /// are made as their default constructors make them.
    pub(crate) fn inheriting_constructor(
        p: &'p mut ProgramLowering<'s>,
        pending: &Pending,
        class: EntityId,
        _via: EntityId,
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
        let chain = body
            .inheritance_chain(class, f)
            .ok_or_else(|| LowerError::at(at, "an inherited constructor no base has"))?;
        // The base made with the arguments: the last virtual base on the
        // way, or else the direct one.
        let made = chain.iter().rposition(|(_, v)| *v).unwrap_or(0);
        let def = body.p.sema.with_body(f).unwrap_or(f);
        let env = body.definition_env(f, def, pending.env.clone());
        let function = if made + 1 == chain.len() {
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
            let (target, next) = (chain[made].0, chain[made + 1].0);
            body.p.inheriting(target, next, f, pending.env.clone())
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
        body.forwarded = vec![(chain[made].0, function, arguments)];
        // The direct base on the way to a virtual one: as its default
        // constructor makes it, which leaves the virtual base alone.
        if made > 0 {
            let direct = chain[0].0;
            let default = body
                .p
                .implicit(direct, super::PendingKind::BaseDefaultConstructor);
            body.forwarded.push((direct, default, vec![]));
        }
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
        let Some(i) = self.forwarded.iter().position(|(via, _, _)| *via == bdef) else {
            return self.initialize(place, b, init, at, out);
        };
        let (_, function, arguments) = self.forwarded.remove(i);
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
