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
        let (captures, uncaptured) = self.captures(&lambda, at, out)?;
        self.pos = lambda.body.end;
        let fields: Vec<(Rc<str>, crate::sema::TypeId)> =
            captures.iter().map(|c| (c.name.clone(), c.ty)).collect();
        let ctx = self.ctx.clone();
        let record = self.p.sema.closure(at, &lambda, &ctx, &fields);
        if !uncaptured.is_empty() {
            self.p.unevaluated.insert(record, uncaptured);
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
        at: usize,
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
                ["this"] | ["*", "this"] => {
                    return Err(self.unsupported(item.start, "a lambda capturing `this`"));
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
            let parameters: Vec<Rc<str>> = lambda
                .ty
                .parameters
                .iter()
                .filter_map(|p| p.name.clone())
                .collect();
            // Names the body declares itself are its own after their
            // declarations.
            let declared = self.body_declarations(lambda.body.clone())?;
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
                    return Err(self.unsupported(at, "a lambda capturing `this`"));
                }
                if t.kind != TokenKind::Identifier
                    || i > 0 && matches!(self.text(i - 1), "." | "->" | "::")
                    || matches!(self.text(i + 1), "::")
                {
                    continue;
                }
                let n = t.text.clone();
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
                }
            }
        }
        // Those also captured are the closure's members.
        uncaptured.retain(|l| !captures.iter().any(|c| c.name == l.name));
        Ok((captures, uncaptured))
    }

    /// The names a lambda's body (`body`, braces included) declares, each
    /// with where it is in scope: from its declarator to the end of its
    /// block.
    fn body_declarations(&self, body: Tokens) -> Result<Vec<(Rc<str>, Tokens)>> {
        let mut out = vec![];
        for (name, at) in self.p.sema.declarations_in(body.clone()) {
            if !self.declares(body.start, at) {
                continue;
            }
            // The innermost block open at the declarator.
            let mut depth = 0i32;
            let mut open = body.start;
            for i in (body.start..at).rev() {
                match self.text(i) {
                    "}" => depth += 1,
                    "{" if depth == 0 => {
                        open = i;
                        break;
                    }
                    "{" => depth -= 1,
                    _ => {}
                }
            }
            let close = self.matching(open)?;
            out.push((name, at..close));
        }
        Ok(out)
    }

    /// Whether the name at `at` is a declarator: what comes before it in
    /// its statement is a type (names, `::`, template arguments, `*`, `&`,
    /// cv-qualifiers), not an expression such as `return a * b`.
    fn declares(&self, start: usize, at: usize) -> bool {
        let mut first = at;
        let mut depth = 0i32;
        while first > start + 1 {
            match self.text(first - 1) {
                "{" | ";" | "}" if depth == 0 => break,
                // A `for`'s or `if`'s own declaration, or a nested
                // lambda's parameter; inside any other parentheses, an
                // expression.
                "(" if depth == 0 => {
                    let before = if first >= 2 { self.text(first - 2) } else { "" };
                    if matches!(before, "for" | "if" | "while" | "switch" | "]") {
                        break;
                    }
                    return false;
                }
                ")" | "]" => depth += 1,
                "(" | "[" => depth -= 1,
                _ => {}
            }
            first -= 1;
        }
        let head = self.text(first);
        if matches!(
            head,
            "return" | "co_return" | "co_yield" | "throw" | "case" | "else" | "delete" | "new"
        ) || self.local(head).is_some()
        {
            return false;
        }
        // Inside template arguments, attributes and `alignas(...)` or
        // `decltype(...)`, anything; outside them, only a type's tokens.
        let mut nested = 0i32;
        let mut angles = 0i32;
        for i in first..at {
            let t = &self.p.sema.tokens[i];
            match &*t.text {
                "(" | "[" => {
                    let opener = if i > first { self.text(i - 1) } else { "" };
                    if nested == 0
                        && t.is("(")
                        && !matches!(
                            opener,
                            "alignas" | "_Alignas" | "decltype" | "__attribute__"
                        )
                    {
                        return false;
                    }
                    nested += 1;
                }
                ")" | "]" => nested -= 1,
                _ if nested > 0 => {}
                "<" => angles += 1,
                ">" => angles -= 1,
                ">>" => angles -= 2,
                _ if angles > 0 => {}
                _ if t.kind == TokenKind::Identifier => {}
                "::" | "," | "*" | "&" | "&&" | "..." => {}
                _ => return false,
            }
        }
        true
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
