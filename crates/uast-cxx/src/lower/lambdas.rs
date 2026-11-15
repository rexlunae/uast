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
    /// block, or of the statement whose condition declares it. Statements
    /// are read as the lowering reads them: a declaration is one whose
    /// first name is a type here.
    fn body_declarations(&mut self, body: Tokens) -> Result<Vec<(Rc<str>, Tokens)>> {
        let (pos, end) = (self.pos, self.end);
        let mut out = vec![];
        let r = self.block_declarations(body.start, &mut out);
        (self.pos, self.end) = (pos, end);
        r?;
        Ok(out)
    }

    /// The declarations in the block opening at `open`.
    fn block_declarations(&mut self, open: usize, out: &mut Vec<(Rc<str>, Tokens)>) -> Result<()> {
        let close = self.matching(open)?;
        let mut i = open + 1;
        while i < close {
            i = self.statement_declarations(i, close, close, out)?;
        }
        Ok(())
    }

    /// The declarations of the statement at `i`, within a block ending at
    /// `close`, whose names are in scope until `scope_end`: where the
    /// statement after it starts.
    fn statement_declarations(
        &mut self,
        i: usize,
        close: usize,
        scope_end: usize,
        out: &mut Vec<(Rc<str>, Tokens)>,
    ) -> Result<usize> {
        match self.text(i) {
            "{" => {
                self.block_declarations(i, out)?;
                Ok(self.matching(i)? + 1)
            }
            ";" => Ok(i + 1),
            "if" | "while" | "switch" | "for" => {
                let mut open = i + 1;
                if self.text(open) == "constexpr" {
                    open += 1;
                }
                let paren_close = self.matching(open)?;
                let body = self.statement_end(paren_close + 1, close)?;
                let mut end = body;
                if self.text(i) == "if" && self.text(end) == "else" {
                    end = self.statement_end(end + 1, close)?;
                }
                // What the parentheses declare is the statement's.
                let head = self.first_part(open + 1, paren_close);
                self.declared(head, end, out)?;
                self.statement_declarations(paren_close + 1, close, body, out)?;
                if end != body {
                    self.statement_declarations(body + 1, close, end, out)?;
                }
                Ok(end)
            }
            "do" => {
                let body = self.statement_declarations(i + 1, close, close, out)?;
                self.statement_end(body, close)
            }
            "case" | "default" => {
                let mut j = i;
                while j < close && self.text(j) != ":" {
                    j += 1;
                }
                Ok(j + 1)
            }
            _ => {
                let end = self.statement_end(i, close)?;
                self.declared(i..end, scope_end, out)?;
                Ok(end)
            }
        }
    }

    /// Where the statement at `i` ends: after its `;` or block.
    fn statement_end(&mut self, i: usize, close: usize) -> Result<usize> {
        match self.text(i) {
            "{" => Ok(self.matching(i)? + 1),
            "if" | "while" | "switch" | "for" => {
                let mut open = i + 1;
                if self.text(open) == "constexpr" {
                    open += 1;
                }
                let paren_close = self.matching(open)?;
                let mut end = self.statement_end(paren_close + 1, close)?;
                if self.text(i) == "if" && self.text(end) == "else" {
                    end = self.statement_end(end + 1, close)?;
                }
                Ok(end)
            }
            "do" => {
                let body = self.statement_end(i + 1, close)?;
                self.statement_end(body, close)
            }
            _ => {
                let mut j = i;
                while j < close && self.text(j) != ";" {
                    if matches!(self.text(j), "(" | "[" | "{") {
                        j = self.matching(j)?;
                    }
                    j += 1;
                }
                Ok((j + 1).min(close))
            }
        }
    }

    /// A `for`'s, `if`'s or `switch`'s first part: up to its first `;`, or
    /// a range-based `for`'s `:`.
    fn first_part(&mut self, start: usize, end: usize) -> Tokens {
        let mut j = start;
        while j < end && !matches!(self.text(j), ";" | ":") {
            if matches!(self.text(j), "(" | "[" | "{")
                && let Ok(c) = self.matching(j)
            {
                j = c;
            }
            j += 1;
        }
        // An init-statement keeps its `;`.
        if j < end && self.text(j) == ";" {
            j += 1;
        }
        start..j
    }

    /// The names the statement `r` declares, if it is a declaration, in
    /// scope until `scope_end`.
    fn declared(
        &mut self,
        r: Tokens,
        scope_end: usize,
        out: &mut Vec<(Rc<str>, Tokens)>,
    ) -> Result<()> {
        if r.is_empty() {
            return Ok(());
        }
        self.pos = r.start;
        self.end = r.end;
        if !self.is_declaration()? {
            return Ok(());
        }
        // Past the specifiers: keywords, `alignas(...)`, and the type's
        // name as the lowering reads it.
        let mut j = r.start;
        let mut named = false;
        while j < r.end {
            let t = self.text(j);
            if t == "alignas" || t == "decltype" {
                j = self.matching(j + 1)? + 1;
            } else if super::declarations::DECLARATION_KEYWORDS.contains(&t) || t == "typename" {
                j += 1;
            } else if !named && (t == "::" || self.p.sema.tokens[j].kind == TokenKind::Identifier) {
                self.pos = j;
                if self.read_name().is_err() {
                    return Ok(());
                }
                j = self.pos;
                named = true;
            } else {
                break;
            }
        }
        // A structured binding: `auto [a, b] = ...`.
        if self.text(j) == "[" || self.text(j) == "&" && self.text(j + 1) == "[" {
            let open = if self.text(j) == "[" { j } else { j + 1 };
            let close = self.matching(open)?;
            for k in open + 1..close {
                if self.p.sema.tokens[k].kind == TokenKind::Identifier {
                    let n = self.p.sema.tokens[k].text.clone();
                    out.push((n, k..scope_end));
                }
            }
            return Ok(());
        }
        let names = Parser::declarator_names_in(&self.p.sema.tokens, j..r.end)
            .ok_or_else(|| self.unsupported(r.start, "this declaration in a lambda"))?;
        for (n, at) in names {
            out.push((n, at..scope_end));
        }
        Ok(())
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
