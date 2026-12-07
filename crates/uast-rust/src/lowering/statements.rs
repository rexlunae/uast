//! Blocks, statements, and the expressions that are control flow: `if`,
//! `match`, loops, `return`, `break`, assignments.

use super::{Lowering, R, Target};
use crate::intrinsic::Intrinsic;
use crate::ir::*;
use uast_core::NodeId;
use uast_semantic::{BinaryOp, Expression, ExpressionKind as K, Place, Projection, Statement};

/// Kinds that are items, lowered before the statements of their block.
pub(crate) const ITEMS: &[&str] = &[
    "function_item",
    "struct_item",
    "enum_item",
    "union_item",
    "impl_item",
    "trait_item",
    "mod_item",
    "use_declaration",
    "const_item",
    "static_item",
    "type_item",
    "macro_definition",
    "extern_crate_declaration",
    "function_signature_item",
    "foreign_mod_item",
];

impl Lowering<'_> {
    /// The statements of block `n`, its value sent to `target`. With
    /// `scope`, they run in a scope of their own.
    pub fn block_into(&mut self, n: NodeId, target: Target, scope: bool) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        let statements = self.scoped(|l| {
            let children: Vec<NodeId> = t
                .children(n)
                .into_iter()
                .filter(|c| t.kind(*c) != "label")
                .collect();
            let mut out = vec![];
            let items: Vec<NodeId> = children
                .iter()
                .copied()
                .filter(|c| {
                    ITEMS.contains(&t.kind(*c))
                        || (t.kind(*c) == "attribute_item"
                            && children
                                .iter()
                                .skip_while(|x| *x != c)
                                .nth(1)
                                .is_some_and(|next| ITEMS.contains(&t.kind(*next))))
                })
                .collect();
            if !items.is_empty() {
                l.items_of(&items, None, &mut out)?;
            }
            let siblings = children.clone();
            let rest: Vec<NodeId> = children
                .into_iter()
                .filter(|c| !items.contains(c) && t.kind(*c) != "attribute_item")
                .collect();
            let tail = rest.last().copied().filter(|&last| l.is_tail(last));
            for &c in &rest {
                if Some(c) == tail {
                    break;
                }
                let predicates = l.cfg_before(&siblings, c);
                if l.configured_out(&predicates) {
                    continue;
                }
                if predicates.is_empty() {
                    l.statement(c, &mut out)?;
                    continue;
                }
                let mut inner = vec![];
                l.statement(c, &mut inner)?;
                out.extend(l.configured(&predicates, inner, t.span(c)));
            }
            match tail {
                Some(tail) => {
                    let predicates = l.cfg_before(&siblings, tail);
                    let tail = if t.kind(tail) == "expression_statement" {
                        t.children(tail)[0]
                    } else {
                        tail
                    };
                    if l.configured_out(&predicates) {
                        if let Target::Assign(name) = &target {
                            out.push(assign(name, none(span), span));
                        }
                    } else if predicates.is_empty() {
                        l.expr_into(tail, target, &mut out)?;
                    } else {
                        // A tail configured out leaves the block's value
                        // `()`, and runs nothing.
                        if let Target::Assign(name) = &target {
                            out.push(assign(name, none(span), span));
                        }
                        let mut inner = vec![];
                        l.expr_into(tail, target, &mut inner)?;
                        out.extend(l.configured(&predicates, inner, t.span(tail)));
                    }
                }
                None => {
                    if let Target::Assign(name) = &target {
                        out.push(assign(name, none(span), span));
                    }
                }
            }
            Ok(out)
        })?;
        Ok(if scope && !statements.is_empty() {
            vec![scoped(statements, span)]
        } else {
            statements
        })
    }

    /// Whether `n`, last in a block, is its value: an expression without
    /// a semicolon after it.
    fn is_tail(&self, n: NodeId) -> bool {
        let t = self.t;
        match t.kind(n) {
            "expression_statement" => !t.text(n).trim_end().ends_with(';'),
            "let_declaration" | "empty_statement" => false,
            k => !ITEMS.contains(&k),
        }
    }

    /// Lowers the statement `n` into `out`.
    pub fn statement(&mut self, n: NodeId, out: &mut Vec<Statement>) -> R<()> {
        let t = self.t;
        let span = t.span(n);
        match t.kind(n) {
            "empty_statement" => {}
            "expression_statement" => {
                for c in t.children(n) {
                    self.expr_into(c, Target::Discard, out)?;
                }
            }
            "let_declaration" => {
                let pattern = t.required(n, "pattern")?;
                let hint = t.field(n, "type").map(|ty| t.text(ty).to_string());
                let Some(value) = t.field(n, "value") else {
                    for name in self.pattern_names(pattern)? {
                        out.push(let_(&name, none(span), span));
                        self.bind_local(&name);
                    }
                    return Ok(());
                };
                let (pre, value) = self.isolated(|l| l.expr_hinted(value, hint.as_deref()))?;
                out.extend(pre);
                let alternative = t.field(n, "alternative");
                match (self.simple_binding(pattern), alternative) {
                    (Some(simple), None) => {
                        out.push(let_(&simple, value, span));
                        self.bind_local(&simple);
                    }
                    (_, alternative) => {
                        let temp = self.fresh("let");
                        out.push(let_(&temp, value, span));
                        if let Some(alternative) = alternative {
                            let test = self.test(pattern, &name(&temp, span))?;
                            let otherwise = self.block_into(alternative, Target::Discard, true)?;
                            out.push(if_(not(test, span), otherwise, vec![]));
                        }
                        self.bind_pattern(pattern, name(&temp, span), out, false)?;
                    }
                }
            }
            "macro_invocation" => self.expr_into(n, Target::Discard, out)?,
            _ => self.expr_into(n, Target::Discard, out)?,
        }
        Ok(())
    }

    /// Lowers `n` into statements that send its value to `target`.
    pub fn expr_into(&mut self, n: NodeId, target: Target, out: &mut Vec<Statement>) -> R<()> {
        let t = self.t;
        let span = t.span(n);
        match t.kind(n) {
            "parenthesized_expression" => {
                let inner = t.children(n)[0];
                return self.expr_into(inner, target, out);
            }
            "block" if t.children(n).iter().any(|c| t.kind(*c) == "label") => {
                // A labeled block: a loop that runs once, which `break 'a v`
                // leaves.
                let label = self.label_of(n);
                let result = self.loop_target(&target, out, span);
                self.s.loops.push((label.clone(), result.clone()));
                let body = self.block_into(n, result_target(&result), false);
                self.s.loops.pop();
                let mut body = body?;
                body.push(Statement::Break {
                    label: label.clone(),
                });
                out.push(Statement::While {
                    condition: bool_(true, span),
                    body,
                    label,
                });
                self.deliver(result, target, out, span);
            }
            "block" => out.extend(self.block_into(n, target, true)?),
            "unsafe_block" | "const_block" => {
                let block = t
                    .children(n)
                    .into_iter()
                    .find(|c| t.kind(*c) == "block")
                    .ok_or_else(|| self.error(n, "a block without its body"))?;
                return self.expr_into(block, target, out);
            }
            "if_expression" => self.if_into(n, target, out)?,
            "match_expression" => self.match_into(n, target, out)?,
            "loop_expression" => {
                let label = self.label_of(n);
                let result = self.loop_target(&target, out, span);
                self.s.loops.push((label.clone(), result.clone()));
                let body = self.block_into(t.required(n, "body")?, Target::Discard, false);
                self.s.loops.pop();
                out.push(Statement::While {
                    condition: bool_(true, span),
                    body: body?,
                    label,
                });
                self.deliver(result, target, out, span);
            }
            "while_expression" => {
                let label = self.label_of(n);
                let condition = t.required(n, "condition")?;
                self.s.loops.push((label.clone(), None));
                let body = t.required(n, "body")?;
                let lowered = self.condition_into(
                    condition,
                    &mut |l: &mut Lowering<'_>| l.block_into(body, Target::Discard, false),
                    Some(vec![Statement::Break { label: None }]),
                );
                self.s.loops.pop();
                out.push(Statement::While {
                    condition: bool_(true, span),
                    body: lowered?,
                    label,
                });
                self.unit_into(target, out, span);
            }
            "for_expression" => {
                let label = self.label_of(n);
                let pattern = t.required(n, "pattern")?;
                let (pre, iterable) = self.isolated(|l| {
                    let v = t.required(n, "value")?;
                    l.expr(v)
                })?;
                out.extend(pre);
                let iterator = self.fresh("iter");
                out.push(let_(
                    &iterator,
                    call(Intrinsic::IntoIter, vec![iterable], span),
                    span,
                ));
                self.s.loops.push((label.clone(), None));
                let body = self.scoped(|l| {
                    let next = l.fresh("next");
                    let mut body = vec![
                        let_(
                            &next,
                            invoke(field(name(&iterator, span), "next", span), vec![], span),
                            span,
                        ),
                        if_(
                            call(Intrinsic::IsNone, vec![name(&next, span)], span),
                            vec![Statement::Break { label: None }],
                            vec![],
                        ),
                    ];
                    let element = field(name(&next, span), "0", span);
                    l.bind_pattern(pattern, element, &mut body, false)?;
                    body.extend(l.block_into(t.required(n, "body")?, Target::Discard, true)?);
                    Ok(body)
                });
                self.s.loops.pop();
                out.push(Statement::While {
                    condition: bool_(true, span),
                    body: body?,
                    label,
                });
                self.unit_into(target, out, span);
            }
            "return_expression" => match t.children(n).first() {
                Some(&value) => self.expr_into(value, Target::Return, out)?,
                None => out.push(Statement::Return { value: none(span) }),
            },
            "break_expression" => {
                let label = self.label_of(n);
                let value = t.children(n).into_iter().find(|c| t.kind(*c) != "label");
                if let Some(value) = value {
                    let frame = match &label {
                        Some(l) => self
                            .s
                            .loops
                            .iter()
                            .rev()
                            .find(|(x, _)| x.as_ref() == Some(l)),
                        None => self.s.loops.last(),
                    };
                    match frame.and_then(|(_, r)| r.clone()) {
                        Some(result) => self.expr_into(value, Target::Assign(result), out)?,
                        None => self.expr_into(value, Target::Discard, out)?,
                    }
                }
                out.push(Statement::Break { label });
            }
            "continue_expression" => {
                let label = self.label_of(n);
                out.push(Statement::Continue { label });
            }
            "assignment_expression" => {
                let left = t.required(n, "left")?;
                let right = t.required(n, "right")?;
                let (pre, value) = self.isolated(|l| l.expr(right))?;
                out.extend(pre);
                self.assign_to(left, value, out)?;
                self.unit_into(target, out, span);
            }
            "compound_assignment_expr" => {
                let left = t.required(n, "left")?;
                let right = t.required(n, "right")?;
                let operator = t
                    .text(t.required(n, "operator")?)
                    .trim_end_matches('=')
                    .to_string();
                let (pre, value) = self.isolated(|l| {
                    let current = l.expr(left)?;
                    let right = l.expr(right)?;
                    Ok(if operator == "+" {
                        call(Intrinsic::AddAssign, vec![current, right], span)
                    } else {
                        l.operator(&operator, current, right, span, n)?
                    })
                })?;
                out.extend(pre);
                self.assign_to(left, value, out)?;
                self.unit_into(target, out, span);
            }
            _ => {
                // What a function gives is wanted as its return type.
                let hint = match &target {
                    Target::Return => self.s.returns.last().cloned().flatten(),
                    Target::Assign(name) => self.s.wanted.get(name).cloned(),
                    Target::Discard => None,
                };
                let (pre, value) = self.isolated(|l| l.expr_hinted(n, hint.as_deref()))?;
                out.extend(pre);
                match target {
                    Target::Discard => {
                        if !matches!(value.kind, K::Name(_) | K::Literal(_)) {
                            out.push(evaluate(value));
                        }
                    }
                    Target::Assign(name) => out.push(assign(&name, value, span)),
                    Target::Return => out.push(Statement::Return { value }),
                }
            }
        }
        Ok(())
    }

    fn unit_into(&self, target: Target, out: &mut Vec<Statement>, span: uast_core::Span) {
        match target {
            Target::Discard => {}
            Target::Assign(name) => out.push(assign(&name, none(span), span)),
            Target::Return => out.push(Statement::Return { value: none(span) }),
        }
    }

    /// The name a loop's `break` value goes to, bound in `out`, when the
    /// loop's value is used.
    fn loop_target(
        &mut self,
        target: &Target,
        out: &mut Vec<Statement>,
        span: uast_core::Span,
    ) -> Option<String> {
        match target {
            Target::Discard => None,
            Target::Assign(name) => Some(name.clone()),
            Target::Return => {
                let temp = self.fresh("loop");
                out.push(let_(&temp, none(span), span));
                Some(temp)
            }
        }
    }

    fn deliver(
        &self,
        result: Option<String>,
        target: Target,
        out: &mut Vec<Statement>,
        span: uast_core::Span,
    ) {
        if let (Some(result), Target::Return) = (result, target) {
            out.push(Statement::Return {
                value: name(&result, span),
            });
        }
    }

    pub fn label_of(&self, n: NodeId) -> Option<String> {
        let t = self.t;
        t.children(n)
            .into_iter()
            .find(|c| t.kind(*c) == "label")
            .map(|l| t.text(l).trim_start_matches('\'').to_string())
    }

    fn if_into(&mut self, n: NodeId, target: Target, out: &mut Vec<Statement>) -> R<()> {
        let t = self.t;
        let condition = t.required(n, "condition")?;
        let consequence = t.required(n, "consequence")?;
        let otherwise = match t.field(n, "alternative") {
            Some(alternative) => {
                // `else_clause`: `else` and a block or another `if`.
                let inner = t.children(alternative)[0];
                let mut body = vec![];
                self.expr_into(inner, target.clone(), &mut body)?;
                Some(body)
            }
            None => {
                let mut body = vec![];
                self.unit_into(target.clone(), &mut body, t.span(n));
                if body.is_empty() { None } else { Some(body) }
            }
        };
        let statements = self.condition_into(
            condition,
            &mut |l: &mut Lowering<'_>| l.block_into(consequence, target.clone(), false),
            otherwise,
        )?;
        out.extend(statements);
        Ok(())
    }

    /// Statements that run `then` when `condition` (an expression, a
    /// `let` or a chain of them joined by `&&`) holds, with the names its
    /// patterns bind, and `otherwise` when not.
    pub fn condition_into(
        &mut self,
        condition: NodeId,
        then: &mut dyn FnMut(&mut Lowering<'_>) -> R<Vec<Statement>>,
        otherwise: Option<Vec<Statement>>,
    ) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(condition);
        let mut parts = vec![];
        self.chain_parts(condition, &mut parts);
        let simple = !parts.iter().any(|p| t.kind(*p) == "let_condition");
        if simple {
            let (mut out, test) = self.isolated(|l| l.expr(condition))?;
            let body = self.scoped(|l| then(l))?;
            out.push(if_(test, body, otherwise.unwrap_or_default()));
            return Ok(out);
        }
        let ok = otherwise.as_ref().map(|_| self.fresh("ok"));
        let mut out = vec![];
        if let Some(ok) = &ok {
            out.push(let_(ok, bool_(false, span), span));
        }
        let chained = self.scoped(|l| l.chain(&parts, ok.as_deref(), then))?;
        out.extend(chained);
        if let (Some(ok), Some(otherwise)) = (ok, otherwise) {
            out.push(if_(not(name(&ok, span), span), otherwise, vec![]));
        }
        Ok(out)
    }

    fn chain_parts(&self, n: NodeId, parts: &mut Vec<NodeId>) {
        let t = self.t;
        match t.kind(n) {
            "let_chain" => {
                for c in t.children(n) {
                    self.chain_parts(c, parts);
                }
            }
            "binary_expression"
                if t.field(n, "operator").is_some_and(|o| t.text(o) == "&&") && self.has_let(n) =>
            {
                for side in ["left", "right"] {
                    if let Some(c) = t.field(n, side) {
                        self.chain_parts(c, parts);
                    }
                }
            }
            "parenthesized_expression" if self.has_let(n) => {
                for c in t.children(n) {
                    self.chain_parts(c, parts);
                }
            }
            _ => parts.push(n),
        }
    }

    fn has_let(&self, n: NodeId) -> bool {
        let t = self.t;
        t.kind(n) == "let_condition" || t.children(n).into_iter().any(|c| self.has_let(c))
    }

    fn chain(
        &mut self,
        parts: &[NodeId],
        ok: Option<&str>,
        then: &mut dyn FnMut(&mut Lowering<'_>) -> R<Vec<Statement>>,
    ) -> R<Vec<Statement>> {
        let t = self.t;
        let Some((&part, rest)) = parts.split_first() else {
            let mut body = vec![];
            if let Some(ok) = ok {
                body.push(assign(
                    ok,
                    bool_(true, uast_core::Span::EMPTY),
                    uast_core::Span::EMPTY,
                ));
            }
            body.extend(then(self)?);
            return Ok(body);
        };
        let span = t.span(part);
        let mut out = vec![];
        if t.kind(part) == "let_condition" {
            let pattern = t.required(part, "pattern")?;
            let value = t.required(part, "value")?;
            let (pre, value) = self.isolated(|l| l.expr(value))?;
            out.extend(pre);
            let temp = self.fresh("let");
            out.push(let_(&temp, value, span));
            let test = self.test(pattern, &name(&temp, span))?;
            let inner = self.scoped(|l| {
                let mut inner = vec![];
                l.bind_pattern(pattern, name(&temp, span), &mut inner, false)?;
                inner.extend(l.chain(rest, ok, then)?);
                Ok(inner)
            })?;
            out.push(if_(test, inner, vec![]));
        } else {
            let (pre, test) = self.isolated(|l| l.expr(part))?;
            out.extend(pre);
            let inner = self.chain(rest, ok, then)?;
            out.push(if_(test, inner, vec![]));
        }
        Ok(out)
    }

    fn match_into(&mut self, n: NodeId, target: Target, out: &mut Vec<Statement>) -> R<()> {
        let t = self.t;
        let span = t.span(n);
        let value = t.required(n, "value")?;
        let (pre, value) = self.isolated(|l| l.expr(value))?;
        out.extend(pre);
        let scrutinee = self.fresh("match");
        out.push(let_(&scrutinee, value, span));
        let done = self.fresh("done");
        out.push(let_(&done, bool_(false, span), span));
        let body = t.required(n, "body")?;
        let mut arms = vec![];
        for arm in t.children(body) {
            if t.kind(arm) != "match_arm" {
                continue;
            }
            let pattern_node = t.required(arm, "pattern")?;
            // `match_pattern`: a pattern and, after `if`, its guard.
            let guard = t.field(pattern_node, "condition");
            // `_` is no named node, so every child is looked at.
            let pattern = t
                .all_children(pattern_node)
                .into_iter()
                .find(|c| Some(*c) != guard && t.kind(*c) != "if")
                .ok_or_else(|| self.error(arm, "a match arm without a pattern"))?;
            let value = t.required(arm, "value")?;
            let test = self.test(pattern, &name(&scrutinee, span))?;
            let statements = self.scoped(|l| {
                let mut inner = vec![];
                l.bind_pattern(pattern, name(&scrutinee, span), &mut inner, false)?;
                let mut taken = vec![assign(&done, bool_(true, span), span)];
                let mut result = vec![];
                l.expr_into(value, target.clone(), &mut result)?;
                taken.extend(result);
                match guard {
                    Some(guard) => {
                        let guarded = l.condition_into(guard, &mut |_| Ok(taken.clone()), None)?;
                        inner.extend(guarded);
                    }
                    None => inner.extend(taken),
                }
                Ok(inner)
            })?;
            let condition = binary(BinaryOp::And, not(name(&done, span), span), test, span);
            arms.push(if_(condition, statements, vec![]));
        }
        out.extend(arms);
        out.push(if_(
            not(name(&done, span), span),
            vec![evaluate(call(
                Intrinsic::Panic,
                vec![
                    string(
                        &format!("no match arm took the value, at {}", self.place(n)),
                        span,
                    ),
                    string(&self.place(n), span),
                ],
                span,
            ))],
            vec![],
        ));
        Ok(())
    }

    /// Statements that store `value` where the place `left` names.
    fn assign_to(&mut self, left: NodeId, value: Expression, out: &mut Vec<Statement>) -> R<()> {
        let t = self.t;
        let span = t.span(left);
        match t.kind(left) {
            "identifier" => {
                let written = crate::lowering::names::raw(t.text(left));
                // What the name stands for here: a static in a function
                // is the module's, under a name of its own.
                let target = match self.path(std::slice::from_ref(&written), span).kind {
                    K::Name(target) => target,
                    _ => written,
                };
                out.push(assign(&target, value, span));
            }
            "self" => out.push(assign("self", value, span)),
            "_" => out.push(evaluate(value)),
            "parenthesized_expression" => {
                let inner = t.children(left)[0];
                self.assign_to(inner, value, out)?;
            }
            "field_expression" => {
                let (pre, object) = self.isolated(|l| l.expr(t.required(left, "value")?))?;
                out.extend(pre);
                let member = t.text(t.required(left, "field")?).to_string();
                match object.kind {
                    K::Name(root) => out.push(Statement::Set {
                        place: Place {
                            root,
                            path: vec![Projection::Field(member)],
                        },
                        value,
                        span,
                    }),
                    _ => out.push(evaluate(call(
                        Intrinsic::SetField,
                        vec![object, string(&member, span), value],
                        span,
                    ))),
                }
            }
            "index_expression" => {
                let children = t.children(left);
                let (pre, (container, index)) =
                    self.isolated(|l| Ok((l.expr(children[0])?, l.expr(children[1])?)))?;
                out.extend(pre);
                out.push(evaluate(call(
                    Intrinsic::SetIndex,
                    vec![container, index, value],
                    span,
                )));
            }
            "unary_expression" if t.text(left).starts_with('*') => {
                let inner = t.children(left)[0];
                let (pre, reference) = self.isolated(|l| l.expr(inner))?;
                out.extend(pre);
                out.push(evaluate(call(
                    Intrinsic::DerefSet,
                    vec![reference, value],
                    span,
                )));
            }
            "tuple_expression" => {
                let temp = self.fresh("tuple");
                out.push(let_(&temp, value, span));
                for (i, element) in t.children(left).into_iter().enumerate() {
                    let part = index(name(&temp, span), int(i as i128, span), span);
                    self.assign_to(element, part, out)?;
                }
            }
            _ => return self.unsupported(left, "the assignment to"),
        }
        Ok(())
    }
}

