//! Constant expressions: enumerators, array bounds, template arguments.

use std::rc::Rc;

use super::{
    Arg, Builtin, Context, EntityId, EntityKind, EvalError, Evaluator, Found, ParameterKind, Sema,
    Type, TypeId, Value,
};
use crate::syntax::Tokens;

impl Sema {
    /// The value of a constant expression's tokens, read where `ctx` is.
    pub fn evaluate(&mut self, tokens: Tokens, ctx: &Context) -> Result<Value, EvalError> {
        let tokens = self.unbraced(tokens);
        let mut e = Evaluator {
            sema: self,
            pos: tokens.start,
            end: tokens.end,
            ctx: ctx.clone(),
            locals: Rc::default(),
            dry: false,
            this: None,
        };
        let v = e.expression()?;
        if e.pos != e.end {
            return Err(EvalError::Unknown);
        }
        Ok(v)
    }

    /// Whether `tokens` are only a name, and it names an enumerator whose
    /// value is zero: `Unset`, `State::Unset`.
    pub(crate) fn zero_enumerator(&mut self, tokens: Tokens, ctx: &Context) -> bool {
        let mut e = Evaluator {
            sema: self,
            pos: tokens.start,
            end: tokens.end,
            ctx: ctx.clone(),
            locals: Rc::default(),
            dry: true,
            this: None,
        };
        let Ok(name) = e.read_name() else {
            return false;
        };
        if e.pos != e.end {
            return false;
        }
        let Some((Found::Entity(found), _)) = self.resolve_name(&name, ctx) else {
            return false;
        };
        matches!(self.entity(found).kind, EntityKind::Enumerator { .. })
            && self
                .enumerator_value(found)
                .is_ok_and(|v| v.integer() == Some(0))
    }

    /// The name written at token `pos` (before `end`), read as an
    /// expression reads it: where it ends, and whether it is a constant
    /// (an enumerator, a `constexpr` or non-volatile `const` variable
    /// with an initializer, or a type). None when it is not a name.
    pub(crate) fn constant_name_at(
        &mut self,
        pos: usize,
        end: usize,
        ctx: &Context,
    ) -> Option<(usize, bool)> {
        let mut e = Evaluator {
            sema: self,
            pos,
            end,
            ctx: ctx.clone(),
            locals: Rc::default(),
            dry: true,
            this: None,
        };
        let name = e.read_name().ok()?;
        let next = e.pos;
        let constant = match self.resolve_name(&name, ctx) {
            Some((Found::Type(_), _)) => true,
            Some((Found::Entity(found), _)) => match self.entity(found).kind.clone() {
                EntityKind::Enumerator { .. } => true,
                EntityKind::Variable(v) if v.constexpr => true,
                EntityKind::Variable(v) if v.initializer.is_some() => {
                    let vctx = self.context_of(found);
                    let t = self.resolve_type(&v.ty, &vctx);
                    let c = self.canonical(t);
                    let (is_const, is_volatile, _) = self.qualifiers(c);
                    is_const && !is_volatile
                }
                _ => false,
            },
            None => false,
        };
        Some((next.max(pos + 1), constant))
    }

    /// A range without the braces of a braced initializer around it.
    pub(crate) fn unbraced(&self, tokens: Tokens) -> Tokens {
        if tokens.len() >= 2
            && self.tokens[tokens.start].is("{")
            && self.tokens[tokens.end - 1].is("}")
        {
            let mut depth = 0;
            for i in tokens.clone() {
                match &*self.tokens[i].text {
                    "{" => depth += 1,
                    "}" => {
                        depth -= 1;
                        if depth == 0 && i != tokens.end - 1 {
                            return tokens;
                        }
                    }
                    _ => {}
                }
            }
            return tokens.start + 1..tokens.end - 1;
        }
        tokens
    }

