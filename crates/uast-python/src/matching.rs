//! `match` statements: each case's pattern is tried on the subject in turn,
//! and the first that matches (and whose guard holds) runs its body.
//!
//! A pattern becomes nested tests on the subject, binding what it captures
//! as it goes. The checks that need the running program (whether a value
//! is a sequence or a mapping, an instance's attributes) are the built-ins
//! `$match_sequence`, `$match_mapping`, `$match_rest` and `$match_class`.

use crate::error::Error;
use crate::intrinsic::Intrinsic;
use crate::ir::{assign, binary, call, e, field, index, int, let_, list, name, run, string};
use crate::lowering::Lowering;
use uast_core::{NodeId, Span};
use uast_semantic::{BinaryOp, Expression, ExpressionKind as K, Literal, Statement, UnaryOp};

type R<T> = Result<T, Error>;

/// A pattern, read from the tree.
enum Pattern {
    /// `_`: matches anything.
    Wildcard,
    /// A name: matches anything, binding it.
    Capture(String),
    /// A literal or dotted name: matches what is equal to it.
    Equal(Expression),
    /// `None`, `True` or `False`: matches only that value itself.
    Same(Expression),
    /// `[a, *rest, b]`: a sequence of matching elements.
    Sequence {
        items: Vec<Pattern>,
        /// Where the starred item is, and the name it binds.
        star: Option<(usize, Option<String>)>,
    },
    /// `{key: pattern, **rest}`.
    Mapping {
        entries: Vec<(Expression, Pattern)>,
        rest: Option<String>,
    },
    /// `Class(a, b, name=c)`.
    Class {
        class: Expression,
        positional: Vec<Pattern>,
        keywords: Vec<(String, Pattern)>,
    },
    /// `a | b`: the first alternative that matches.
    Or(Vec<Pattern>),
    /// `pattern as name`.
    As(Box<Pattern>, String),
}

fn boolean(value: bool, span: Span) -> Expression {
    e(K::Literal(Literal::Boolean(value)), span)
}

fn not(value: Expression, span: Span) -> Expression {
    e(
        K::Unary {
            op: UnaryOp::Not,
            operand: Box::new(value),
        },
        span,
    )
}

