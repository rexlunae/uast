//! Expressions, read by precedence climbing.
//!
//! An operand's effects go to the statements before it, in the order they
//! run, and what is left is free of effects. When a later operand has
//! effects, an earlier operand's value is kept in a binding first, so
//! operands are evaluated left to right: an order C++ allows everywhere
//! and requires where it sequences operands.

use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Literal, Signedness, Statement, UnaryOp, ValueType,
};

use super::body::Result;
use super::conversions::{address_of_binding, binary, constant, name, offset_integer};
use super::{Body, Init, LowerError, Lvalue, Operand};
use crate::Parser;
use crate::TokenKind;
use crate::sema::{Arg, Builtin, Category, EntityKind, Found, Type, TypeId};
use crate::syntax::{AssignOperator, BinaryOperator, Operator};

pub(crate) use crate::string_literal::string_bytes;

impl Body<'_, '_> {
    /// An expression, commas included.
    pub(crate) fn expression(&mut self, out: &mut Vec<Statement>) -> Result<Operand> {
        let mut op = self.assignment(out)?;
        while self.eat(",") {
            op = self.assignment(out)?;
        }
        Ok(op)
    }

    /// An assignment-expression: an assignment, a conditional, or less.
    pub(crate) fn assignment(&mut self, out: &mut Vec<Statement>) -> Result<Operand> {
        let at = self.pos;
        if self.at("throw") {
            return self.throw_expression(at, out);
        }
        // The left side's statements are kept apart until it is known
        // whether it is assigned to: C++17 evaluates the right side of a
        // built-in assignment first.
        let mut left_out = vec![];
        let left_mark = self.temporaries.len();
        let frame = self.begin_order_frame();
        let left = self.binary(1, &mut left_out)?;
        self.finish_order_left(frame);
        let op = AssignOperator::from_token(self.peek()).filter(|_| !self.at("?"));
        let class_operand = self.is_class_operand(&left);
        let scalar = op.is_some() && !class_operand;
        let class_assign = op.is_some() && class_operand;
        if !class_assign {
            self.finish_order_frame(frame);
            if self.order_active.is_empty() {
                self.resolve_deferred_in(&mut left_out)?;
            }
        }
        // The left side's temporaries, kept apart with its statements:
        // made after the right side's, they end before them.
        let mut left_temporaries = vec![];
        if scalar {
            left_temporaries = self.temporaries.split_off(left_mark);
        } else if !class_assign {
            out.append(&mut left_out);
        }
        if self.at("?") {
            return self.conditional(left, at, out);
        }
        let Some(op) = op else {
            return Ok(left);
        };
        let op_at = self.pos;
        self.pos += 1;
        if self.is_class_operand(&left) {
            if self.at("{") {
                // `x = {a, b}`: the list is the argument; each assignment
                // operator's parameter says how it initializes it
                // (`operator=(int)`, an initializer list, or the class's
                // own copy or move from an object the list makes).
                self.finish_order_frame(frame);
                if self.order_active.is_empty() {
                    self.resolve_deferred_in(&mut left_out)?;
                }
                out.append(&mut left_out);
                if op != AssignOperator::Assign {
                    return Err(self.unsupported(op_at, "a compound assignment of a braced list"));
                }
                let close = self.matching(self.pos)?;
                let list = self.braced_operand(self.pos..close + 1)?;
                let operands = vec![left.clone(), list];
                if let Some(r) = self.try_overloaded(Operator::Assign, operands, &[], op_at, out)? {
                    self.pos = close + 1;
                    return Ok(r);
                }
                // The implicit copy or move assignment: from an object of
                // `x`'s class the list initializes.
                let Operand::Object(_, t, _) = &left else {
                    unreachable!("a class operand is an object")
                };
                let t = self.bare(*t);
                let items = self.braced_items()?;
                let right = self.temporary_object(t, Init::Braced(items), op_at, out)?;
                return self.overloaded(op.operator(), vec![left, right], op_at, out);
            }
            let mut right_out = vec![];
            let right = self.assignment(&mut right_out)?;
            let mut call_out = vec![];
            if let Some(r) = self.try_overloaded(
                op.operator(),
                vec![left.clone(), right.clone()],
                &[],
                op_at,
                &mut call_out,
            )? {
                // A user-declared operator keeps the left-to-right order.
                self.finish_order_frame(frame);
                if self.order_active.is_empty() {
                    self.resolve_deferred_in(&mut left_out)?;
                    self.resolve_deferred_in(&mut right_out)?;
                    self.resolve_deferred_in(&mut call_out)?;
                }
                out.append(&mut left_out);
                out.append(&mut right_out);
                out.append(&mut call_out);
                return Ok(r);
            }
            // A built-in compound assignment sequences the right operand
            // before the left (C++17 [expr.ass]/1): the right side's
            // effects run first and its value is kept before the left
            // side's effects can change it.
            let Some(binary) = op.binary() else {
                return Err(LowerError::at(
                    op_at,
                    format!(
                        "no `{}` takes these operands",
                        op.operator().function_name()
                    ),
                ));
            };
            let barrier = self.order_frames[frame].barrier;
            let left_len = self.order_frames[frame].left_len;
            let mut tail = self.temporaries.split_off(barrier);
            let right_temporaries = tail.split_off(left_len);
            self.temporaries.extend(right_temporaries);
            self.pop_order_frame(frame);
            let mut right_side = std::mem::take(&mut right_out);
            let Some(right) = self.converted_operand(right, op_at, &mut right_side)? else {
                return Err(LowerError::at(
                    op_at,
                    format!(
                        "no `{}` takes these operands",
                        op.operator().function_name()
                    ),
                ));
            };
            let (right, right_type) = self.value(right, op_at)?;
            let right_mark = right_side.len();
            let right = self.freeze(
                Operand::Value(right, right_type),
                &mut right_side,
                right_mark,
            )?;
            let right_all = self.temporaries[barrier..].to_vec();
            self.apply_order_frame(frame, Some(right_all));
            self.temporaries.extend(tail);
            if self.order_active.is_empty() {
                self.resolve_deferred_in(&mut right_side)?;
                self.resolve_deferred_in(&mut left_out)?;
                self.resolve_deferred_in(&mut call_out)?;
            }
            out.append(&mut right_side);
            out.append(&mut left_out);
            let Some(left) = self.converted_operand(left, op_at, out)? else {
                return Err(LowerError::at(
                    op_at,
                    format!(
                        "no `{}` takes these operands",
                        op.operator().function_name()
                    ),
                ));
            };
            let Operand::Object(place, ty, Category::LValue) = left else {
                return Err(LowerError::at(
                    op_at,
                    format!(
                        "no `{}` takes these operands",
                        op.operator().function_name()
                    ),
                ));
            };
            let bare = self.bare(ty);
            let current = self.load(&place, ty, op_at)?;
            let combined =
                self.arithmetic(binary, Operand::Value(current, bare), right, op_at, out)?;
            let value = self.value_as(combined, ty, op_at, out)?;
            self.store(&place, ty, value, op_at, out)?;
            return Ok(Operand::Object(place, ty, Category::LValue));
        }
        let Operand::Object(place, ty, Category::LValue) = left else {
            return Err(LowerError::at(
                at,
                "assigning to a value that is not an lvalue",
            ));
        };
        let right = if self.at("{") {
            Operand::Value(self.braced_scalar(ty, out)?, ty)
        } else {
            self.assignment(out)?
        };
        self.temporaries.append(&mut left_temporaries);
        self.apply_scalar_order_frame(frame);
        // The right side's value is read before the left side is found.
        let right = match right {
            Operand::Object(_, of, _) if !left_out.is_empty() && !self.p.is_class(of) => {
                // Read as it is used: an array decays to the address of
                // its first element.
                let (read, of) = self.value(right, op_at)?;
                let of = self.bare(of);
                let kept = self.temporary();
                out.push(Statement::Let {
                    name: kept.clone(),
                    value_type: Some(self.scalar_of(of, op_at)?),
                    value: read,
                    span: self.span(op_at),
                });
                Operand::Value(name(&kept), of)
            }
            Operand::Value(value, of)
                if !left_out.is_empty()
                    && !matches!(value.kind, K::Literal(_) | K::Name(_))
                    && !self.p.is_class(of) =>
            {
                let of = self.bare(of);
                let kept = self.temporary();
                out.push(Statement::Let {
                    name: kept.clone(),
                    value_type: Some(self.scalar_of(of, op_at)?),
                    value,
                    span: self.span(op_at),
                });
                Operand::Value(name(&kept), of)
            }
            other => other,
        };
        out.append(&mut left_out);
        let value = match op.binary() {
            None => self.value_as(right, ty, op_at, out)?,
            Some(binary) => {
                let current = self.load(&place, ty, op_at)?;
                let bare = self.p.sema.unqualified(ty);
                let combined =
                    self.arithmetic(binary, Operand::Value(current, bare), right, op_at, out)?;
                self.value_as(combined, ty, op_at, out)?
            }
        };
        self.store(&place, ty, value, op_at, out)?;
        Ok(Operand::Object(place, ty, Category::LValue))
    }

    /// `c ? a : b`, its condition read.
    fn conditional(
        &mut self,
        condition: Operand,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        self.expect("?")?;
        let condition = self.truth(condition, at, out)?;
        let mark = self.temporaries.len();
        let mut then_out = vec![];
        let a_start = self.pos;
        let a = self.expression(&mut then_out)?;
        let a_throws = self.throw_operand(a_start, self.pos);
        let middle = self.temporaries.len();
        self.expect(":")?;
        let mut else_out = vec![];
        let b_start = self.pos;
        let b = self.assignment(&mut else_out)?;
        let b_throws = self.throw_operand(b_start, self.pos);
        let end = self.temporaries.len();
        // Objects of one class, not both lvalues: a prvalue initialized
        // from whichever operand the condition chooses, an operand that is
        // a prvalue built in it directly. That is done before the
        // branches' temporaries are guarded, as building in place drops
        // the operand's own temporary.
        if let (Operand::Object(_, ta, ca), Operand::Object(_, tb, cb)) = (&a, &b)
            && self.p.is_class(*ta)
            && self.bare(*ta) == self.bare(*tb)
            && !(*ca == Category::LValue && *cb == Category::LValue)
            && a_throws == b_throws
        {
            let ty = self.bare(*ta);
            let storage = self.p.storage(ty, at)?;
            let result = self.temporary();
            out.push(Statement::Let {
                name: result.clone(),
                value_type: Some(storage),
                value: Expression::new(K::Zero(storage), Span::EMPTY),
                span: self.span(at),
            });
            let place = Lvalue::Memory(address_of_binding(&result));
            let mut made_a: Vec<Expression> = self.temporaries[mark..middle]
                .iter()
                .map(|c| c.address.clone())
                .collect();
            let mut made_b: Vec<Expression> = self.temporaries[middle..end]
                .iter()
                .map(|c| c.address.clone())
                .collect();
            // Temporaries initializing the result makes belong to the
            // branch that makes them.
            let made_by =
                |this: &mut Self, op: Operand, start: usize, branch: &mut Vec<Statement>| {
                    let known: Vec<Expression> =
                        this.temporaries.iter().map(|c| c.address.clone()).collect();
                    this.initialize(&place, ty, Init::Operand(op, start), at, branch)?;
                    Ok::<_, LowerError>(
                        this.temporaries
                            .iter()
                            .filter(|c| !known.contains(&c.address))
                            .map(|c| c.address.clone())
                            .collect::<Vec<_>>(),
                    )
                };
            made_a.extend(made_by(self, a, a_start, &mut then_out)?);
            made_b.extend(made_by(self, b, b_start, &mut else_out)?);
            let positions = |this: &Self, made: &[Expression]| -> Vec<usize> {
                (0..this.temporaries.len())
                    .filter(|i| made.contains(&this.temporaries[*i].address))
                    .collect()
            };
            let in_a = positions(self, &made_a);
            let in_b = positions(self, &made_b);
            self.guard_branch(in_a, &mut then_out, at, out)?;
            self.guard_branch(in_b, &mut else_out, at, out)?;
            out.push(Statement::If {
                condition,
                then_body: then_out,
                else_body: else_out,
            });
            self.temporary_made(address_of_binding(&result), ty);
            return Ok(Operand::Object(place, ty, Category::PRValue));
        }
        self.guard_branch((mark..middle).collect(), &mut then_out, at, out)?;
        self.guard_branch((middle..end).collect(), &mut else_out, at, out)?;
        // One operand a throw-expression: the result is the other's, which
        // is what the conditional gives whenever it gives anything.
        if a_throws != b_throws {
            let (condition, throwing, other, op) = if a_throws {
                (condition, then_out, else_out, b)
            } else {
                let not = Expression::new(
                    K::Unary {
                        op: UnaryOp::Not,
                        operand: Box::new(condition),
                    },
                    Span::EMPTY,
                );
                (not, else_out, then_out, a)
            };
            out.push(Statement::If {
                condition,
                then_body: throwing,
                else_body: vec![],
            });
            out.extend(other);
            return Ok(op);
        }
        // Both lvalues of one type: the object one of them is.
        if let (
            Operand::Object(pa, ta, Category::LValue),
            Operand::Object(pb, tb, Category::LValue),
        ) = (&a, &b)
            && self.bare(*ta) == self.bare(*tb)
        {
            if matches!(pa, Lvalue::BitField { .. }) || matches!(pb, Lvalue::BitField { .. }) {
                return Err(self.unsupported(at, "`?:` choosing between bit-fields"));
            }
            let ty = *ta;
            let aa = self.address(pa);
            let ab = self.address(pb);
            let chosen = self.select(
                condition,
                then_out,
                aa,
                else_out,
                ab,
                uast_semantic::ValueType::Pointer,
                out,
            );
            return Ok(Operand::Object(
                Lvalue::Memory(chosen),
                ty,
                Category::LValue,
            ));
        }
        if self.is_void_operand(&a) || self.is_void_operand(&b) {
            out.push(Statement::If {
                condition,
                then_body: then_out,
                else_body: else_out,
            });
            let void = self.void_type();
            return Ok(Operand::Value(
                Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
                void,
            ));
        }
        let (ea, ta) = self.value(a, at)?;
        let (eb, tb) = self.value(b, at)?;
        let is_zero = |e: &Expression| matches!(&e.kind, K::Literal(Literal::Fixed { value, .. }) if value == "0");
        let ty = if self.bare(ta) == self.bare(tb) {
            self.bare(ta)
        } else if self.p.scalar(ta) == Some(ValueType::Pointer)
            && self.p.scalar(tb) == Some(ValueType::Pointer)
        {
            // A null pointer constant takes the other's type.
            let null = self.builtin(Builtin::NullPtr);
            if self.bare(ta) == null {
                self.bare(tb)
            } else {
                self.bare(ta)
            }
        } else if self.p.scalar(ta) == Some(ValueType::Pointer)
            && matches!(self.p.scalar(tb), Some(ValueType::Fixed { .. }))
            && is_zero(&eb)
        {
            self.bare(ta)
        } else if self.p.scalar(tb) == Some(ValueType::Pointer)
            && matches!(self.p.scalar(ta), Some(ValueType::Fixed { .. }))
            && is_zero(&ea)
        {
            self.bare(tb)
        } else {
            self.p.sema.arithmetic(ta, tb)
        };
        let ea = self.convert(ea, ta, ty, at)?;
        let eb = self.convert(eb, tb, ty, at)?;
        let vt = self.scalar_of(ty, at)?;
        let chosen = self.select(condition, then_out, ea, else_out, eb, vt, out);
        Ok(Operand::Value(chosen, ty))
    }

