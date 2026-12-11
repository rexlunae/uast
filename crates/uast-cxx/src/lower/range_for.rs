//! The range-based `for`: `for (decl : range) body` runs as
//! `auto&& r = range; auto b = begin(r), e = end(r); for (; b != e; ++b)
//! { decl = *b; body }`, `begin` and `end` the range's members, its
//! array bounds, or the functions argument-dependent lookup finds.

use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{BinaryOp, Expression, ExpressionKind as K, Statement, ValueType};

use super::body::{Jump, Result};
use super::conversions::{address_of_binding, binary, constant, name, offset_integer};
use super::statements::{forever, leave, not};
use super::{Body, Init, LowerError, Lvalue, Operand};
use crate::sema::{Category, EntityKind, Type, TypeId};
use crate::syntax::{BinaryOperator, Operator};

impl Body<'_, '_> {
    /// The range-based `for` whose parentheses are `open..=close`, its
    /// declaration ending at the `:` at `colon`.
    pub(crate) fn range_for(
        &mut self,
        open: usize,
        colon: usize,
        close: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let at = open - 1;
        self.open_scope();
        // The range, bound to a reference that keeps a temporary alive.
        let end = self.end;
        self.pos = colon + 1;
        self.end = close;
        let mark = self.temporaries.len();
        let range = self.expression(out)?;
        self.end = end;
        if self.pos != close {
            return Err(self.error("expected `)`"));
        }
        let range_type = match &range {
            Operand::Object(_, t, _) => *t,
            _ => return Err(self.unsupported(colon + 1, "a range that is not an object")),
        };
        let address = self.bind_reference(range, range_type, at, out)?;
        self.extend_temporary(&address, mark);
        self.end_temporaries(mark, out)?;
        let range_binding = self.binding("range");
        out.push(Statement::Let {
            name: range_binding.clone(),
            value_type: Some(ValueType::Pointer),
            value: address,
            span: self.span(at),
        });
        let range_place = Lvalue::Memory(name(&range_binding));
        // Its first and past-the-end iterators.
        let bare = self.bare(range_type);
        // Each iterator is held before the next is made, so that a
        // class result built in place is built where it is held.
        let ((first_place, first_type), (last_place, last_type)) =
            match self.p.sema.ty(bare).clone() {
                Type::ConstantArray { element, size } => {
                    let pointer = self.p.sema.intern(Type::Pointer(element));
                    let bytes = self.p.size_of(element, at)? * size;
                    let past = binary(
                        BinaryOp::Add,
                        name(&range_binding),
                        constant(i128::from(bytes), offset_integer(), at)?,
                    );
                    let first = Operand::Value(name(&range_binding), pointer);
                    let first = self.held("begin", first, out.len(), at, out)?;
                    let last =
                        self.held("end", Operand::Value(past, pointer), out.len(), at, out)?;
                    (first, last)
                }
                _ if self.p.is_class(bare) => {
                    let mark = out.len();
                    let first = self.range_end("begin", &range_place, bare, at, out)?;
                    let first = self.held("begin", first, mark, at, out)?;
                    let mark = out.len();
                    let last = self.range_end("end", &range_place, bare, at, out)?;
                    let last = self.held("end", last, mark, at, out)?;
                    (first, last)
                }
                _ => {
                    return Err(LowerError::at(
                        colon + 1,
                        "a range that is neither an array nor a class",
                    ));
                }
            };
        let exit = self.binding("for");
        let next = self.binding("next");
        let mut body = vec![];
        // `b != e`
        let mark = self.temporaries.len();
        let b = Operand::Object(first_place.clone(), first_type, Category::LValue);
        let e = Operand::Object(last_place, last_type, Category::LValue);
        let differ = if self.is_class_operand(&b) {
            let r = self.overloaded(Operator::ExclaimEqual, vec![b, e], at, &mut body)?;
            self.truth(r, at, &mut body)?
        } else {
            let (b, _) = self.value(b, at)?;
            let (e, _) = self.value(e, at)?;
            binary(BinaryOp::NotEqual, b, e)
        };
        let differ = self.full_condition(differ, mark, &mut body)?;
        body.push(Statement::If {
            condition: not(differ),
            then_body: vec![leave(&exit)],
            else_body: vec![],
        });
        // `decl = *b`, then the body, in a scope of their own.
        let depth = self.scopes.len();
        self.jumps.push(Jump {
            exit: exit.clone(),
            next: Some(next.clone()),
            exit_depth: depth,
            next_depth: depth,
        });
        let mut inner = vec![];
        let r = self.range_body(open, colon, close, &first_place, first_type, at, &mut inner);
        self.jumps.pop();
        r?;
        let after = self.pos;
        inner.push(leave(&next));
        body.push(forever(&next, inner));
        // `++b`
        let mark = self.temporaries.len();
        let b = Operand::Object(first_place.clone(), first_type, Category::LValue);
        if self.is_class_operand(&b) {
            self.overloaded(Operator::PlusPlus, vec![b], at, &mut body)?;
        } else {
            let stepped =
                self.stepped(&first_place, first_type, BinaryOperator::Add, at, &mut body)?;
            self.store(&first_place, first_type, stepped, at, &mut body)?;
        }
        self.end_temporaries(mark, &mut body)?;
        out.push(forever(&exit, body));
        self.close_scope(out)?;
        self.pos = after;
        Ok(())
    }