    /// The value a name's entity has: an enumerator's, a constant's, a
    /// value parameter's.
    pub fn value_of(&mut self, e: EntityId, ctx: &Context) -> Result<Value, EvalError> {
        match self.entity(e).kind.clone() {
            EntityKind::Enumerator { .. } => {
                let v = self.enumerator_value(e)?;
                let enumeration = self.entity(e).parent.unwrap_or(EntityId::UNIT);
                if !self.enumerating.contains(&enumeration) {
                    return Ok(v);
                }
                // Before its enumeration is complete, an enumerator has
                // the type of its value: the underlying type when one is
                // fixed, else the smallest of `int`, `long` and
                // `unsigned long` that holds it.
                let Value::Integer(i, _) = v else {
                    return Ok(v);
                };
                let ty = match self.fixed_underlying(enumeration) {
                    Some(t) => t,
                    None => {
                        let b = if i >= i32::MIN as i128 && i <= i32::MAX as i128 {
                            Builtin::Int
                        } else if i >= i64::MIN as i128 && i <= i64::MAX as i128 {
                            Builtin::Long
                        } else {
                            Builtin::UnsignedLong
                        };
                        self.intern(Type::Builtin(b))
                    }
                };
                Ok(Value::Integer(i, ty))
            }
            EntityKind::Variable(v) => {
                if let Some(cached) = self.values.get(&e) {
                    return cached.ok_or(EvalError::Unknown);
                }
                let Some(init) = v.initializer.clone() else {
                    // A static member declared in the class and defined
                    // with its value out of line is not read.
                    return Err(EvalError::Unknown);
                };
                let vctx = self.context_of(e);
                // A constant of class or array type.
                let declared = self.resolve_type(&v.ty, &vctx);
                let dc = self.canonical(declared);
                let dc = self.unqualified(dc);
                if self.record_of(dc).is_some() || self.is_array(dc) {
                    let value = self.initialize(dc, init, &vctx);
                    if value != Err(EvalError::Dependent) {
                        self.values.insert(e, value.ok());
                    }
                    return value;
                }
                let value = self.evaluate(init, &vctx);
                let value = match value {
                    Ok(Value::Integer(i, t)) => {
                        let ty = self.resolve_type(&v.ty, &vctx);
                        let cty = self.canonical(ty);
                        let ty = if matches!(self.ty(cty), Type::Builtin(_) | Type::Enum(_)) {
                            let c = self.canonical(ty);
                            self.unqualified(c)
                        } else {
                            t
                        };
                        let i = super::instantiate::convert_value(self, i, ty);
                        Ok(Value::Integer(i, ty))
                    }
                    other => other,
                };
                if value != Err(EvalError::Dependent) {
                    self.values.insert(e, value.ok());
                }
                value
            }
            EntityKind::TemplateParameter(p) if p.kind == ParameterKind::Value => {
                match ctx.env.as_ref().and_then(|env| env.get(e).cloned()) {
                    Some(Arg::Value(v)) | Some(Arg::Written(v, _)) => Ok(v),
                    Some(_) | None => Err(EvalError::Dependent),
                }
            }
            EntityKind::TemplateParameter(_) => Err(EvalError::Dependent),
            _ => Err(EvalError::Unknown),
        }
    }

    /// An enumerator's value: written, or one more than the one before.
    pub fn enumerator_value(&mut self, e: EntityId) -> Result<Value, EvalError> {
        if let Some(cached) = self.values.get(&e) {
            return cached.ok_or(EvalError::Unknown);
        }
        let EntityKind::Enumerator { value, previous } = self.entity(e).kind.clone() else {
            return Err(EvalError::Unknown);
        };
        // Against an enumerator whose value uses itself.
        self.values.insert(e, None);
        let enumeration = self.entity(e).parent.unwrap_or(EntityId::UNIT);
        let first = self.first_enum(enumeration);
        let ty = self.intern(Type::Enum(first));
        let v = match value {
            Some(tokens) => {
                let ctx = Context::new(enumeration, self.env_of(enumeration));
                self.enumerating.push(enumeration);
                let v = self.evaluate(tokens, &ctx);
                self.enumerating.pop();
                v.and_then(|v| v.integer().ok_or(EvalError::Unknown))
            }
            None => match previous {
                Some(p) => self
                    .enumerator_value(p)
                    .and_then(|v| v.integer().ok_or(EvalError::Unknown))
                    .map(|i| i + 1),
                None => Ok(0),
            },
        };
        let v = v.map(|i| Value::Integer(i, ty));
        if v == Err(EvalError::Dependent) {
            self.values.remove(&e);
        } else {
            self.values.insert(e, v.ok());
        }
        v
    }

    /// An enumeration's underlying type when it is fixed: written, or
    /// `int` for a scoped one.
    fn fixed_underlying(&mut self, e: EntityId) -> Option<TypeId> {
        let def = self.definition(e).unwrap_or(e);
        let EntityKind::Enumeration(en) = self.entity(def).kind.clone() else {
            return None;
        };
        if let Some(u) = &en.underlying {
            let ctx = self.context_of(def);
            let t = self.resolve_type(u, &ctx);
            let c = self.canonical(t);
            return Some(self.unqualified(c));
        }
        en.scoped.then(|| self.intern(Type::Builtin(Builtin::Int)))
    }

