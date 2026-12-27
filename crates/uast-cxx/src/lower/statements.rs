//! Statements: blocks, declarations, `if`, loops, `switch` and jumps.
//!
//! Every loop becomes `while true` with its condition tested inside, so a
//! condition's effects run each time it is tested. A loop's body is a loop
//! of one iteration inside it, which `continue` leaves.

use std::collections::HashSet;
use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Literal, Statement, UnaryOp};

use super::body::{Jump, Result, Returns};
use super::conversions::{binary, constant, name};
use super::{Body, LowerError, Lvalue, Operand};
use crate::sema::{Builtin, Category};

fn yes() -> Expression {
    Expression::new(K::Literal(Literal::Boolean(true)), Span::EMPTY)
}

pub(crate) fn not(e: Expression) -> Expression {
    Expression::new(
        K::Unary {
            op: UnaryOp::Not,
            operand: Box::new(e),
        },
        Span::EMPTY,
    )
}

/// Whether `s` is or holds a label.
fn holds_label(s: &Statement) -> bool {
    match s {
        Statement::Label { .. } => true,
        Statement::If {
            then_body,
            else_body,
            ..
        } => then_body.iter().chain(else_body).any(holds_label),
        Statement::While { body, .. } | Statement::ForEach { body, .. } => {
            body.iter().any(holds_label)
        }
        _ => false,
    }
}

/// What a label of the function is named in its body.
fn label_binding(label: &str) -> String {
    format!("{label}__label")
}

/// `while true` with a label.
pub(crate) fn forever(label: &str, body: Vec<Statement>) -> Statement {
    Statement::While {
        condition: yes(),
        body,
        label: Some(label.into()),
    }
}

pub(crate) fn leave(label: &str) -> Statement {
    Statement::Break {
        label: Some(label.into()),
    }
}

impl Body<'_, '_> {
    /// Lowers the statements of the block whose braces are at `open` and
    /// `close`; reading goes on after it.
    pub(crate) fn block(
        &mut self,
        open: usize,
        close: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let end = self.end;
        self.open_scope();
        self.pos = open + 1;
        self.end = close;
        while self.pos < close {
            self.statement(out)?;
        }
        self.close_scope(out)?;
        self.end = end;
        self.pos = close + 1;
        Ok(())
    }

    /// Lowers one statement, in a scope of its own.
    fn scoped(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        self.open_scope();
        self.statement(out)?;
        self.close_scope(out)
    }

