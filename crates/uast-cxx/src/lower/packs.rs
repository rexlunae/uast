//! Parameter packs: a function template's pack parameter is one parameter
//! for each element its arguments deduce, and a pack expansion `p...` in
//! a call's arguments is its pattern once for each element, the packs it
//! names standing for that element.

use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Literal, Statement};

use super::body::Result;
use super::conversions::constant;
use super::{Body, Expansion, Local, LowerError, Operand, Scope};
use crate::sema::{Arg, Builtin, Category, Context, EntityId, FoldOperator, TypeId};
use crate::syntax::{BinaryOperator, Parameter, TemplateArgument, Tokens, TypeName};

impl Body<'_, '_> {
    /// The parameters of a function its arguments in `ctx` give, a pack
    /// expanded to one for each of its elements: each one's type, the
    /// declared parameter it comes from, and its place in that pack.
    pub(crate) fn expanded_parameters(
        &mut self,
        parameters: &[Parameter],
        ctx: &Context,
    ) -> Vec<(TypeId, usize, Option<usize>)> {
        let mut out = vec![];
        for (i, parameter) in parameters.iter().enumerate() {
            let TypeName::Pack(inner) = &parameter.ty else {
                let t = self.p.sema.resolve_type(&parameter.ty, ctx);
                out.push((t, i, None));
                continue;
            };
            let arg = TemplateArgument::Type((**inner).clone());
            let packs = self.p.sema.packs_in_argument(&arg, ctx);
            let n = packs.first().map(|(_, n)| *n).unwrap_or(0);
            for k in 0..n {
                let element = element_context(ctx, &packs, k);
                let t = self.p.sema.resolve_type(inner, &element);
                out.push((t, i, Some(k)));
            }
        }
        out
    }

    /// Whether the tokens `r` are a pack expansion: a pattern and `...`.
    pub(crate) fn is_expansion(&self, r: &Tokens) -> bool {
        r.end > r.start + 1 && self.text(r.end - 1) == "..."
    }

    /// How many elements the expansion with pattern `pattern` has, the
    /// template packs it names, and the function parameter packs.
    pub(crate) fn expansion(&mut self, pattern: Tokens) -> Result<Expansion> {
        let mut functions = vec![];
        for i in pattern.clone() {
            let text = self.text(i);
            if let Some(k) = self.packs.iter().position(|(n, _)| &**n == text)
                && !functions.contains(&k)
            {
                functions.push(k);
            }
        }
        let arg = TemplateArgument::Expression(pattern.clone());
        let ctx = self.ctx.clone();
        let templates = self.p.sema.packs_in_argument(&arg, &ctx);
        let mut lengths = templates
            .iter()
            .map(|(_, n)| *n)
            .chain(functions.iter().map(|k| self.packs[*k].1.len()));
        let Some(n) = lengths.next() else {
            return Err(LowerError::at(
                pattern.start,
                "a pack expansion that names no pack",
            ));
        };
        if lengths.any(|m| m != n) {
            return Err(LowerError::at(
                pattern.start,
                "a pack expansion of packs of different lengths",
            ));
        }
        Ok(Expansion {
            length: n,
            templates,
            functions,
        })
    }

    /// The pattern `pattern` lowered for element `k` of the packs it
    /// names.
    pub(crate) fn element_operand(
        &mut self,
        pattern: Tokens,
        k: usize,
        expansion: &Expansion,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let locals: Vec<Local> = expansion
            .functions
            .iter()
            .map(|f| self.packs[*f].1[k].clone())
            .collect();
        let saved = self.ctx.clone();
        self.ctx = element_context(&saved, &expansion.templates, k);
        self.scopes.push(Scope {
            locals,
            ..Scope::default()
        });
        let op = self.operand_in(pattern, out);
        self.scopes.pop();
        self.ctx = saved;
        op
    }
}

impl Body<'_, '_> {
    /// `sizeof...(p)`, after the `...`: how many elements pack `p` has.
    pub(crate) fn pack_size(&mut self, at: usize) -> Result<Operand> {
        let open = self.pos;
        if !self.at("(") || self.matching(open)? != open + 2 {
            return Err(self.error("expected `(` and a pack's name"));
        }
        self.pos = open + 3;
        let expansion = self.expansion(open + 1..open + 2)?;
        let size_t = self.builtin(Builtin::UnsignedLong);
        let vt = self.scalar_of(size_t, at)?;
        Ok(Operand::Value(
            constant(expansion.length as i128, vt, at)?,
            size_t,
        ))
    }

