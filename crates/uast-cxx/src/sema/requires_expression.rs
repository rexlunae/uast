//! A requires-expression, `requires (T t) { t + t; typename T::type; }`:
//! true when every requirement in it is well formed for the arguments
//! known here, as C++ checks it.

use std::rc::Rc;

use super::evaluator::Evaluator;
use super::{Arg, Category, Context, EntityKind, EvalError, Found, Sema, Type, TypeId, Value};
use crate::Parser;
use crate::TokenKind;
use crate::syntax::{Operator, Tokens};

type Result<T> = std::result::Result<T, EvalError>;

/// What one requirement came to.
enum Met {
    Yes,
    No,
    /// It names a template parameter whose argument is not known here.
    Dependent,
}

impl Evaluator<'_> {
    /// `requires (parameters) { requirements }`, at `requires`.
    pub(crate) fn requires_expression(&mut self) -> Result<Value> {
        self.expect("requires")?;
        let ctx = self.ctx.clone();
        let mut names: Vec<(Rc<str>, TypeId)> = vec![];
        let mut dependent = false;
        let mut failed = false;
        if self.at("(") {
            let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
            for p in self.sema.split_top(self.pos + 1..close, Operator::Comma) {
                match self.sema.requires_parameter(p, &ctx) {
                    Ok(Some(named)) => names.push(named),
                    Ok(None) => {}
                    Err(EvalError::Dependent) => dependent = true,
                    // A parameter whose type substitution fails: the
                    // expression is false.
                    Err(EvalError::Unknown) => failed = true,
                }
            }
            self.pos = close + 1;
        }
        if !self.at("{") {
            return Err(EvalError::Unknown);
        }
        let close = self.matching(self.pos).ok_or(EvalError::Unknown)?;
        let body = self.pos + 1..close;
        self.pos = close + 1;
        if self.dry {
            return Ok(self.sema.bool_value(true));
        }
        if failed {
            return Ok(self.sema.bool_value(false));
        }
        if dependent {
            return Err(EvalError::Dependent);
        }
        let depth = self.sema.named_types.len();
        self.sema
            .named_types
            .extend(names.into_iter().map(|(n, t)| (ctx.scope, n, t)));
        let met = self.sema.requirements_met(body, &ctx);
        self.sema.named_types.truncate(depth);
        match met {
            Met::Yes => Ok(self.sema.bool_value(true)),
            Met::No => Ok(self.sema.bool_value(false)),
            Met::Dependent => Err(EvalError::Dependent),
        }
    }
}

impl Sema {
    pub(crate) fn bool_value(&mut self, b: bool) -> Value {
        let t = self.intern(Type::Builtin(super::Builtin::Bool));
        Value::Integer(b as i128, t)
    }

    /// A parameter of a requires-expression, `const T& t`: its name and
    /// type. `Ok(None)` for one without a name.
    fn requires_parameter(
        &mut self,
        p: Tokens,
        ctx: &Context,
    ) -> Result<Option<(Rc<str>, TypeId)>> {
        if p.is_empty() {
            return Ok(None);
        }
        let last = &self.tokens[p.end - 1];
        let (ty, name) = if last.kind == TokenKind::Identifier && p.len() > 1 {
            (p.start..p.end - 1, Some(last.text.clone()))
        } else {
            (p.clone(), None)
        };
        let t = Parser::type_in(&self.tokens, ty).ok_or(EvalError::Unknown)?;
        let t = self.resolve_type(&t, ctx);
        let t = self.checked_type(t)?;
        // A reference parameter names an object of the referenced type.
        let t = self.canonical(t);
        let t = self.remove_reference(t);
        Ok(name.map(|n| (n, t)))
    }

    fn checked_type(&mut self, t: TypeId) -> Result<TypeId> {
        if self.is_dependent(t) {
            return Err(EvalError::Dependent);
        }
        if self.type_failed(t) {
            return Err(EvalError::Unknown);
        }
        Ok(t)
    }