    /// The temporaries `made` with destructors, made in the branch of
    /// `?:` whose statements are `branch`: destroyed at the end of the
    /// full-expression only if that branch ran. Their storage, and the
    /// flags of `?:` within the branch, move before the `?:`, where the
    /// full-expression's end sees them; a flag the branch sets last says
    /// it ran.
    fn guard_branch(
        &mut self,
        made: Vec<usize>,
        branch: &mut Vec<Statement>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        if made.is_empty() {
            return Ok(());
        }
        let flag = self.temporary();
        out.push(Statement::Let {
            name: flag.clone(),
            value_type: Some(ValueType::Boolean),
            value: Expression::new(K::Literal(Literal::Boolean(false)), Span::EMPTY),
            span: Span::EMPTY,
        });
        // Bindings moved already: one flag guards every temporary its
        // branch made.
        let mut moved: Vec<String> = vec![];
        for i in made {
            let c = self.temporaries[i].clone();
            let K::Address(place) = &c.address.kind else {
                return Err(self.unsupported(
                    at,
                    "a temporary with a destructor made in one branch of `?:` not in a binding",
                ));
            };
            let mut hoisted = vec![place.root.clone()];
            match &c.guard {
                Some(g) => match &g.kind {
                    K::Name(n) => hoisted.push(n.clone()),
                    _ => return Err(self.unsupported(at, "a `?:` flag that is not a binding")),
                },
                None => self.temporaries[i].guard = Some(name(&flag)),
            }
            for binding in hoisted {
                if moved.contains(&binding) {
                    continue;
                }
                let Some(k) = branch
                    .iter()
                    .position(|s| matches!(s, Statement::Let { name, .. } if *name == binding))
                else {
                    return Err(self.unsupported(
                        at,
                        "a temporary with a destructor made in one branch of `?:` out of reach",
                    ));
                };
                out.push(branch.remove(k));
                moved.push(binding);
            }
        }
        branch.push(Statement::Assign {
            name: flag,
            value: Expression::new(K::Literal(Literal::Boolean(true)), Span::EMPTY),
            span: Span::EMPTY,
        });
        Ok(())
    }

    /// `condition ? a : b` where computing each value has effects.
    #[allow(clippy::too_many_arguments)]
    fn select(
        &mut self,
        condition: Expression,
        then_out: Vec<Statement>,
        a: Expression,
        else_out: Vec<Statement>,
        b: Expression,
        vt: ValueType,
        out: &mut Vec<Statement>,
    ) -> Expression {
        let t = self.temporary();
        out.push(Statement::Let {
            name: t.clone(),
            value_type: Some(vt),
            value: Expression::new(K::Zero(vt), Span::EMPTY),
            span: Span::EMPTY,
        });
        let mut then_body = then_out;
        then_body.push(Statement::Assign {
            name: t.clone(),
            value: a,
            span: Span::EMPTY,
        });
        let mut else_body = else_out;
        else_body.push(Statement::Assign {
            name: t.clone(),
            value: b,
            span: Span::EMPTY,
        });
        out.push(Statement::If {
            condition,
            then_body,
            else_body,
        });
        name(&t)
    }

    /// A value kept in a binding inserted at `mark`, so that statements
    /// after it do not change it.
    pub(crate) fn freeze(
        &mut self,
        op: Operand,
        out: &mut Vec<Statement>,
        mark: usize,
    ) -> Result<Operand> {
        match op {
            Operand::Value(e, t) => {
                if matches!(e.kind, K::Literal(_) | K::Zero(_)) || self.p.is_void(t) {
                    return Ok(Operand::Value(e, t));
                }
                let vt = self.scalar_of(t, 0)?;
                let b = self.temporary();
                out.insert(
                    mark,
                    Statement::Let {
                        name: b.clone(),
                        value_type: Some(vt),
                        value: e,
                        span: Span::EMPTY,
                    },
                );
                Ok(Operand::Value(name(&b), t))
            }
            Operand::Object(Lvalue::Memory(address), t, c)
                if !matches!(address.kind, K::Name(_) | K::Address(_)) =>
            {
                let b = self.temporary();
                out.insert(
                    mark,
                    Statement::Let {
                        name: b.clone(),
                        value_type: Some(ValueType::Pointer),
                        value: address,
                        span: Span::EMPTY,
                    },
                );
                Ok(Operand::Object(Lvalue::Memory(name(&b)), t, c))
            }
            other => Ok(other),
        }
    }

    /// Binary operators of precedence `min` and up.
    fn binary(&mut self, min: u8, out: &mut Vec<Statement>) -> Result<Operand> {
        let mut left = self.unary(out)?;
        while let Some(op) = BinaryOperator::from_token(self.peek()) {
            let p = op.precedence();
            if p < min {
                break;
            }
            let at = self.pos;
            self.pos += 1;
            // Built in unless an `operator&&` could take a class operand
            // (either one's namespaces may declare it): `std::is_same<A,
            // B>() && ...` converts each to `bool`, the right evaluated
            // only when it decides. The right operand's statements are
            // kept apart until that is known.
            if op.is_logical() {
                let mut right_out = vec![];
                let mark = self.temporaries.len();
                let right = self.binary(p + 1, &mut right_out)?;
                left = self.combine_logical(op, left, right, right_out, mark, at, out)?;
                continue;
            }
            let mark = out.len();
            let right = self.binary(p + 1, out)?;
            left = self.combine_binary(op, left, right, mark, at, out)?;
        }
        Ok(left)
    }