    /// Lowers a C++17 fold expression inside parentheses (`inner`), if the
    /// tokens form one; returns `Ok(None)` for ordinary parenthesized
    /// expressions.
    pub(crate) fn fold_expression(
        &mut self,
        inner: Tokens,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Option<Operand>> {
        let ctx = self.ctx.clone();
        let Some(mut fold) = self.p.sema.fold_in(inner, &ctx) else {
            return Ok(None);
        };
        // `fold_in` detects template packs to distinguish `(pattern op ... op init)`
        // from `(init op ... op pattern)`. When `init` names a function parameter
        // pack instead, swap it with `pattern`.
        if let Some(init) = fold.init.clone()
            && !fold.right
            && init.clone().any(|i| {
                let text = self.text(i);
                self.packs.iter().any(|(n, _)| &**n == text)
            })
        {
            fold.init = Some(fold.pattern);
            fold.pattern = init;
            fold.right = true;
        }
        let expansion = self.expansion(fold.pattern.clone())?;
        if expansion.length == 0 {
            if let Some(init) = fold.init {
                return Ok(Some(self.operand_in(init, out)?));
            }
            return match fold.op {
                FoldOperator::Binary(BinaryOperator::LogicalAnd) => {
                    let t = self.builtin(Builtin::Bool);
                    Ok(Some(Operand::Value(
                        Expression::new(K::Literal(Literal::Boolean(true)), Span::EMPTY),
                        t,
                    )))
                }
                FoldOperator::Binary(BinaryOperator::LogicalOr) => {
                    let t = self.builtin(Builtin::Bool);
                    Ok(Some(Operand::Value(
                        Expression::new(K::Literal(Literal::Boolean(false)), Span::EMPTY),
                        t,
                    )))
                }
                FoldOperator::Comma => {
                    let t = self.builtin(Builtin::Void);
                    Ok(Some(Operand::Value(
                        Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
                        t,
                    )))
                }
                _ => Err(LowerError::at(at, "empty pack in unary fold expression")),
            };
        }
        if fold.op == FoldOperator::Comma {
            let mut last = None;
            if !fold.right
                && let Some(init) = fold.init.clone()
            {
                last = Some(self.operand_in(init, out)?);
            }
            for k in 0..expansion.length {
                last = Some(self.element_operand(fold.pattern.clone(), k, &expansion, out)?);
            }
            if fold.right
                && let Some(init) = fold.init
            {
                last = Some(self.operand_in(init, out)?);
            }
            return Ok(last);
        }
        if let FoldOperator::Binary(
            bop @ (BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr),
        ) = fold.op
        {
            let mut acc = if !fold.right
                && let Some(init) = fold.init.clone()
            {
                self.operand_in(init, out)?
            } else {
                self.element_operand(fold.pattern.clone(), 0, &expansion, out)?
            };
            let start = if !fold.right && fold.init.is_some() {
                0
            } else {
                1
            };
            for k in start..expansion.length {
                let mark = self.temporaries.len();
                let mut rhs_out = vec![];
                let rhs =
                    self.element_operand(fold.pattern.clone(), k, &expansion, &mut rhs_out)?;
                acc = self.logical(bop, acc, rhs, rhs_out, mark, at, out)?;
            }
            if fold.right
                && let Some(init) = fold.init
            {
                let mark = self.temporaries.len();
                let mut rhs_out = vec![];
                let rhs = self.operand_in(init, &mut rhs_out)?;
                acc = self.logical(bop, acc, rhs, rhs_out, mark, at, out)?;
            }
            return Ok(Some(acc));
        }
        if !fold.right {
            let mut acc = if let Some(init) = fold.init.clone() {
                self.operand_in(init, out)?
            } else {
                self.element_operand(fold.pattern.clone(), 0, &expansion, out)?
            };
            let start = if fold.init.is_some() { 0 } else { 1 };
            for k in start..expansion.length {
                let rhs = self.element_operand(fold.pattern.clone(), k, &expansion, out)?;
                acc = self.apply_fold_op(fold.op, acc, rhs, at, out)?;
            }
            return Ok(Some(acc));
        }
        let mut items = Vec::with_capacity(expansion.length + usize::from(fold.init.is_some()));
        for k in 0..expansion.length {
            items.push(self.element_operand(fold.pattern.clone(), k, &expansion, out)?);
        }
        if let Some(init) = fold.init {
            items.push(self.operand_in(init, out)?);
        }
        let mut acc = items.pop().expect("non-empty fold");
        for lhs in items.into_iter().rev() {
            acc = self.apply_fold_op(fold.op, lhs, acc, at, out)?;
        }
        Ok(Some(acc))
    }

    /// Combines two operands with a fold expression's operator.
    fn apply_fold_op(
        &mut self,
        op: FoldOperator,
        left: Operand,
        right: Operand,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        match op {
            FoldOperator::Binary(bop) => {
                if self.is_class_operand(&left) || self.is_class_operand(&right) {
                    self.overloaded(bop.operator(), vec![left, right], at, out)
                } else {
                    self.arithmetic(bop, left, right, at, out)
                }
            }
            FoldOperator::Assign(aop) => {
                if self.is_class_operand(&left) {
                    return self.overloaded(aop.operator(), vec![left, right], at, out);
                }
                let Operand::Object(place, ty, Category::LValue) = left else {
                    return Err(LowerError::at(
                        at,
                        "assigning to a value that is not an lvalue",
                    ));
                };
                let value = match aop.binary() {
                    None => self.value_as(right, ty, at, out)?,
                    Some(binary) => {
                        let current = self.load(&place, ty, at)?;
                        let bare = self.p.sema.unqualified(ty);
                        let combined =
                            self.arithmetic(binary, Operand::Value(current, bare), right, at, out)?;
                        self.value_as(combined, ty, at, out)?
                    }
                };
                self.store(&place, ty, value, at, out)?;
                Ok(Operand::Object(place, ty, Category::LValue))
            }
            FoldOperator::Comma => Ok(right),
        }
    }
}

/// `ctx` with each of `packs` standing for its element `k`.
pub(crate) fn element_context(ctx: &Context, packs: &[(EntityId, usize)], k: usize) -> Context {
    let mut env = ctx.env.as_ref().map(|e| (**e).clone()).unwrap_or_default();
    for (q, _) in packs {
        if let Some(Arg::Pack(items)) = env.get(*q).cloned()
            && let Some(item) = items.get(k)
        {
            env.bindings.insert(*q, item.clone());
        }
    }
    Context::new(ctx.scope, Some(Rc::new(env)))
}