    /// Lowers the statement being read.
    pub(crate) fn statement(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        // Attributes (`[[maybe_unused]] int n = 0;`, `[[likely]]`) change
        // nothing lowered; a lambda never begins with `[[`.
        while self.peek() == "[" && self.text(self.pos + 1) == "[" {
            self.pos = self.matching(self.pos)? + 1;
        }
        let at = self.pos;
        match self.peek() {
            "{" => {
                let close = self.matching(at)?;
                self.block(at, close, out)
            }
            ";" => {
                self.pos += 1;
                Ok(())
            }
            "if" => self.if_(out),
            "while" => self.while_(out),
            "do" => self.do_(out),
            "for" => self.for_(out),
            "switch" => self.switch(out),
            "break" => {
                self.pos += 1;
                self.expect(";")?;
                let jump = self
                    .jumps
                    .last()
                    .cloned()
                    .ok_or_else(|| LowerError::at(at, "`break` outside a loop or switch"))?;
                self.leave_scopes(jump.exit_depth, out)?;
                out.push(leave(&jump.exit));
                Ok(())
            }
            "continue" => {
                self.pos += 1;
                self.expect(";")?;
                let (next, depth) = self
                    .jumps
                    .iter()
                    .rev()
                    .find_map(|j| j.next.clone().map(|n| (n, j.next_depth)))
                    .ok_or_else(|| LowerError::at(at, "`continue` outside a loop"))?;
                self.leave_scopes(depth, out)?;
                out.push(leave(&next));
                Ok(())
            }
            "return" => self.return_(out),
            "static_assert" => {
                self.pos = self.find_from(";", at, self.end)? + 1;
                Ok(())
            }
            "goto" => {
                if !self.p.sema.tokens[at + 1].is_identifier() {
                    return Err(self.unsupported(at, "a computed goto"));
                }
                self.pos = at + 2;
                self.expect(";")?;
                // The objects a goto leaves would need destroying, and a
                // forward one cannot know which it leaves.
                if self.scopes.iter().any(|s| !s.cleanups.is_empty()) {
                    return Err(
                        self.unsupported(at, "a goto out of a scope with objects to destroy")
                    );
                }
                out.push(Statement::Goto {
                    label: label_binding(self.text(at + 1)),
                });
                Ok(())
            }
            "try" | "asm" | "__asm__" | "co_return" | "co_yield" => {
                Err(self.unsupported(at, &format!("`{}`", self.peek())))
            }
            "case" | "default" => Err(LowerError::at(at, "a case label outside a switch's body")),
            "using"
                if self.p.sema.tokens[at + 1].is_identifier()
                    && self.peek_at(1) != "namespace"
                    && matches!(self.peek_at(2), "=" | "[[" | "[") =>
            {
                self.local_alias(at)
            }
            "using"
                if self.peek_at(1) != "namespace"
                    && (self.p.sema.tokens[at + 1].is_identifier()
                        || matches!(self.peek_at(1), "::" | "typename")) =>
            {
                self.local_using(at)
            }
            "typedef" => self.local_typedef(at),
            "struct" | "class" | "union" if self.defines_local_class(at) => self.local_class(at),
            "using" | "namespace" => {
                Err(self.unsupported(at, &format!("`{}` in a function", self.peek())))
            }
            _ => {
                if self.peek_at(1) == ":" && self.p.sema.tokens[at].is_identifier() {
                    out.push(Statement::Label {
                        name: label_binding(self.text(at)),
                    });
                    self.pos = at + 2;
                    // A label may end a block.
                    if self.pos < self.end && self.peek() != "}" {
                        self.statement(out)?;
                    }
                    return Ok(());
                }
                if self.is_declaration()? {
                    return self.declaration(out);
                }
                let semi = self.find_from(";", at, self.end)?;
                let end = self.end;
                self.end = semi;
                let mark = self.temporaries.len();
                self.expression(out)?;
                if self.pos != semi {
                    return Err(self.error("expected `;`"));
                }
                self.end_temporaries(mark, out)?;
                self.end = end;
                self.pos = semi + 1;
                Ok(())
            }
        }
    }

    /// The condition in the parentheses at `open`, its effects to `out`.
    fn parenthesized_condition(
        &mut self,
        open: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        let close = self.matching(open)?;
        if self.find_from(";", open + 1, close).is_ok() {
            return Err(self.unsupported(open, "a statement before a condition"));
        }
        self.condition_between(open, close, out)
    }

    /// The condition after `start` (a `(` or an init-statement's `;`) up
    /// to `close` (a `)` or a `for`'s `;`), its effects to `out`.
    fn condition_between(
        &mut self,
        start: usize,
        close: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        let open = start;
        let end = self.end;
        self.pos = open + 1;
        self.end = close;
        let mark = self.temporaries.len();
        let c = if self.is_condition_declaration()? {
            self.condition_declaration(out)?
        } else {
            self.expression(out)?
        };
        if self.pos != close {
            let expected = self.text(close).to_string();
            return Err(self.error(&format!("expected `{expected}`")));
        }
        let c = self.truth(c, open, out)?;
        let c = self.full_condition(c, mark, out)?;
        self.end = end;
        self.pos = close + 1;
        Ok(c)
    }

    /// The index just past the statement at `pos`, not lowered.
    fn skip(&self, pos: usize) -> Result<usize> {
        match self.text(pos) {
            "{" => Ok(self.matching(pos)? + 1),
            "if" => {
                let mut p = pos + 1;
                if self.text(p) == "constexpr" {
                    p += 1;
                }
                let after = self.skip(self.matching(p)? + 1)?;
                if self.text(after) == "else" {
                    self.skip(after + 1)
                } else {
                    Ok(after)
                }
            }
            "for" | "while" | "switch" => self.skip(self.matching(pos + 1)? + 1),
            "do" => {
                let after = self.skip(pos + 1)?;
                Ok(self.find_from(";", after, self.end)? + 1)
            }
            // A labelled statement.
            _ if self.text(pos + 1) == ":" && self.p.sema.tokens[pos].is_identifier() => {
                self.skip(pos + 2)
            }
            _ => Ok(self.find_from(";", pos, self.end)? + 1),
        }
    }

