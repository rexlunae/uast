//! Constraints: a template's `requires` clause and a concept's
//! definition, checked where a partial specialization is chosen and where
//! a concept-id is evaluated.
//!
//! A constraint is a disjunction of conjunctions of atoms. An atom whose
//! substitution fails (an expression not worked out with the arguments
//! given) is not satisfied, as C++ has it. A requires-expression
//! (`requires (T t) { t + t; }`) holds when each of its requirements is
//! well formed.

use std::rc::Rc;

use super::{Arg, Context, EntityId, Env, EvalError, Sema, Type, Value};
use crate::syntax::{Operator, Tokens};

impl Sema {
    /// Whether the constraint the template `e` was declared with holds
    /// for the arguments in `env`; one without a constraint does.
    pub(crate) fn constraint_satisfied(&mut self, e: EntityId, env: &Env) -> bool {
        let typed = self.typed_parameters(e);
        let clause = self.constraint_of(e);
        let trailing = self.trailing_constraint_of(e);
        if typed.is_empty() && clause.is_none() && trailing.is_none() {
            return true;
        }
        // A specialization declared from outside its template's scope
        // has its header read where it is written.
        let header = self.header_scope(e);
        let ctx = Context::new(header, Some(Rc::new(env.clone())));
        // The names of a requires-expression or body being typed are not
        // in scope in another declaration's constraint.
        let outer = std::mem::take(&mut self.named_types);
        // Its parameters' type-constraints first, each for its argument
        // or each of a pack's; then its `requires` clause, then its
        // trailing `requires` clause.
        // A type-constraint's concept is named outside the template,
        // where the parameter's own name does not hide it.
        let around = Context::new(self.entity(header).parent.unwrap_or(EntityId::UNIT), None);
        let holds = typed
            .into_iter()
            .all(|(p, tokens)| match env.get(p).cloned() {
                Some(Arg::Pack(items)) => items
                    .iter()
                    .all(|a| self.type_constraint_holds(tokens.clone(), a.clone(), &ctx, &around)),
                Some(a) => self.type_constraint_holds(tokens, a, &ctx, &around),
                None => true,
            })
            && clause.is_none_or(|tokens| self.holds(tokens, &ctx))
            && trailing.is_none_or(|tokens| self.holds(tokens, &ctx));
        self.named_types = outer;
        holds
    }

    /// The parameters of the template `e` declared with a
    /// type-constraint (`template <C T>`), each with it.
    fn typed_parameters(&self, e: EntityId) -> Vec<(EntityId, Tokens)> {
        self.parameters_of(e)
            .unwrap_or_default()
            .iter()
            .filter_map(|p| Some((*p, self.type_constraints.get(p)?.clone())))
            .collect()
    }

    /// The constraint `e` was declared with, or the member of a template
    /// it was made from was.
    pub(super) fn constraint_of(&self, e: EntityId) -> Option<Tokens> {
        let mut current = Some(e);
        while let Some(c) = current {
            if let Some(tokens) = self.constraints.get(&c) {
                return Some(tokens.clone());
            }
            current = self.entity(c).pattern;
        }
        None
    }

    /// The trailing `requires` clause on function `e` (or its template pattern).
    pub(super) fn trailing_constraint_of(&self, e: EntityId) -> Option<Tokens> {
        let mut current = Some(e);
        while let Some(c) = current {
            if let super::EntityKind::Function(f) = &self.entity(c).kind
                && let Some(tokens) = &f.trailing_requires
            {
                return Some(tokens.clone());
            }
            current = self.entity(c).pattern;
        }
        None
    }

    /// The value of the concept-id `concept<args>`: whether its
    /// definition holds for them.
    pub(crate) fn concept_value(
        &mut self,
        concept: EntityId,
        args: &[Arg],
    ) -> Result<Value, EvalError> {
        if args.iter().any(|a| self.arg_is_dependent(a)) {
            return Err(EvalError::Dependent);
        }
        let (parameters, tokens) = self
            .concepts
            .get(&concept)
            .cloned()
            .ok_or(EvalError::Unknown)?;
        // Its arguments with the defaults of those not given, and a pack
        // parameter's gathered.
        let ctx = self.context_of(concept);
        let args = self
            .complete_arguments(concept, args, &ctx)
            .ok_or(EvalError::Unknown)?;
        if args.len() != parameters.len() {
            return Err(EvalError::Unknown);
        }
        let mut env = Env::default();
        for (p, a) in parameters.iter().zip(args.iter()) {
            env.bindings.insert(*p, a.clone());
        }
        let ctx = Context::new(concept, Some(Rc::new(env)));
        // Names a requires-expression around the concept-id gives are not
        // in scope in the concept's definition.
        let outer = std::mem::take(&mut self.named_types);
        let holds = self.holds(tokens, &ctx);
        self.named_types = outer;
        let t = self.intern(Type::Builtin(super::Builtin::Bool));
        Ok(Value::Integer(holds as i128, t))
    }

    /// Whether a constraint holds, as [`Sema::holds`]; for a nested
    /// requirement.
    pub(crate) fn holds_constraint(&mut self, tokens: Tokens, ctx: &Context) -> bool {
        self.holds(tokens, ctx)
    }

