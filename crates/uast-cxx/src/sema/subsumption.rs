//! Which of two templates is more constrained: one whose associated
//! constraints subsume the other's, and not the other way round
//! ([temp.constr.order]).
//!
//! A template's associated constraints are normalized: its parameters'
//! type-constraints and its `requires` clause, split at their top-level
//! `&&` and `||`, and each concept-id replaced by the concept's
//! definition with the concept's parameters mapped to the arguments. An
//! atom is known by where it was written and its mapping, spelled with
//! the template's own parameters as their positions, so the same
//! concept used by two templates gives the same atoms.

use std::collections::HashMap;
use std::rc::Rc;

use super::evaluator::Evaluator;
use super::normal::Normal;
use super::{Context, EntityId, EntityKind, Found, Sema};
use crate::TokenKind;
use crate::syntax::{Operator, Tokens};

/// What each parameter in scope stands for, spelled.
type Mapping = HashMap<Rc<str>, Rc<str>>;

impl Sema {
    /// Whether the template `a`'s associated constraints subsume `b`'s
    /// and not the other way round. One without constraints is less
    /// constrained than one with them.
    pub(crate) fn more_constrained(&mut self, a: EntityId, b: EntityId) -> bool {
        let na = self.normal_form(a);
        let nb = self.normal_form(b);
        entails(vec![&na], vec![&nb]) && !entails(vec![&nb], vec![&na])
    }

    /// The template `e`'s associated constraints in normal form.
    fn normal_form(&mut self, e: EntityId) -> Normal {
        // A specialization declared from outside its template's scope
        // has its header read where it is written.
        let header = self.header_scope(e);
        let parameters = self
            .parameters_of(e)
            .map(|p| p.to_vec())
            .unwrap_or_default();
        let mut mapping = Mapping::new();
        for (index, p) in parameters.iter().enumerate() {
            let name = self.entity(*p).name.clone();
            if !name.is_empty() {
                mapping.insert(name, format!("${index}").into());
            }
        }
        let mut parts = vec![];
        for (index, p) in parameters.iter().enumerate() {
            let Some(tokens) = self.type_constraints.get(p).cloned() else {
                continue;
            };
            let pack = matches!(&self.entity(*p).kind, EntityKind::TemplateParameter(t) if t.pack);
            let first: Rc<str> = format!("${index}").into();
            // A pack's constraint is a fold over its elements: one atom.
            // Its concept is named outside the template, where the
            // parameter's own name does not hide it (`template <C C>`).
            let around = self.entity(header).parent.unwrap_or(EntityId::UNIT);
            let expanded = if pack {
                None
            } else {
                self.expand_concept_id(tokens.clone(), Some(first.clone()), &mapping, around)
            };
            parts.push(expanded.unwrap_or_else(|| {
                let spelled = self.spell(tokens.clone(), &mapping);
                Normal::Atom(format!("{}#{first}:{spelled}", tokens.start).into())
            }));
        }
        if let Some(tokens) = self.constraint_of(e) {
            parts.push(self.normalize(tokens, &mapping, header));
        }
        if let Some(tokens) = self.trailing_constraint_of(e) {
            parts.push(self.normalize(tokens, &mapping, header));
        }
        Normal::And(parts)
    }

    /// The constraint `tokens`, written in `scope` with its parameters
    /// standing for `mapping`, in normal form.
    fn normalize(&mut self, tokens: Tokens, mapping: &Mapping, scope: EntityId) -> Normal {
        let disjuncts = self.split_top(tokens.clone(), Operator::PipePipe);
        if disjuncts.len() > 1 {
            let parts = disjuncts
                .into_iter()
                .map(|d| self.normalize(d, mapping, scope))
                .collect();
            return Normal::Or(parts);
        }
        let conjuncts = self.split_top(tokens.clone(), Operator::AmpAmp);
        if conjuncts.len() > 1 {
            let parts = conjuncts
                .into_iter()
                .map(|c| self.normalize(c, mapping, scope))
                .collect();
            return Normal::And(parts);
        }
        if tokens.is_empty() {
            return Normal::And(vec![]);
        }
        if self.tokens[tokens.start].is("(")
            && self.closing(tokens.start, tokens.end) == Some(tokens.end - 1)
        {
            return self.normalize(tokens.start + 1..tokens.end - 1, mapping, scope);
        }
        if let Some(n) = self.expand_concept_id(tokens.clone(), None, mapping, scope) {
            return n;
        }
        let spelled = self.spell(tokens.clone(), mapping);
        Normal::Atom(format!("{}:{spelled}", tokens.start).into())
    }

