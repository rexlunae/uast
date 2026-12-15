//! A function named where a pointer to a function or a reference to one
//! is initialized: the one of those the name finds whose type is the
//! target's, a template's arguments deduced from it.

use std::rc::Rc;

use super::{Arg, Category, Context, EntityId, EntityKind, Env, ParameterKind, Sema, Type, TypeId};

impl Sema {
    /// The function type a pointer or reference of type `target`, or
    /// `target` itself, is or points or refers to.
    pub(crate) fn function_target(&mut self, target: TypeId) -> Option<TypeId> {
        let c = self.canonical(target);
        let c = self.unqualified(c);
        let inner = match self.ty(c).clone() {
            Type::Pointer(i) | Type::LValueReference(i) | Type::RValueReference(i) => i,
            Type::Function { .. } => c,
            _ => return None,
        };
        let i = self.canonical(inner);
        let i = self.unqualified(i);
        matches!(self.ty(i), Type::Function { .. }).then_some(i)
    }

    /// Whether two function types are the same: their results, their
    /// parameters without top-level qualifiers, and whether they take
    /// more.
    pub(crate) fn same_function_type(&mut self, a: TypeId, b: TypeId) -> bool {
        let shape = |s: &mut Sema, t: TypeId| {
            let c = s.canonical(t);
            let Type::Function {
                result,
                parameters,
                variadic,
            } = s.ty(c).clone()
            else {
                return None;
            };
            let parameters: Vec<TypeId> = parameters
                .iter()
                .map(|p| {
                    let c = s.canonical(*p);
                    s.unqualified(c)
                })
                .collect();
            Some((s.canonical(result), parameters, variadic))
        };
        let (x, y) = (shape(self, a), shape(self, b));
        x.is_some() && x == y
    }

    /// Template arguments as written for `f`, bound to its parameters:
    /// `None` when the name gives more than the parameters consume, as a
    /// specialization's arguments must all be used.
    ///
    /// A call's viability is not applied: taking a function's address does
    /// not call it, so its parameters need no arguments here.
    pub(crate) fn bind_explicit(
        &mut self,
        f: EntityId,
        explicit: &[Arg],
    ) -> Option<Option<Rc<Env>>> {
        let params: Vec<EntityId> = self.parameters_of(f)?.to_vec();
        if params.is_empty() {
            return None;
        }
        // A pack the arguments do not reach takes the rest; a template's
        // parameters without a pack each take one argument.
        let mut consumed = 0usize;
        let mut has_pack = false;
        for p in &params {
            let EntityKind::TemplateParameter(tp) = &self.entity(*p).kind else {
                continue;
            };
            if tp.pack {
                has_pack = true;
                break;
            }
            consumed += 1;
        }
        if !has_pack && explicit.len() > consumed {
            return None;
        }
        let mut given = self.env_of(f).map(|e| (*e).clone()).unwrap_or_default();
        self.bind(&params, explicit, &mut given);
        // A parameter the arguments do not reach takes its default, resolved
        // against those that came before it, as a call's does. One with no
        // default leaves the name incomplete, so it is not the one meant.
        for p in &params {
            if given.bindings.contains_key(p) {
                continue;
            }
            let EntityKind::TemplateParameter(tp) = self.entity(*p).kind.clone() else {
                return None;
            };
            if tp.pack {
                given
                    .bindings
                    .insert(*p, Arg::Pack(Rc::from(Vec::<Arg>::new())));
                continue;
            }
            let dctx = Context::new(f, Some(Rc::new(given.clone())));
            let value = if let Some(t) = &tp.default_type {
                Arg::Type(self.resolve_type(t, &dctx))
            } else if let Some(v) = &tp.default_value {
                Arg::Value(self.evaluate(v.clone(), &dctx).ok()?)
            } else {
                return None;
            };
            given.bindings.insert(*p, value);
        }
        // A default that does not substitute is no specialization at all:
        // `template <class T, class = typename T::type> f(U = int)` gives no
        // `f` for an `T` without a `type`, though every parameter the
        // signature names is bound. The check is the one a call makes,
        // before its constraint and without the call's argument counts.
        let ctx = Context::new(f, Some(Rc::new(given.clone())));
        for p in &params {
            let EntityKind::TemplateParameter(tp) = self.entity(*p).kind.clone() else {
                continue;
            };
            let failed = match (&tp.ty, &tp.default_type) {
                (Some(t), _) if tp.kind == ParameterKind::Value => {
                    let t = self.resolve_type(t, &ctx);
                    self.type_failed(t)
                }
                (_, Some(_)) => match ctx.env.as_ref().and_then(|e| e.get(*p)).cloned() {
                    Some(a) => self.arg_failed(&a),
                    None => false,
                },
                _ => false,
            };
            if failed {
                return None;
            }
        }
        // A constrained overload whose arguments do not meet its constraint
        // is not a candidate, even though taking its address calls nothing.
        if !self.constraint_satisfied(f, &given) {
            return None;
        }
        Some(Some(Rc::new(given)))
    }

