//! The names a lambda's body declares, read as the lowering reads its
//! statements, so that a capture default leaves them out where they are in
//! scope.

use std::rc::Rc;

use super::Body;
use super::body::Result;
use crate::Parser;
use crate::TokenKind;
use crate::syntax::Tokens;

/// Names declared, each with the tokens where it is in scope; and the
/// local type aliases declared, each with where it is in scope, which make
/// declarations of what follows. Scopes are token ranges, so a nested
/// lambda's body, read after its enclosing block, still sees the enclosing
/// block's aliases.
pub(crate) type Declared = (Vec<(Rc<str>, Tokens)>, Vec<(Rc<str>, Tokens)>);

impl Body<'_, '_> {
    /// The names a lambda's `parameters` and body (`body`, braces
    /// included) declare, its nested lambdas' included, each with where
    /// it is in scope: from its declarator to the end of its block, or of
    /// the statement whose
    /// condition declares it. A declaration is a statement whose first
    /// name is a type here, as the lowering reads statements.
    pub(crate) fn body_declarations(
        &mut self,
        body: Tokens,
        parameters: &[Rc<str>],
    ) -> Result<Declared> {
        let (pos, end) = (self.pos, self.end);
        // The lambda's parameters are variables throughout its body.
        let mut out: Declared = (
            parameters
                .iter()
                .map(|p| (p.clone(), body.clone()))
                .collect(),
            vec![],
        );
        let r = self.lambda_body_declarations(body, &mut out);
        (self.pos, self.end) = (pos, end);
        r?;
        Ok(out)
    }

    /// The declarations of `body` and of the lambdas within it.
    fn lambda_body_declarations(&mut self, body: Tokens, out: &mut Declared) -> Result<()> {
        self.block_declarations(body.start, out)?;
        // Nested lambdas: their parameters and their bodies' names.
        let mut i = body.start + 1;
        while i + 1 < body.end {
            if self.text(i) == "["
                && Parser::lambda_starts_at(&self.p.sema.tokens, i)
                && let Some(l) = Parser::lambda_in(&self.p.sema.tokens, i, body.end)
            {
                for p in &l.ty.parameters {
                    if let Some(n) = &p.name {
                        out.0.push((n.clone(), l.body.clone()));
                    }
                }
                // Its init-captures are variables in its body too.
                for n in self.init_capture_names(l.captures.clone()) {
                    out.0.push((n, l.body.clone()));
                }
                self.block_declarations(l.body.start, out)?;
            }
            i += 1;
        }
        Ok(())
    }

    /// The names a lambda's init-captures (`x = e`, `&x = e`, `x(e)`,
    /// `x{e}`) declare, among the capture brackets' tokens `captures`.
    pub(crate) fn init_capture_names(&mut self, captures: Tokens) -> Vec<Rc<str>> {
        let mut names = vec![];
        for item in self.items(captures.start, captures.end) {
            let mut i = item.start;
            if self.text(i) == "&" {
                i += 1;
            }
            if i + 1 < item.end
                && self.p.sema.tokens[i].kind == TokenKind::Identifier
                && matches!(self.text(i + 1), "=" | "(" | "{")
            {
                names.push(self.p.sema.tokens[i].text.clone());
            }
        }
        names
    }

    /// The declarations in the block opening at `open`.
    fn block_declarations(&mut self, open: usize, out: &mut Declared) -> Result<()> {
        let close = self.matching(open)?;
        let mut i = open + 1;
        while i < close {
            i = self.statement_declarations(i, close, close, out)?;
        }
        Ok(())
    }

