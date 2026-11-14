//! Statements: blocks, declarations, `if`, loops, `switch` and jumps.
//!
//! Every loop becomes `while true` with its condition tested inside, so a
//! condition's effects run each time it is tested. A loop's body is a loop
//! of one iteration inside it, which `continue` leaves.

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Literal, Statement, UnaryOp};

use super::body::{Jump, Result, Returns};
use super::conversions::{binary, constant, name};
use super::{Body, LowerError, Lvalue, Operand};
use crate::sema::Builtin;

fn yes() -> Expression {
    Expression::new(K::Literal(Literal::Boolean(true)), Span::EMPTY)
}

fn not(e: Expression) -> Expression {
    Expression::new(
        K::Unary {
            op: UnaryOp::Not,
            operand: Box::new(e),
        },
        Span::EMPTY,
    )
}

/// `while true` with a label.
fn forever(label: &str, body: Vec<Statement>) -> Statement {
    Statement::While {
        condition: yes(),
        body,
        label: Some(label.into()),
    }
}

fn leave(label: &str) -> Statement {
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
        self.scopes.push(vec![]);
        self.pos = open + 1;
        self.end = close;
        while self.pos < close {
            self.statement(out)?;
        }
        self.scopes.pop();
        self.end = end;
        self.pos = close + 1;
        Ok(())
    }

    /// Lowers one statement, in a scope of its own.
    fn scoped(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        self.scopes.push(vec![]);
        let r = self.statement(out);
        self.scopes.pop();
        r
    }

    /// Lowers the statement being read.
    pub(crate) fn statement(&mut self, out: &mut Vec<Statement>) -> Result<()> {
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
                    .ok_or_else(|| LowerError::at(at, "`break` outside a loop or switch"))?;
                out.push(leave(&jump.exit.clone()));
                Ok(())
            }
            "continue" => {
                self.pos += 1;
                self.expect(";")?;
                let next = self
                    .jumps
                    .iter()
                    .rev()
                    .find_map(|j| j.next.clone())
                    .ok_or_else(|| LowerError::at(at, "`continue` outside a loop"))?;
                out.push(leave(&next));
                Ok(())
            }
            "return" => self.return_(out),
            "static_assert" => {
                self.pos = self.find_from(";", at, self.end)? + 1;
                Ok(())
            }
            "goto" | "try" | "throw" | "asm" | "__asm__" | "co_return" | "co_yield" => {
                Err(self.unsupported(at, &format!("`{}`", self.peek())))
            }
            "case" | "default" => Err(LowerError::at(at, "a case label outside a switch's body")),
            "using" | "typedef" | "namespace" => {
                Err(self.unsupported(at, &format!("`{}` in a function", self.peek())))
            }
            _ => {
                if self.peek_at(1) == ":" && self.p.sema.tokens[at].is_identifier() {
                    return Err(self.unsupported(at, "a label"));
                }
                if self.is_declaration()? {
                    return self.declaration(out);
                }
                let semi = self.find_from(";", at, self.end)?;
                let end = self.end;
                self.end = semi;
                self.expression(out)?;
                if self.pos != semi {
                    return Err(self.error("expected `;`"));
                }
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
        let end = self.end;
        self.pos = open + 1;
        self.end = close;
        if self.is_declaration()? {
            return Err(self.unsupported(open, "a declaration as a condition"));
        }
        let c = self.expression(out)?;
        if self.pos != close {
            return Err(self.error("expected `)`"));
        }
        let c = self.truth(c, open)?;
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
        let condition = self.parenthesized_condition(self.pos, out)?;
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
        let value = self
            .p
            .sema
            .evaluate(open + 1..close, &ctx)
            .map_err(|e| LowerError::at(at, format!("an `if constexpr` condition: {e:?}")))?;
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
        let condition = self.parenthesized_condition(open, &mut body)?;
        body.push(Statement::If {
            condition: not(condition),
            then_body: vec![leave(&exit)],
            else_body: vec![],
        });
        // `continue` starts the loop again, testing the condition.
        let next = self.binding("next");
        self.jumps.push(Jump {
            exit: exit.clone(),
            next: Some(next.clone()),
        });
        let mut inner = vec![];
        let r = self.scoped(&mut inner);
        self.jumps.pop();
        r?;
        inner.push(leave(&next));
        body.push(forever(&next, inner));
        out.push(forever(&exit, body));
        Ok(())
    }

    fn do_(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        self.pos += 1;
        let exit = self.binding("do");
        let next = self.binding("next");
        self.jumps.push(Jump {
            exit: exit.clone(),
            next: Some(next.clone()),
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
        let at = self.pos;
        let open = self.pos + 1;
        if self.text(open) != "(" {
            return Err(self.error("expected `(`"));
        }
        let close = self.matching(open)?;
        let first = self.find_from(";", open + 1, close);
        let Ok(first) = first else {
            return Err(self.unsupported(at, "a range-based `for`"));
        };
        let second = self.find_from(";", first + 1, close)?;
        self.scopes.push(vec![]);
        // The init-statement, a declaration or an expression.
        let end = self.end;
        self.pos = open + 1;
        self.end = first + 1;
        let r = self.statement(out);
        self.end = end;
        if let Err(e) = r {
            self.scopes.pop();
            return Err(e);
        }
        let exit = self.binding("for");
        let next = self.binding("next");
        let mut body = vec![];
        if second > first + 1 {
            self.pos = first + 1;
            self.end = second;
            let c = self.expression(&mut body);
            self.end = end;
            let c = c?;
            if self.pos != second {
                self.scopes.pop();
                return Err(self.error("expected `;`"));
            }
            let c = self.truth(c, first + 1)?;
            body.push(Statement::If {
                condition: not(c),
                then_body: vec![leave(&exit)],
                else_body: vec![],
            });
        }
        self.pos = close + 1;
        self.jumps.push(Jump {
            exit: exit.clone(),
            next: Some(next.clone()),
        });
        let mut inner = vec![];
        let r = self.scoped(&mut inner);
        self.jumps.pop();
        if let Err(e) = r {
            self.scopes.pop();
            return Err(e);
        }
        let after = self.pos;
        inner.push(leave(&next));
        body.push(forever(&next, inner));
        if close > second + 1 {
            self.pos = second + 1;
            self.end = close;
            let r = self.expression(&mut body);
            self.end = end;
            r?;
            if self.pos != close {
                self.scopes.pop();
                return Err(self.error("expected `)`"));
            }
        }
        self.scopes.pop();
        self.pos = after;
        out.push(forever(&exit, body));
        Ok(())
    }

    /// `switch`: each section runs when an earlier one ran on into it or
    /// its labels match, `default` when no label matches.
    fn switch(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        let at = self.pos;
        let open = self.pos + 1;
        let close = self.matching(open)?;
        let end = self.end;
        self.pos = open + 1;
        self.end = close;
        let operand = self.expression(out)?;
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
        let matched = self.temporary();
        out.push(Statement::Let {
            name: matched.clone(),
            value_type: Some(uast_semantic::ValueType::Boolean),
            value: Expression::new(K::Literal(Literal::Boolean(false)), Span::EMPTY),
            span: self.span(at),
        });
        self.pos = close + 1;
        if !self.at("{") {
            return Err(self.unsupported(self.pos, "a switch whose body is not a block"));
        }
        let body_open = self.pos;
        let body_close = self.matching(body_open)?;
        let exit = self.binding("switch");
        self.jumps.push(Jump {
            exit: exit.clone(),
            next: None,
        });
        self.scopes.push(vec![]);
        let r = self.switch_sections(body_open, body_close, &subject, &matched, promoted);
        self.scopes.pop();
        self.jumps.pop();
        let mut sections = r?;
        sections.push(leave(&exit));
        out.push(forever(&exit, sections));
        self.end = end;
        self.pos = body_close + 1;
        Ok(())
    }

    fn switch_sections(
        &mut self,
        open: usize,
        close: usize,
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
        let r = self.return_value(at, semi, out);
        self.end = end;
        r?;
        self.pos = semi + 1;
        Ok(())
    }

    fn return_value(&mut self, at: usize, semi: usize, out: &mut Vec<Statement>) -> Result<()> {
        let unit = || Expression::new(K::Literal(Literal::Unit), Span::EMPTY);
        let value = match self.returns {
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
                    self.value_as(op, t, at)?
                }
            }
            Returns::Reference(t) => {
                let op = self.expression(out)?;
                self.bind_reference(op, t, at, out)?
            }
            Returns::Object(t) => {
                let target = Lvalue::Memory(name(super::body::RESULT));
                self.initialize_from_tokens(&target, t, at, out)?;
                unit()
            }
        };
        if self.pos != semi {
            return Err(self.error("expected `;`"));
        }
        out.push(Statement::Return { value });
        Ok(())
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
                .and_then(|op| self.value_as(op, t, open));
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