    /// The loop variable declared from `*b`, then the body.
    #[allow(clippy::too_many_arguments)]
    fn range_body(
        &mut self,
        open: usize,
        colon: usize,
        close: usize,
        first: &Lvalue,
        first_type: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        self.open_scope();
        let mark = self.temporaries.len();
        let b = Operand::Object(first.clone(), first_type, Category::LValue);
        let element = if self.is_class_operand(&b) {
            self.overloaded(Operator::Star, vec![b], at, out)?
        } else {
            self.dereference(b, at)?
        };
        let end = self.end;
        self.pos = open + 1;
        self.end = colon;
        self.injected = Some(Init::Operand(element, colon + 1));
        let declared = self.declaration(out);
        self.injected = None;
        self.end = end;
        declared?;
        self.end_temporaries(mark, out)?;
        self.pos = close + 1;
        self.statement(out)?;
        self.close_scope(out)
    }

    /// `r.begin()` (or `end`) when the range's class has the member, or
    /// `begin(r)` as argument-dependent lookup finds it.
    fn range_end(
        &mut self,
        which: &str,
        range: &Lvalue,
        class: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let def = self
            .class_definition(class)
            .ok_or_else(|| LowerError::at(at, "a range of a class not defined"))?;
        let mut members = vec![];
        for f in self.p.sema.lookup_member(def, which) {
            for f in self.p.sema.follow(f) {
                if matches!(self.p.sema.entity(f).kind, EntityKind::Function(_))
                    && !members.contains(&f)
                {
                    members.push(f);
                }
            }
        }
        let callee = if members.is_empty() {
            Operand::Overload {
                candidates: vec![],
                explicit: None,
                name: Some(Rc::from(which)),
                object: None,
            }
        } else {
            Operand::Overload {
                candidates: members,
                explicit: None,
                name: Some(Rc::from(which)),
                object: Some((range.clone(), class)),
            }
        };
        let arguments = if members_called(&callee) {
            vec![]
        } else {
            vec![Operand::Object(range.clone(), class, Category::LValue)]
        };
        self.call(callee, arguments, at, out)
    }

    /// An iterator kept for the loop: a scalar in a binding, an object in
    /// storage of its own destroyed when the loop's scope ends, declared
    /// at `mark`, before the statements that made it, so that a result
    /// built in place can be built there.
    fn held(
        &mut self,
        what: &str,
        op: Operand,
        mark: usize,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<(Lvalue, TypeId)> {
        let t = match &op {
            Operand::Value(_, t) | Operand::Object(_, t, _) => self.bare(*t),
            _ => return Err(LowerError::at(at, "an iterator that is not a value")),
        };
        let binding = self.binding(what);
        if let Some(vt) = self.p.scalar(t) {
            let (value, from) = self.value(op, at)?;
            let value = self.convert(value, from, t, at)?;
            out.push(Statement::Let {
                name: binding.clone(),
                value_type: Some(vt),
                value,
                span: self.span(at),
            });
            return Ok((Lvalue::Binding(binding), t));
        }
        let storage = self.p.storage(t, at)?;
        out.insert(
            mark,
            Statement::Let {
                name: binding.clone(),
                value_type: Some(storage),
                value: Expression::new(K::Zero(storage), Span::EMPTY),
                span: self.span(at),
            },
        );
        let place = Lvalue::Memory(address_of_binding(&binding));
        self.initialize(&place, t, Init::Operand(op, at), at, out)?;
        self.local_made(address_of_binding(&binding), t);
        Ok((place, t))
    }
}

/// Whether a call of `callee` runs on its object, taking no arguments.
fn members_called(callee: &Operand) -> bool {
    matches!(
        callee,
        Operand::Overload {
            object: Some(_),
            ..
        }
    )
}