    /// The declarations of the statement at `i`, within a block ending at
    /// `close`, whose names are in scope until `scope_end`. Where the next
    /// statement starts.
    fn statement_declarations(
        &mut self,
        i: usize,
        close: usize,
        scope_end: usize,
        out: &mut Declared,
    ) -> Result<usize> {
        let i = self.past_attributes(i, close)?;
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
                let head = self.first_part(open + 1, paren_close, self.text(i) == "for");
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

    /// Past the attributes at `i`: `[[...]]`, `__attribute__((...))`.
    fn past_attributes(&mut self, mut i: usize, close: usize) -> Result<usize> {
        while i < close {
            if self.text(i) == "[" && self.text(i + 1) == "[" {
                i = self.matching(i)? + 1;
            } else if self.text(i) == "__attribute__" {
                i = self.matching(i + 1)? + 1;
            } else {
                break;
            }
        }
        Ok(i)
    }

    /// Where the statement at `i` ends: after its `;` or block.
    fn statement_end(&mut self, i: usize, close: usize) -> Result<usize> {
        let i = self.past_attributes(i, close)?;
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

    /// A `for`'s, `if`'s or `switch`'s first part: through its first `;`,
    /// or up to a range-based `for`'s `:` (one no `?` pairs with).
    fn first_part(&mut self, start: usize, end: usize, for_head: bool) -> Tokens {
        let mut j = start;
        let mut conditionals = 0;
        while j < end {
            match self.text(j) {
                ";" => return start..j + 1,
                "?" => conditionals += 1,
                ":" if conditionals > 0 => conditionals -= 1,
                ":" if for_head => return start..j,
                "(" | "[" | "{" => {
                    if let Ok(c) = self.matching(j) {
                        j = c;
                    }
                }
                _ => {}
            }
            j += 1;
        }
        start..j
    }

    /// The names the statement `r` declares, if it is a declaration, in
    /// scope until `scope_end`.
    fn declared(&mut self, r: Tokens, scope_end: usize, out: &mut Declared) -> Result<()> {
        if r.is_empty() {
            return Ok(());
        }
        // A local alias: `using T = ...;`, `typedef ... T;`.
        if self.text(r.start) == "using"
            && self.text(r.start + 2) == "="
            && self.p.sema.tokens[r.start + 1].kind == TokenKind::Identifier
        {
            let n = self.p.sema.tokens[r.start + 1].text.clone();
            out.1.push((n, r.start..scope_end));
            return Ok(());
        }
        if self.text(r.start) == "typedef" {
            let last = (r.start..r.end)
                .rev()
                .find(|k| self.p.sema.tokens[*k].kind == TokenKind::Identifier);
            if let Some(k) = last {
                let n = self.p.sema.tokens[k].text.clone();
                out.1.push((n, r.start..scope_end));
            }
            return Ok(());
        }
        // A statement led by a variable the body declares (a nested
        // lambda's parameter among them) is an expression.
        let head = self.text(r.start).to_string();
        if out
            .0
            .iter()
            .any(|(n, scope)| **n == *head && scope.contains(&r.start))
        {
            return Ok(());
        }
        self.pos = r.start;
        self.end = r.end;
        let aliased = out
            .1
            .iter()
            .any(|(a, scope)| **a == *head && scope.contains(&r.start));
        if !aliased && !self.is_declaration()? {
            return Ok(());
        }
        // Past the specifiers: keywords, `alignas(...)`, and the one type
        // (built-in words, `auto`, `decltype(...)`, or a name as the
        // lowering reads it).
        let mut j = r.start;
        let mut typed = false;
        while j < r.end {
            let t = self.text(j).to_string();
            if t == "alignas" {
                j = self.matching(j + 1)? + 1;
            } else if t == "decltype" {
                j = self.matching(j + 1)? + 1;
                typed = true;
            } else if super::declarations::is_builtin(&t) || t == "auto" {
                j += 1;
                typed = true;
            } else if super::declarations::DECLARATION_KEYWORDS.contains(&t.as_str())
                || t == "typename"
            {
                j += 1;
            } else if !typed && (t == "::" || self.p.sema.tokens[j].kind == TokenKind::Identifier) {
                self.pos = j;
                if self.read_name().is_err() {
                    return Err(self.unsupported(r.start, "this declaration in a lambda"));
                }
                j = self.pos;
                typed = true;
            } else {
                break;
            }
        }
        // A structured binding: `auto [a, b] = ...`.
        if self.text(j) == "[" || matches!(self.text(j), "&" | "&&") && self.text(j + 1) == "[" {
            let open = if self.text(j) == "[" { j } else { j + 1 };
            let close = self.matching(open)?;
            for (k, token) in self
                .p
                .sema
                .tokens
                .iter()
                .enumerate()
                .take(close)
                .skip(open + 1)
            {
                if token.kind == TokenKind::Identifier {
                    let n = token.text.clone();
                    out.0.push((n, k..scope_end));
                }
            }
            return Ok(());
        }
        // Each declarator, the commas between them found as the lowering
        // finds a list's items (template arguments kept whole), its
        // initializer left out.
        let end = if self.text(r.end - 1) == ";" {
            r.end - 1
        } else {
            r.end
        };
        for item in self.items(j, end) {
            let mut stop = item.start;
            while stop < item.end && !matches!(self.text(stop), "=" | "{") {
                if matches!(self.text(stop), "(" | "[") {
                    stop = self.matching(stop)?;
                }
                stop += 1;
            }
            // `x(1)`: a direct initializer, not a function's parameters.
            if stop == item.end
                && self.text(stop - 1) == ")"
                && let Some(open) = (item.start..stop).find(|k| self.text(*k) == "(")
                && self.matching(open)? == stop - 1
                && open > item.start
                && self.p.sema.tokens[open - 1].kind == TokenKind::Identifier
            {
                stop = open;
            }
            let (n, at) = Parser::declarator_name_in(&self.p.sema.tokens, item.start..stop)
                .ok_or_else(|| self.unsupported(item.start, "this declarator in a lambda"))?;
            out.0.push((n, at..scope_end));
        }
        Ok(())
    }
}