    /// Combines `left` and `right` (whose effects are in `right_out`, with
    /// temporaries past `mark`) with `&&` or `||`, calling an overloaded
    /// operator when one is declared and viable, else short-circuiting.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn combine_logical(
        &mut self,
        op: BinaryOperator,
        left: Operand,
        right: Operand,
        mut right_out: Vec<Statement>,
        mark: usize,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let function = op.operator();
        let user_defined =
            self.is_user_defined_operand(&left) || self.is_user_defined_operand(&right);
        if user_defined && self.operator_declared(function, &[left.clone(), right.clone()], at)? {
            let mut prep = vec![];
            let mut read = None;
            let scalar_left = match &left {
                Operand::Object(_, t, _) => {
                    let bare = self.bare(*t);
                    self.p.scalar(bare).is_some()
                }
                _ => false,
            };
            let left_now = if !right_out.is_empty() && scalar_left {
                let (v, vt) = self.value(left.clone(), at)?;
                let len = prep.len();
                read = Some(self.freeze(Operand::Value(v, vt), &mut prep, len)?);
                let len = prep.len();
                self.freeze(left.clone(), &mut prep, len)?
            } else {
                let len = prep.len();
                self.freeze(left.clone(), &mut prep, len)?
            };
            let values: Vec<Option<Operand>> = if read.is_some() {
                vec![read, None]
            } else {
                vec![]
            };
            let mut call = vec![];
            let operands = vec![left_now, right.clone()];
            if let Some(r) = self.try_overloaded(function, operands, &values, at, &mut call)? {
                out.append(&mut prep);
                out.append(&mut right_out);
                out.append(&mut call);
                return Ok(r);
            }
        }
        self.logical(op, left, right, right_out, mark, at, out)
    }

    /// Combines `left` and `right` (evaluated after `out` length `mark`) with
    /// a non-logical binary operator, freezing `left` before `right`'s effects
    /// so C++17 sequencing (e.g. `<<`, `>>`) and scalar reads are preserved.
    pub(crate) fn combine_binary(
        &mut self,
        op: BinaryOperator,
        mut left: Operand,
        right: Operand,
        mark: usize,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        // A scalar left operand is read before the right operand's
        // effects (C++17 sequences `<<` and `>>` so; for the rest
        // either order is the program's). A built-in operator takes
        // what was read; an overloaded one takes it for a parameter by
        // value and the object for one by reference.
        let mut read = None;
        if out.len() > mark {
            let scalar = match &left {
                Operand::Object(_, t, _) => {
                    let bare = self.bare(*t);
                    self.p.scalar(bare).is_some()
                }
                _ => false,
            };
            if scalar {
                let (v, vt) = self.value(left.clone(), at)?;
                let value = self.freeze(Operand::Value(v, vt), out, mark)?;
                if self.is_class_operand(&right) {
                    read = Some(value);
                    left = self.freeze(left, out, mark)?;
                } else {
                    left = value;
                }
            } else {
                left = self.freeze(left, out, mark)?;
            }
        }
        if let Some(read) = read {
            return self.overloaded_with(op.operator(), vec![left, right], &[Some(read)], at, out);
        }
        self.apply(op, left, right, at, out)
    }

    /// `a && b` or `a || b`: `b` is evaluated only when `a` does not
    /// decide.
    /// `right` was lowered after `mark` temporaries, its statements in
    /// `right_out`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn logical(
        &mut self,
        op: BinaryOperator,
        left: Operand,
        right: Operand,
        mut right_out: Vec<Statement>,
        mark: usize,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let bool_ = self.builtin(Builtin::Bool);
        let r = self.truth(right, at, &mut right_out)?;
        // Temporaries created while evaluating the right-hand side stay alive
        // until the enclosing full-expression ends, destroyed then only if
        // that side actually ran (just as `?:` guards branch temporaries).
        let made: Vec<usize> = (mark..self.temporaries.len()).collect();
        let l = self.truth(left, at, out)?;
        let bop = if op == BinaryOperator::LogicalAnd {
            BinaryOp::And
        } else {
            BinaryOp::Or
        };
        if right_out.is_empty() && made.is_empty() {
            return Ok(Operand::Value(binary(bop, l, r), bool_));
        }
        self.guard_branch(made, &mut right_out, at, out)?;
        let t = self.temporary();
        out.push(Statement::Let {
            name: t.clone(),
            value_type: Some(ValueType::Boolean),
            value: l,
            span: Span::EMPTY,
        });
        right_out.push(Statement::Assign {
            name: t.clone(),
            value: r,
            span: Span::EMPTY,
        });
        let condition = if op == BinaryOperator::LogicalAnd {
            name(&t)
        } else {
            Expression::new(
                K::Unary {
                    op: UnaryOp::Not,
                    operand: Box::new(name(&t)),
                },
                Span::EMPTY,
            )
        };
        out.push(Statement::If {
            condition,
            then_body: right_out,
            else_body: vec![],
        });
        Ok(Operand::Value(name(&t), bool_))
    }

    /// Whether an operand is an object of class type.
    pub(crate) fn is_class_operand(&mut self, op: &Operand) -> bool {
        match op {
            Operand::Object(_, t, _) => self.p.is_class(*t),
            _ => false,
        }
    }

    /// Whether an operand has class or enumeration type (including enum
    /// prvalues) and can therefore select an overloaded operator.
    pub(crate) fn is_user_defined_operand(&mut self, op: &Operand) -> bool {
        match op {
            Operand::Object(_, t, _) | Operand::Value(_, t) => {
                let bare = self.bare(*t);
                self.p.is_class(bare) || matches!(self.p.sema.ty(bare), Type::Enum(_))
            }
            _ => false,
        }
    }

    /// A binary operator applied.
    pub(crate) fn apply(
        &mut self,
        op: BinaryOperator,
        left: Operand,
        right: Operand,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        if self.is_class_operand(&left) || self.is_class_operand(&right) {
            return self.overloaded(op.operator(), vec![left, right], at, out);
        }
        if op == BinaryOperator::ThreeWay {
            return self.three_way(left, right, at, out);
        }
        self.arithmetic(op, left, right, at, out)
    }

    /// The built-in `a <=> b` on scalars: a copy of the comparison
    /// category's `less`, `equal` or `greater` (`unordered` too, for
    /// floating operands), the class `<compare>` declares.
    fn three_way(
        &mut self,
        left: Operand,
        right: Operand,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let (l, lt) = self.promoted_value(left, at)?;
        let (r, rt) = self.promoted_value(right, at)?;
        let l = self.freeze(Operand::Value(l, lt), out, out.len())?;
        let r = self.freeze(Operand::Value(r, rt), out, out.len())?;
        let (lb, rb) = (self.bare(lt), self.bare(rt));
        let pointers = matches!(self.p.sema.ty(lb), Type::Pointer(_))
            || matches!(self.p.sema.ty(rb), Type::Pointer(_));
        let float = !pointers && {
            let common = self.p.sema.arithmetic(lt, rt);
            matches!(
                self.p.scalar(common),
                Some(ValueType::Float | ValueType::Float32)
            )
        };
        let category = if float {
            "partial_ordering"
        } else {
            "strong_ordering"
        };
        let Some(class) = self.p.sema.comparison_category(category) else {
            return Err(self.unsupported(at, "`<=>` where `<compare>` is not included"));
        };
        let def = self
            .class_definition(class)
            .ok_or_else(|| LowerError::at(at, "a comparison category that is not defined"))?;
        let value = |body: &mut Self, name: &str| -> Result<Expression> {
            let member = body
                .p
                .sema
                .lookup_member(def, name)
                .into_iter()
                .find(|m| matches!(body.p.sema.entity(*m).kind, EntityKind::Variable(_)))
                .ok_or_else(|| {
                    LowerError::at(at, format!("a comparison category without `{name}`"))
                })?;
            match body.entity_operand(member, at)? {
                Operand::Object(place, ..) => Ok(body.address(&place)),
                _ => Err(LowerError::at(at, format!("`{name}` is no object"))),
            }
        };
        let start = value(self, if float { "unordered" } else { "equal" })?;
        let chosen = self.temporary();
        out.push(Statement::Let {
            name: chosen.clone(),
            value_type: Some(ValueType::Pointer),
            value: start,
            span: Span::EMPTY,
        });
        let mut tests = vec![
            (BinaryOperator::Lt, "less"),
            (BinaryOperator::Gt, "greater"),
        ];
        if float {
            tests.push((BinaryOperator::Eq, "equivalent"));
        }
        for (op, name) in tests {
            let test = self.arithmetic(op, l.clone(), r.clone(), at, out)?;
            let condition = self.truth(test, at, out)?;
            let address = value(self, name)?;
            out.push(Statement::If {
                condition,
                then_body: vec![Statement::Assign {
                    name: chosen.clone(),
                    value: address,
                    span: Span::EMPTY,
                }],
                else_body: vec![],
            });
        }
        let source = Operand::Object(Lvalue::Memory(name(&chosen)), class, Category::LValue);
        self.temporary_object(class, Init::Operand(source, at), at, out)
    }

    /// A built-in arithmetic, bitwise, comparison or pointer operator.
    pub(crate) fn arithmetic(
        &mut self,
        op: BinaryOperator,
        left: Operand,
        right: Operand,
        at: usize,
        _out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let (l, lt) = self.promoted_value(left, at)?;
        let (r, rt) = self.promoted_value(right, at)?;
        let lb = self.bare(lt);
        let rb = self.bare(rt);
        let bool_ = self.builtin(Builtin::Bool);
        let lp = match self.p.sema.ty(lb).clone() {
            Type::Pointer(e) => Some(e),
            _ => None,
        };
        let rp = match self.p.sema.ty(rb).clone() {
            Type::Pointer(e) => Some(e),
            _ => None,
        };
        let null = self.builtin(Builtin::NullPtr);
        let pointerish = |t: TypeId, p: &Option<TypeId>| p.is_some() || t == null;
        if pointerish(lb, &lp) || pointerish(rb, &rp) {
            use BinaryOperator as B;
            return match (op, lp, rp, comparison(op)) {
                (B::Add, Some(e), None, _) => Ok(Operand::Value(
                    self.offset(l, e, r, rt, BinaryOp::Add, at)?,
                    lb,
                )),
                (B::Add, None, Some(e), _) => Ok(Operand::Value(
                    self.offset(r, e, l, lt, BinaryOp::Add, at)?,
                    rb,
                )),
                (B::Sub, Some(e), None, _) if rb != null => Ok(Operand::Value(
                    self.offset(l, e, r, rt, BinaryOp::Subtract, at)?,
                    lb,
                )),
                (B::Sub, Some(e), Some(_), _) => {
                    let size = self.p.size_of(e, at)?;
                    let a = Expression::new(
                        K::Convert {
                            to: offset_integer(),
                            value: Box::new(l),
                        },
                        Span::EMPTY,
                    );
                    let b = Expression::new(
                        K::Convert {
                            to: offset_integer(),
                            value: Box::new(r),
                        },
                        Span::EMPTY,
                    );
                    let mut d = binary(BinaryOp::Subtract, a, b);
                    if size != 1 {
                        d = binary(
                            BinaryOp::Divide,
                            d,
                            constant(size as i128, offset_integer(), at)?,
                        );
                    }
                    let ptrdiff = self.builtin(Builtin::Long);
                    Ok(Operand::Value(d, ptrdiff))
                }
                (_, _, _, Some(compare)) => {
                    // Both sides as the pointer type; a null pointer
                    // constant converts.
                    let target = if lp.is_some() { lb } else { rb };
                    let l = self.convert(l, lt, target, at)?;
                    let r = self.convert(r, rt, target, at)?;
                    Ok(Operand::Value(binary(compare, l, r), bool_))
                }
                _ => Err(self.unsupported(at, &format!("`{op}` on a pointer"))),
            };
        }
        match op {
            BinaryOperator::Shl | BinaryOperator::Shr => {
                let pl = self.p.sema.promote(lt);
                let pr = self.p.sema.promote(rt);
                let l = self.convert(l, lt, pl, at)?;
                let r = self.convert(r, rt, pr, at)?;
                let bop = if op == BinaryOperator::Shl {
                    BinaryOp::ShiftLeft
                } else {
                    BinaryOp::ShiftRight
                };
                Ok(Operand::Value(binary(bop, l, r), pl))
            }
            _ => {
                let common = self.p.sema.arithmetic(lt, rt);
                let l = self.convert(l, lt, common, at)?;
                let r = self.convert(r, rt, common, at)?;
                let float = matches!(
                    self.p.scalar(common),
                    Some(ValueType::Float | ValueType::Float32)
                );
                use BinaryOperator as B;
                let (bop, ty) = match (op, comparison(op)) {
                    (_, Some(compare)) => (compare, bool_),
                    (B::Add, _) => (BinaryOp::Add, common),
                    (B::Sub, _) => (BinaryOp::Subtract, common),
                    (B::Mul, _) => (BinaryOp::Multiply, common),
                    (B::Div, _) => (BinaryOp::Divide, common),
                    (B::Rem, _) if !float => (BinaryOp::Remainder, common),
                    (B::BitAnd, _) if !float => (BinaryOp::BitAnd, common),
                    (B::BitOr, _) if !float => (BinaryOp::BitOr, common),
                    (B::BitXor, _) if !float => (BinaryOp::BitXor, common),
                    _ => return Err(self.unsupported(at, &format!("`{op}` on these operands"))),
                };
                Ok(Operand::Value(binary(bop, l, r), ty))
            }
        }
    }

    /// `pointer op index`, the index counted in elements of `element`.
    fn offset(
        &mut self,
        pointer: Expression,
        element: TypeId,
        index: Expression,
        index_type: TypeId,
        op: BinaryOp,
        at: usize,
    ) -> Result<Expression> {
        let size = self.p.size_of(element, at)?;
        // An index that is a number moves the pointer by a number of
        // bytes, written as that number, as a member's offset is.
        if let K::Literal(Literal::Fixed { value, .. }) = &index.kind
            && let Ok(count) = value.parse::<u64>()
            && let Some(bytes) = count.checked_mul(size).filter(|b| *b <= i64::MAX as u64)
        {
            return Ok(binary(
                op,
                pointer,
                constant(i128::from(bytes), offset_integer(), at)?,
            ));
        }
        let long = self.builtin(Builtin::Long);
        let index = self.convert(index, index_type, long, at)?;
        let bytes = if size == 1 {
            index
        } else {
            binary(
                BinaryOp::Multiply,
                index,
                constant(size as i128, offset_integer(), at)?,
            )
        };
        Ok(binary(op, pointer, bytes))
    }

    /// Unary operators, casts and `sizeof`.
    pub(crate) fn unary(&mut self, out: &mut Vec<Statement>) -> Result<Operand> {
        let at = self.pos;
        let op = self.peek().to_string();
        match op.as_str() {
            // GNU's mark that silences warnings: nothing to the value.
            "__extension__" => {
                self.pos += 1;
                self.unary(out)
            }
            "+" | "-" | "~" => {
                let unary = match op.as_str() {
                    "+" => Operator::Plus,
                    "-" => Operator::Minus,
                    _ => Operator::Tilde,
                };
                self.pos += 1;
                let operand = self.unary(out)?;
                if self.is_class_operand(&operand) {
                    return self.overloaded(unary, vec![operand], at, out);
                }
                let (e, t) = self.promoted_value(operand, at)?;
                let float = matches!(
                    self.p.scalar(t),
                    Some(ValueType::Float | ValueType::Float32)
                );
                let p = if float {
                    self.bare(t)
                } else {
                    self.p.sema.promote(t)
                };
                let e = self.convert(e, t, p, at)?;
                Ok(Operand::Value(
                    match unary {
                        Operator::Plus => {
                            let mut e = e;
                            e.span = Span::EMPTY;
                            e
                        }
                        Operator::Minus => Expression::new(
                            K::Unary {
                                op: UnaryOp::Negate,
                                operand: Box::new(e),
                            },
                            Span::EMPTY,
                        ),
                        _ if float => return Err(LowerError::at(at, "`~` on a floating value")),
                        _ => Expression::new(
                            K::Unary {
                                op: UnaryOp::BitNot,
                                operand: Box::new(e),
                            },
                            Span::EMPTY,
                        ),
                    },
                    p,
                ))
            }
            "!" => {
                self.pos += 1;
                let operand = self.unary(out)?;
                if self.is_class_operand(&operand) {
                    return self.overloaded(Operator::Exclaim, vec![operand], at, out);
                }
                let e = self.truth(operand, at, out)?;
                let bool_ = self.builtin(Builtin::Bool);
                Ok(Operand::Value(
                    Expression::new(
                        K::Unary {
                            op: UnaryOp::Not,
                            operand: Box::new(e),
                        },
                        Span::EMPTY,
                    ),
                    bool_,
                ))
            }
            "*" => {
                self.pos += 1;
                let operand = self.unary(out)?;
                if self.is_class_operand(&operand) {
                    return self.overloaded(Operator::Star, vec![operand], at, out);
                }
                self.dereference(operand, at)
            }
            "&" => {
                self.pos += 1;
                let operand = self.unary(out)?;
                match operand {
                    Operand::Object(place, t, Category::LValue) => {
                        let p = self.p.sema.intern(Type::Pointer(t));
                        Ok(Operand::Value(self.address(&place), p))
                    }
                    // `&f` of one function is its address; of several, or
                    // of a template, the set stays to be chosen from by
                    // the pointer or reference it initializes, as `f` is.
                    Operand::Overload {
                        ref candidates,
                        ref explicit,
                        object: None,
                        ..
                    } => match candidates.as_slice() {
                        // A specialization named with its arguments as
                        // written is already the one function meant, so
                        // its address is taken here rather than left to
                        // the initializer to choose.
                        [f] if !self.p.sema.parameters_of(*f).is_some_and(|p| !p.is_empty())
                            || explicit.is_some() =>
                        {
                            let (address, pointer) =
                                self.sole_function(candidates, explicit.as_deref(), at)?;
                            Ok(Operand::Value(address, pointer))
                        }
                        _ => Ok(operand),
                    },
                    Operand::Object(place, t, _)
                        if {
                            let c = self.p.sema.canonical(t);
                            matches!(self.p.sema.ty(c), Type::Function { .. })
                        } =>
                    {
                        let p = self.p.sema.intern(Type::Pointer(t));
                        Ok(Operand::Value(self.address(&place), p))
                    }
                    Operand::Overload { .. } => {
                        Err(self.unsupported(at, "a member function's address"))
                    }
                    _ => Err(LowerError::at(
                        at,
                        "taking the address of a value that is not an lvalue",
                    )),
                }
            }
            "++" | "--" => {
                let (step, function) = if op == "++" {
                    (BinaryOperator::Add, Operator::PlusPlus)
                } else {
                    (BinaryOperator::Sub, Operator::MinusMinus)
                };
                self.pos += 1;
                let operand = self.unary(out)?;
                if self.is_class_operand(&operand) {
                    return self.overloaded(function, vec![operand], at, out);
                }
                let Operand::Object(place, ty, Category::LValue) = operand else {
                    return Err(LowerError::at(
                        at,
                        "incrementing a value that is not an lvalue",
                    ));
                };
                let next = self.stepped(&place, ty, step, at, out)?;
                self.store(&place, ty, next, at, out)?;
                Ok(Operand::Object(place, ty, Category::LValue))
            }
            "sizeof" if self.peek_at(1) == "..." => {
                self.pos += 2;
                self.pack_size(at)
            }
            "sizeof" | "alignof" | "__alignof__" | "_Alignof" => {
                self.pos += 1;
                self.size_or_alignment(op == "sizeof", at, out)
            }
            // A postfix-expression: `static_cast<B&>(d).f()`.
            "static_cast" | "reinterpret_cast" | "const_cast" => {
                self.pos += 1;
                let cast = self.named_cast(&op, at, out)?;
                self.postfix(cast, at, out)
            }
            "new" => self.new_expression(at, out),
            "delete" => self.delete_expression(at, out),
            "::" if matches!(self.peek_at(1), "new" | "delete") => {
                self.pos += 1;
                if self.at("new") {
                    self.new_expression(at, out)
                } else {
                    self.delete_expression(at, out)
                }
            }
            "dynamic_cast" | "typeid" | "co_await" | "noexcept" => {
                Err(self.unsupported(at, &format!("`{op}`")))
            }
            "(" if self.is_cast()? => {
                let close = self.matching(at)?;
                let t = self.type_in(at + 1..close)?;
                self.pos = close + 1;
                let operand = self.unary(out)?;
                self.cast(operand, t, false, at, out)
            }
            _ => {
                let operand = self.primary(out)?;
                self.postfix(operand, at, out)
            }
        }
    }

    /// The value `++` or `--` gives an object.
    pub(crate) fn stepped(
        &mut self,
        place: &Lvalue,
        ty: TypeId,
        step: BinaryOperator,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        let current = self.load(place, ty, at)?;
        let bare = self.p.sema.unqualified(ty);
        let one = Operand::Value(
            constant(
                1,
                ValueType::Fixed {
                    bits: 32,
                    signedness: uast_semantic::Signedness::Signed,
                },
                at,
            )?,
            self.builtin(Builtin::Int),
        );
        let next = self.arithmetic(step, Operand::Value(current, bare), one, at, out)?;
        self.value_as(next, ty, at, out)
    }

    /// `*operand` for a pointer.
    pub(crate) fn dereference(&mut self, operand: Operand, at: usize) -> Result<Operand> {
        let (e, t) = self.value(operand, at)?;
        let b = self.bare(t);
        match self.p.sema.ty(b).clone() {
            Type::Pointer(target) => {
                let tc = self.p.sema.canonical(target);
                // A function: its address is where it is.
                if matches!(self.p.sema.ty(tc), Type::Function { .. }) {
                    return Ok(Operand::Object(Lvalue::Memory(e), tc, Category::LValue));
                }
                Ok(Operand::Object(Lvalue::Memory(e), target, Category::LValue))
            }
            _ => Err(LowerError::at(
                at,
                "dereferencing a value that is not a pointer",
            )),
        }
    }

    /// Whether the parentheses being read hold a type: a C-style cast.
    fn is_cast(&mut self) -> Result<bool> {
        let open = self.pos;
        let close = self.matching(open)?;
        if close == open + 1 || close + 1 >= self.end {
            return Ok(false);
        }
        let first = self.text(open + 1).to_string();
        // No cast is to a function type: `(long(x)) + 1` groups a
        // functional cast.
        let written = Parser::type_in(&self.p.sema.tokens, open + 1..close)
            .filter(|t| !matches!(t, crate::syntax::TypeName::Function(_)));
        if super::declarations::starts_type(&first) {
            return Ok(written.is_some());
        }
        let identifier = self.p.sema.tokens[open + 1].kind == TokenKind::Identifier
            && !crate::is_keyword(&first);
        if !(identifier || first == "::") || (identifier && self.local(&first).is_some()) {
            return Ok(false);
        }
        let Some(written) = written else {
            return Ok(false);
        };
        let save = (self.pos, self.end);
        self.pos = open + 1;
        self.end = close;
        let name = self.read_name();
        self.pos = save.0;
        self.end = save.1;
        let Ok(name) = name else { return Ok(false) };
        let _ = written;
        Ok(self.name_type(&name).is_some())
    }

    /// The type the tokens `r` name.
    pub(crate) fn type_in(&mut self, r: crate::syntax::Tokens) -> Result<TypeId> {
        let written = Parser::type_in(&self.p.sema.tokens, r.clone())
            .ok_or_else(|| LowerError::at(r.start, "a type that cannot be read"))?;
        let ctx = self.ctx.clone();
        let t = self.p.sema.resolve_type(&written, &ctx);
        // `decltype(e)`: what `e` names may be the body's locals, which
        // only the lowering knows.
        if self.text(r.start) == "decltype"
            && self.text(r.start + 1) == "("
            && self.matching(r.start + 1).ok() == Some(r.end - 1)
        {
            let inner = r.start + 2..r.end - 1;
            let names_local = inner.clone().any(|i| self.local(self.text(i)).is_some());
            let known = !matches!(self.p.sema.ty(t), Type::Unknown(_) | Type::Decltype(_));
            return match self.declared_type_of(inner)? {
                Some(d) => Ok(d),
                None if known && !names_local => Ok(t),
                None => self.expression_type_of(r.start + 2..r.end - 1),
            };
        }
        Ok(t)
    }

    /// `decltype` of an unparenthesized name or member access, which is
    /// the type it is declared with, when it names a local or a field.
    pub(crate) fn declared_type_of(&mut self, r: crate::syntax::Tokens) -> Result<Option<TypeId>> {
        if r.len() == 1
            && let Some(local) = self.local(self.text(r.start)).cloned()
        {
            return Ok(Some(local.declared));
        }
        // `e.m`, `e->m`, or the member qualified, `e.B::m`.
        if r.len() < 3 || !self.p.sema.tokens[r.end - 1].is_identifier() {
            return Ok(None);
        }
        let mut named = r.end - 1;
        while named >= r.start + 3
            && self.text(named - 1) == "::"
            && self.p.sema.tokens[named - 2].is_identifier()
        {
            named -= 2;
        }
        let op = named - 1;
        if op <= r.start || !matches!(self.text(op), "." | "->") {
            return Ok(None);
        }
        let qualifier = (named < r.end - 1).then(|| self.text(r.end - 3).to_string());
        // Only an object written with names, `.`, `->`, `::` and brackets,
        // so that the access is the whole expression.
        let object = r.start..op;
        let mut depth = 0usize;
        for i in object.clone() {
            match self.text(i) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                "." | "->" | "::" | "this" => {}
                _ if depth > 0 || self.p.sema.tokens[i].is_identifier() => {}
                _ => return Ok(None),
            }
        }
        let Ok(t) = self.unevaluated_type(object) else {
            return Ok(None);
        };
        let t = if self.text(op) == "->" {
            let c = self.bare(t);
            match self.p.sema.ty(c).clone() {
                Type::Pointer(p) => p,
                _ => return Ok(None),
            }
        } else {
            t
        };
        let b = self.bare(t);
        let Some(def) = self.class_definition(b) else {
            return Ok(None);
        };
        let name = self.text(r.end - 1).to_string();
        for m in self.p.sema.lookup_member(def, &name) {
            if !matches!(self.p.sema.entity(m).kind, EntityKind::Field(_)) {
                continue;
            }
            // `e.B::m` names the `m` class `B` declares.
            let declared_by = self.p.sema.entity(m).parent;
            if let Some(q) = &qualifier
                && declared_by.is_none_or(|c| *self.p.sema.entity(c).name != **q)
            {
                continue;
            }
            return Ok(Some(self.p.sema.declared_type(m)));
        }
        Ok(None)
    }

    /// The expression `r` lowered without being evaluated: what it makes
    /// is dropped.
    pub(crate) fn unevaluated(&mut self, r: crate::syntax::Tokens) -> Result<Operand> {
        let (pos, end) = (self.pos, self.end);
        let mark = self.temporaries.len();
        let mut scratch = vec![];
        self.unevaluated_depth += 1;
        let op = self.operand_in(r, &mut scratch);
        self.unevaluated_depth -= 1;
        self.temporaries.truncate(mark);
        (self.pos, self.end) = (pos, end);
        op
    }

    /// The type of the expression `r`, which is not evaluated.
    fn unevaluated_type(&mut self, r: crate::syntax::Tokens) -> Result<TypeId> {
        if self.text(r.start) == "{" {
            return match self.braced_operand(r)? {
                Operand::Braced(_, t) => Ok(t),
                _ => unreachable!("a braced operand"),
            };
        }
        match self.unevaluated(r.clone())? {
            Operand::Object(_, t, _) | Operand::Value(_, t) => Ok(t),
            _ => Err(self.unsupported(r.start, "the type of a function or type")),
        }
    }

    /// `decltype` of the expression `r`: its type, a reference for an
    /// lvalue or xvalue.
    fn expression_type_of(&mut self, r: crate::syntax::Tokens) -> Result<TypeId> {
        Ok(match self.unevaluated(r.clone())? {
            Operand::Object(_, t, Category::LValue) => self.p.sema.intern(Type::LValueReference(t)),
            Operand::Object(_, t, Category::XValue) => self.p.sema.intern(Type::RValueReference(t)),
            Operand::Object(_, t, _) | Operand::Value(_, t) => t,
            _ => return Err(self.unsupported(r.start, "`decltype` of a function or type")),
        })
    }

    /// `t`, or for a class template's name initialized with `items`, the
    /// specialization its deduction guides deduce.
    pub(crate) fn deduced_class(
        &mut self,
        t: TypeId,
        items: &[crate::syntax::Tokens],
        at: usize,
    ) -> Result<TypeId> {
        let Some(template) = self.p.sema.deducible_template(t) else {
            return Ok(t);
        };
        let mut typed = vec![];
        for r in items {
            if self.text(r.end.saturating_sub(1)) == "..." {
                return Err(self.unsupported(r.start, "deducing a class from a pack expansion"));
            }
            let op = self.unevaluated(r.clone())?;
            typed.push(self.typed(&op, r.start)?);
        }
        self.p.sema.deduce_class(template, &typed).ok_or_else(|| {
            let name = self.p.sema.entity(template).name.clone();
            LowerError::at(
                at,
                format!("no deduction guide of `{name}` takes these arguments"),
            )
        })
    }

    /// `static_cast<T>(e)` and the like.
    fn named_cast(&mut self, kind: &str, at: usize, out: &mut Vec<Statement>) -> Result<Operand> {
        if !self.at("<") {
            return Err(self.error("expected `<`"));
        }
        let open = self.pos;
        let (close, type_end) = self.closing_angle(open)?;
        let t = self.type_in(open + 1..type_end)?;
        self.pos = close + 1;
        if !self.at("(") {
            return Err(self.error("expected `(`"));
        }
        let paren = self.pos;
        let paren_close = self.matching(paren)?;
        let end = self.end;
        self.pos = paren + 1;
        self.end = paren_close;
        let operand = self.expression(out);
        self.end = end;
        let operand = operand?;
        if self.pos != paren_close {
            return Err(self.error("expected `)`"));
        }
        self.pos = paren_close + 1;
        self.cast(operand, t, kind == "reinterpret_cast", at, out)
    }

    /// The `>` (or `>>`, when it closes both an inner template argument list
    /// and the cast's own `<`) closing the angle list whose `<` is at `open`,
    /// paired with the exclusive end of the type range inside it.
    fn closing_angle(&self, open: usize) -> Result<(usize, usize)> {
        let mut depth = 0i32;
        let mut angle = 0i32;
        for i in open..self.end {
            match self.text(i) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "<" if depth == 0 => angle += 1,
                ">" if depth == 0 => {
                    angle -= 1;
                    if angle == 0 {
                        return Ok((i, i));
                    }
                }
                ">>" if depth == 0 => {
                    if angle == 2 {
                        return Ok((i, i + 1));
                    }
                    if angle < 2 {
                        return Err(
                            self.unsupported(i, "`>>` closing template arguments in a cast")
                        );
                    }
                    angle -= 2;
                }
                _ => {}
            }
        }
        Err(LowerError::at(open, "an unclosed `<`"))
    }

    /// An operand converted to `t` as a cast converts it.
    fn cast(
        &mut self,
        operand: Operand,
        t: TypeId,
        reinterpret: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let c = self.p.sema.canonical(t);
        match self.p.sema.ty(c).clone() {
            Type::LValueReference(r) | Type::RValueReference(r) => {
                let category = if matches!(self.p.sema.ty(c), Type::LValueReference(_)) {
                    Category::LValue
                } else {
                    Category::XValue
                };
                let downcast = match &operand {
                    Operand::Object(_, from, _) if !reinterpret => {
                        let (fb, rb) = (self.bare(*from), self.bare(r));
                        if fb != rb && self.p.is_class(fb) && self.p.is_class(rb) {
                            self.base_offset(rb, fb, at)?
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                let address = match operand {
                    Operand::Object(place, _, _) if reinterpret => self.address(&place),
                    // A base class's object as the derived class's it is
                    // part of: the offset taken back.
                    Operand::Object(place, _, _) if downcast.is_some() => {
                        let a = self.address(&place);
                        match downcast {
                            Some(0) | None => a,
                            Some(offset) => {
                                self.moved_pointer(a, offset, BinaryOp::Subtract, at)?
                            }
                        }
                    }
                    op => self.bind_reference(op, r, at, out)?,
                };
                return Ok(Operand::Object(Lvalue::Memory(address), r, category));
            }
            _ => {}
        }
        if self.p.is_void(t) {
            let void = self.void_type();
            return Ok(Operand::Value(
                Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
                void,
            ));
        }
        if self.p.is_class(t) {
            return self.temporary_object(t, Init::Operand(operand, at), at, out);
        }
        // A class object converted by its conversion function.
        let operand = if reinterpret {
            operand
        } else {
            self.converted_object(operand, t, at, out)?
        };
        let (e, from) = self.value(operand, at)?;
        let fb = self.bare(from);
        let tb = self.bare(t);
        // A base class's address as a derived class's: the offset taken
        // back.
        if let (Type::Pointer(p), Type::Pointer(q)) =
            (self.p.sema.ty(fb).clone(), self.p.sema.ty(tb).clone())
            && !reinterpret
            && let Some(offset) = self.base_offset(q, p, at)?
            && offset != 0
        {
            let moved = self.moved_pointer(e, offset, BinaryOp::Subtract, at)?;
            return Ok(Operand::Value(moved, tb));
        }
        let pointers = self.p.scalar(fb) == Some(ValueType::Pointer)
            && self.p.scalar(tb) == Some(ValueType::Pointer);
        if pointers && (reinterpret || self.base_offset(fb, tb, at)?.is_none()) {
            return Ok(Operand::Value(e, tb));
        }
        Ok(Operand::Value(self.convert(e, from, t, at)?, tb))
    }

    /// `sizeof` or `alignof`, its keyword read.
    fn size_or_alignment(
        &mut self,
        size: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let t = if self.at("(") {
            let open = self.pos;
            let close = self.matching(open)?;
            let first = self.text(open + 1).to_string();
            // The variable being declared, named alone: a value, even
            // where an outer type has its name.
            let declaring = close == open + 2
                && self
                    .declaring
                    .as_ref()
                    .is_some_and(|(name, _, tokens)| **name == *first && tokens.contains(&open));
            // `sizeof(a)[0]` is the size of `(a)[0]`: an operand that goes
            // on past the parentheses is read whole, below.
            let postfix = matches!(self.text(close + 1), "[" | "(" | "." | "->" | "++" | "--");
            if declaring
                && !postfix
                && let Some((_, ty, _)) = &self.declaring
            {
                // `sizeof(n)` of the variable `n` being declared: its type,
                // the operand alone (`sizeof(T) + 10` adds after it).
                let t = *ty;
                self.pos = close + 1;
                return self.size_of_type(t, size, at);
            }
            let is_type = if declaring {
                false
            } else if super::declarations::starts_type(&first) {
                true
            } else {
                let save = (self.pos, self.end);
                self.pos = open;
                let cast = self.is_cast_or_type(open, close);
                self.pos = save.0;
                self.end = save.1;
                cast?
            };
            if is_type {
                let t = self.type_in(open + 1..close)?;
                self.pos = close + 1;
                t
            } else {
                self.expression_type(out)?
            }
        } else {
            self.expression_type(out)?
        };
        self.size_of_type(t, size, at)
    }

    /// `sizeof` (or `alignof`) of type `t`, a `size_t` constant.
    fn size_of_type(&mut self, t: TypeId, size: bool, at: usize) -> Result<Operand> {
        let (s, a) = self
            .p
            .sema
            .size_align(t)
            .ok_or_else(|| LowerError::at(at, "the size of a type with no known size"))?;
        let size_t = self.builtin(Builtin::UnsignedLong);
        let vt = self.scalar_of(size_t, at)?;
        Ok(Operand::Value(
            constant(i128::from(if size { s } else { a }), vt, at)?,
            size_t,
        ))
    }

    /// Whether the parentheses at `open` hold only a type.
    fn is_cast_or_type(&mut self, open: usize, close: usize) -> Result<bool> {
        let first = self.text(open + 1).to_string();
        let identifier = self.p.sema.tokens[open + 1].kind == TokenKind::Identifier
            && !crate::is_keyword(&first);
        if !(identifier || first == "::") || (identifier && self.local(&first).is_some()) {
            return Ok(false);
        }
        // `(n)` of the variable `n` being declared, in its initializer: the
        // variable, though an outer type has its name.
        if close == open + 2
            && self
                .declaring
                .as_ref()
                .is_some_and(|(name, _, tokens)| **name == *first && tokens.contains(&open))
        {
            return Ok(false);
        }
        if Parser::type_in(&self.p.sema.tokens, open + 1..close).is_none() {
            return Ok(false);
        }
        self.pos = open + 1;
        self.end = close;
        let Ok(name) = self.read_name() else {
            return Ok(false);
        };
        Ok(self.name_type(&name).is_some())
    }

    /// The type of the unevaluated unary-expression being read.
    fn expression_type(&mut self, _out: &mut Vec<Statement>) -> Result<TypeId> {
        // Not evaluated: what lowering it makes, its temporaries
        // included, is dropped.
        let mut scratch = vec![];
        let mark = self.temporaries.len();
        self.unevaluated_depth += 1;
        let op = self.unary(&mut scratch);
        self.unevaluated_depth -= 1;
        self.temporaries.truncate(mark);
        match op? {
            Operand::Value(_, t) | Operand::Object(_, t, _) => Ok(t),
            _ => Err(self.unsupported(self.pos, "`sizeof` of a function or type")),
        }
    }

    /// A braced list as an argument: its items, typed without being
    /// lowered.
    fn braced_operand(&mut self, r: crate::syntax::Tokens) -> Result<Operand> {
        let close = self.matching(r.start)?;
        let items = self.items(r.start + 1, close);
        self.list_operand(items)
    }

    /// The braced list of `items`, typed without being lowered.
    pub(crate) fn list_operand(&mut self, items: Vec<crate::syntax::Tokens>) -> Result<Operand> {
        let mut types = vec![];
        for item in &items {
            if self.text(item.start) == "{" {
                let t = self.unevaluated_type(item.clone())?;
                types.push((t, Category::PRValue));
            } else if self.is_expansion(item) {
                // Each of a pack expansion's elements is an item.
                let pattern = item.start..item.end - 1;
                let expansion = self.expansion(pattern.clone())?;
                for k in 0..expansion.length {
                    let mark = self.temporaries.len();
                    let mut scratch = vec![];
                    let op = self.element_operand(pattern.clone(), k, &expansion, &mut scratch);
                    self.temporaries.truncate(mark);
                    types.push(self.typed(&op?, item.start)?);
                }
            } else {
                let op = self.unevaluated(item.clone())?;
                types.push(self.typed(&op, item.start)?);
            }
        }
        let t = self.p.sema.intern(Type::InitList(Rc::from(types)));
        Ok(Operand::Braced(items, t))
    }

    /// A temporary object of class type `t`, initialized.
    pub(crate) fn temporary_object(
        &mut self,
        t: TypeId,
        init: Init,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        // A prvalue of the type is the temporary already.
        if let Init::Operand(Operand::Object(place, from, Category::PRValue), _) = &init
            && self.bare(*from) == self.bare(t)
        {
            return Ok(Operand::Object(place.clone(), *from, Category::PRValue));
        }
        let storage = self.p.storage(t, at)?;
        let b = self.temporary();
        out.push(Statement::Let {
            name: b.clone(),
            value_type: Some(storage),
            value: Expression::new(K::Zero(storage), Span::EMPTY),
            span: self.span(at),
        });
        let place = Lvalue::Memory(address_of_binding(&b));
        self.initialize(&place, t, init, at, out)?;
        self.temporary_made(address_of_binding(&b), t);
        Ok(Operand::Object(place, t, Category::PRValue))
    }

    /// Whether every name inside brackets in `start..end` (an
    /// `offsetof`'s array indices) is a constant: an enumerator, a
    /// `constexpr` variable, or a type. A call, even of a `constexpr`
    /// function, is refused for now.
    fn constant_indices(&mut self, start: usize, end: usize) -> bool {
        let mut depth = 0usize;
        let mut i = start;
        while i < end {
            let text = self.text(i).to_string();
            match text.as_str() {
                "[" => depth += 1,
                "]" => depth = depth.saturating_sub(1),
                // Literals, and operands that are not evaluated.
                "true" | "false" | "nullptr" => {}
                // An operand that is not evaluated needs only types, but
                // a local's type is the body's: refused there.
                "sizeof" | "alignof" | "__alignof__" | "decltype" if depth > 0 => {
                    if self.text(i + 1) == "(" {
                        let Ok(close) = self.matching(i + 1) else {
                            return false;
                        };
                        let named_local = (i + 2..close).any(|k| {
                            let t = self.text(k).to_string();
                            self.local(&t).is_some()
                        });
                        if named_local {
                            return false;
                        }
                        i = close;
                    }
                }
                _ if depth > 0
                    && (text == "::"
                        || text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')) =>
                {
                    if self.local(&text).is_some() {
                        return false;
                    }
                    let ctx = self.ctx.clone();
                    match self.p.sema.constant_name_at(i, end, &ctx) {
                        Some((next, true)) => {
                            i = next;
                            continue;
                        }
                        _ => return false,
                    }
                }
                _ => {}
            }
            i += 1;
        }
        true
    }

    /// Whether the operand just lowered from the tokens `start..end` is
    /// a throw-expression, possibly parenthesized: `throw x`, `(throw x)`,
    /// `((throw x))`, but not `(throw x, y)` or `(throw x), y`, comma
    /// expressions of `y`'s type. Decided from what was lowered: the
    /// tokens, their enclosing parentheses taken off, are the last
    /// throw-expression's.
    fn throw_operand(&self, mut start: usize, mut end: usize) -> bool {
        while start + 1 < end
            && self.text(start) == "("
            && self.matching(start).is_ok_and(|close| close + 1 == end)
        {
            start += 1;
            end -= 1;
        }
        self.last_throw == Some((start, end))
    }

    /// Calls, subscripts, member accesses and postfix `++` after an
    /// operand.
    /// `start` is where the postfix expression begins, the place a call's
    /// source-location builtins name.
    fn postfix(
        &mut self,
        mut operand: Operand,
        start: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        loop {
            let at = self.pos;
            match self.peek() {
                "(" => {
                    let close = self.matching(at)?;
                    let items = self.items(at + 1, close);
                    self.pos = close + 1;
                    operand = match operand {
                        Operand::Type(t) => {
                            let t = self.deduced_class(t, &items, at)?;
                            if self.p.is_class(t) {
                                self.temporary_object(t, Init::Parenthesized(items), at, out)?
                            } else {
                                let mut args = self.arguments(&items, out)?;
                                match args.len() {
                                    0 if self.p.is_void(t) => Operand::Value(
                                        Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
                                        self.void_type(),
                                    ),
                                    0 => {
                                        let vt = self.scalar_of(t, at)?;
                                        Operand::Value(constant(0, vt, at)?, t)
                                    }
                                    1 => {
                                        let a = args.pop().expect("one argument");
                                        self.cast(a, t, false, at, out)?
                                    }
                                    _ => {
                                        return Err(LowerError::at(
                                            at,
                                            "a scalar cast with several values",
                                        ));
                                    }
                                }
                            }
                        }
                        // `HUGE_VAL`, `INFINITY`, `NAN`: positive infinity
                        // and GCC's positive quiet NaN. A NaN's payload
                        // string must be empty.
                        Operand::Overload {
                            ref candidates,
                            name: Some(ref n),
                            object: None,
                            ..
                        } if candidates.is_empty()
                            && matches!(
                                &**n,
                                "__builtin_huge_val"
                                    | "__builtin_inf"
                                    | "__builtin_huge_valf"
                                    | "__builtin_inff"
                                    | "__builtin_nan"
                                    | "__builtin_nanf"
                            ) =>
                        {
                            let nan = n.starts_with("__builtin_nan");
                            let float = n.ends_with('f');
                            let empty_payload = items.len() == 1
                                && items[0].len() == 1
                                && self.text(items[0].start) == "\"\"";
                            if nan != empty_payload || (!nan && !items.is_empty()) {
                                return Err(self.unsupported(at, "this floating builtin"));
                            }
                            // The target's bits, held in an integer and
                            // read back as the floating value: a NaN made by
                            // arithmetic has no fixed sign, GCC's is
                            // positive and quiet.
                            let (bits, pattern, vt, t) = match (float, nan) {
                                (true, true) => {
                                    (32, 0x7fc0_0000_u64, ValueType::Float32, Builtin::Float)
                                }
                                (true, false) => {
                                    (32, 0x7f80_0000, ValueType::Float32, Builtin::Float)
                                }
                                (false, true) => {
                                    (64, 0x7ff8_0000_0000_0000, ValueType::Float, Builtin::Double)
                                }
                                (false, false) => {
                                    (64, 0x7ff0_0000_0000_0000, ValueType::Float, Builtin::Double)
                                }
                            };
                            let fixed = ValueType::Fixed {
                                bits,
                                signedness: Signedness::Unsigned,
                            };
                            let b = self.temporary();
                            out.push(Statement::Let {
                                name: b.clone(),
                                value_type: Some(fixed),
                                value: Expression::new(
                                    K::Literal(Literal::Fixed {
                                        value: pattern.to_string(),
                                        bits,
                                        signedness: Signedness::Unsigned,
                                    }),
                                    Span::EMPTY,
                                ),
                                span: self.span(at),
                            });
                            let e = Expression::new(
                                K::Load {
                                    value_type: vt,
                                    address: Box::new(address_of_binding(&b)),
                                    order: Some(uast_core::ByteOrder::Little),
                                },
                                Span::EMPTY,
                            );
                            let t = self.builtin(t);
                            Operand::Value(e, t)
                        }
                        // `__builtin_offsetof(T, a.b[2])`, `offsetof`: a
                        // type and a member designator, not two values;
                        // the constant evaluator reads them.
                        Operand::Overload {
                            ref candidates,
                            name: Some(ref n),
                            object: None,
                            ..
                        } if candidates.is_empty() && &**n == "__builtin_offsetof" => {
                            // An index is folded only when it is a
                            // constant; one read at run time is not
                            // lowered yet.
                            if !self.constant_indices(start, close) {
                                return Err(
                                    self.unsupported(at, "an offsetof index read at run time")
                                );
                            }
                            let ctx = self.ctx.clone();
                            let value = self
                                .p
                                .sema
                                .evaluate(start..close + 1, &ctx)
                                .ok()
                                .and_then(|v| v.integer())
                                .ok_or_else(|| self.unsupported(at, "this offsetof"))?;
                            let size_t = self.builtin(Builtin::UnsignedLong);
                            let vt = self.scalar_of(size_t, at)?;
                            Operand::Value(constant(value, vt, at)?, size_t)
                        }
                        // `__builtin_constant_p(e)` does not evaluate `e`,
                        // and nothing that runs is known to be constant:
                        // 0, as an unoptimized build gives for anything
                        // but a literal.
                        Operand::Overload {
                            ref candidates,
                            name: Some(ref n),
                            object: None,
                            ..
                        } if candidates.is_empty()
                            && &**n == "__builtin_constant_p"
                            && items.len() == 1 =>
                        {
                            let int = self.builtin(Builtin::Int);
                            let vt = self.scalar_of(int, at)?;
                            Operand::Value(constant(0, vt, at)?, int)
                        }
                        Operand::Overload { .. } => {
                            let args = self.arguments(&items, out)?;
                            let outer = self.call_begin.replace(start);
                            let called = self.call(operand, args, at, out);
                            self.call_begin = outer;
                            called?
                        }
                        other if self.is_class_operand(&other) => {
                            let mut args = vec![other];
                            args.extend(self.arguments(&items, out)?);
                            self.overloaded(Operator::Call, args, at, out)?
                        }
                        // A pointer to a function, or the function it
                        // points to.
                        other => match self.called_address(other, at)? {
                            Some((address, function)) => {
                                // The callee is read before the arguments
                                // are evaluated, which may change it.
                                let address = self.kept(address, ValueType::Pointer, out);
                                let args = self.arguments(&items, out)?;
                                self.call_address(address, function, args, at, out)?
                            }
                            None => return Err(self.unsupported(at, "a call of a value")),
                        },
                    };
                }
                "{" if matches!(operand, Operand::Type(_)) => {
                    let Operand::Type(t) = operand else {
                        unreachable!()
                    };
                    let items = self.braced_items()?;
                    let t = self.deduced_class(t, &items, at)?;
                    operand = if self.p.is_class(t) {
                        self.temporary_object(t, Init::Braced(items), at, out)?
                    } else {
                        let e = match items.len() {
                            0 if self.p.is_void(t) => {
                                Expression::new(K::Literal(Literal::Unit), Span::EMPTY)
                            }
                            0 => {
                                let vt = self.scalar_of(t, at)?;
                                constant(0, vt, at)?
                            }
                            1 => {
                                let a = self.operand_in(items[0].clone(), out)?;
                                self.value_as(a, t, at, out)?
                            }
                            _ => {
                                return Err(LowerError::at(
                                    at,
                                    "a scalar initialized with several values",
                                ));
                            }
                        };
                        Operand::Value(e, t)
                    };
                }
                "[" => {
                    let close = self.matching(at)?;
                    let end = self.end;
                    self.pos = at + 1;
                    self.end = close;
                    let mark = out.len();
                    let index = self.expression(out);
                    self.end = end;
                    let index = index?;
                    if self.pos != close {
                        return Err(self.error("expected `]`"));
                    }
                    self.pos = close + 1;
                    if self.is_class_operand(&operand) {
                        operand =
                            self.overloaded(Operator::Subscript, vec![operand, index], at, out)?;
                        continue;
                    }
                    if out.len() > mark {
                        operand = self.freeze(operand, out, mark)?;
                    }
                    let (base, bt) = self.value(operand, at)?;
                    let (i, it) = self.value(index, at)?;
                    let b = self.bare(bt);
                    let Type::Pointer(element) = self.p.sema.ty(b).clone() else {
                        return Err(LowerError::at(
                            at,
                            "a subscript of a value that is not an array or pointer",
                        ));
                    };
                    let address = self.offset(base, element, i, it, BinaryOp::Add, at)?;
                    operand = Operand::Object(Lvalue::Memory(address), element, Category::LValue);
                }
                "." | "->" => {
                    let arrow = self.at("->");
                    self.pos += 1;
                    if arrow && self.is_class_operand(&operand) {
                        operand = self.overloaded(Operator::Arrow, vec![operand], at, out)?;
                    }
                    let (place, class, category) = if arrow {
                        match self.dereference(operand, at)? {
                            Operand::Object(place, t, c) => (place, t, c),
                            _ => unreachable!("a dereference is an object"),
                        }
                    } else {
                        match operand {
                            Operand::Object(place, t, c) => (place, t, c),
                            _ => {
                                return Err(LowerError::at(
                                    at,
                                    "a member of a value that is not an object",
                                ));
                            }
                        }
                    };
                    if self.at("~") {
                        operand = self.destructor_call(place, class, at, out)?;
                        continue;
                    }
                    operand = self.member(place, class, category, at)?;
                }
                "++" | "--" => {
                    let (step, function) = if self.at("++") {
                        (BinaryOperator::Add, Operator::PlusPlus)
                    } else {
                        (BinaryOperator::Sub, Operator::MinusMinus)
                    };
                    self.pos += 1;
                    if self.is_class_operand(&operand) {
                        let int = self.builtin(Builtin::Int);
                        let zero = Operand::Value(
                            constant(
                                0,
                                ValueType::Fixed {
                                    bits: 32,
                                    signedness: uast_semantic::Signedness::Signed,
                                },
                                at,
                            )?,
                            int,
                        );
                        operand = self.overloaded(function, vec![operand, zero], at, out)?;
                        continue;
                    }
                    let Operand::Object(place, ty, Category::LValue) = operand else {
                        return Err(LowerError::at(
                            at,
                            "incrementing a value that is not an lvalue",
                        ));
                    };
                    let vt = self.scalar_of(ty, at)?;
                    let old = self.load(&place, ty, at)?;
                    let t = self.temporary();
                    out.push(Statement::Let {
                        name: t.clone(),
                        value_type: Some(vt),
                        value: old,
                        span: self.span(at),
                    });
                    let bare = self.p.sema.unqualified(ty);
                    let next = self.stepped(&place, ty, step, at, out)?;
                    self.store(&place, ty, next, at, out)?;
                    operand = Operand::Value(name(&t), bare);
                }
                _ => return Ok(operand),
            }
        }
    }

    /// The arguments of a call, each lowered left to right.
    pub(crate) fn arguments(
        &mut self,
        items: &[crate::syntax::Tokens],
        out: &mut Vec<Statement>,
    ) -> Result<Vec<Operand>> {
        let mut args: Vec<Operand> = vec![];
        for r in items {
            if self.text(r.start) == "{" {
                let a = self.braced_operand(r.clone())?;
                args.push(a);
                continue;
            }
            if self.is_expansion(r) {
                let pattern = r.start..r.end - 1;
                let expansion = self.expansion(pattern.clone())?;
                for k in 0..expansion.length {
                    let mark = out.len();
                    let a = self.element_operand(pattern.clone(), k, &expansion, out)?;
                    args = self.after_argument(args, a, mark, out)?;
                }
                continue;
            }
            let mark = out.len();
            let a = self.operand_in(r.clone(), out)?;
            args = self.after_argument(args, a, mark, out)?;
        }
        Ok(args)
    }

    /// The arguments with one more, those before frozen when lowering it
    /// wrote statements after `mark` that could change them.
    fn after_argument(
        &mut self,
        args: Vec<Operand>,
        a: Operand,
        mark: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Vec<Operand>> {
        let mut args = if out.len() > mark {
            let mut frozen = vec![];
            for earlier in args {
                frozen.push(self.freeze(earlier, out, mark)?);
            }
            frozen
        } else {
            args
        };
        args.push(a);
        Ok(args)
    }

    /// `p->~T()` or `o.~T()`: the object ends as its scope's end would end
    /// it, its storage left.
    fn destructor_call(
        &mut self,
        place: Lvalue,
        class: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        self.pos += 1;
        self.read_name()?;
        if !(self.at("(") && self.peek_at(1) == ")") {
            return Err(self.error("expected `()` after a destructor's name"));
        }
        self.pos += 2;
        let address = self.address(&place);
        if !self.destroy_virtually(address.clone(), class, false, at, out)? {
            self.destroy(address, class, at, out)?;
        }
        let void = self.void_type();
        Ok(Operand::Value(
            Expression::new(K::Literal(uast_semantic::Literal::Unit), Span::EMPTY),
            void,
        ))
    }

    /// `o.Base<T>::m`: the class the name reads in is `Base`, the base of
    /// the object's class named by its injected-class-name, or an alias
    /// of it (`using Base = Base;`, as absl's btree names it), which the
    /// type alone does not say: `Base` would resolve to the derived
    /// class, whose own `m`, or none, is not the base's.
    fn qualifier_base(&mut self, class: TypeId, r: crate::syntax::Tokens) -> Option<TypeId> {
        let mut written = Parser::type_in(&self.p.sema.tokens, r)?;
        while let crate::syntax::TypeName::Qualified(_, inner) = written {
            written = *inner;
        }
        let crate::syntax::TypeName::Named(name) = &written else {
            return None;
        };
        if name.global || name.parts.len() != 1 || name.parts[0].arguments.is_some() {
            return None;
        }
        let crate::syntax::UnqualifiedName::Identifier(ident) = &name.parts[0].name else {
            return None;
        };
        let d = self.class_definition(class)?;
        if self.p.sema.entity(d).name == *ident {
            return Some(class);
        }
        let mut pending = self.p.sema.bases(d).to_vec();
        let mut visited = vec![d];
        while let Some(base) = pending.pop() {
            let Some(rec) = self.p.sema.record_of(base) else {
                continue;
            };
            let Some(def) = self.p.sema.definition(rec) else {
                continue;
            };
            if visited.contains(&def) {
                continue;
            }
            visited.push(def);
            if self.p.sema.names_base(d, ident, rec) || self.p.sema.names_base(d, ident, def) {
                return Some(self.p.sema.type_of_entity(def));
            }
            pending.extend(self.p.sema.bases(def).iter().copied());
        }
        None
    }

    /// A member of the object at `place`, of class type `class`, named by
    /// the identifier being read.
    fn member(
        &mut self,
        place: Lvalue,
        class: TypeId,
        category: Category,
        at: usize,
    ) -> Result<Operand> {
        // `o.template f<T>()`: `template` only says that `<` begins
        // arguments.
        if self.at("template") {
            self.pos += 1;
        }
        if self.at("~") {
            return Err(self.unsupported(self.pos, "this kind of member name"));
        }
        // `o.operator->()`: the operator's function, named.
        if self.at("operator") {
            let name_at = self.pos;
            let op = match (self.peek_at(1), self.peek_at(2)) {
                ("(", ")") => {
                    self.pos += 3;
                    Operator::Call
                }
                ("[", "]") => {
                    self.pos += 3;
                    Operator::Subscript
                }
                (t, _) if self.p.sema.tokens[name_at + 1].kind == TokenKind::Punctuator => {
                    let op = Operator::from_token(t).ok_or_else(|| {
                        LowerError::at(name_at, format!("`operator{t}` names no operator"))
                    })?;
                    self.pos += 2;
                    op
                }
                _ => return Err(self.unsupported(name_at, "a conversion function named")),
            };
            return self.named_member(
                place,
                class,
                category,
                Rc::from(op.function_name()),
                name_at,
                false,
                at,
            );
        }
        // `o.Base::m`: the member of that class, called without dispatch.
        let mut place = place;
        let mut class = class;
        // `o.a < b` compares; only `o.Base<T>::m` names a class.
        let qualified = self.peek_at(1) == "::"
            || self.peek_at(1) == "<"
                && self
                    .closing_angle(self.pos + 1)
                    .is_ok_and(|(close, _)| self.text(close + 1) == "::");
        if qualified {
            let start = self.pos;
            let mut i = self.pos;
            loop {
                let mut j = i + 1;
                if self.text(j) == "<" {
                    j = self.closing_angle(j)?.0 + 1;
                }
                if self.text(j) != "::" {
                    break;
                }
                i = j + 1;
            }
            if i == start || self.text(i - 1) != "::" {
                return Err(self.unsupported(start, "this kind of member name"));
            }
            let scope = match self.qualifier_base(class, start..i - 1) {
                Some(base) => base,
                None => self.type_in(start..i - 1)?,
            };
            let path = self
                .base_path(class, scope)
                .ok_or_else(|| LowerError::at(start, "a member of a class the object is not of"))?;
            let address = self.address(&place);
            place = Lvalue::Memory(self.base_address(address, path, at)?);
            class = scope;
            self.pos = i;
        }
        let name_at = self.pos;
        let member: Rc<str> = self.text(name_at).into();
        self.pos += 1;
        self.named_member(place, class, category, member, name_at, qualified, at)
    }

    /// The member named `member` (at `name_at`) of the object at `place`;
    /// `qualified` when the name was (`o.Base::f`), which calls without
    /// dispatch.
    #[allow(clippy::too_many_arguments)]
    fn named_member(
        &mut self,
        place: Lvalue,
        class: TypeId,
        category: Category,
        member: Rc<str>,
        name_at: usize,
        qualified: bool,
        at: usize,
    ) -> Result<Operand> {
        let def = self
            .class_definition(class)
            .ok_or_else(|| LowerError::at(at, "a member of a value that is not a class object"))?;
        let mut found = vec![];
        for e in self.p.sema.lookup_member(def, &member) {
            for e in self.p.sema.follow(e) {
                if !found.contains(&e) {
                    found.push(e);
                }
            }
        }
        let Some(&first) = found.first() else {
            let spelled = self.p.sema.spelling(class);
            return Err(LowerError::at(
                name_at,
                format!("`{spelled}` has no member `{member}`"),
            ));
        };
        // `o.f<T>()`: a member function template given its arguments.
        let explicit = if self.at("<") && self.p.sema.is_template_entity(first) {
            let written = self.template_arguments_written()?;
            let ctx = self.ctx.clone();
            Some(Rc::from(self.resolve_arguments_in_body(&written, &ctx)))
        } else {
            None
        };
        match self.p.sema.entity(first).kind.clone() {
            EntityKind::Field(_) => {
                let object = self.address(&place);
                self.field_operand(def, first, object, category, name_at)
            }
            EntityKind::Function(_) => Ok(Operand::Overload {
                candidates: found
                    .into_iter()
                    .filter(|f| matches!(self.p.sema.entity(*f).kind, EntityKind::Function(_)))
                    .collect(),
                explicit,
                // Named without a class, a virtual member is the object's
                // final overrider.
                name: (!qualified).then(|| member.clone()),
                object: Some((place, class)),
            }),
            EntityKind::Variable(_) => self.entity_operand(first, name_at),
            EntityKind::Enumerator { .. } => self.entity_operand(first, name_at),
            _ => Err(self.unsupported(name_at, &format!("the member `{member}`"))),
        }
    }

    /// A field's offset in class `def` (possibly in one of its bases) and
    /// its type.
    /// The member of type `ty` at `address`: a reference member's
    /// referee, which is an lvalue, or the member itself.
    fn member_object(
        &mut self,
        address: Expression,
        ty: TypeId,
        category: Category,
        at: usize,
    ) -> Result<Operand> {
        let c = self.p.sema.canonical(ty);
        match *self.p.sema.ty(c) {
            Type::LValueReference(referee) | Type::RValueReference(referee) => {
                let pointer = self.p.sema.intern(Type::Pointer(referee));
                let held = self.load(&Lvalue::Memory(address), pointer, at)?;
                Ok(Operand::Object(
                    Lvalue::Memory(held),
                    referee,
                    Category::LValue,
                ))
            }
            _ => Ok(Operand::Object(Lvalue::Memory(address), ty, category)),
        }
    }

    /// The field `field` of the `def` at `object`, of the object's
    /// value category: a reference member's referee, a bit-field, or the
    /// member object.
    pub(crate) fn field_operand(
        &mut self,
        def: crate::sema::EntityId,
        field: crate::sema::EntityId,
        object: Expression,
        category: Category,
        at: usize,
    ) -> Result<Operand> {
        match self.field_lvalue(def, field, object, at)? {
            (Lvalue::Memory(address), ty) => self.member_object(address, ty, category, at),
            (place, ty) => Ok(Operand::Object(place, ty, category)),
        }
    }

    /// An expression that is not built from operators: a literal, a name,
    /// `this`, parentheses.
    fn primary(&mut self, out: &mut Vec<Statement>) -> Result<Operand> {
        let at = self.pos;
        let Some(token) = self
            .p
            .sema
            .tokens
            .get(at)
            .filter(|_| at < self.end)
            .cloned()
        else {
            return Err(self.error("expected an expression"));
        };
        match token.kind {
            TokenKind::Number => {
                self.pos += 1;
                return self.number(&token.text, at);
            }
            TokenKind::Character => {
                self.pos += 1;
                let value = crate::sema::character(&token.text)
                    .ok_or_else(|| LowerError::at(at, "a character literal that cannot be read"))?;
                let b = match token.text.split('\'').next().unwrap_or("") {
                    "" => Builtin::Char,
                    "u8" => Builtin::Char8,
                    "u" => Builtin::Char16,
                    "U" => Builtin::Char32,
                    "L" => Builtin::WChar,
                    _ => return Err(self.unsupported(at, "this character literal")),
                };
                let t = self.builtin(b);
                let vt = self.scalar_of(t, at)?;
                return Ok(Operand::Value(constant(value, vt, at)?, t));
            }
            TokenKind::String => return self.string(at),
            _ => {}
        }
        match &*token.text {
            "true" | "false" => {
                self.pos += 1;
                let t = self.builtin(Builtin::Bool);
                Ok(Operand::Value(
                    Expression::new(
                        K::Literal(Literal::Boolean(&*token.text == "true")),
                        Span::EMPTY,
                    ),
                    t,
                ))
            }
            "nullptr" | "__null" => {
                self.pos += 1;
                let t = self.builtin(Builtin::NullPtr);
                Ok(Operand::Value(constant(0, ValueType::Pointer, at)?, t))
            }
            // The enclosing function's name, a string.
            "__func__" | "__FUNCTION__" | "__PRETTY_FUNCTION__" => {
                self.pos += 1;
                let pretty = &*token.text == "__PRETTY_FUNCTION__";
                let text = self.p.sema.function_name_text(self.ctx.scope, pretty);
                // One array for the function, whichever use names it.
                let function = self.p.sema.past_local_aliases(self.ctx.scope);
                let key = (self.p.unit, function, text.clone());
                if let Some(named) = self.p.function_names.get(&key) {
                    return Ok(named.clone());
                }
                let named = self.string_object(text.into_bytes(), at)?;
                self.p.function_names.insert(key, named.clone());
                Ok(named)
            }
            "this" => {
                self.pos += 1;
                let (address, class) = self.enclosing_object(at)?;
                let p = self.p.sema.intern(Type::Pointer(class));
                Ok(Operand::Value(address, p))
            }
            "(" if self.text(at + 1) == "{" => self.statement_expression(at, out),
            "(" => {
                let close = self.matching(at)?;
                if let Some(op) = self.fold_expression(at + 1..close, at, out)? {
                    self.pos = close + 1;
                    return Ok(op);
                }
                let end = self.end;
                self.pos = at + 1;
                self.end = close;
                let op = self.expression(out);
                self.end = end;
                let op = op?;
                if self.pos != close {
                    return Err(self.error("expected `)`"));
                }
                self.pos = close + 1;
                Ok(op)
            }
            "[" => self.lambda(out),
            // A functional cast to a dependent name's type:
            // `typename T::U(x)`.
            "typename" => {
                self.pos = at + 1;
                self.read_name()?;
                let t = self.type_in(at..self.pos)?;
                Ok(Operand::Type(t))
            }
            t if super::declarations::is_builtin(t) => {
                // A functional cast to a fundamental type: `int(x)`.
                let mut end = at;
                while super::declarations::is_builtin(self.text(end)) {
                    end += 1;
                }
                let t = self.type_in(at..end)?;
                self.pos = end;
                Ok(Operand::Type(t))
            }
            _ => self.named(out),
        }
    }

    /// An integer or floating literal.
    fn number(&mut self, text: &str, at: usize) -> Result<Operand> {
        if let Some((value, b)) = crate::sema::number(text) {
            let t = self.builtin(b);
            let vt = self.scalar_of(t, at)?;
            let mut expr = constant(value, vt, at)?;
            if value == 0 {
                expr.span = self.span(at);
            }
            return Ok(Operand::Value(expr, t));
        }
        let lower = text.to_ascii_lowercase().replace('\'', "");
        if lower.ends_with('l') || lower.starts_with("0x") {
            return Err(self.unsupported(at, "this floating literal"));
        }
        // A `float` literal: its decimal value rounded once, straight to
        // binary32, held as the binary64 of that value (which is exact).
        if let Some(digits) = lower.strip_suffix('f') {
            let Ok(value) = digits.parse::<f32>() else {
                return Err(self.unsupported(at, "this floating literal"));
            };
            let t = self.builtin(Builtin::Float);
            let exact = Expression::new(
                K::Literal(Literal::Float(format!("{:?}", f64::from(value)))),
                self.span(at),
            );
            return Ok(Operand::Value(
                Expression::new(
                    K::Convert {
                        to: ValueType::Float32,
                        value: Box::new(exact),
                    },
                    self.span(at),
                ),
                t,
            ));
        }
        let t = self.builtin(Builtin::Double);
        Ok(Operand::Value(
            Expression::new(
                K::Literal(Literal::Float(text.replace('\'', ""))),
                self.span(at),
            ),
            t,
        ))
    }

    /// A string literal (adjacent ones joined): a constant array of
    /// `char` with a terminating NUL, held in a global.
    fn string(&mut self, at: usize) -> Result<Operand> {
        let mut bytes = vec![];
        while self.pos < self.end && self.p.sema.tokens[self.pos].kind == TokenKind::String {
            let text = self.p.sema.tokens[self.pos].text.clone();
            let prefix = &text[..text.find('"').unwrap_or(0)];
            if !matches!(prefix, "" | "u8" | "R" | "u8R") {
                return Err(self.unsupported(self.pos, "a wide string literal"));
            }
            bytes.extend(string_bytes(&text));
            self.pos += 1;
        }
        self.string_object(bytes, at)
    }

    /// A string literal's array of `const char` holding `bytes` and the
    /// null after them.
    pub(crate) fn string_object(&mut self, mut bytes: Vec<u8>, at: usize) -> Result<Operand> {
        bytes.push(0);
        let char_ = self.builtin(Builtin::Char);
        let const_char = self.p.sema.qualify(char_, true, false);
        let ty = self.p.sema.intern(Type::ConstantArray {
            element: const_char,
            size: bytes.len() as u64,
        });
        // Its bytes are `char`s, signed on the targets translated, as a
        // `char` lowers: so the inference may take the array for the
        // constant text a `const char *` reads.
        let element = ValueType::Fixed {
            bits: 8,
            signedness: uast_semantic::Signedness::Signed,
        };
        let storage = ValueType::Aggregate(self.p.array(element, bytes.len() as u64));
        let mut elements = vec![];
        for (i, b) in bytes.iter().enumerate() {
            if *b != 0 {
                elements.push((i as u64, constant(i128::from(*b as i8), element, at)?));
            }
        }
        let global = self.p.fresh("string");
        self.p.program.globals.push(uast_semantic::Global {
            name: global.clone(),
            value_type: storage,
            value: Expression::new(
                K::Array {
                    value_type: storage,
                    elements,
                },
                Span::EMPTY,
            ),
            span: Span::EMPTY,
            constant: false,
        });
        // A string literal's array is never written ([lex.string]): the
        // inference may take it for constant text.
        self.p.program.claims.constants.insert(global.clone());
        Ok(Operand::Object(
            Lvalue::Memory(address_of_binding(&global)),
            ty,
            Category::LValue,
        ))
    }

    /// The variable or function unqualified `name` names where it also
    /// names a class or enumeration in the same scope, which it hides, as
    /// `struct s {}; int s;` does.
    fn hidden_by_value(&mut self, name: &crate::syntax::Name) -> Option<crate::sema::EntityId> {
        let [part] = name.parts.as_slice() else {
            return None;
        };
        if name.global || part.arguments.is_some() {
            return None;
        }
        let crate::syntax::UnqualifiedName::Identifier(text) = &part.name else {
            return None;
        };
        let found = self.p.sema.lookup(text, self.ctx.scope);
        let mut value = None;
        let mut ty = false;
        for f in found {
            for g in self.p.sema.follow(f) {
                match self.p.sema.entity(g).kind {
                    EntityKind::Variable(_) | EntityKind::Function(_) => {
                        value.get_or_insert(f);
                    }
                    EntityKind::Record(_) | EntityKind::Enumeration(_) => ty = true,
                    _ => {}
                }
            }
        }
        value.filter(|_| ty)
    }

    /// A name: a local, a global, a function, an enumerator, a member of
    /// the object a member function runs on, a type.
    fn named(&mut self, _out: &mut Vec<Statement>) -> Result<Operand> {
        let at = self.pos;
        let text = self.peek().to_string();
        // The variable being declared, named in an unevaluated operand of
        // its own initializer: only its type is read. It hides any outer
        // local of its name there.
        if self.unevaluated_depth > 0
            && self.peek_at(1) != "::"
            && let Some((name, ty, tokens)) = &self.declaring
            && **name == *text
            && tokens.contains(&at)
        {
            let ty = *ty;
            self.pos += 1;
            return Ok(Operand::Object(
                Lvalue::Binding(text.clone()),
                ty,
                Category::LValue,
            ));
        }
        if self.p.sema.tokens[at].kind == TokenKind::Identifier
            && !crate::is_keyword(&text)
            && self.peek_at(1) != "::"
            && let Some(local) = self.local(&text).cloned()
        {
            self.pos += 1;
            return Ok(self.local_operand(&local));
        }
        // `operator*()`: an operator function named.
        if !(self.p.sema.tokens[at].kind == TokenKind::Identifier
            || text == "::"
            || text == "operator")
            || crate::is_keyword(&text) && text != "operator"
        {
            return Err(self.error("expected an expression"));
        }
        let name = self.read_name()?;
        let last = name.parts.len() - 1;
        if name.parts.iter().enumerate().any(|(i, p)| {
            !matches!(p.name, crate::syntax::UnqualifiedName::Identifier(_))
                && !(i == last && matches!(p.name, crate::syntax::UnqualifiedName::Operator(_)))
        }) {
            return Err(self.unsupported(at, "this kind of name"));
        }
        let hiding = self.hidden_by_value(&name);
        if hiding.is_none()
            && let Some(t) = self.name_type(&name)
        {
            return Ok(Operand::Type(t));
        }
        let ctx = self.ctx.clone();
        let found = match hiding {
            Some(e) => Some((Found::Entity(e), self.p.sema.entity(e).name.clone())),
            None => self.p.sema.resolve_name(&name, &ctx),
        };
        match found {
            Some((Found::Type(t), _)) => Ok(Operand::Type(t)),
            Some((Found::Entity(e), _)) => {
                let followed = self.p.sema.follow(e);
                let e = followed.first().copied().unwrap_or(e);
                match self.p.sema.entity(e).kind.clone() {
                    EntityKind::Function(_) => {
                        let mut candidates = vec![];
                        // The overloads where the name is found as well as
                        // where the function found is declared: `std`'s
                        // `using ::sqrt;` stands beside its own
                        // `float sqrt(float)`, and `using A::f; using B::f;`
                        // in a block gives both.
                        let mut set = self.p.sema.overloads(e);
                        if name.parts.len() > 1 {
                            set.extend(self.p.sema.qualified_lookup(&name, &ctx));
                        } else if let Some(last) = name.identifier().map(|i| i.to_string())
                            && !name.global
                        {
                            set.extend(self.p.sema.lookup(&last, ctx.scope));
                        }
                        for f in set {
                            for f in self.p.sema.follow(f) {
                                if matches!(self.p.sema.entity(f).kind, EntityKind::Function(_))
                                    && !candidates.contains(&f)
                                {
                                    candidates.push(f);
                                }
                            }
                        }
                        if !candidates.contains(&e) {
                            candidates.push(e);
                        }
                        if name.parts.len() > 1 {
                            self.p.sema.seen_at(&mut candidates, name.last().at);
                        }
                        let explicit = name.last().arguments.as_ref().map(|a| -> Rc<[Arg]> {
                            Rc::from(self.resolve_arguments_in_body(a, &ctx))
                        });
                        let unqualified = !name.is_qualified();
                        Ok(Operand::Overload {
                            candidates,
                            explicit,
                            name: if unqualified {
                                name.identifier().map(Rc::from)
                            } else {
                                None
                            },
                            object: None,
                        })
                    }
                    EntityKind::Field(_) => {
                        let (object, class) = self.implicit_object(e, at)?;
                        let def = self
                            .class_definition(class)
                            .ok_or_else(|| LowerError::at(at, "a member function of no class"))?;
                        self.field_operand(def, e, object, Category::LValue, at)
                    }
                    // A variable template's specialization that is not a
                    // constant: an object of its own.
                    EntityKind::Variable(v)
                        if v.parameters.is_some()
                            && !v.constexpr
                            && name.last().arguments.is_some() =>
                    {
                        let written = name.last().arguments.clone().expect("arguments");
                        let args = self.resolve_arguments_in_body(&written, &ctx);
                        let (pattern, env, args) = self
                            .p
                            .sema
                            .variable_specialization(e, &args, &ctx)
                            .map_err(|err| {
                                self.unsupported(
                                    at,
                                    &format!("a variable template's specialization ({err:?})"),
                                )
                            })?;
                        let vctx = crate::sema::Context::new(pattern, Some(env.clone()));
                        let ty = self.p.variable_type(pattern, &vctx, at)?;
                        let global = self.p.specialization_global(e, &args, pattern, env, at)?;
                        Ok(Operand::Object(
                            Lvalue::Memory(address_of_binding(&global)),
                            ty,
                            Category::LValue,
                        ))
                    }
                    // A variable template's specialization, a constant.
                    EntityKind::Variable(v)
                        if v.parameters.is_some() && name.last().arguments.is_some() =>
                    {
                        let written = name.last().arguments.clone().expect("arguments");
                        let args = self.resolve_arguments_in_body(&written, &ctx);
                        let value = self
                            .p
                            .sema
                            .variable_template_value(e, &args, &ctx)
                            .map_err(|err| {
                                self.unsupported(
                                    at,
                                    &format!(
                                        "a variable template's specialization that is not a constant ({err:?})"
                                    ),
                                )
                            })?;
                        self.constant_operand(value, at)
                    }
                    // A concept-id: whether the concept holds, a `bool`.
                    EntityKind::Concept if name.last().arguments.is_some() => {
                        let written = name.last().arguments.clone().expect("arguments");
                        let args = self.resolve_arguments_in_body(&written, &ctx);
                        let value = self.p.sema.concept_value(e, &args).map_err(|err| {
                            self.unsupported(at, &format!("a concept-id not known here ({err:?})"))
                        })?;
                        self.constant_operand(value, at)
                    }
                    _ => self.entity_operand(e, at),
                }
            }
            // A function argument-dependent lookup may find, or a
            // built-in one (`::__builtin_memmove` too).
            None if self.at("(")
                && (!name.is_qualified()
                    || name.global
                        && name.parts.len() == 1
                        && name
                            .identifier()
                            .is_some_and(|n| n.starts_with("__builtin_"))) =>
            {
                Ok(Operand::Overload {
                    candidates: vec![],
                    explicit: None,
                    name: name.identifier().map(Rc::from),
                    object: None,
                })
            }
            None => {
                let spelled = self.p.sema.token_text(at..self.pos);
                Err(LowerError::at(at, format!("`{spelled}` is not declared")))
            }
        }
    }

    /// A variable, enumerator or template parameter's value.
    fn entity_operand(&mut self, e: crate::sema::EntityId, at: usize) -> Result<Operand> {
        let ctx = self.ctx.clone();
        match self.p.sema.entity(e).kind.clone() {
            EntityKind::Enumerator { .. } | EntityKind::TemplateParameter(_) => {
                let v = self.p.sema.value_of(e, &ctx).map_err(|err| {
                    LowerError::at(at, format!("a constant with no value: {err:?}"))
                })?;
                self.constant_operand(v, at)
            }
            EntityKind::Variable(v) => {
                let vctx = self.p.sema.context_of(e);
                let ty = self.p.variable_type(e, &vctx, at)?;
                let constant_scalar = v.constexpr
                    || (self.p.scalar(ty).is_some() && {
                        let c = self.p.sema.canonical(ty);
                        matches!(self.p.sema.ty(c), Type::Qualified { constant: true, .. })
                    });
                if constant_scalar
                    && self.p.scalar(ty).is_some()
                    && let Ok(value) = self.p.sema.value_of(e, &ctx)
                {
                    return self.constant_operand(value, at);
                }
                // Only its type is asked for: one no unit defines needs
                // no storage, and its address is never read.
                if self.unevaluated_depth > 0 && self.p.declared_only(e) {
                    return Ok(Operand::Object(
                        Lvalue::Memory(constant(0, ValueType::Pointer, at)?),
                        ty,
                        Category::LValue,
                    ));
                }
                let global = self.p.global(e, at)?;
                Ok(Operand::Object(
                    Lvalue::Memory(address_of_binding(&global)),
                    ty,
                    Category::LValue,
                ))
            }
            _ => {
                let spelled = self.p.sema.qualified_spelling(e);
                Err(self.unsupported(at, &format!("using `{spelled}` here")))
            }
        }
    }

    /// Resolves template arguments written inside a function body with the
    /// body's in-scope locals visible to `decltype(...)` and `sizeof(...)`.
    fn resolve_arguments_in_body(
        &mut self,
        written: &[crate::syntax::TemplateArgument],
        ctx: &crate::sema::Context,
    ) -> Vec<Arg> {
        let depth = self.p.sema.named_types.len();
        for scope in &self.scopes {
            for local in &scope.locals {
                self.p
                    .sema
                    .named_types
                    .push((ctx.scope, local.name.clone(), local.declared));
            }
        }
        let args = self.p.sema.resolve_arguments(written, ctx);
        self.p.sema.named_types.truncate(depth);
        args
    }

    /// A constant's value as an operand.
    fn constant_operand(&mut self, v: crate::sema::Value, at: usize) -> Result<Operand> {
        match v {
            crate::sema::Value::Integer(i, t) => {
                let vt = self.scalar_of(t, at)?;
                Ok(Operand::Value(constant(i, vt, at)?, t))
            }
            crate::sema::Value::Null => {
                let t = self.builtin(Builtin::NullPtr);
                Ok(Operand::Value(constant(0, ValueType::Pointer, at)?, t))
            }
            _ => Err(self.unsupported(at, "a constant that is an address or object")),
        }
    }
}

/// The semantic layer's comparison a C++ comparison operator is.
fn comparison(op: BinaryOperator) -> Option<BinaryOp> {
    Some(match op {
        BinaryOperator::Eq => BinaryOp::Equal,
        BinaryOperator::Ne => BinaryOp::NotEqual,
        BinaryOperator::Lt => BinaryOp::Less,
        BinaryOperator::Gt => BinaryOp::Greater,
        BinaryOperator::Le => BinaryOp::LessEqual,
        BinaryOperator::Ge => BinaryOp::GreaterEqual,
        _ => return None,
    })
}
