//! Lambda-expressions: each makes an object of its closure class, whose
//! members hold what it captures.

use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Statement};

use super::body::Result;
use super::conversions::address_of_binding;
use super::{Body, Capture, Init, Local, LowerError, Lvalue, Operand};
use crate::Parser;
use crate::TokenKind;
use crate::sema::{Category, EntityKind, Type};
use crate::syntax::{Lambda, Tokens, TypeName};

impl Body<'_, '_> {
    /// The lambda-expression at `[`: a temporary closure object.
    pub(crate) fn lambda(&mut self, out: &mut Vec<Statement>) -> Result<Operand> {
        let at = self.pos;
        let lambda = Parser::lambda_in(&self.p.sema.tokens, at, self.end)
            .ok_or_else(|| self.error("a lambda's syntax"))?;
        if lambda.template_parameters.is_some()
            || lambda.ty.parameters.iter().any(|p| generic(&p.ty))
        {
            return Err(self.unsupported(at, "a generic lambda"));
        }
        let (captures, uncaptured) = self.captures(&lambda, out)?;
        self.pos = lambda.body.end;
        let fields: Vec<(Rc<str>, crate::sema::TypeId)> =
            captures.iter().map(|c| (c.name.clone(), c.ty)).collect();
        let ctx = self.ctx.clone();
        let record = self.p.sema.closure(at, &lambda, &ctx, &fields);
        if !uncaptured.is_empty() {
            self.p.unevaluated.insert((self.p.unit, record), uncaptured);
        }
        if !captures.iter().any(|c| &*c.name == "this")
            && let Some(class) = self.enclosing_class()
        {
            self.p.uncaptured_this.insert((self.p.unit, record), class);
        }
        let t = self.p.sema.type_of_entity(record);
        let storage = self.p.storage(t, at)?;
        let b = self.temporary();
        out.push(Statement::Let {
            name: b.clone(),
            value_type: Some(storage),
            value: Expression::new(K::Zero(storage), Span::EMPTY),
            span: self.span(at),
        });
        let address = address_of_binding(&b);
        let members: Vec<_> = self
            .p
            .sema
            .entity(record)
            .children
            .iter()
            .copied()
            .filter(|c| matches!(self.p.sema.entity(*c).kind, EntityKind::Field(_)))
            .collect();
        for (capture, member) in captures.into_iter().zip(members) {
            let (place, ty) = self.field_lvalue(record, member, address.clone(), capture.at)?;
            let c = self.p.sema.canonical(ty);
            if let Type::LValueReference(referee) = *self.p.sema.ty(c) {
                let op = self.single_operand(capture.init, capture.at, out)?;
                let bound = self.bind_reference(op, referee, capture.at, out)?;
                let pointer = self.p.sema.intern(Type::Pointer(referee));
                self.store(&place, pointer, bound, capture.at, out)?;
            } else {
                self.initialize(&place, ty, capture.init, capture.at, out)?;
            }
        }
        self.temporary_made(address.clone(), t);
        Ok(Operand::Object(
            Lvalue::Memory(address),
            t,
            Category::PRValue,
        ))
    }