    /// An enumeration's underlying type: written, `int` for a scoped one,
    /// else the smallest of `int`, `unsigned`, `long` and `unsigned long`
    /// that holds its values.
    pub fn enum_underlying(&mut self, e: EntityId) -> TypeId {
        if let Some(t) = self.fixed_underlying(e) {
            return t;
        }
        let def = self.definition(e).unwrap_or(e);
        if !matches!(self.entity(def).kind, EntityKind::Enumeration(_)) {
            return self.intern(Type::Builtin(Builtin::Int));
        }
        let (mut lo, mut hi) = (0i128, 0i128);
        for c in self.entity(def).children.clone() {
            if let Ok(Value::Integer(v, _)) = self.enumerator_value(c) {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        let b = if lo < 0 {
            if lo >= i32::MIN as i128 && hi <= i32::MAX as i128 {
                Builtin::Int
            } else {
                Builtin::Long
            }
        } else if hi <= u32::MAX as i128 {
            Builtin::UnsignedInt
        } else if hi <= i64::MAX as i128 {
            Builtin::Long
        } else {
            Builtin::UnsignedLong
        };
        // Clang gives an enumeration whose values are all non-negative
        // and fit `int` the type `unsigned int`; its promotion is `int`.
        self.intern(Type::Builtin(b))
    }

    /// A variable template's value for arguments.
    pub fn variable_template_value(
        &mut self,
        var: EntityId,
        args: &[Arg],
        ctx: &Context,
    ) -> Result<Value, EvalError> {
        let (pattern, env, _) = self.variable_specialization(var, args, ctx)?;
        let EntityKind::Variable(v) = self.entity(pattern).kind.clone() else {
            return Err(EvalError::Unknown);
        };
        let init = v.initializer.ok_or(EvalError::Unknown)?;
        self.evaluate(init, &Context::new(pattern, Some(env)))
    }

    /// The declaration a variable template's specialization for `args` is
    /// made from (the template's, a partial specialization's, or an
    /// explicit specialization's), the parameters' values for it, and the
    /// template's arguments completed and canonical, which name the
    /// specialization whichever declaration it is made from.
    #[allow(clippy::type_complexity)]
    pub fn variable_specialization(
        &mut self,
        var: EntityId,
        args: &[Arg],
        ctx: &Context,
    ) -> Result<(EntityId, Rc<super::Env>, Rc<[Arg]>), EvalError> {
        if args.iter().any(|a| self.arg_is_dependent(a)) {
            return Err(EvalError::Dependent);
        }
        let args: Vec<Arg> = args.iter().map(|a| self.canonical_arg(a)).collect();
        let args: Rc<[Arg]> = self
            .complete_arguments(var, &args, ctx)
            .unwrap_or_else(|| Rc::from(args));
        self.know_explicit(var);
        let explicit = self
            .specializations
            .get(&var)
            .and_then(|s| s.by_arguments.get(&args))
            .copied();
        let (pattern, env) = match explicit {
            Some(e) => (e, self.env_of(e).map(|e| (*e).clone()).unwrap_or_default()),
            None => match self.choose_partial(var, &args) {
                Some((p, env)) => (p, env),
                None => {
                    let params = self
                        .parameters_of(var)
                        .map(|p| p.to_vec())
                        .unwrap_or_default();
                    let mut env = self.env_of(var).map(|e| (*e).clone()).unwrap_or_default();
                    self.bind(&params, &args, &mut env);
                    (var, env)
                }
            },
        };
        Ok((pattern, Rc::new(env), args))
    }

    /// Whether class `derived` has `base` among its bases, at any depth.
    pub fn derives_from(&mut self, derived: EntityId, base: EntityId) -> bool {
        let Some(def) = self.definition(derived) else {
            return false;
        };
        let base_first = self.record(base).map(|r| r.first).unwrap_or(base);
        if self.record(def).map(|r| r.first) == Some(base_first) {
            return true;
        }
        for b in self.bases(def).iter() {
            if let Some(r) = self.record_of(*b) {
                if self.record(r).map(|r| r.first) == Some(base_first) {
                    return true;
                }
                if self.derives_from(r, base) {
                    return true;
                }
            }
        }
        false
    }
}
