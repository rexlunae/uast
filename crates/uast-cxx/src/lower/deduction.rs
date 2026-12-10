//! The `auto` result of a function deduced by lowering its body as far as
//! its first `return`, where the body's locals are known.

use std::rc::Rc;

use super::{Body, LowerError, Pending, PendingKind, ProgramLowering};
use crate::sema::{Category, Context, EntityId, EntityKind, Env, Type, TypeId};
use crate::syntax::TypeName;

/// The error a lowering that only deduces a result stops with, which
/// unwinds it; what stopped it is in [`ProgramLowering::deduced`].
const DEDUCED: &str = "(the result is deduced)";

impl ProgramLowering<'_> {
    /// The result of the definition `def` made for `env`, whose `auto`
    /// result the first `return` its body reaches deduces.
    pub(crate) fn deduce_result(
        &mut self,
        def: EntityId,
        env: Option<Rc<Env>>,
        at: usize,
    ) -> Result<TypeId, LowerError> {
        let EntityKind::Function(func) = self.sema.entity(def).kind.clone() else {
            return Err(LowerError::at(at, "not a function"));
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return Err(LowerError::at(at, "a function without a function type"));
        };
        let key = (def, self.sema.env_spelling(env.as_deref()));
        if self.deducing.contains(&key) {
            let spelling = self.sema.qualified_spelling(def);
            return Err(LowerError::at(
                at,
                format!("`{spelling}` is used before its `auto` result is deduced"),
            ));
        }
        self.deducing.push(key);
        let pending = Pending {
            name: String::new(),
            unit: self.unit,
            definition: def,
            kind: PendingKind::Function,
            env: env.clone(),
        };
        let prev_deduced = self.deduced.take();
        let lowered = Body::function(self, &pending);
        self.deducing.pop();
        // A stop at a `return` leaves what it returns in `deduced`; any
        // other error is the lowering's.
        let stopped = self.deduced.take();
        self.deduced = prev_deduced;
        let value = match (lowered, stopped) {
            (Err(_), Some(value)) => value,
            (Err(e), None) => return Err(e),
            (Ok(_), _) => None,
        };
        Ok(self.sema.deduce_result(def, env, &ft.result, value))
    }

    /// Whether the definition `def` made for `env` is having its result
    /// deduced.
    pub(crate) fn is_deducing(&mut self, def: EntityId, env: Option<&Env>) -> bool {
        let key = (def, self.sema.env_spelling(env));
        self.deducing.contains(&key)
    }

    /// Stops a deducing lowering at a `return` of `value`, or of nothing.
    pub(crate) fn deduced(&mut self, value: Option<(TypeId, Category)>) -> LowerError {
        self.deduced = Some(value);
        LowerError::new(DEDUCED)
    }

    /// The declared type of variable `def` in `ctx`. When `def` has an `auto`
    /// type whose initializer calls a function with a pending `auto` return
    /// type (`deduced from the body`), lowers the initializer expression to
    /// deduce any pending callees and then returns the deduced variable type.
    pub(crate) fn variable_type(
        &mut self,
        def: EntityId,
        ctx: &Context,
        at: usize,
    ) -> Result<TypeId, LowerError> {
        let ty = self.sema.declared_type_in(def, ctx);
        if !self.contains_pending_result(ty) {
            return Ok(ty);
        }
        let EntityKind::Variable(v) = self.sema.entity(def).kind.clone() else {
            return Ok(ty);
        };
        let Some(init) = v.initializer.clone() else {
            return Ok(ty);
        };
        let key = (def, self.sema.env_spelling(ctx.env.as_deref()));
        if self.deducing.contains(&key) {
            let spelling = self.sema.qualified_spelling(def);
            return Err(LowerError::at(
                at,
                format!("`{spelling}` is used before its `auto` type is deduced"),
            ));
        }
        self.deducing.push(key);
        let tokens = self.sema.unbraced(init);
        let lowered = {
            let mut body = Body::new(self, ctx.clone(), None, super::body::Returns::Nothing);
            body.pos = tokens.start;
            body.end = tokens.end;
            let mut discard = vec![];
            match body.expression(&mut discard) {
                Ok(op) => body.typed(&op, at),
                Err(e) => Err(e),
            }
        };
        self.deducing.pop();
        let typed = lowered?;
        let ty = self.sema.declared_type_in(def, ctx);
        if !self.contains_pending_result(ty) {
            return Ok(ty);
        }
        let mut deduced = self.sema.substitute_placeholder(&v.ty, typed, ctx.clone());
        if v.constexpr {
            let c = self.sema.canonical(deduced);
            if !matches!(
                self.sema.ty(c),
                Type::LValueReference(_) | Type::RValueReference(_)
            ) {
                deduced = self.sema.qualify(deduced, true, false);
            }
        }
        Ok(deduced)
    }

    fn contains_pending_result(&mut self, t: TypeId) -> bool {
        let pending = self.sema.pending_result();
        self.contains_type(t, pending)
    }

    fn contains_type(&self, t: TypeId, target: TypeId) -> bool {
        if t == target {
            return true;
        }
        match self.sema.ty(t) {
            Type::Qualified { inner, .. }
            | Type::Pointer(inner)
            | Type::LValueReference(inner)
            | Type::RValueReference(inner)
            | Type::IncompleteArray(inner)
            | Type::ConstantArray { element: inner, .. }
            | Type::Atomic(inner)
            | Type::Typedef {
                underlying: inner, ..
            }
            | Type::Elaborated { named: inner, .. } => self.contains_type(*inner, target),
            _ => false,
        }
    }
}