impl Lowering<'_> {
    pub(crate) fn match_statement(&mut self, n: NodeId) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(n);
        let subjects = t.fields(n, "subject");
        let subject = match subjects.as_slice() {
            [one] if !self.trailing_comma(n) => self.expression(*one)?,
            many => {
                let mut elements = vec![];
                for &s in many {
                    elements.push(self.expression(s)?);
                }
                e(K::Tuple { elements }, span)
            }
        };
        let held = self.fresh("subject");
        let done = self.fresh("matched");
        let mut out = vec![
            let_(&held, subject, span),
            let_(&done, boolean(false, span), span),
        ];
        let body = t.required(n, "body")?;
        for case in t.fields(body, "alternative") {
            let patterns: Vec<NodeId> = t
                .unfielded(case)
                .into_iter()
                .filter(|&c| t.kind(c) == "case_pattern")
                .collect();
            let pattern = match patterns.as_slice() {
                [one] => self.case_pattern(*one)?,
                many => self.sequence_pattern(many)?,
            };
            let ok = self.fresh("case");
            let mut tried = vec![let_(&ok, boolean(false, span), span)];
            tried.extend(self.test(
                &pattern,
                name(&held, span),
                vec![assign(&ok, boolean(true, span), span)],
                span,
            ));
            let mut condition = name(&ok, span);
            if let Some(guard) = t.field(case, "guard") {
                let guard = self.expression(t.children(guard)[0])?;
                condition = binary(BinaryOp::And, condition, guard, span);
            }
            let mut then_body = vec![assign(&done, boolean(true, span), span)];
            then_body.extend(self.block(t.required(case, "consequence")?)?);
            tried.push(Statement::If {
                condition,
                then_body,
                else_body: vec![],
            });
            out.push(Statement::If {
                condition: not(name(&done, span), span),
                then_body: tried,
                else_body: vec![],
            });
        }
        Ok(out)
    }

    /// Whether the subjects of `match` end with a comma, making one subject
    /// a tuple of one.
    fn trailing_comma(&self, n: NodeId) -> bool {
        let t = self.t;
        let children = t.all_children(n);
        let Some(at) = children.iter().position(|&c| t.kind(c) == ":") else {
            return false;
        };
        at > 0 && t.kind(children[at - 1]) == ","
    }

    fn case_pattern(&mut self, n: NodeId) -> R<Pattern> {
        let t = self.t;
        let tokens = t.all_children(n);
        if let [one] = tokens.as_slice() {
            match t.kind(*one) {
                "as_pattern" => {
                    let parts = t.children(*one);
                    let inner = self.case_pattern(parts[0])?;
                    let alias = t.text(parts[parts.len() - 1]).to_string();
                    return Ok(Pattern::As(Box::new(inner), alias));
                }
                "keyword_pattern" => {
                    return Err(self.error(n, "a keyword pattern outside a class pattern"));
                }
                _ => {}
            }
        }
        self.simple(n, &tokens)
    }

    /// A pattern written as `tokens`, the children of `n`.
    fn simple(&mut self, n: NodeId, tokens: &[NodeId]) -> R<Pattern> {
        let t = self.t;
        match tokens {
            [] => Ok(Pattern::Wildcard),
            [minus, number] if t.kind(*minus) == "-" => {
                let span = t.span(n);
                let value = self.expression(*number)?;
                Ok(Pattern::Equal(e(
                    K::Unary {
                        op: UnaryOp::Negate,
                        operand: Box::new(value),
                    },
                    span,
                )))
            }
            [one] => self.pattern_node(*one),
            _ => Err(self.error(n, "a pattern this lowering does not read")),
        }
    }

    fn pattern_node(&mut self, n: NodeId) -> R<Pattern> {
        let t = self.t;
        let span = t.span(n);
        Ok(match t.kind(n) {
            "_" => Pattern::Wildcard,
            "case_pattern" => self.case_pattern(n)?,
            "dotted_name" => {
                let parts: Vec<String> = t
                    .children(n)
                    .into_iter()
                    .map(|p| t.text(p).to_string())
                    .collect();
                if parts.len() == 1 {
                    Pattern::Capture(parts[0].clone())
                } else {
                    Pattern::Equal(dotted(&parts, span))
                }
            }
            "string" | "concatenated_string" | "integer" | "float" => {
                Pattern::Equal(self.expression(n)?)
            }
            "true" | "false" | "none" => Pattern::Same(self.expression(n)?),
            "union_pattern" => {
                let mut alternatives = vec![];
                let mut part = vec![];
                for c in t.all_children(n) {
                    if t.kind(c) == "|" {
                        alternatives.push(self.simple(n, &part)?);
                        part.clear();
                    } else {
                        part.push(c);
                    }
                }
                alternatives.push(self.simple(n, &part)?);
                Pattern::Or(alternatives)
            }
            "list_pattern" | "tuple_pattern" => {
                let items = t.children(n);
                self.sequence_pattern(&items)?
            }
            "dict_pattern" => {
                let mut entries = vec![];
                let mut rest = None;
                let mut key = vec![];
                for c in t.all_children(n) {
                    match t.kind(c) {
                        "{" | "}" | "," => {}
                        ":" => {}
                        "splat_pattern" => rest = self.splat_name(c),
                        "case_pattern" => {
                            let value = self.case_pattern(c)?;
                            let key_pattern = self.simple(n, &key)?;
                            key.clear();
                            let key = match key_pattern {
                                Pattern::Equal(k) | Pattern::Same(k) => k,
                                _ => {
                                    return Err(self.error(
                                        n,
                                        "a mapping pattern's key must be a literal or a dotted name",
                                    ));
                                }
                            };
                            entries.push((key, value));
                        }
                        _ => key.push(c),
                    }
                }
                Pattern::Mapping { entries, rest }
            }
            "class_pattern" => {
                let children = t.children(n);
                let parts: Vec<String> = t
                    .children(children[0])
                    .into_iter()
                    .map(|p| t.text(p).to_string())
                    .collect();
                let class = dotted(&parts, span);
                let mut positional = vec![];
                let mut keywords = vec![];
                for &c in &children[1..] {
                    let inner = t.all_children(c);
                    match inner.as_slice() {
                        [k] if t.kind(*k) == "keyword_pattern" => {
                            let tokens = t.all_children(*k);
                            let keyword = t.text(tokens[0]).to_string();
                            let value = self.simple(*k, &tokens[2..])?;
                            keywords.push((keyword, value));
                        }
                        _ => positional.push(self.case_pattern(c)?),
                    }
                }
                Pattern::Class {
                    class,
                    positional,
                    keywords,
                }
            }
            "as_pattern" => {
                let parts = t.children(n);
                let inner = self.case_pattern(parts[0])?;
                Pattern::As(Box::new(inner), t.text(parts[parts.len() - 1]).to_string())
            }
            _ => return Err(self.error(n, &format!("a {} pattern", t.kind(n)))),
        })
    }

    /// The name `*name` or `**name` binds; none for `*_`.
    fn splat_name(&self, n: NodeId) -> Option<String> {
        let t = self.t;
        t.children(n)
            .into_iter()
            .find(|&c| t.kind(c) == "identifier")
            .map(|c| t.text(c).to_string())
    }

    /// A sequence pattern of the case patterns `items`.
    fn sequence_pattern(&mut self, items: &[NodeId]) -> R<Pattern> {
        let t = self.t;
        let mut out = vec![];
        let mut star = None;
        for (at, &item) in items.iter().enumerate() {
            let inner = t.all_children(item);
            match inner.as_slice() {
                [s] if t.kind(*s) == "splat_pattern" => {
                    star = Some((at, self.splat_name(*s)));
                    out.push(Pattern::Wildcard);
                }
                _ => out.push(self.case_pattern(item)?),
            }
        }
        Ok(Pattern::Sequence { items: out, star })
    }

    /// Statements that run `then` when `pattern` matches `subject`, having
    /// bound what it captures.
    fn test(
        &mut self,
        pattern: &Pattern,
        subject: Expression,
        then: Vec<Statement>,
        span: Span,
    ) -> Vec<Statement> {
        match pattern {
            Pattern::Wildcard => then,
            Pattern::Capture(n) => {
                let mut out = vec![assign(n, subject, span)];
                out.extend(then);
                out
            }
            Pattern::Equal(value) => vec![Statement::If {
                condition: binary(BinaryOp::Equal, subject, value.clone(), span),
                then_body: then,
                else_body: vec![],
            }],
            Pattern::Same(value) => vec![Statement::If {
                condition: binary(BinaryOp::Is, subject, value.clone(), span),
                then_body: then,
                else_body: vec![],
            }],
            Pattern::As(inner, alias) => {
                let mut bound = vec![assign(alias, subject.clone(), span)];
                bound.extend(then);
                self.test(inner, subject, bound, span)
            }
            Pattern::Or(alternatives) => {
                let held = self.fresh("alternative");
                let found = self.fresh("found");
                let mut out = vec![
                    let_(&held, subject, span),
                    let_(&found, boolean(false, span), span),
                ];
                for alternative in alternatives {
                    let tried = self.test(
                        alternative,
                        name(&held, span),
                        vec![assign(&found, boolean(true, span), span)],
                        span,
                    );
                    out.push(Statement::If {
                        condition: not(name(&found, span), span),
                        then_body: tried,
                        else_body: vec![],
                    });
                }
                out.push(Statement::If {
                    condition: name(&found, span),
                    then_body: then,
                    else_body: vec![],
                });
                out
            }
            Pattern::Sequence { items, star } => {
                let held = self.fresh("elements");
                let fixed = items.len() - usize::from(star.is_some());
                let elements = run(
                    Intrinsic::MatchSequence,
                    vec![subject, int(fixed, span), boolean(star.is_some(), span)],
                    span,
                );
                let mut body = then;
                for (at, item) in items.iter().enumerate().rev() {
                    let element = match star {
                        Some((s, bound)) if at == *s => {
                            let Some(bound) = bound else {
                                continue;
                            };
                            let after = items.len() - s - 1;
                            let stop = (after > 0).then(|| {
                                Box::new(e(K::Literal(Literal::Integer(format!("-{after}"))), span))
                            });
                            let slice = e(
                                K::Slice {
                                    value: Box::new(name(&held, span)),
                                    start: Some(Box::new(int(*s, span))),
                                    stop,
                                    step: None,
                                },
                                span,
                            );
                            let mut out =
                                vec![assign(bound, call("list", vec![slice], span), span)];
                            out.extend(body);
                            body = out;
                            continue;
                        }
                        Some((s, _)) if at > *s => e(
                            K::Literal(Literal::Integer(format!("-{}", items.len() - at))),
                            span,
                        ),
                        _ => int(at, span),
                    };
                    body = self.test(item, index(name(&held, span), element, span), body, span);
                }
                vec![
                    let_(&held, elements, span),
                    Statement::If {
                        condition: binary(
                            BinaryOp::IsNot,
                            name(&held, span),
                            e(K::Literal(Literal::Unit), span),
                            span,
                        ),
                        then_body: body,
                        else_body: vec![],
                    },
                ]
            }
            Pattern::Mapping { entries, rest } => {
                let held = self.fresh("values");
                let keys = list(entries.iter().map(|(k, _)| k.clone()).collect(), span);
                let mut body = then;
                if let Some(rest) = rest {
                    let mut out = vec![assign(
                        rest,
                        run(
                            Intrinsic::MatchRest,
                            vec![subject.clone(), keys.clone()],
                            span,
                        ),
                        span,
                    )];
                    out.extend(body);
                    body = out;
                }
                for (at, (_, value)) in entries.iter().enumerate().rev() {
                    body = self.test(
                        value,
                        index(name(&held, span), int(at, span), span),
                        body,
                        span,
                    );
                }
                vec![
                    let_(
                        &held,
                        run(Intrinsic::MatchMapping, vec![subject, keys], span),
                        span,
                    ),
                    Statement::If {
                        condition: binary(
                            BinaryOp::IsNot,
                            name(&held, span),
                            e(K::Literal(Literal::Unit), span),
                            span,
                        ),
                        then_body: body,
                        else_body: vec![],
                    },
                ]
            }
            Pattern::Class {
                class,
                positional,
                keywords,
            } => {
                let held = self.fresh("attributes");
                let names = list(
                    keywords.iter().map(|(k, _)| string(k, span)).collect(),
                    span,
                );
                let mut body = then;
                let all: Vec<&Pattern> = positional
                    .iter()
                    .chain(keywords.iter().map(|(_, p)| p))
                    .collect();
                for (at, p) in all.iter().enumerate().rev() {
                    body = self.test(p, index(name(&held, span), int(at, span), span), body, span);
                }
                vec![
                    let_(
                        &held,
                        run(
                            Intrinsic::MatchClass,
                            vec![subject, class.clone(), int(positional.len(), span), names],
                            span,
                        ),
                        span,
                    ),
                    Statement::If {
                        condition: binary(
                            BinaryOp::IsNot,
                            name(&held, span),
                            e(K::Literal(Literal::Unit), span),
                            span,
                        ),
                        then_body: body,
                        else_body: vec![],
                    },
                ]
            }
        }
    }
}

/// `a.b.c` as an expression.
fn dotted(parts: &[String], span: Span) -> Expression {
    let mut value = name(&parts[0], span);
    for part in &parts[1..] {
        value = field(value, part, span);
    }
    value
}