    /// The concept-id `tokens` (`C<A...>`, or a type-constraint's `C` or
    /// `C<A...>` with `first` before its arguments) as the concept's
    /// definition in normal form; `None` when it is no concept-id.
    fn expand_concept_id(
        &mut self,
        tokens: Tokens,
        first: Option<Rc<str>>,
        mapping: &Mapping,
        scope: EntityId,
    ) -> Option<Normal> {
        if tokens.is_empty()
            || !matches!(self.tokens[tokens.start].kind, TokenKind::Identifier)
                && !self.tokens[tokens.start].is("::")
        {
            return None;
        }
        let ctx = Context::new(scope, None);
        let mut ev = Evaluator {
            sema: self,
            pos: tokens.start,
            end: tokens.end,
            ctx: ctx.clone(),
            locals: Rc::default(),
            dry: false,
            this: None,
        };
        let mut name = ev.read_name().ok()?;
        if ev.pos != tokens.end {
            return None;
        }
        let last = name.parts.last_mut()?;
        let pieces = match last.arguments.take() {
            Some(_) => {
                let (close, _) = ev.closing_angle(last.at + 2)?;
                ev.split(last.at + 2, close)
            }
            None if first.is_some() => vec![],
            None => return None,
        };
        let Some((Found::Entity(concept), _)) = self.resolve_name(&name, &ctx) else {
            return None;
        };
        if !matches!(self.entity(concept).kind, EntityKind::Concept) {
            return None;
        }
        let (parameters, definition) = self.concepts.get(&concept).cloned()?;
        let mut args: Vec<Rc<str>> = first.into_iter().collect();
        for p in pieces.into_iter().filter(|p| !p.is_empty()) {
            args.push(self.spell(p, mapping).into());
        }
        // The concept's parameters mapped to the arguments: a pack to the
        // rest of them, and one not given to its default, spelled by the
        // parameter and what it is worked out from, the arguments before
        // it.
        let mut inner = Mapping::new();
        let mut given = args.into_iter();
        let mut before: Vec<Rc<str>> = vec![];
        for p in parameters.iter() {
            let EntityKind::TemplateParameter(tp) = &self.entity(*p).kind else {
                return None;
            };
            let value: Rc<str> = if tp.pack {
                let rest: Vec<Rc<str>> = given.by_ref().collect();
                format!("[{}]", rest.join(" , ")).into()
            } else if let Some(a) = given.next() {
                a
            } else if tp.default_type.is_some() || tp.default_value.is_some() {
                format!("default {p:?} of [{}]", before.join(" , ")).into()
            } else {
                return None;
            };
            before.push(value.clone());
            let name = self.entity(*p).name.clone();
            if !name.is_empty() {
                inner.insert(name, value);
            }
        }
        if given.next().is_some() {
            return None;
        }
        Some(self.normalize(definition, &inner, concept))
    }