    /// The type of function `f` with template arguments `env`.
    pub(crate) fn function_type_of(&mut self, f: EntityId, env: Option<Rc<Env>>) -> Option<TypeId> {
        let EntityKind::Function(func) = self.entity(f).kind.clone() else {
            return None;
        };
        let ctx = Context::new(f, env.or_else(|| self.env_of(f)));
        Some(self.resolve_type(&func.ty, &ctx))
    }

    /// The function of `candidates` that a pointer or reference of type
    /// `target` takes when initialized from their name, with its template
    /// arguments: one of the type the target points or refers to, a
    /// function that is not a template before one that is.
    ///
    /// A specialization named with its arguments as written, as
    /// `&T::MpVarint<false>` is, takes those rather than deducing them
    /// from the target's parameter types: the name already says which one.
    pub(crate) fn resolve_overloaded(
        &mut self,
        candidates: &[EntityId],
        explicit: Option<&[Arg]>,
        target: TypeId,
    ) -> Option<(EntityId, Option<Rc<Env>>)> {
        let want = self.function_target(target)?;
        let Type::Function { parameters, .. } = self.ty(want).clone() else {
            return None;
        };
        let template = |s: &Sema, f: EntityId| s.parameters_of(f).is_some_and(|p| !p.is_empty());
        for &f in candidates {
            if template(self, f) {
                continue;
            }
            let env = self.env_of(f);
            if let Some(t) = self.function_type_of(f, env.clone())
                && self.same_function_type(t, want)
            {
                return Some((f, env));
            }
        }
        // A template's arguments as written, rather than deduced. Taking a
        // function's address does not call it, so a candidate is not put
        // through a call's viability: its parameters need no arguments
        // here. Its arguments must all be consumed, though, so a name with
        // more arguments than it has parameters is not the one meant.
        if let Some(explicit) = explicit {
            for &f in candidates {
                if !template(self, f) {
                    continue;
                }
                let Some(env) = self.bind_explicit(f, explicit) else {
                    continue;
                };
                if let Some(t) = self.function_type_of(f, env.clone())
                    && self.same_function_type(t, want)
                {
                    return Some((f, env));
                }
            }
            return None;
        }
        // A template's arguments deduced as from a call with arguments of
        // the target's parameter types.
        let args: Vec<(TypeId, Category)> = parameters
            .iter()
            .map(|p| {
                let c = self.canonical(*p);
                match *self.ty(c) {
                    Type::LValueReference(r) => (r, Category::LValue),
                    Type::RValueReference(r) => (r, Category::XValue),
                    _ => (*p, Category::PRValue),
                }
            })
            .collect();
        for &f in candidates {
            if !template(self, f) {
                continue;
            }
            let Some((_, _, env)) = self.viable(f, None, &args) else {
                continue;
            };
            if let Some(t) = self.function_type_of(f, env.clone())
                && self.same_function_type(t, want)
            {
                return Some((f, env));
            }
        }
        None
    }
}