    fn if_(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        let at = self.pos;
        self.pos += 1;
        if self.eat("constexpr") {
            return self.if_constexpr(at, out);
        }
        if !self.at("(") {
            return Err(self.unsupported(at, "`if consteval`"));
        }
        // `if (init; condition)` or `if (T x = expr)`: the scope lasts through
        // both branches.
        let open = self.pos;
        let close = self.matching(open)?;
        self.open_scope();
        let condition = if let Ok(semi) = self.find_from(";", open + 1, close) {
            let end = self.end;
            self.pos = open + 1;
            self.end = semi + 1;
            let init = self.statement(out);
            self.end = end;
            init?;
            self.condition_between(semi, close, out)?
        } else {
            self.parenthesized_condition(open, out)?
        };
        self.if_branches(condition, out)?;
        self.close_scope(out)
    }

    /// The branches of an `if` whose condition is lowered.
    fn if_branches(&mut self, condition: Expression, out: &mut Vec<Statement>) -> Result<()> {
        let mut then_body = vec![];
        self.scoped(&mut then_body)?;
        let mut else_body = vec![];
        if self.eat("else") {
            self.scoped(&mut else_body)?;
        }
        out.push(Statement::If {
            condition,
            then_body,
            else_body,
        });
        Ok(())
    }

    /// `if constexpr`: only the branch the constant picks is lowered, as
    /// only it is instantiated.
    fn if_constexpr(&mut self, at: usize, out: &mut Vec<Statement>) -> Result<()> {
        let open = self.pos;
        let close = self.matching(open)?;
        let ctx = self.ctx.clone();
        // A requires-expression in the condition can use the body's
        // locals: those it names, each the innermost of its name, as a
        // name in it finds one, found by the map of each scope. Only
        // those are given, so that a condition costs what it names, where
        // every local of every scope was given and looked through.
        let mut named = HashSet::new();
        let locals: Vec<_> = (open + 1..close)
            .filter_map(|i| {
                let text = self.text(i);
                if !named.insert(text) {
                    return None;
                }
                let local = self.local(text)?;
                Some((ctx.scope, local.name.clone(), local.declared))
            })
            .collect();
        let depth = self.p.sema.named_types.len();
        self.p.sema.named_types.extend(locals);
        let value = self.p.sema.evaluate(open + 1..close, &ctx);
        self.p.sema.named_types.truncate(depth);
        let value =
            value.map_err(|e| LowerError::at(at, format!("an `if constexpr` condition: {e:?}")))?;
        let truth = value.integer().ok_or_else(|| {
            LowerError::at(at, "an `if constexpr` condition that is not a number")
        })? != 0;
        let then_start = close + 1;
        let then_end = self.skip(then_start)?;
        let has_else = self.text(then_end) == "else";
        let after = if has_else {
            self.skip(then_end + 1)?
        } else {
            then_end
        };
        if truth {
            self.pos = then_start;
            self.scoped(out)?;
        } else if has_else {
            self.pos = then_end + 1;
            self.scoped(out)?;
        }
        self.pos = after;
        Ok(())
    }

    fn while_(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        let open = self.pos + 1;
        let exit = self.binding("while");
        let mut body = vec![];
        let exit_depth = self.scopes.len();
        self.open_scope();
        let condition = self.parenthesized_condition(open, &mut body)?;
        let mut exit_body = vec![];
        self.leave_scopes(exit_depth, &mut exit_body)?;
        exit_body.push(leave(&exit));
        body.push(Statement::If {
            condition: not(condition),
            then_body: exit_body,
            else_body: vec![],
        });
        // `continue` starts the loop again, testing the condition after
        // destroying any variable declared by the condition.
        let next = self.binding("next");
        let next_depth = self.scopes.len();
        self.jumps.push(Jump {
            exit: exit.clone(),
            next: Some(next.clone()),
            exit_depth,
            next_depth,
        });
        let mut inner = vec![];
        let r = self.scoped(&mut inner);
        self.jumps.pop();
        r?;
        inner.push(leave(&next));
        body.push(forever(&next, inner));
        self.close_scope(&mut body)?;
        out.push(forever(&exit, body));
        Ok(())
    }