fn result_target(result: &Option<String>) -> Target {
    match result {
        Some(name) => Target::Assign(name.clone()),
        None => Target::Discard,
    }
}

impl Lowering<'_> {
    /// The `#[cfg(...)]` predicates of the attributes right before `n`.
    /// Whether `predicates` are known not to hold: the crate's settings are
    /// known, and one of them fails.
    /// Whether `predicate` holds: settled here when the crate's `cfg`
    /// settings are known (a dependency's features are its own), else
    /// as the program runs.
    pub(crate) fn cfg_value(&self, predicate: &str, span: uast_core::Span) -> Expression {
        match &self.s.cfg {
            Some(cfg) => bool_(crate::library::cfg_holds(predicate, cfg), span),
            None => call(Intrinsic::Cfg, vec![string(predicate, span)], span),
        }
    }

    pub(crate) fn configured_out(&self, predicates: &[String]) -> bool {
        match &self.s.cfg {
            Some(cfg) => predicates
                .iter()
                .any(|p| !crate::library::cfg_holds(p, cfg)),
            None => false,
        }
    }

    /// The `cfg` predicates of the attributes written inside `n`, at its
    /// start (`#[cfg(feature = "kv")] key_values: ...`).
    pub(crate) fn cfg_within(&self, n: NodeId) -> Vec<String> {
        let children = self.t.children(n);
        let first = children
            .iter()
            .position(|c| self.t.kind(*c) != "attribute_item")
            .unwrap_or(children.len());
        match children.get(first) {
            Some(after) => self.cfg_before(&children, *after),
            None => self.cfg_before(&[children.clone(), vec![n]].concat(), n),
        }
    }

    fn cfg_before(&self, siblings: &[NodeId], n: NodeId) -> Vec<String> {
        let t = self.t;
        let Some(at) = siblings.iter().position(|c| *c == n) else {
            return vec![];
        };
        let mut out = vec![];
        for &c in siblings[..at].iter().rev() {
            if t.kind(c) != "attribute_item" {
                break;
            }
            let text = t.text(c);
            if let Some(inner) = text
                .strip_prefix("#[cfg(")
                .and_then(|r| r.strip_suffix(")]"))
            {
                out.push(inner.trim().to_string());
            }
        }
        out
    }

    /// `statements` run only where the `cfg` predicates hold. What they bind
    /// stays bound after them, and a name they would bind keeps its value
    /// where they do not run.
    fn configured(
        &mut self,
        predicates: &[String],
        statements: Vec<Statement>,
        span: uast_core::Span,
    ) -> Vec<Statement> {
        let mut condition: Option<Expression> = None;
        for p in predicates {
            let holds = self.cfg_value(p, span);
            condition = Some(match condition {
                Some(c) => and(c, holds, span),
                None => holds,
            });
        }
        let condition = condition.unwrap_or_else(|| bool_(true, span));
        let mut out = vec![];
        let mut others = vec![];
        for statement in statements {
            match statement {
                Statement::Let {
                    name,
                    value_type,
                    value,
                    span,
                } => {
                    // Flush what came before, in order.
                    if !others.is_empty() {
                        out.push(if_(condition.clone(), std::mem::take(&mut others), vec![]));
                    }
                    let marker = self.scope_marker(span);
                    let previous =
                        call(Intrinsic::Previous, vec![string(&name, span), marker], span);
                    let value = e(
                        K::Conditional {
                            condition: Box::new(condition.clone()),
                            then_value: Box::new(value),
                            else_value: Box::new(previous),
                        },
                        span,
                    );
                    out.push(Statement::Let {
                        name,
                        value_type,
                        value,
                        span,
                    });
                }
                other => others.push(other),
            }
        }
        if !others.is_empty() {
            out.push(if_(condition, others, vec![]));
        }
        out
    }
}
