//! A type alias declared in a function body, `using T = ...;` or
//! `typedef ... T;`, which the body's types name.

use super::Body;
use super::body::Result;
use crate::Parser;
use crate::syntax::{Tokens, TypeName};

impl Body<'_, '_> {
    /// Whether `tokens` is an unparenthesized local identifier or a
    /// locally-rooted postfix member-access chain (`local`, `local.a.b`,
    /// `local->a.b`, `local[0].a`, `local.Base::a`) that `declared_type_of`
    /// can resolve without mistaking a top-level cast `(S*) ptr->field` or
    /// binary expression for a receiver.
    fn is_local_member_chain(&self, tokens: &Tokens) -> bool {
        if tokens.is_empty() || self.local(self.text(tokens.start)).is_none() {
            return false;
        }
        if tokens.len() == 1 {
            return true;
        }
        let mut i = tokens.start + 1;
        let mut ended_with_member = false;
        while i < tokens.end {
            match self.text(i) {
                "." | "->" => {
                    i += 1;
                    if i >= tokens.end || !self.p.sema.tokens[i].is_identifier() {
                        return false;
                    }
                    i += 1;
                    while i + 1 < tokens.end
                        && self.text(i) == "::"
                        && self.p.sema.tokens[i + 1].is_identifier()
                    {
                        i += 2;
                    }
                    ended_with_member = true;
                }
                "[" | "(" => {
                    let Ok(close) = self.matching(i) else {
                        return false;
                    };
                    if close >= tokens.end {
                        return false;
                    }
                    i = close + 1;
                    ended_with_member = false;
                }
                _ => return false,
            }
        }
        ended_with_member
    }

    /// Resolves a standalone `decltype(local)` or locally-rooted member-access
    /// chain alias right at its declaration using the body's locals (so a
    /// local shadowing a global keeps its own type), while leaving casts
    /// (e.g. `decltype((S*) ptr->field)`) and all other aliases lazy.
    fn resolve_local_decltype(&mut self, ty: TypeName) -> Result<TypeName> {
        let TypeName::Decltype(ref tokens) = ty else {
            return Ok(ty);
        };
        if self.is_local_member_chain(tokens)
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

    /// `using Q::name;` (or `using typename Q::name;`) from the `using`:
    /// `name` is looked up as what `Q` declares by it in the function from
    /// here on, as libc++ writes `using __adl_only::make_error_code;`
    /// before an unqualified call.
    pub(crate) fn local_using(&mut self, at: usize) -> Result<()> {
        let semi = self.find_from(";", at, self.end)?;
        let typename = self.text(at + 1) == "typename";
        let start = at + 1 + usize::from(typename);
        if (start..semi).any(|k| matches!(self.text(k), "," | "...")) {
            return Err(self.unsupported(at, "a `using` declaration of more than one name"));
        }
        let Some(crate::syntax::TypeName::Named(name)) =
            Parser::type_in(&self.p.sema.tokens, start..semi)
        else {
            return Err(self.error("expected a qualified name"));
        };
        if name.parts.len() < 2 && !name.global {
            return Err(self.error("expected a qualified name"));
        }
        let imported = match &name.last().name {
            crate::syntax::UnqualifiedName::Identifier(i) => Some(i.clone()),
            _ => None,
        };
        let scope = self.ctx.scope;
        let declarator = crate::syntax::UsingDeclarator {
            name,
            typename,
            pack: false,
        };
        let id = self.p.sema.local_using(semi - 1, declarator, scope);
        if let Some(imported) = imported {
            let block = self.scopes.last_mut().expect("a function has a scope");
            // An earlier using-declaration of the name in this block is
            // found with this one: `using A::f; using B::f;` gives both
            // sets of overloads.
            let earlier: Vec<_> = block
                .imported
                .iter()
                .filter(|(n, _)| *n == imported)
                .map(|&(_, e)| e)
                .collect();
            block.imported.push((imported.clone(), id));
            for e in earlier {
                self.p.sema.join_local_using(id, &imported, e);
            }
        }
        self.ctx.scope = id;
        self.pos = semi + 1;
        Ok(())
    }

    /// Whether the statement at `at` (`struct`, `class` or `union`)
    /// defines a named class: the name, maybe `final` or bases, then `{`.
    pub(crate) fn defines_local_class(&self, at: usize) -> bool {
        if !self.p.sema.tokens[at + 1].is_identifier() {
            return false;
        }
        matches!(self.text(at + 2), "{" | ":" | "final")
    }

    /// `struct S { ... };` from the `struct`: the class `S` is defined in
    /// the function from here on. A declarator after the class
    /// (`struct S { ... } s;`) has no lowering yet.
    pub(crate) fn local_class(&mut self, at: usize) -> Result<()> {
        let open = self.find_from("{", at, self.end)?;
        let close = self.matching(open)?;
        if self.text(close + 1) != ";" {
            return Err(self.unsupported(at, "a variable declared with a class it defines"));
        }
        let ctx = self.ctx.clone();
        self.ctx.scope = self
            .p
            .sema
            .local_class(at, close + 2, &ctx)
            .ok_or_else(|| self.error("expected a class definition"))?;
        self.pos = close + 2;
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
