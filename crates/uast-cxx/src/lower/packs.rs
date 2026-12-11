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
use crate::syntax::{
    AssignOperator, BinaryOperator, Operator, Parameter, TemplateArgument, Tokens, TypeName,
};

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
        let mut steps: Vec<Option<usize>> =
            Vec::with_capacity(expansion.length + usize::from(fold.init.is_some()));
        if !fold.right && fold.init.is_some() {
            steps.push(None);
        }
        for k in 0..expansion.length {
            steps.push(Some(k));
        }
        if fold.right && fold.init.is_some() {
            steps.push(None);
        }
        match fold.op {
            FoldOperator::Comma => {
                if !fold.right {
                    let mut acc =
                        self.eval_fold_step(steps[0], &fold.pattern, &fold.init, &expansion, out)?;
                    for &step in &steps[1..] {
                        let mark = out.len();
                        let rhs =
                            self.eval_fold_step(step, &fold.pattern, &fold.init, &expansion, out)?;
                        acc = self.combine_comma(acc, rhs, mark, at, out)?;
                    }
                    Ok(Some(acc))
                } else {
                    self.fold_right_comma(&steps, 0, &fold.pattern, &fold.init, &expansion, at, out)
                        .map(Some)
                }
            }
            FoldOperator::Binary(bop) if bop.is_logical() => {
                if !fold.right {
                    let mut acc =
                        self.eval_fold_step(steps[0], &fold.pattern, &fold.init, &expansion, out)?;
                    for &step in &steps[1..] {
                        let mut right_out = vec![];
                        let mark = self.temporaries.len();
                        let rhs = self.eval_fold_step(
                            step,
                            &fold.pattern,
                            &fold.init,
                            &expansion,
                            &mut right_out,
                        )?;
                        acc = self.combine_logical(bop, acc, rhs, right_out, mark, at, out)?;
                    }
                    Ok(Some(acc))
                } else {
                    self.fold_right_logical(
                        bop,
                        &steps,
                        0,
                        &fold.pattern,
                        &fold.init,
                        &expansion,
                        at,
                        out,
                    )
                    .map(Some)
                }
            }
            FoldOperator::Binary(bop) => {
                if !fold.right {
                    let mut acc =
                        self.eval_fold_step(steps[0], &fold.pattern, &fold.init, &expansion, out)?;
                    for &step in &steps[1..] {
                        let mark = out.len();
                        let rhs =
                            self.eval_fold_step(step, &fold.pattern, &fold.init, &expansion, out)?;
                        acc = self.combine_binary(bop, acc, rhs, mark, at, out)?;
                    }
                    Ok(Some(acc))
                } else {
                    self.fold_right_binary(
                        bop,
                        &steps,
                        0,
                        &fold.pattern,
                        &fold.init,
                        &expansion,
                        at,
                        out,
                    )
                    .map(Some)
                }
            }
            FoldOperator::Assign(aop) => {
                if fold.right {
                    // C++17 sequences each assignment's RHS before its LHS.
                    let last = *steps.last().expect("non-empty fold");
                    let mut acc =
                        self.eval_fold_step(last, &fold.pattern, &fold.init, &expansion, out)?;
                    for &step in steps[..steps.len() - 1].iter().rev() {
                        let mark = out.len();
                        let lhs =
                            self.eval_fold_step(step, &fold.pattern, &fold.init, &expansion, out)?;
                        acc = self.combine_assign(aop, lhs, acc, mark, at, out)?;
                    }
                    Ok(Some(acc))
                } else {
                    self.fold_left_assign(
                        aop,
                        &steps,
                        steps.len() - 1,
                        &fold.pattern,
                        &fold.init,
                        &expansion,
                        at,
                        out,
                    )
                    .map(Some)
                }
            }
        }
    }

    fn eval_fold_step(
        &mut self,
        step: Option<usize>,
        pattern: &Tokens,
        init: &Option<Tokens>,
        expansion: &Expansion,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        match step {
            Some(k) => self.element_operand(pattern.clone(), k, expansion, out),
            None => self.operand_in(init.clone().expect("fold init"), out),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fold_right_comma(
        &mut self,
        steps: &[Option<usize>],
        idx: usize,
        pattern: &Tokens,
        init: &Option<Tokens>,
        expansion: &Expansion,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let left = self.eval_fold_step(steps[idx], pattern, init, expansion, out)?;
        if idx + 1 == steps.len() {
            return Ok(left);
        }
        let mark = out.len();
        let right = self.fold_right_comma(steps, idx + 1, pattern, init, expansion, at, out)?;
        self.combine_comma(left, right, mark, at, out)
    }

    fn combine_comma(
        &mut self,
        mut left: Operand,
        right: Operand,
        mark: usize,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        if self.is_user_defined_operand(&left) || self.is_user_defined_operand(&right) {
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
                    read = Some(value);
                    left = self.freeze(left, out, mark)?;
                } else {
                    left = self.freeze(left, out, mark)?;
                }
            }
            let values: Vec<Option<Operand>> = if read.is_some() {
                vec![read, None]
            } else {
                vec![]
            };
            if let Some(r) =
                self.try_overloaded(Operator::Comma, vec![left, right.clone()], &values, at, out)?
            {
                return Ok(r);
            }
        }
        Ok(right)
    }

    #[allow(clippy::too_many_arguments)]
    fn fold_right_logical(
        &mut self,
        bop: BinaryOperator,
        steps: &[Option<usize>],
        idx: usize,
        pattern: &Tokens,
        init: &Option<Tokens>,
        expansion: &Expansion,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let left = self.eval_fold_step(steps[idx], pattern, init, expansion, out)?;
        if idx + 1 == steps.len() {
            return Ok(left);
        }
        let mut right_out = vec![];
        let mark = self.temporaries.len();
        let right = self.fold_right_logical(
            bop,
            steps,
            idx + 1,
            pattern,
            init,
            expansion,
            at,
            &mut right_out,
        )?;
        self.combine_logical(bop, left, right, right_out, mark, at, out)
    }

    #[allow(clippy::too_many_arguments)]
    fn fold_right_binary(
        &mut self,
        bop: BinaryOperator,
        steps: &[Option<usize>],
        idx: usize,
        pattern: &Tokens,
        init: &Option<Tokens>,
        expansion: &Expansion,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let left = self.eval_fold_step(steps[idx], pattern, init, expansion, out)?;
        if idx + 1 == steps.len() {
            return Ok(left);
        }
        let mark = out.len();
        let right =
            self.fold_right_binary(bop, steps, idx + 1, pattern, init, expansion, at, out)?;
        self.combine_binary(bop, left, right, mark, at, out)
    }

    #[allow(clippy::too_many_arguments)]
    fn fold_left_assign(
        &mut self,
        aop: AssignOperator,
        steps: &[Option<usize>],
        idx: usize,
        pattern: &Tokens,
        init: &Option<Tokens>,
        expansion: &Expansion,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        if idx == 0 {
            return self.eval_fold_step(steps[0], pattern, init, expansion, out);
        }
        let rhs = self.eval_fold_step(steps[idx], pattern, init, expansion, out)?;
        let mark = out.len();
        let lhs = self.fold_left_assign(aop, steps, idx - 1, pattern, init, expansion, at, out)?;
        self.combine_assign(aop, lhs, rhs, mark, at, out)
    }

    /// Combines `left aop right` where `right` was evaluated before `left`
    /// (with `left`'s statements added past `out` length `mark`).
    fn combine_assign(
        &mut self,
        aop: AssignOperator,
        left: Operand,
        mut right: Operand,
        mark: usize,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let mut read = None;
        if out.len() > mark {
            let scalar = match &right {
                Operand::Object(_, t, _) => {
                    let bare = self.bare(*t);
                    self.p.scalar(bare).is_some()
                }
                _ => false,
            };
            if scalar {
                let (v, vt) = self.value(right.clone(), at)?;
                let value = self.freeze(Operand::Value(v, vt), out, mark)?;
                if self.is_class_operand(&left) {
                    read = Some(value);
                    right = self.freeze(right, out, mark)?;
                } else {
                    right = value;
                }
            } else {
                right = self.freeze(right, out, mark)?;
            }
        }
        if self.is_class_operand(&left) {
            if let Some(read) = read {
                return self.overloaded_with(
                    aop.operator(),
                    vec![left, right],
                    &[None, Some(read)],
                    at,
                    out,
                );
            }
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