    fn do_(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        self.pos += 1;
        let exit = self.binding("do");
        let next = self.binding("next");
        let depth = self.scopes.len();
        self.jumps.push(Jump {
            exit: exit.clone(),
            next: Some(next.clone()),
            exit_depth: depth,
            next_depth: depth,
        });
        let mut inner = vec![];
        let r = self.scoped(&mut inner);
        self.jumps.pop();
        r?;
        inner.push(leave(&next));
        let mut body = vec![forever(&next, inner)];
        self.expect("while")?;
        let open = self.pos;
        let condition = self.parenthesized_condition(open, &mut body)?;
        self.expect(";")?;
        body.push(Statement::If {
            condition: not(condition),
            then_body: vec![leave(&exit)],
            else_body: vec![],
        });
        out.push(forever(&exit, body));
        Ok(())
    }

    fn for_(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        let open = self.pos + 1;
        if self.text(open) != "(" {
            return Err(self.error("expected `(`"));
        }
        let close = self.matching(open)?;
        let first = self.find_from(";", open + 1, close);
        let Ok(first) = first else {
            let colon = self.find_from(":", open + 1, close)?;
            return self.range_for(open, colon, close, out);
        };
        let second = self.find_from(";", first + 1, close)?;
        self.open_scope();
        // The init-statement, a declaration or an expression.
        let end = self.end;
        self.pos = open + 1;
        self.end = first + 1;
        self.statement(out)?;
        self.end = end;
        let exit = self.binding("for");
        let next = self.binding("next");
        let mut body = vec![];
        let exit_depth = self.scopes.len();
        self.open_scope();
        if second > first + 1 {
            let c = self.condition_between(first, second, &mut body)?;
            let mut exit_body = vec![];
            self.leave_scopes(exit_depth, &mut exit_body)?;
            exit_body.push(leave(&exit));
            body.push(Statement::If {
                condition: not(c),
                then_body: exit_body,
                else_body: vec![],
            });
        }
        self.pos = close + 1;
        let next_depth = self.scopes.len();
        self.jumps.push(Jump {
            exit: exit.clone(),
            next: Some(next.clone()),
            exit_depth,
            next_depth,
        });
        let mut inner = vec![];
        let r = self.scoped(&mut inner);
        self.jumps.pop();
        r?;
        let after = self.pos;
        inner.push(leave(&next));
        body.push(forever(&next, inner));
        if close > second + 1 {
            self.pos = second + 1;
            self.end = close;
            let mark = self.temporaries.len();
            self.expression(&mut body)?;
            self.end = end;
            if self.pos != close {
                return Err(self.error("expected `)`"));
            }
            self.end_temporaries(mark, &mut body)?;
        }
        self.close_scope(&mut body)?;
        out.push(forever(&exit, body));
        self.close_scope(out)?;
        self.pos = after;
        Ok(())
    }

