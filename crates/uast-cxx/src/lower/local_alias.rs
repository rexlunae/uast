//! A type alias declared in a function body, `using T = ...;` or
//! `typedef ... T;`, which the body's types name.

use super::Body;
use super::body::Result;
use crate::Parser;
use crate::syntax::TypeName;

impl Body<'_, '_> {
    /// Resolves a standalone `decltype(local)` / `decltype(local.field)` alias
    /// right at its declaration using the body's locals (so a local shadowing a
    /// global keeps its own type) while leaving other aliases lazy.
    fn resolve_local_decltype(&mut self, ty: TypeName) -> Result<TypeName> {
        if let TypeName::Decltype(ref tokens) = ty
            && let Some(declared) = self.declared_type_of(tokens.clone())?
        {
            return Ok(TypeName::Resolved(declared));
        }
        Ok(ty)
    }

    /// `using A = T;` from the `using`: `A` names `T` in the function from
    /// here on.
    pub(crate) fn local_alias(&mut self, at: usize) -> Result<()> {
        let semi = self.find_from(";", at, self.end)?;
        let equals = self.find_from("=", at, semi)?;
        if self.peek_at(2) != "=" && self.peek_at(2) != "[[" && self.peek_at(2) != "[" {
            return Err(self.unsupported(at, "a `using` declaration in a function"));
        }
        let name = self.text(at + 1).into();
        let ty = Parser::type_in(&self.p.sema.tokens, equals + 1..semi)
            .ok_or_else(|| self.error("expected a type"))?;
        let scope = self.ctx.scope;
        self.p.sema.register_elaborated_tags(&ty, &self.ctx);
        let ty = self.resolve_local_decltype(ty)?;
        self.ctx.scope = self.p.sema.local_alias(at + 1, name, ty, scope);
        self.pos = semi + 1;
        Ok(())
    }

    /// `typedef T A;` from the `typedef`: `A` names `T` in the function
    /// from here on. A declarator other than a name after the type, such
    /// as an array's or a function's, has no lowering yet.
    pub(crate) fn local_typedef(&mut self, at: usize) -> Result<()> {
        let semi = self.find_from(";", at, self.end)?;
        let named = semi - 1;
        if !self.p.sema.simple_typedef(at, named) {
            return Err(self.unsupported(at, "a `typedef` with this declarator in a function"));
        }
        let name = self.text(named).into();
        let ty = Parser::type_in(&self.p.sema.tokens, at + 1..named)
            .ok_or_else(|| self.error("expected a type"))?;
        let scope = self.ctx.scope;
        self.p.sema.register_elaborated_tags(&ty, &self.ctx);
        let ty = self.resolve_local_decltype(ty)?;
        self.ctx.scope = self.p.sema.local_alias(named, name, ty, scope);
        self.pos = semi + 1;
        Ok(())
    }
}