    /// `tokens` spelled with the parameters in `mapping` replaced by what
    /// they stand for.
    fn spell(&self, tokens: Tokens, mapping: &Mapping) -> String {
        // A parameter alone is what it stands for, as it is: passed on to
        // another concept it spells the same as where it was given.
        if tokens.len() == 1
            && let t = &self.tokens[tokens.start]
            && t.kind == TokenKind::Identifier
            && let Some(m) = mapping.get(&t.text)
        {
            return m.to_string();
        }
        let mut out = String::new();
        for i in tokens.clone() {
            let t = &self.tokens[i];
            let member = i > tokens.start && matches!(&*self.tokens[i - 1].text, "::" | "." | "->");
            let text = match mapping.get(&t.text) {
                Some(m) if t.kind == TokenKind::Identifier && !member => &**m,
                _ => &*t.text,
            };
            if !out.is_empty() {
                out.push(' ');
            }
            // An expression with an operator binding more loosely than
            // where it goes is parenthesized, as written it would be; a
            // type (`$0 *`) is not, so that `T*` with `T` standing for
            // `$0 *` spells as `$0 * *` does.
            if needs_parentheses(text) {
                out.push_str("( ");
                out.push_str(text);
                out.push_str(" )");
            } else {
                out.push_str(text);
            }
        }
        out
    }
}

/// Whether a mapping's spelling, its tokens separated by spaces, has an
/// operator outside brackets that binds more loosely than `*`: an
/// expression to parenthesize where it is substituted.
fn needs_parentheses(spelled: &str) -> bool {
    let tokens: Vec<&str> = spelled.split(' ').collect();
    let mut depth = 0i32;
    for (i, t) in tokens.iter().enumerate() {
        match *t {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "+" | "-" | "/" | "%" | "==" | "!=" | "<=" | ">=" | "||" | "|" | "^" | "?" | "="
            | "," | "<=>"
                if depth == 0 && i > 0 =>
            {
                return true;
            }
            // `T&&` is a type; `a && b` an expression.
            "&&" if depth == 0 && i > 0 && i + 1 < tokens.len() => return true,
            _ => {}
        }
    }
    false
}

/// Whether the conjunction of `left` implies the disjunction of `right`:
/// the sequent `left ⊢ right`, decomposed until only atoms are left on
/// both sides, which holds where an atom is on both.
fn entails(left: Vec<&Normal>, right: Vec<&Normal>) -> bool {
    let mut l = vec![];
    for n in left {
        add(&mut l, n);
    }
    let mut r = vec![];
    for n in right {
        add(&mut r, n);
    }
    sequent(l, r)
}

/// Adds `n` to one side of a sequent, once.
fn add<'n>(side: &mut Vec<&'n Normal>, n: &'n Normal) {
    if !side.contains(&n) {
        side.push(n);
    }
}

/// [`entails`] over sides without repeats. An atom on both sides proves
/// it before any branching; each branch adds one formula to a side.
fn sequent(mut left: Vec<&Normal>, mut right: Vec<&Normal>) -> bool {
    if left
        .iter()
        .any(|l| matches!(l, Normal::Atom(_)) && right.contains(l))
    {
        return true;
    }
    // A conjunction on the left and a disjunction on the right give their
    // parts to the same sequent.
    if let Some(i) = left.iter().position(|n| matches!(n, Normal::And(_))) {
        let Normal::And(parts) = left.swap_remove(i) else {
            unreachable!()
        };
        for p in parts {
            add(&mut left, p);
        }
        return sequent(left, right);
    }
    if let Some(i) = right.iter().position(|n| matches!(n, Normal::Or(_))) {
        let Normal::Or(parts) = right.swap_remove(i) else {
            unreachable!()
        };
        for p in parts {
            add(&mut right, p);
        }
        return sequent(left, right);
    }
    // A disjunction on the left and a conjunction on the right: each part
    // its own sequent, all of which must hold.
    if let Some(i) = left.iter().position(|n| matches!(n, Normal::Or(_))) {
        let Normal::Or(parts) = left.swap_remove(i) else {
            unreachable!()
        };
        return parts.iter().all(|p| {
            let mut l = left.clone();
            add(&mut l, p);
            sequent(l, right.clone())
        });
    }
    if let Some(i) = right.iter().position(|n| matches!(n, Normal::And(_))) {
        let Normal::And(parts) = right.swap_remove(i) else {
            unreachable!()
        };
        return parts.iter().all(|p| {
            let mut r = right.clone();
            add(&mut r, p);
            sequent(left.clone(), r)
        });
    }
    false
}