    fn holds(&mut self, tokens: Tokens, ctx: &Context) -> bool {
        let disjuncts = self.split_top(tokens.clone(), Operator::PipePipe);
        if disjuncts.len() > 1 {
            return disjuncts.into_iter().any(|d| self.holds(d, ctx));
        }
        let conjuncts = self.split_top(tokens.clone(), Operator::AmpAmp);
        if conjuncts.len() > 1 {
            return conjuncts.into_iter().all(|c| self.holds(c, ctx));
        }
        self.atom_holds(tokens, ctx)
    }

    fn atom_holds(&mut self, tokens: Tokens, ctx: &Context) -> bool {
        if tokens.is_empty() {
            return true;
        }
        let first = &*self.tokens[tokens.start].text;
        // `(constraint)`, as a whole.
        if first == "(" && self.closing(tokens.start, tokens.end) == Some(tokens.end - 1) {
            return self.holds(tokens.start + 1..tokens.end - 1, ctx);
        }
        match self.evaluate(tokens, ctx) {
            Ok(v) => v.integer().is_some_and(|i| i != 0),
            // Arguments not known here: nothing tells it apart.
            Err(EvalError::Dependent) => true,
            // Substitution failed.
            Err(EvalError::Unknown) => false,
        }
    }

    /// Whether the `<` at `open` has a `>` closing it before `end`, as a
    /// template argument list's has; `T::value < 0 || true` has none.
    fn closes_angle(&self, open: usize, end: usize) -> bool {
        let mut depth = 0i32;
        let mut angle = 0i32;
        for token in self.tokens.iter().take(end).skip(open) {
            match &*token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth -= 1;
                    if depth < 0 {
                        return false;
                    }
                }
                "<" if depth == 0 => angle += 1,
                ">" if depth == 0 => {
                    angle -= 1;
                    if angle == 0 {
                        return true;
                    }
                }
                ">>" if depth == 0 => {
                    angle -= 2;
                    if angle <= 0 {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// The parts of `tokens` between the `op`s outside brackets and
    /// template argument lists.
    pub(crate) fn split_top(&self, tokens: Tokens, op: Operator) -> Vec<Tokens> {
        self.split_top_except(tokens, op, &std::collections::HashSet::new())
    }

    /// The items of a braced list, `tokens` between its braces: split at
    /// the commas outside brackets and template argument lists, where a
    /// `<` after an unqualified name that `scope` sees as no template is
    /// a comparison (`{n < 2, 3 > 2}`).
    pub(crate) fn split_items(&mut self, tokens: Tokens, scope: EntityId) -> Vec<Tokens> {
        let mut comparisons = std::collections::HashSet::new();
        for i in tokens.clone() {
            if !self.tokens[i].is("<")
                || i == tokens.start
                || self.tokens[i - 1].kind != crate::TokenKind::Identifier
                || i - 1 > tokens.start && matches!(&*self.tokens[i - 2].text, "::" | "." | "->")
            {
                continue;
            }
            let name = self.tokens[i - 1].text.clone();
            let found: Vec<EntityId> = self
                .lookup(&name, scope)
                .into_iter()
                .flat_map(|f| self.follow(f))
                .collect();
            if !found.is_empty() && !found.iter().any(|f| self.is_template_entity(*f)) {
                comparisons.insert(i);
            }
        }
        self.split_top_except(tokens, Operator::Comma, &comparisons)
    }

    /// [`split_top`](Self::split_top), with the `<`s at `comparisons`
    /// read as operators.
    fn split_top_except(
        &self,
        tokens: Tokens,
        op: Operator,
        comparisons: &std::collections::HashSet<usize>,
    ) -> Vec<Tokens> {
        let mut out = vec![];
        let mut depth = 0i32;
        // Template argument lists: a `<` after a name opens one.
        let mut angle = 0i32;
        let mut start = tokens.start;
        for i in tokens.clone() {
            match &*self.tokens[i].text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "<" if depth == 0
                    && i > tokens.start
                    && !comparisons.contains(&i)
                    && self.tokens[i - 1].kind == crate::TokenKind::Identifier
                    && self.closes_angle(i, tokens.end) =>
                {
                    angle += 1
                }
                ">" if depth == 0 && angle > 0 => angle -= 1,
                ">>" if depth == 0 && angle > 0 => angle = (angle - 2).max(0),
                // `!(a && b)` and `C<A && B>` keep theirs within brackets.
                _ if angle > 0 => {}
                // `T&&` before `,` or `>` is a type, not an operator.
                t if t == op.token()
                    && depth == 0
                    && !matches!(
                        self.tokens.get(i + 1).map(|t| &*t.text),
                        Some("," | ">" | ">>" | ")" | "...")
                    ) =>
                {
                    out.push(start..i);
                    start = i + 1;
                }
                _ => {}
            }
        }
        out.push(start..tokens.end);
        out
    }

    /// The bracket closing the one at `open`, before `end`.
    pub(super) fn closing(&self, open: usize, end: usize) -> Option<usize> {
        let mut depth = 0i32;
        for (i, token) in self.tokens.iter().enumerate().take(end).skip(open) {
            match &*token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        None
    }
}