    /// What a lambda captures, in its closure's members' order: those its
    /// capture list names, then those a capture default takes, each a
    /// local its body names.
    fn captures(
        &mut self,
        lambda: &Lambda,
        out: &mut Vec<Statement>,
    ) -> Result<(Vec<Capture>, Vec<Local>)> {
        let mut captures: Vec<Capture> = vec![];
        let mut uncaptured: Vec<Local> = vec![];
        let mut default: Option<bool> = None;
        let items = self.items(lambda.captures.start, lambda.captures.end);
        for item in items {
            let text: Vec<Rc<str>> = self.p.sema.tokens[item.clone()]
                .iter()
                .map(|t| t.text.clone())
                .collect();
            let words: Vec<&str> = text.iter().map(|t| &**t).collect();
            match words.as_slice() {
                ["&"] => default = Some(true),
                ["="] => default = Some(false),
                ["this"] => {
                    let c = self.captured_this(item.start)?;
                    captures.push(c);
                }
                ["*", "this"] => {
                    return Err(self.unsupported(item.start, "a lambda capturing `*this`"));
                }
                [.., "..."] => {
                    return Err(self.unsupported(item.start, "a lambda capturing a pack"));
                }
                ["&", n] => {
                    let c = self.captured_local(n, true, item.start)?;
                    captures.push(c);
                }
                [n] => {
                    let c = self.captured_local(n, false, item.start)?;
                    captures.push(c);
                }
                _ => {
                    let c = self.init_capture(item, out)?;
                    captures.push(c);
                }
            }
        }
        if let Some(by_reference) = default {
            // Its parameters and init-captures are variables in its body.
            let mut parameters: Vec<Rc<str>> = lambda
                .ty
                .parameters
                .iter()
                .filter_map(|p| p.name.clone())
                .collect();
            parameters.extend(self.init_capture_names(lambda.captures.clone()));
            // Names the body declares itself are its own after their
            // declarations.
            let (declared, aliases) = self.body_declarations(lambda.body.clone(), &parameters)?;
            let unevaluated = self.unevaluated_in(lambda.body.clone())?;
            for i in lambda.body.clone() {
                // A name only in an unevaluated operand (`sizeof(x)`) is
                // not captured; its type is all the body sees of it.
                if unevaluated.iter().any(|r| r.contains(&i)) {
                    let n = self.p.sema.tokens[i].text.clone();
                    if !parameters.contains(&n)
                        && let Some(local) = self.local(&n).cloned()
                        && !uncaptured.iter().any(|l: &Local| l.name == n)
                    {
                        uncaptured.push(local);
                    }
                    continue;
                }
                let t = &self.p.sema.tokens[i];
                if t.is("this") {
                    if !captures.iter().any(|c| &*c.name == "this") {
                        let c = self.captured_this(i)?;
                        captures.push(c);
                    }
                    continue;
                }
                if t.kind != TokenKind::Identifier
                    || i > 0 && matches!(self.text(i - 1), "." | "->")
                    || matches!(self.text(i + 1), "::")
                {
                    continue;
                }
                let n = t.text.clone();
                if i > 0 && self.text(i - 1) == "::" {
                    // A member named with its class (`C::v`), not through
                    // an object: the capture default takes the enclosing
                    // object.
                    let mut s = i;
                    while s >= 2
                        && self.text(s - 1) == "::"
                        && self.p.sema.tokens[s - 2].kind == TokenKind::Identifier
                    {
                        s -= 2;
                    }
                    let through_object = s >= 1 && matches!(self.text(s - 1), "." | "->" | "::");
                    // Read where it is written: past the aliases the body
                    // declares before it (`using A = C; A::v`), which the
                    // enclosing function does not see.
                    let outer = self.ctx.scope;
                    self.ctx.scope = self.body_aliases_at(&aliases, i);
                    let member = self.qualifies_enclosing_member(s..i + 1);
                    self.ctx.scope = outer;
                    if !through_object && !captures.iter().any(|c| &*c.name == "this") && member {
                        let c = self.captured_this(i)?;
                        captures.push(c);
                    }
                    continue;
                }
                if parameters.contains(&n)
                    || captures.iter().any(|c| c.name == n)
                    || declared
                        .iter()
                        .any(|(d, scope)| *d == n && scope.contains(&i))
                {
                    continue;
                }
                if self.packs.iter().any(|(p, _)| *p == n) {
                    return Err(self.unsupported(i, "a lambda capturing a pack"));
                }
                if self.local(&n).is_some() {
                    let c = self.captured_local(&n, by_reference, i)?;
                    captures.push(c);
                } else if let Some(c) = self.captured_capture(&n, by_reference, i, out)? {
                    captures.push(c);
                } else if !captures.iter().any(|c| &*c.name == "this")
                    && self.names_enclosing_member(&n)
                {
                    // A member named without `this->`: the capture
                    // default takes the enclosing object.
                    let c = self.captured_this(i)?;
                    captures.push(c);
                }
            }
        }
        // Those also captured are the closure's members.
        uncaptured.retain(|l| !captures.iter().any(|c| c.name == l.name));
        Ok((captures, uncaptured))
    }

