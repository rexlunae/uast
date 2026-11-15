//! The `auto` result of a function deduced by lowering its body as far as
//! its first `return`, where the body's locals are known.

use std::rc::Rc;

use super::{Body, LowerError, Pending, PendingKind, ProgramLowering};
use crate::sema::{Category, EntityId, EntityKind, Env, TypeId};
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
        self.deduced = None;
        let lowered = Body::function(self, &pending);
        self.deducing.pop();
        // A stop at a `return` leaves what it returns in `deduced`; any
        // other error is the lowering's.
        let stopped = self.deduced.take();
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
}