    /// The ranges between `sep`s outside brackets.
    fn split_on(&self, tokens: Tokens, sep: &str) -> Vec<Tokens> {
        let mut out = vec![];
        let mut depth = 0i32;
        let mut start = tokens.start;
        for i in tokens.clone() {
            match &*self.tokens[i].text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                t if t == sep && depth == 0 => {
                    out.push(start..i);
                    start = i + 1;
                }
                _ => {}
            }
        }
        if start < tokens.end {
            out.push(start..tokens.end);
        }
        out
    }

    /// Whether every requirement of a requires-expression's body holds.
    fn requirements_met(&mut self, body: Tokens, ctx: &Context) -> Met {
        let mut dependent = false;
        for r in self.split_on(body, ";") {
            if r.is_empty() {
                continue;
            }
            match self.requirement(r, ctx) {
                Met::Yes => {}
                Met::No => return Met::No,
                Met::Dependent => dependent = true,
            }
        }
        if dependent { Met::Dependent } else { Met::Yes }
    }

    fn requirement(&mut self, r: Tokens, ctx: &Context) -> Met {
        let first = self.tokens[r.start].text.clone();
        match &*first {
            // A type requirement: `typename T::type`.
            "typename" => {
                let Some(t) = Parser::type_in(&self.tokens, r.start + 1..r.end) else {
                    return Met::No;
                };
                let t = self.resolve_type(&t, ctx);
                met(self.checked_type(t).map(|_| ()))
            }
            // A nested requirement: `requires C<T>`.
            "requires" => {
                if self.holds_constraint(r.start + 1..r.end, ctx) {
                    Met::Yes
                } else {
                    Met::No
                }
            }
            // A compound requirement: `{ e } noexcept -> C<A>`.
            "{" => {
                let Some(close) = self.closing_brace(r.clone()) else {
                    return Met::No;
                };
                let typed = self.expression_type(r.start + 1..close, ctx);
                let (t, category) = match typed {
                    Ok(t) => t,
                    Err(e) => return met(Err(e)),
                };
                let mut at = close + 1;
                if at < r.end && self.tokens[at].is("noexcept") {
                    at += 1;
                }
                if at < r.end && self.tokens[at].is("->") {
                    let t = match category {
                        Category::LValue => self.intern(Type::LValueReference(t)),
                        Category::XValue => self.intern(Type::RValueReference(t)),
                        Category::PRValue => t,
                    };
                    return self.type_constraint(at + 1..r.end, Arg::Type(t), ctx);
                }
                Met::Yes
            }
            // A simple requirement: an expression that must be valid.
            _ => met(self.expression_type(r, ctx).map(|_| ())),
        }
    }

    fn closing_brace(&self, r: Tokens) -> Option<usize> {
        let mut depth = 0;
        for i in r {
            match &*self.tokens[i].text {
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

    /// Whether the type-constraint `C<A...>` a template parameter was
    /// declared with holds for its argument `t`: whether `C<t, A...>` is
    /// satisfied, or `t` is not known yet.
    ///
    /// The concept is named where the template is declared, `outer`, as
    /// the parameter's own name is in scope in the template (`template
    /// <C C>`); its arguments are read in the template, `ctx`.
    pub(crate) fn type_constraint_holds(
        &mut self,
        tokens: Tokens,
        t: Arg,
        ctx: &Context,
        outer: &Context,
    ) -> bool {
        !matches!(self.type_constraint_in(tokens, t, ctx, outer), Met::No)
    }

    /// `C<A...>` after `->`: whether `C<t, A...>` is satisfied.
    fn type_constraint(&mut self, tokens: Tokens, t: Arg, ctx: &Context) -> Met {
        self.type_constraint_in(tokens, t, ctx, ctx)
    }

    /// [`type_constraint`](Self::type_constraint), with the concept named
    /// in `outer` and its arguments read in `ctx`.
    fn type_constraint_in(
        &mut self,
        tokens: Tokens,
        t: Arg,
        ctx: &Context,
        outer: &Context,
    ) -> Met {
        let mut ev = Evaluator {
            sema: self,
            pos: tokens.start,
            end: tokens.end,
            ctx: outer.clone(),
            locals: Rc::default(),
            dry: false,
            this: None,
        };
        let Ok(mut name) = ev.read_name() else {
            return Met::No;
        };
        if ev.pos != tokens.end {
            return Met::No;
        }
        let mut written = name.parts.last_mut().and_then(|p| p.arguments.take());
        // Its arguments are read where the template's parameters are seen
        // (`C<U*>`, `U` an earlier parameter), as types or expressions.
        if written.is_some() && ctx.scope != outer.scope {
            let mut inner = Evaluator {
                sema: self,
                pos: tokens.start,
                end: tokens.end,
                ctx: ctx.clone(),
                locals: Rc::default(),
                dry: false,
                this: None,
            };
            if let Ok(mut n) = inner.read_name()
                && inner.pos == tokens.end
                && let Some(w) = n.parts.last_mut().and_then(|p| p.arguments.take())
            {
                written = Some(w);
            }
        }
        let Some((Found::Entity(concept), _)) = self.resolve_name(&name, outer) else {
            return Met::No;
        };
        if !matches!(self.entity(concept).kind, EntityKind::Concept) {
            return Met::No;
        }
        let mut args = vec![t];
        if let Some(w) = written {
            args.extend(self.resolve_arguments(&w, ctx));
        }
        match self.concept_value(concept, &args) {
            Ok(v) if v.integer().is_some_and(|i| i != 0) => Met::Yes,
            Ok(_) => Met::No,
            Err(e) => met(Err(e)),
        }
    }
}

fn met(r: Result<()>) -> Met {
    match r {
        Ok(()) => Met::Yes,
        Err(EvalError::Dependent) => Met::Dependent,
        Err(EvalError::Unknown) => Met::No,
    }
}