    /// The scope a lambda's body reads token `at` in, for its capture
    /// default: the current one, inside the aliases among `aliases` (the
    /// body's, from `body_declarations`) in scope at `at`, in the order
    /// they are declared. An alias whose type cannot be read is left out.
    fn body_aliases_at(
        &mut self,
        aliases: &[(Rc<str>, Tokens)],
        at: usize,
    ) -> crate::sema::EntityId {
        let mut in_scope: Vec<&(Rc<str>, Tokens)> =
            aliases.iter().filter(|(_, r)| r.contains(&at)).collect();
        in_scope.sort_by_key(|(_, r)| r.start);
        let mut scope = self.ctx.scope;
        for (name, r) in in_scope {
            let Ok(semi) = self.find_from(";", r.start, r.end) else {
                continue;
            };
            let (named, ty) = if self.text(r.start) == "using" {
                (r.start + 1, r.start + 3..semi)
            } else {
                (semi - 1, r.start + 1..semi - 1)
            };
            if let Some(ty) = Parser::type_in(&self.p.sema.tokens, ty) {
                scope = self.p.sema.local_alias(named, name.clone(), ty, scope);
            }
        }
        scope
    }

    /// The unevaluated operands in `tokens`: what `sizeof`, `alignof`,
    /// `decltype` and `noexcept` apply to.
    fn unevaluated_in(&self, tokens: Tokens) -> Result<Vec<Tokens>> {
        let mut out = vec![];
        for i in tokens.clone() {
            if !matches!(
                self.text(i),
                "sizeof"
                    | "alignof"
                    | "__alignof__"
                    | "__alignof"
                    | "_Alignof"
                    | "decltype"
                    | "noexcept"
            ) {
                continue;
            }
            let mut open = i + 1;
            if self.text(open) == "..." {
                open += 1;
            }
            if self.text(open) == "(" {
                let close = self.matching(open)?;
                out.push(open..close + 1);
            } else if open < tokens.end && self.p.sema.tokens[open].kind == TokenKind::Identifier {
                // `sizeof x`.
                out.push(open..open + 1);
            }
        }
        Ok(out)
    }

