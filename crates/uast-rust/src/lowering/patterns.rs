//! Patterns: whether a value matches one, and the names it binds.

use super::{Lowering, R};
use crate::intrinsic::Intrinsic;
use crate::ir::*;
use crate::lowering::names::raw;
use uast_core::NodeId;
use uast_semantic::{BinaryOp, Expression, Statement};

impl Lowering<'_> {
    /// The name a pattern that always matches binds the whole value to
    /// (`x`, `mut x`, `ref x`), or `None` for any other pattern.
    pub fn simple_binding(&self, p: NodeId) -> Option<String> {
        let t = self.t;
        match t.kind(p) {
            "identifier" if !is_path_like(t.text(p)) => Some(raw(t.text(p))),
            "self" => Some("self".into()),
            "mut_pattern" | "ref_pattern" => {
                let inner = t
                    .parts(p)
                    .into_iter()
                    .find(|c| t.kind(*c) != "mutable_specifier")?;
                self.simple_binding(inner)
            }
            "reference_pattern" => {
                let inner = t
                    .parts(p)
                    .into_iter()
                    .find(|c| t.kind(*c) != "mutable_specifier")?;
                self.simple_binding(inner)
            }
            _ => None,
        }
    }

    /// The names pattern `p` binds.
    pub fn pattern_names(&self, p: NodeId) -> R<Vec<String>> {
        let mut out = vec![];
        self.collect_names(p, &mut out);
        Ok(out)
    }

    fn collect_names(&self, p: NodeId, out: &mut Vec<String>) {
        let t = self.t;
        match t.kind(p) {
            "identifier" => {
                if !is_path_like(t.text(p)) && !out.contains(&raw(t.text(p))) {
                    out.push(raw(t.text(p)));
                }
            }
            "shorthand_field_identifier" => {
                if !out.contains(&raw(t.text(p))) {
                    out.push(raw(t.text(p)));
                }
            }
            "or_pattern" => {
                if let Some(first) = t.parts(p).first() {
                    self.collect_names(*first, out);
                }
            }
            "scoped_identifier" | "field_identifier" | "type_identifier" => {}
            "tuple_struct_pattern" | "struct_pattern" => {
                let ty = t.field(p, "type");
                for c in t.parts(p) {
                    if Some(c) != ty {
                        self.collect_names(c, out);
                    }
                }
            }
            "field_pattern" => match t.field(p, "pattern") {
                Some(inner) => self.collect_names(inner, out),
                None => {
                    if let Some(name) = t.field(p, "name") {
                        self.collect_names(name, out);
                    }
                }
            },
            "captured_pattern" => {
                for c in t.parts(p) {
                    self.collect_names(c, out);
                }
            }
            "range_pattern" | "negative_literal" | "integer_literal" | "string_literal"
            | "char_literal" | "boolean_literal" | "float_literal" => {}
            _ => {
                for c in t.parts(p) {
                    self.collect_names(c, out);
                }
            }
        }
    }

    /// Whether `value` (an expression without effects) matches `p`.
    pub fn test(&mut self, p: NodeId, value: &Expression) -> R<Expression> {
        let t = self.t;
        let span = t.span(p);
        Ok(match t.kind(p) {
            "_" | "remaining_field_pattern" => bool_(true, span),
            "identifier" if is_path_like(t.text(p)) => {
                let path = self.path(&[raw(t.text(p))], span);
                call(Intrinsic::PatternEqual, vec![value.clone(), path], span)
            }
            "identifier" | "self" => bool_(true, span),
            "mut_pattern" | "ref_pattern" | "reference_pattern" => {
                let inner = t
                    .parts(p)
                    .into_iter()
                    .find(|c| t.kind(*c) != "mutable_specifier")
                    .ok_or_else(|| self.error(p, "an empty pattern"))?;
                self.test(inner, value)?
            }
            "captured_pattern" => {
                let parts = t.parts(p);
                match parts.as_slice() {
                    [_, inner] => self.test(*inner, value)?,
                    _ => return self.unsupported(p, "the pattern"),
                }
            }
            "scoped_identifier" => {
                let segments = self.segments(p)?;
                let path = self.path(&segments, span);
                call(Intrinsic::PatternEqual, vec![value.clone(), path], span)
            }
            "integer_literal" | "string_literal" | "char_literal" | "boolean_literal"
            | "float_literal" | "raw_string_literal" | "negative_literal" => {
                let literal = self.literal_pattern(p)?;
                call(Intrinsic::PatternEqual, vec![value.clone(), literal], span)
            }
            "range_pattern" => {
                let left = t.field(p, "left");
                let right = t.field(p, "right");
                let inclusive = t.text(p).contains("..=") || t.text(p).contains("...");
                let mut test = bool_(true, span);
                if let Some(left) = left {
                    let low = self.literal_pattern(left)?;
                    test = call(
                        Intrinsic::Compare,
                        vec![string(">=", span), value.clone(), low],
                        span,
                    );
                }
                if let Some(right) = right {
                    let high = self.literal_pattern(right)?;
                    let op = if inclusive { "<=" } else { "<" };
                    test = and(
                        test,
                        call(
                            Intrinsic::Compare,
                            vec![string(op, span), value.clone(), high],
                            span,
                        ),
                        span,
                    );
                }
                test
            }
            "or_pattern" => {
                let mut test: Option<Expression> = None;
                for alternative in t.parts(p) {
                    let one = self.test(alternative, value)?;
                    test = Some(match test {
                        Some(t) => binary(BinaryOp::Or, t, one, span),
                        None => one,
                    });
                }
                test.unwrap_or_else(|| bool_(false, span))
            }
            "tuple_pattern" => {
                let parts = t.parts(p);
                let mut test = call(
                    Intrinsic::IsTuple,
                    vec![value.clone(), int(parts.len() as i128, span)],
                    span,
                );
                let rest = parts
                    .iter()
                    .position(|c| t.kind(*c) == "remaining_field_pattern");
                if rest.is_some() {
                    test = bool_(true, span);
                }
                for (i, part) in parts.iter().enumerate() {
                    if Some(i) == rest {
                        continue;
                    }
                    let element = self.positional(value, i, rest, parts.len(), span);
                    let one = self.test(*part, &element)?;
                    test = and(test, one, span);
                }
                test
            }
            "tuple_struct_pattern" => {
                let ty = t.required(p, "type")?;
                let segments = self.segments(ty)?;
                let path = self.path(&segments, span);
                let mut test = call(Intrinsic::Is, vec![value.clone(), path], span);
                let parts: Vec<NodeId> = t.parts(p).into_iter().filter(|c| *c != ty).collect();
                let rest = parts
                    .iter()
                    .position(|c| t.kind(*c) == "remaining_field_pattern");
                for (i, part) in parts.iter().enumerate() {
                    if Some(i) == rest {
                        continue;
                    }
                    let element = match rest {
                        Some(r) if i > r => call(
                            Intrinsic::FieldFromEnd,
                            vec![value.clone(), int((parts.len() - i - 1) as i128, span)],
                            span,
                        ),
                        _ => field(value.clone(), &i.to_string(), span),
                    };
                    let one = self.test(*part, &element)?;
                    test = and(test, one, span);
                }
                test
            }
            "struct_pattern" => {
                let ty = t.required(p, "type")?;
                let segments = self.segments(ty)?;
                let path = self.path(&segments, span);
                let mut test = call(Intrinsic::Is, vec![value.clone(), path], span);
                for f in t.parts(p) {
                    if f == ty || t.kind(f) != "field_pattern" {
                        continue;
                    }
                    let member = raw(t.text(t.required(f, "name")?));
                    if let Some(inner) = t.field(f, "pattern") {
                        let element = field(value.clone(), &member, span);
                        let one = self.test(inner, &element)?;
                        test = and(test, one, span);
                    }
                }
                test
            }
            "slice_pattern" => {
                let parts = t.parts(p);
                let rest = parts.iter().position(|c| {
                    t.kind(*c) == "remaining_field_pattern"
                        || (t.kind(*c) == "captured_pattern" && t.text(*c).ends_with(".."))
                });
                let length = call(Intrinsic::Length, vec![value.clone()], span);
                let mut test = match rest {
                    Some(_) => binary(
                        BinaryOp::GreaterEqual,
                        length,
                        int(parts.len() as i128 - 1, span),
                        span,
                    ),
                    None => binary(
                        BinaryOp::Equal,
                        length,
                        int(parts.len() as i128, span),
                        span,
                    ),
                };
                for (i, part) in parts.iter().enumerate() {
                    if Some(i) == rest {
                        continue;
                    }
                    let element = self.element(value, i, rest, parts.len(), span);
                    let one = self.test(*part, &element)?;
                    test = and(test, one, span);
                }
                test
            }
            "generic_pattern" => return self.unsupported(p, "the pattern"),
            _ => return self.unsupported(p, "the pattern"),
        })
    }

    fn literal_pattern(&mut self, p: NodeId) -> R<Expression> {
        let t = self.t;
        if t.kind(p) == "negative_literal" {
            let inner = t.parts(p)[0];
            let value = self.expr(inner)?;
            return Ok(e(
                uast_semantic::ExpressionKind::Unary {
                    op: uast_semantic::UnaryOp::Negate,
                    operand: Box::new(value),
                },
                t.span(p),
            ));
        }
        if matches!(t.kind(p), "identifier" | "scoped_identifier") {
            let segments = self.segments(p)?;
            return Ok(self.path(&segments, t.span(p)));
        }
        self.expr(p)
    }

    /// Element `i` of a tuple pattern's value, counting from the end
    /// after a `..`.
    fn positional(
        &self,
        value: &Expression,
        i: usize,
        rest: Option<usize>,
        count: usize,
        span: uast_core::Span,
    ) -> Expression {
        match rest {
            Some(r) if i > r => call(
                Intrinsic::FromEnd,
                vec![value.clone(), int((count - i) as i128, span)],
                span,
            ),
            _ => index(value.clone(), int(i as i128, span), span),
        }
    }

    /// Element `i` of a slice pattern's value.
    fn element(
        &self,
        value: &Expression,
        i: usize,
        rest: Option<usize>,
        count: usize,
        span: uast_core::Span,
    ) -> Expression {
        match rest {
            Some(r) if i > r => call(
                Intrinsic::FromEnd,
                vec![value.clone(), int((count - i) as i128, span)],
                span,
            ),
            _ => call(
                Intrinsic::Index,
                vec![value.clone(), int(i as i128, span)],
                span,
            ),
        }
    }

    /// Statements that bind the names of `p` to the parts of `value` it
    /// matches: new names, or with `reassign` the names already bound.
    pub fn bind_pattern(
        &mut self,
        p: NodeId,
        value: Expression,
        out: &mut Vec<Statement>,
        reassign: bool,
    ) -> R<()> {
        let t = self.t;
        let span = t.span(p);
        let put = |l: &mut Self, n: String, v: Expression, out: &mut Vec<Statement>| {
            if reassign {
                out.push(assign(&n, v, span));
            } else {
                out.push(let_(&n, v, span));
                l.bind_local(&n);
            }
        };
        match t.kind(p) {
            "_"
            | "remaining_field_pattern"
            | "integer_literal"
            | "string_literal"
            | "char_literal"
            | "boolean_literal"
            | "float_literal"
            | "raw_string_literal"
            | "negative_literal"
            | "range_pattern"
            | "scoped_identifier" => {}
            "identifier" if is_path_like(t.text(p)) => {}
            "identifier" => put(self, raw(t.text(p)), value, out),
            "self" => put(self, "self".into(), value, out),
            "mut_pattern" | "ref_pattern" | "reference_pattern" => {
                let inner = t
                    .parts(p)
                    .into_iter()
                    .find(|c| t.kind(*c) != "mutable_specifier")
                    .ok_or_else(|| self.error(p, "an empty pattern"))?;
                self.bind_pattern(inner, value, out, reassign)?;
            }
            "captured_pattern" => {
                let parts = t.parts(p);
                if let [binding, inner] = parts.as_slice() {
                    let temp = self.fresh("at");
                    out.push(let_(&temp, value, span));
                    self.bind_pattern(*binding, name(&temp, span), out, reassign)?;
                    self.bind_pattern(*inner, name(&temp, span), out, reassign)?;
                } else if let [binding] = parts.as_slice() {
                    // `rest @ ..` in a slice: bound by the slice.
                    self.bind_pattern(*binding, value, out, reassign)?;
                }
            }
            "or_pattern" => {
                let names = self.pattern_names(p)?;
                if names.is_empty() {
                    return Ok(());
                }
                let temp = self.fresh("or");
                out.push(let_(&temp, value, span));
                if !reassign {
                    for n in &names {
                        out.push(let_(n, none(span), span));
                        self.bind_local(n);
                    }
                }
                let mut chain: Vec<Statement> = vec![];
                for alternative in t.parts(p).into_iter().rev() {
                    let test = self.test(alternative, &name(&temp, span))?;
                    let mut body = vec![];
                    self.bind_pattern(alternative, name(&temp, span), &mut body, true)?;
                    chain = vec![if_(test, body, chain)];
                }
                out.extend(chain);
            }
            "tuple_pattern" => {
                let parts = t.parts(p);
                let temp = self.fresh("tuple");
                out.push(let_(&temp, value, span));
                let rest = parts
                    .iter()
                    .position(|c| t.kind(*c) == "remaining_field_pattern");
                for (i, part) in parts.iter().enumerate() {
                    if Some(i) == rest {
                        continue;
                    }
                    let element = self.positional(&name(&temp, span), i, rest, parts.len(), span);
                    self.bind_pattern(*part, element, out, reassign)?;
                }
            }
            "tuple_struct_pattern" => {
                let ty = t.required(p, "type")?;
                let parts: Vec<NodeId> = t.parts(p).into_iter().filter(|c| *c != ty).collect();
                if parts
                    .iter()
                    .all(|c| self.pattern_names(*c).map(|n| n.is_empty()).unwrap_or(true))
                {
                    return Ok(());
                }
                let temp = self.fresh("variant");
                out.push(let_(&temp, value, span));
                let rest = parts
                    .iter()
                    .position(|c| t.kind(*c) == "remaining_field_pattern");
                for (i, part) in parts.iter().enumerate() {
                    if Some(i) == rest {
                        continue;
                    }
                    let element = match rest {
                        Some(r) if i > r => call(
                            Intrinsic::FieldFromEnd,
                            vec![name(&temp, span), int((parts.len() - i - 1) as i128, span)],
                            span,
                        ),
                        _ => field(name(&temp, span), &i.to_string(), span),
                    };
                    self.bind_pattern(*part, element, out, reassign)?;
                }
            }
            "struct_pattern" => {
                let ty = t.required(p, "type")?;
                let temp = self.fresh("struct");
                out.push(let_(&temp, value, span));
                for f in t.parts(p) {
                    if f == ty || t.kind(f) != "field_pattern" {
                        continue;
                    }
                    let name_node = t.required(f, "name")?;
                    let member = raw(t.text(name_node));
                    let element = field(name(&temp, span), &member, span);
                    match t.field(f, "pattern") {
                        Some(inner) => self.bind_pattern(inner, element, out, reassign)?,
                        None => put(self, member, element, out),
                    }
                }
            }
            "slice_pattern" => {
                let parts = t.parts(p);
                let temp = self.fresh("slice");
                out.push(let_(&temp, value, span));
                let rest = parts.iter().position(|c| {
                    t.kind(*c) == "remaining_field_pattern"
                        || (t.kind(*c) == "captured_pattern" && t.text(*c).ends_with(".."))
                });
                for (i, part) in parts.iter().enumerate() {
                    if Some(i) == rest {
                        if t.kind(*part) == "captured_pattern" {
                            let middle = call(
                                Intrinsic::Middle,
                                vec![
                                    name(&temp, span),
                                    int(i as i128, span),
                                    int((parts.len() - i - 1) as i128, span),
                                ],
                                span,
                            );
                            self.bind_pattern(*part, middle, out, reassign)?;
                        }
                        continue;
                    }
                    let element = self.element(&name(&temp, span), i, rest, parts.len(), span);
                    self.bind_pattern(*part, element, out, reassign)?;
                }
            }
            _ => return self.unsupported(p, "the pattern"),
        }
        Ok(())
    }
}

/// Whether an identifier in a pattern names a constant or a unit variant
/// (written with a capital, as Rust's naming lints insist) rather than a
/// new binding.
fn is_path_like(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_uppercase)
}