    /// `switch`: each section runs when an earlier one ran on into it or
    /// its labels match, `default` when no label matches.
    fn switch(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        let at = self.pos;
        let open = self.pos + 1;
        let close = self.matching(open)?;
        let end = self.end;
        self.open_scope();
        let cond_start = if let Ok(semi) = self.find_from(";", open + 1, close) {
            self.pos = open + 1;
            self.end = semi + 1;
            let init = self.statement(out);
            self.end = end;
            init?;
            semi + 1
        } else {
            open + 1
        };
        self.pos = cond_start;
        self.end = close;
        let mark = self.temporaries.len();
        let operand = if self.is_condition_declaration()? {
            self.condition_declaration(out)?
        } else {
            self.expression(out)?
        };
        self.end = end;
        if self.pos != close {
            return Err(self.error("expected `)`"));
        }
        let (value, ty) = self.value(operand, at)?;
        let promoted = self.p.sema.promote(ty);
        let value = self.convert(value, ty, promoted, at)?;
        let vt = self.scalar_of(promoted, at)?;
        let subject = self.temporary();
        out.push(Statement::Let {
            name: subject.clone(),
            value_type: Some(vt),
            value,
            span: self.span(at),
        });
        self.end_temporaries(mark, out)?;
        let matched = self.temporary();
        out.push(Statement::Let {
            name: matched.clone(),
            value_type: Some(uast_semantic::ValueType::Boolean),
            value: Expression::new(K::Literal(Literal::Boolean(false)), Span::EMPTY),
            span: self.span(at),
        });
        self.pos = close + 1;
        // Its body: a block, or one statement, labels and all (as
        // `CHECK_EQ` writes `switch (0) case 0: default: if ...`).
        let braced = self.at("{");
        let (body_open, body_close) = if braced {
            (self.pos, self.matching(self.pos)?)
        } else {
            (close, end)
        };
        let exit = self.binding("switch");
        self.open_scope();
        let depth = self.scopes.len();
        self.jumps.push(Jump {
            exit: exit.clone(),
            next: None,
            exit_depth: depth,
            next_depth: depth,
        });
        let r = self.switch_sections(body_open, body_close, !braced, &subject, &matched, promoted);
        self.jumps.pop();
        let mut sections = r?;
        self.close_scope(&mut sections)?;
        sections.push(leave(&exit));
        out.push(forever(&exit, sections));
        self.close_scope(out)?;
        self.end = end;
        if braced {
            self.pos = body_close + 1;
        }
        Ok(())
    }

