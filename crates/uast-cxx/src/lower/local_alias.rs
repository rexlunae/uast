//! A type alias declared in a function body, `using T = ...;` or
//! `typedef ... T;`, which the body's types name.

use super::Body;
use super::body::Result;
use crate::syntax::TypeName;

impl Body<'_, '_> {
    /// `using A = T;` from the `using`: `A` names `T` in the function from
    /// here on.
    pub(crate) fn local_alias(&mut self, at: usize) -> Result<()> {
        let semi = self.find_from(";", at, self.end)?;
        let equals = self.find_from("=", at, semi)?;
        if self.peek_at(2) != "=" && self.peek_at(2) != "[[" && self.peek_at(2) != "[" {
            return Err(self.unsupported(at, "a `using` declaration in a function"));
        }
        let name = self.text(at + 1).into();
        let resolved = self.type_in(equals + 1..semi)?;
        let scope = self.ctx.scope;
        self.ctx.scope = self
            .p
            .sema
            .local_alias(at + 1, name, TypeName::Resolved(resolved), scope);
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
        let resolved = self.type_in(at + 1..named)?;
        let scope = self.ctx.scope;
        self.ctx.scope = self
            .p
            .sema
            .local_alias(named, name, TypeName::Resolved(resolved), scope);
        self.pos = semi + 1;
        Ok(())
    }
}