    /// In a lambda's body, what the enclosing lambda captured, captured
    /// again by a nested one: the enclosing closure's member stands for
    /// the variable. None when `n` is no such member.
    fn captured_capture(
        &mut self,
        n: &Rc<str>,
        by_reference: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Option<Capture>> {
        let Some(class) = self.this else {
            return Ok(None);
        };
        let Some(def) = self.class_definition(class) else {
            return Ok(None);
        };
        if !self.p.sema.closures.values().any(|c| *c == def)
            || !self
                .p
                .sema
                .lookup_member(def, n)
                .iter()
                .any(|m| matches!(self.p.sema.entity(*m).kind, EntityKind::Field(_)))
        {
            return Ok(None);
        }
        let op = self.operand_in(at..at + 1, out)?;
        let Operand::Object(_, t, _) = &op else {
            return Ok(None);
        };
        let ty = if by_reference {
            self.p.sema.intern(Type::LValueReference(*t))
        } else {
            // The member's type, `const` kept, as a copy of it is declared.
            self.p.sema.canonical(*t)
        };
        Ok(Some(Capture {
            name: n.clone(),
            ty,
            init: Init::Operand(op, at),
            at,
        }))
    }

    /// `this` captured: the enclosing object's address, in a member named
    /// `this`, which no name written can be.
    fn captured_this(&mut self, at: usize) -> Result<Capture> {
        let (address, class) = self.enclosing_object(at)?;
        let ty = self.p.sema.intern(Type::Pointer(class));
        Ok(Capture {
            name: Rc::from("this"),
            ty,
            init: Init::Operand(Operand::Value(address, ty), at),
            at,
        })
    }

    /// Whether the body has an object it runs on: a member function's, or
    /// in a lambda's body, one its closure captured.
    fn has_enclosing_object(&mut self) -> bool {
        let Some(class) = self.this else {
            return false;
        };
        match self.class_definition(class) {
            Some(def) if self.p.sema.is_closure(def) => self
                .p
                .sema
                .lookup_member(def, "this")
                .into_iter()
                .any(|m| matches!(self.p.sema.entity(m).kind, EntityKind::Field(_))),
            _ => true,
        }
    }

    /// Whether `n` names a non-static member of the class of the object
    /// the body runs on.
    fn names_enclosing_member(&mut self, n: &str) -> bool {
        if !self.has_enclosing_object() {
            return false;
        }
        let Some(mut class) = self.this else {
            return false;
        };
        if let Some(def) = self.class_definition(class)
            && self.p.sema.is_closure(def)
        {
            let Some(field) = self
                .p
                .sema
                .lookup_member(def, "this")
                .into_iter()
                .find(|m| matches!(self.p.sema.entity(*m).kind, EntityKind::Field(_)))
            else {
                return false;
            };
            let pointer = self.p.sema.declared_type(field);
            let pointer = self.p.sema.canonical(pointer);
            let Type::Pointer(enclosing) = *self.p.sema.ty(pointer) else {
                return false;
            };
            class = enclosing;
        }
        let Some(def) = self.class_definition(class) else {
            return false;
        };
        self.p
            .sema
            .lookup_member(def, n)
            .into_iter()
            .any(|m| match &self.p.sema.entity(m).kind {
                EntityKind::Field(_) => true,
                EntityKind::Function(f) => !f.is_static,
                _ => false,
            })
    }

    /// Whether the qualified name `r` (`C::v`) names a non-static member
    /// of the class of the object the body runs on, or of one of its
    /// bases.
    fn qualifies_enclosing_member(&mut self, r: Tokens) -> bool {
        if !self.has_enclosing_object() {
            return false;
        }
        let Some(class) = self.enclosing_class() else {
            return false;
        };
        let Some(enclosing) = self.class_definition(class) else {
            return false;
        };
        let (pos, end) = (self.pos, self.end);
        self.pos = r.start;
        self.end = r.end;
        let name = self.read_name();
        let read_all = self.pos == r.end;
        (self.pos, self.end) = (pos, end);
        let Ok(name) = name else {
            return false;
        };
        if !read_all {
            return false;
        }
        let ctx = self.ctx.clone();
        let Some((crate::sema::Found::Entity(e), _)) = self.p.sema.resolve_name(&name, &ctx) else {
            return false;
        };
        let members: Vec<_> = self
            .p
            .sema
            .overloads(e)
            .into_iter()
            .chain(std::iter::once(e))
            .flat_map(|m| self.p.sema.follow(m))
            .collect();
        members.into_iter().any(|m| {
            let non_static = match &self.p.sema.entity(m).kind {
                EntityKind::Field(_) => true,
                EntityKind::Function(f) => !f.is_static,
                _ => false,
            };
            non_static
                && self
                    .p
                    .sema
                    .entity(m)
                    .parent
                    .is_some_and(|p| self.is_or_derives_from(enclosing, p))
        })
    }

    /// Whether class `def` is class `base` or derives from it.
    fn is_or_derives_from(
        &mut self,
        def: crate::sema::EntityId,
        base: crate::sema::EntityId,
    ) -> bool {
        if def == base {
            return true;
        }
        let bases = self.p.sema.bases(def);
        bases.iter().any(|b| {
            self.class_definition(*b)
                .is_some_and(|d| self.is_or_derives_from(d, base))
        })
    }

    /// The object a member function's body runs on, and its class: in a
    /// lambda's body, the object its closure captured.
    pub(crate) fn enclosing_object(
        &mut self,
        at: usize,
    ) -> Result<(Expression, crate::sema::TypeId)> {
        let class = self
            .this
            .ok_or_else(|| LowerError::at(at, "`this` outside a member function"))?;
        if let Some(def) = self.class_definition(class)
            && self.p.sema.is_closure(def)
        {
            let field = self
                .p
                .sema
                .lookup_member(def, "this")
                .into_iter()
                .find(|m| matches!(self.p.sema.entity(*m).kind, EntityKind::Field(_)));
            let Some(field) = field else {
                // Not captured: named only in unevaluated operands
                // (`sizeof(v)`), where only its type matters, so no
                // object that runs may be reached through it.
                return match self.p.uncaptured_this.get(&(self.p.unit, def)) {
                    Some(&class) => Ok((
                        super::conversions::constant(0, uast_semantic::ValueType::Pointer, at)?,
                        class,
                    )),
                    None => {
                        Err(self.unsupported(at, "`this` in a lambda that does not capture it"))
                    }
                };
            };
            let op = self.field_operand(
                def,
                field,
                super::conversions::name(super::body::THIS),
                Category::LValue,
                at,
            )?;
            let (address, pointer) = self.value(op, at)?;
            let pointer = self.p.sema.canonical(pointer);
            let Type::Pointer(enclosing) = *self.p.sema.ty(pointer) else {
                return Err(LowerError::at(
                    at,
                    "a captured `this` that is not a pointer",
                ));
            };
            return Ok((address, enclosing));
        }
        Ok((super::conversions::name(super::body::THIS), class))
    }

    /// The class of the object the body runs on, captured or not: in a
    /// lambda's body, the enclosing one's.
    fn enclosing_class(&mut self) -> Option<crate::sema::TypeId> {
        let class = self.this?;
        let Some(def) = self.class_definition(class) else {
            return Some(class);
        };
        if !self.p.sema.is_closure(def) {
            return Some(class);
        }
        let field = self
            .p
            .sema
            .lookup_member(def, "this")
            .into_iter()
            .find(|m| matches!(self.p.sema.entity(*m).kind, EntityKind::Field(_)));
        match field {
            Some(field) => {
                let pointer = self.p.sema.declared_type(field);
                let pointer = self.p.sema.canonical(pointer);
                match *self.p.sema.ty(pointer) {
                    Type::Pointer(enclosing) => Some(enclosing),
                    _ => None,
                }
            }
            None => self.p.uncaptured_this.get(&(self.p.unit, def)).copied(),
        }
    }

    /// The object member `m` of a class is reached through when named
    /// without one, and the object's class: in a lambda's body, the object
    /// its closure captured, unless `m` is the closure's own.
    pub(crate) fn implicit_object(
        &mut self,
        m: crate::sema::EntityId,
        at: usize,
    ) -> Result<(Expression, crate::sema::TypeId)> {
        let class = self
            .this
            .ok_or_else(|| self.unsupported(at, "a member named outside a member function"))?;
        if let Some(def) = self.class_definition(class)
            && self.p.sema.is_closure(def)
            && self.p.sema.entity(m).parent != Some(def)
        {
            return self.enclosing_object(at);
        }
        Ok((super::conversions::name(super::body::THIS), class))
    }

    /// A local captured by its name: by reference, or by copy.
    fn captured_local(&mut self, n: &str, by_reference: bool, at: usize) -> Result<Capture> {
        let local = self
            .local(n)
            .cloned()
            .ok_or_else(|| LowerError::at(at, format!("`{n}` captured is not a local")))?;
        let op = self.local_operand(&local);
        // A static local is not copied: the closure names the one object,
        // as its body would.
        let by_reference = by_reference || local.storage == super::Storage::Global;
        let ty = if by_reference {
            self.p.sema.intern(Type::LValueReference(local.ty))
        } else {
            local.ty
        };
        Ok(Capture {
            name: local.name.clone(),
            ty,
            init: Init::Operand(op, at),
            at,
        })
    }

    /// `name = e`, `&name = e`, `name{e}`: a member made from an
    /// expression, its type deduced as `auto` (or `auto&`) would be.
    fn init_capture(&mut self, item: Tokens, out: &mut Vec<Statement>) -> Result<Capture> {
        let mut i = item.start;
        let by_reference = self.text(i) == "&";
        if by_reference {
            i += 1;
        }
        if self.p.sema.tokens[i].kind != TokenKind::Identifier {
            return Err(self.unsupported(item.start, "this capture"));
        }
        let name = self.p.sema.tokens[i].text.clone();
        let r = match self.text(i + 1) {
            "=" => i + 2..item.end,
            "(" | "{" => {
                let close = self.matching(i + 1)?;
                if close + 1 != item.end {
                    return Err(self.unsupported(item.start, "this capture"));
                }
                i + 2..close
            }
            _ => return Err(self.unsupported(item.start, "this capture")),
        };
        let op = self.operand_in(r, out)?;
        let ty = match &op {
            Operand::Value(_, t) | Operand::Object(_, t, _) => *t,
            _ => return Err(self.unsupported(item.start, "this capture")),
        };
        let ty = if by_reference {
            let r = self.p.sema.remove_reference(ty);
            self.p.sema.intern(Type::LValueReference(r))
        } else {
            self.p.sema.decay(ty)
        };
        Ok(Capture {
            name,
            ty,
            init: Init::Operand(op, item.start),
            at: item.start,
        })
    }
}

/// Whether a parameter's type is `auto`, as a generic lambda's is.
fn generic(t: &TypeName) -> bool {
    match t {
        TypeName::Auto => true,
        TypeName::Qualified(_, i)
        | TypeName::Pointer(i)
        | TypeName::LvalueReference(i)
        | TypeName::RvalueReference(i)
        | TypeName::Pack(i) => generic(i),
        _ => false,
    }
}