    /// The sections of a switch's body, after `open` and before `close`:
    /// all of them, or with `single`, the one statement there and the
    /// labels before it, leaving the position after it.
    fn switch_sections(
        &mut self,
        open: usize,
        close: usize,
        single: bool,
        subject: &str,
        matched: &str,
        ty: crate::sema::TypeId,
    ) -> Result<Vec<Statement>> {
        let vt = self.scalar_of(ty, open)?;
        // Each section: its labels' values, whether it is `default`, its
        // statements.
        let mut sections: Vec<(Vec<i128>, bool, Vec<Statement>)> = vec![];
        let mut values = vec![];
        self.pos = open + 1;
        self.end = close;
        while self.pos < close {
            if self.at("case") || self.at("default") {
                let mut labels = vec![];
                let mut default = false;
                while self.at("case") || self.at("default") {
                    if self.eat("default") {
                        default = true;
                    } else {
                        self.pos += 1;
                        let colon = self.find_from(":", self.pos, close)?;
                        let ctx = self.ctx.clone();
                        let v = self
                            .p
                            .sema
                            .evaluate(self.pos..colon, &ctx)
                            .ok()
                            .and_then(|v| v.integer())
                            .ok_or_else(|| {
                                self.unsupported(self.pos, "a case label that is not a constant")
                            })?;
                        labels.push(v);
                        values.push(v);
                        self.pos = colon;
                    }
                    self.expect(":")?;
                }
                sections.push((labels, default, vec![]));
                continue;
            }
            let Some(section) = sections.last_mut() else {
                return Err(self.unsupported(self.pos, "a statement before a switch's first label"));
            };
            let mut statements = std::mem::take(&mut section.2);
            let r = self.statement(&mut statements);
            if let Some(section) = sections.last_mut() {
                section.2 = statements;
            }
            r?;
            if single {
                break;
            }
        }
        let mut out = vec![];
        let any = values
            .iter()
            .map(|v| {
                Ok(binary(
                    uast_semantic::BinaryOp::Equal,
                    name(subject),
                    constant(*v, vt, open)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .reduce(|a, b| binary(uast_semantic::BinaryOp::Or, a, b));
        for (labels, default, statements) in sections {
            let mut condition = name(matched);
            for v in labels {
                condition = binary(
                    uast_semantic::BinaryOp::Or,
                    condition,
                    binary(
                        uast_semantic::BinaryOp::Equal,
                        name(subject),
                        constant(v, vt, open)?,
                    ),
                );
            }
            if default {
                let none = match &any {
                    Some(any) => not(any.clone()),
                    None => yes(),
                };
                condition = binary(uast_semantic::BinaryOp::Or, condition, none);
            }
            let mut then_body = vec![Statement::Assign {
                name: matched.into(),
                value: yes(),
                span: Span::EMPTY,
            }];
            then_body.extend(statements);
            // A goto to a label in the section enters it without its
            // test; falling out of it still falls into the next.
            if then_body.iter().any(holds_label) {
                then_body.push(Statement::Assign {
                    name: matched.into(),
                    value: yes(),
                    span: Span::EMPTY,
                });
            }
            out.push(Statement::If {
                condition,
                then_body,
                else_body: vec![],
            });
        }
        Ok(out)
    }

    fn return_(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        let at = self.pos;
        self.pos += 1;
        let semi = self.find_from(";", self.pos, self.end)?;
        let end = self.end;
        self.end = semi;
        let mark = self.temporaries.len();
        let r = self.return_value(at, semi, mark, out);
        self.end = end;
        r?;
        self.pos = semi + 1;
        Ok(())
    }

    /// The `return` at `at`, whose own temporaries are those made since
    /// `mark`.
    fn return_value(
        &mut self,
        at: usize,
        semi: usize,
        mark: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let unit = || Expression::new(K::Literal(Literal::Unit), Span::EMPTY);
        let value = match self.returns {
            Returns::Deduce => {
                let value = if self.pos < semi {
                    match self.expression(out)? {
                        Operand::Value(_, t) => Some((t, Category::PRValue)),
                        Operand::Object(_, t, c) => Some((t, c)),
                        _ => return Err(self.error("a `return` of no value")),
                    }
                } else {
                    None
                };
                return Err(self.p.deduced(value));
            }
            Returns::Nothing => {
                if self.pos < semi {
                    self.expression(out)?;
                }
                unit()
            }
            Returns::Value(t) => {
                if self.at("{") {
                    self.braced_scalar(t, out)?
                } else {
                    let op = self.expression(out)?;
                    self.value_as(op, t, at, out)?
                }
            }
            Returns::Reference(t) => {
                let op = self.expression(out)?;
                self.bind_reference(op, t, at, out)?
            }
            Returns::Object(t) => {
                // The local built in the result already.
                let built = self.p.sema.tokens[self.pos].is_identifier()
                    && self.pos + 1 == semi
                    && self
                        .local(self.text(self.pos))
                        .is_some_and(|l| l.binding == super::body::RESULT);
                if built {
                    self.pos = semi;
                } else {
                    let target = Lvalue::Memory(name(super::body::RESULT));
                    self.initialize_from_tokens(&target, t, at, out)?;
                }
                unit()
            }
        };
        if self.pos != semi {
            return Err(self.error("expected `;`"));
        }
        // The value is kept before the temporaries and the locals are
        // destroyed.
        let value = match self.returns {
            Returns::Value(t) => {
                let vt = self.scalar_of(t, at)?;
                self.kept(value, vt, out)
            }
            Returns::Reference(_) => self.kept(value, uast_semantic::ValueType::Pointer, out),
            _ => value,
        };
        // The return's own temporaries end here. Ones an enclosing
        // expression made (around a statement expression that returns)
        // and the open scopes' locals are destroyed on this path too, in
        // the reverse of the order they were made; ones an enclosing
        // expression owns stay that expression's to destroy where it
        // goes on. An unevaluated operand's statements are dropped, so
        // it never leaves a deferred cleanup behind.
        self.end_temporaries(mark, out)?;
        if self.order_active.is_empty() || self.unevaluated_depth > 0 {
            self.leave_cleanups(out)?;
        } else {
            self.defer_leave_cleanups(out);
        }
        match self.destructor_exit.clone() {
            Some(exit) => out.push(leave(&exit)),
            None => out.push(Statement::Return { value }),
        }
        Ok(())
    }

    /// A condition's value kept before the temporaries made since `mark`
    /// are destroyed.
    pub(crate) fn full_condition(
        &mut self,
        c: Expression,
        mark: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        if self.temporaries.len() == mark {
            return Ok(c);
        }
        let c = self.kept(c, uast_semantic::ValueType::Boolean, out);
        self.end_temporaries(mark, out)?;
        Ok(c)
    }

    /// `{}` or `{e}` initializing a scalar of type `t`.
    pub(crate) fn braced_scalar(
        &mut self,
        t: crate::sema::TypeId,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        let open = self.pos;
        let close = self.matching(open)?;
        let end = self.end;
        let e = if close == open + 1 {
            let vt = self.scalar_of(t, open)?;
            constant(0, vt, open)
        } else {
            self.pos = open + 1;
            self.end = close;
            let r = self
                .assignment(out)
                .and_then(|op| self.value_as(op, t, open, out));
            self.end = end;
            let e = r?;
            if self.pos != close {
                return Err(self.error("expected `}`"));
            }
            Ok(e)
        };
        self.pos = close + 1;
        e
    }

    /// A GNU statement expression, `({ statements })`, whose `(` is at
    /// `at`: its statements run in a scope of their own, and its value is
    /// that of its last statement when that is an expression (a scalar,
    /// kept past the scope's end), `void` otherwise.
    pub(crate) fn statement_expression(
        &mut self,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let close = self.matching(at)?;
        let brace = self.matching(at + 1)?;
        if brace + 1 != close {
            return Err(LowerError::at(
                brace + 1,
                "expected `)` after a statement expression's block",
            ));
        }
        let end = self.end;
        self.open_scope();
        self.pos = at + 2;
        self.end = brace;
        let mut result = None;
        while self.pos < brace {
            if self.is_last_expression(brace)? {
                result = Some(self.last_value(brace, out)?);
                break;
            }
            self.statement(out)?;
        }
        self.close_scope(out)?;
        self.end = end;
        self.pos = close + 1;
        Ok(match result {
            Some(op) => op,
            None => {
                let void = self.void_type();
                Operand::Value(
                    Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
                    void,
                )
            }
        })
    }

    /// Whether the statement being read is an expression statement that
    /// ends just before the `}` at `brace`.
    fn is_last_expression(&mut self, brace: usize) -> Result<bool> {
        let at = self.pos;
        let first = self.peek();
        if matches!(
            first,
            "{" | ";"
                | "if"
                | "while"
                | "do"
                | "for"
                | "switch"
                | "break"
                | "continue"
                | "return"
                | "static_assert"
                | "goto"
                | "try"
                | "asm"
                | "__asm__"
                | "case"
                | "default"
                | "using"
                | "typedef"
                | "namespace"
                | "co_return"
                | "co_yield"
        ) || (self.peek_at(1) == ":" && self.p.sema.tokens[at].is_identifier())
        {
            return Ok(false);
        }
        if self.find_from(";", at, brace)? != brace - 1 {
            return Ok(false);
        }
        Ok(!self.is_declaration()?)
    }

    /// The value of a statement expression's last statement, an
    /// expression ending just before the `}` at `brace`.
    fn last_value(&mut self, brace: usize, out: &mut Vec<Statement>) -> Result<Operand> {
        let at = self.pos;
        let semi = brace - 1;
        self.end = semi;
        let mark = self.temporaries.len();
        let op = self.expression(out)?;
        if self.pos != semi {
            return Err(self.error("expected `;`"));
        }
        let result = if self.is_void_operand(&op) {
            op
        } else {
            let (value, t) = self.value(op, at)?;
            let vt = self.scalar_of(t, at).map_err(|_| {
                self.unsupported(at, "a statement expression whose value is a class object")
            })?;
            let kept = self.temporary();
            out.push(Statement::Let {
                name: kept.clone(),
                value_type: Some(vt),
                value,
                span: self.span(at),
            });
            Operand::Value(name(&kept), t)
        };
        self.end_temporaries(mark, out)?;
        self.end = brace;
        self.pos = brace;
        Ok(result)
    }

    /// Whether an operand is `void`.
    pub(crate) fn is_void_operand(&mut self, op: &Operand) -> bool {
        match op {
            Operand::Value(_, t) => self.p.is_void(*t),
            _ => false,
        }
    }

    pub(crate) fn void_type(&mut self) -> crate::sema::TypeId {
        self.builtin(Builtin::Void)
    }
}
