//! What a function's parameters are within its own declaration and body,
//! and the type an `auto` result is deduced as from the function's
//! `return` statements.

use super::{Category, Context, EntityId, EntityKind, EvalError, Sema, Type, TypeId};
use crate::syntax::{Definition, TypeName};

impl Sema {
    /// The declared type of the parameter named `name` of the function
    /// `ctx` is in, if it has one: an error for a pack, whose elements a
    /// type of one cannot stand for.
    pub(crate) fn function_parameter(
        &mut self,
        name: &str,
        ctx: &Context,
    ) -> Option<Result<TypeId, EvalError>> {
        // Past the aliases, constants and locals the body declares before
        // it, a local of the name hiding the parameter.
        let mut function = ctx.scope;
        while self.is_local_alias(function)
            || matches!(self.entity(function).kind, EntityKind::Block)
        {
            let e = self.entity(function);
            if matches!(e.kind, EntityKind::Variable(_)) && *e.name == *name {
                return None;
            }
            match e.parent {
                Some(p) => function = p,
                None => break,
            }
        }
        let EntityKind::Function(f) = &self.entity(function).kind else {
            return None;
        };
        let TypeName::Function(ft) = &*f.ty else {
            return None;
        };
        let p = ft
            .parameters
            .iter()
            .find(|p| p.name.as_deref() == Some(name))?
            .clone();
        if matches!(p.ty, TypeName::Pack(_)) {
            return Some(Err(EvalError::Dependent));
        }
        // The type as the declaration has it, not as an alias the body
        // declares of the same name would make it.
        let own = Context::new(function, ctx.env.clone());
        Some(Ok(self.resolve_type(&p.ty, &own)))
    }

    /// The result type `result` of the function `f` names in `ctx`. An
    /// `auto` one (`auto`, `const auto&`, `auto*`, `auto&&`) is what the
    /// body's first `return` deduces: read here when its operand names
    /// nothing the body declares, else [`Sema::pending_result`] until the
    /// lowering, which knows the body's locals, deduces it.
    pub(crate) fn result_type(&mut self, f: EntityId, result: &TypeName, ctx: &Context) -> TypeId {
        if !placeholder(result) {
            return self.resolve_type(result, ctx);
        }
        let failed = self.intern(Type::Unknown("auto".into()));
        let Some(body) = self.with_body(f) else {
            return failed;
        };
        let EntityKind::Function(func) = &self.entity(body).kind else {
            return failed;
        };
        let Definition::Body(tokens) = func.definition.clone() else {
            return failed;
        };
        let env = self.definition_env(f, body, ctx.env.clone());
        let key = (body, self.env_spelling(env.as_deref()));
        if let Some(t) = self.deduced_results.get(&key) {
            return *t;
        }
        if self.deducing_returns.contains(&body) {
            return self.pending_result();
        }
        let ctx = Context::new(body, env);
        let declared = self.declared_in(tokens.clone());
        let Some((start, end)) = self.returns_in(tokens.clone()).into_iter().next() else {
            return self.intern(Type::Builtin(super::Builtin::Void));
        };
        if start == end {
            return self.intern(Type::Builtin(super::Builtin::Void));
        }
        // A local, or a discarded `if constexpr` branch before it, is
        // the lowering's to see.
        let discards = (tokens.start..start)
            .any(|i| &*self.tokens[i].text == "constexpr" && &*self.tokens[i - 1].text == "if");
        if discards || (start..end).any(|i| declared.contains(&self.tokens[i].text)) {
            return self.pending_result();
        }
        self.deducing_returns.push(body);
        let typed = self.expression_type(start..end, &ctx);
        self.deducing_returns.pop();
        match typed {
            Ok(typed) => self.substitute_placeholder(result, typed, ctx),
            Err(_) => self.pending_result(),
        }
    }

    /// The type an `auto` result has until the lowering deduces it.
    pub(crate) fn pending_result(&mut self) -> TypeId {
        self.intern(Type::Unknown("auto, deduced from the body".into()))
    }

    /// Records the `auto` result of the definition `body` made with `env`,
    /// which the lowering deduced from a `return` of a `value`, or from
    /// none (`void`).
    pub(crate) fn deduce_result(
        &mut self,
        body: EntityId,
        env: Option<std::rc::Rc<super::Env>>,
        result: &TypeName,
        value: Option<(TypeId, Category)>,
    ) -> TypeId {
        let key = (body, self.env_spelling(env.as_deref()));
        let ctx = Context::new(body, env);
        let t = match value {
            Some(value) => self.substitute_placeholder(result, value, ctx),
            None => self.intern(Type::Builtin(super::Builtin::Void)),
        };
        self.deduced_results.insert(key, t);
        t
    }

    /// The template arguments `env` gives the declaration `f`, for its
    /// definition `body`, whose parameters stand for the declaration's.
    fn definition_env(
        &mut self,
        f: EntityId,
        body: EntityId,
        env: Option<std::rc::Rc<super::Env>>,
    ) -> Option<std::rc::Rc<super::Env>> {
        if body != f
            && let (Some(declared), Some(defined), Some(given)) = (
                self.parameters_of(f).map(<[_]>::to_vec),
                self.parameters_of(body).map(<[_]>::to_vec),
                env.clone(),
            )
        {
            let mut e = (*given).clone();
            for (c, d) in declared.iter().zip(defined.iter()) {
                if let Some(a) = given.get(*c).cloned() {
                    e.bindings.insert(*d, a);
                }
            }
            return Some(std::rc::Rc::new(e));
        }
        env
    }

    /// Template arguments spelled in a fixed order with their inline
    /// namespaces, which tells two environments apart even when their
    /// arguments lie in different inline namespaces and spell alike
    /// without them (`N::I::A` and `N::J::A`).
    pub(crate) fn env_spelling(&mut self, env: Option<&super::Env>) -> String {
        let Some(env) = env else {
            return String::new();
        };
        let mut bindings: Vec<_> = env.bindings.iter().map(|(p, a)| (*p, a.clone())).collect();
        bindings.sort_by_key(|(p, _)| *p);
        let was_linkage = std::mem::replace(&mut self.linkage_spellings, true);
        let mut parts = vec![];
        for (_, a) in bindings {
            let a = self.canonical_arg(&a);
            parts.push(self.argument_spelling(&a));
        }
        self.linkage_spellings = was_linkage;
        parts.join(", ")
    }

    /// The names a body declares (its locals, a range-`for`'s variable),
    /// found by their place: a name after a type that a declarator's
    /// punctuation follows.
    fn declared_in(
        &self,
        tokens: crate::syntax::Tokens,
    ) -> std::collections::HashSet<std::rc::Rc<str>> {
        self.declarations_in(tokens)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    /// The names a body declares, each with the token that names it.
    pub(crate) fn declarations_in(
        &self,
        tokens: crate::syntax::Tokens,
    ) -> Vec<(std::rc::Rc<str>, usize)> {
        let mut out = vec![];
        for (i, t) in self
            .tokens
            .iter()
            .enumerate()
            .take(tokens.end.saturating_sub(1))
            .skip(tokens.start + 1)
        {
            if t.kind != crate::TokenKind::Identifier {
                continue;
            }
            let before = &self.tokens[i - 1];
            let after = &*self.tokens[i + 1].text;
            let typed = before.kind == crate::TokenKind::Identifier
                || matches!(
                    &*before.text,
                    ">" | ">>" | "*" | "&" | "&&" | "auto" | "const"
                )
                || crate::is_keyword(&before.text) && before.text.as_ref() != "return";
            if typed && matches!(after, "=" | "{" | "(" | ";" | "," | ":" | "[" | ")") {
                out.push((t.text.clone(), i));
            }
        }
        out
    }

    /// `result` with its `auto` made what a return of `value` deduces.
    pub(crate) fn substitute_placeholder(
        &mut self,
        result: &TypeName,
        (t, category): (TypeId, Category),
        ctx: Context,
    ) -> TypeId {
        match result {
            TypeName::Auto => self.decay(t),
            TypeName::Qualified(q, inner) => {
                let inner = self.substitute_placeholder(inner, (t, category), ctx);
                self.intern(Type::Qualified {
                    inner,
                    constant: q.constant,
                    volatile: q.volatile,
                })
            }
            // `auto&`, `const auto&`: a reference to the value's type,
            // qualified as written.
            TypeName::LvalueReference(inner) => {
                let referee = self.referee(inner, t);
                self.intern(Type::LValueReference(referee))
            }
            // `auto&&` forwards: an lvalue's reference, else the value's
            // type made an rvalue reference.
            TypeName::RvalueReference(inner) => {
                let referee = self.referee(inner, t);
                if matches!(**inner, TypeName::Auto) && category == Category::LValue {
                    self.intern(Type::LValueReference(referee))
                } else {
                    self.intern(Type::RValueReference(referee))
                }
            }
            // `auto*`, `const auto*`: the pointee's type, qualified as
            // written, of a value that must be a pointer.
            TypeName::Pointer(inner) => {
                let d = self.decay(t);
                let c = self.canonical(d);
                match *self.ty(c) {
                    Type::Pointer(pointee) => {
                        let pointee = match &**inner {
                            TypeName::Auto => pointee,
                            other => self.referee(other, pointee),
                        };
                        self.intern(Type::Pointer(pointee))
                    }
                    _ => self.intern(Type::Unknown("auto*".into())),
                }
            }
            other => self.resolve_type(other, &ctx),
        }
    }

    /// What a reference to `auto` (with qualifiers) binds to a value of
    /// type `t`.
    fn referee(&mut self, inner: &TypeName, t: TypeId) -> TypeId {
        match inner {
            TypeName::Qualified(q, _) => self.intern(Type::Qualified {
                inner: t,
                constant: q.constant,
                volatile: q.volatile,
            }),
            _ => t,
        }
    }

    /// The operands of the `return` statements of the body `tokens`
    /// (braces included), outside the lambdas in it: each an empty range
    /// for a `return;`.
    fn returns_in(&self, tokens: crate::syntax::Tokens) -> Vec<(usize, usize)> {
        let mut out = vec![];
        let mut i = tokens.start;
        while i < tokens.end {
            let text = &*self.tokens[i].text;
            if text == "["
                && i > tokens.start
                && !matches!(&*self.tokens[i - 1].text, ")" | "]")
                // After a keyword (`else [&] { ... }`, `return [] { ... }`)
                // as after punctuation; after a name, a subscript.
                && (self.tokens[i - 1].kind != crate::TokenKind::Identifier
                    || crate::is_keyword(&self.tokens[i - 1].text)
                        && &*self.tokens[i - 1].text != "this")
                && let Some(close) = self.matching_token(i, tokens.end)
            {
                // A lambda: its body is a function of its own.
                let mut j = close + 1;
                if j < tokens.end
                    && &*self.tokens[j].text == "("
                    && let Some(c) = self.matching_token(j, tokens.end)
                {
                    j = c + 1;
                }
                while j < tokens.end && &*self.tokens[j].text != "{" && &*self.tokens[j].text != ";"
                {
                    j += 1;
                }
                if j < tokens.end
                    && &*self.tokens[j].text == "{"
                    && let Some(c) = self.matching_token(j, tokens.end)
                {
                    i = c + 1;
                    continue;
                }
            }
            if text == "return" {
                let start = i + 1;
                let mut depth = 0i32;
                let mut j = start;
                while j < tokens.end {
                    match &*self.tokens[j].text {
                        "(" | "[" | "{" => depth += 1,
                        ")" | "]" | "}" => depth -= 1,
                        ";" if depth == 0 => break,
                        _ => {}
                    }
                    j += 1;
                }
                out.push((start, j));
                i = j;
            }
            i += 1;
        }
        out
    }

    /// The bracket closing the one at `open`, before `end`.
    fn matching_token(&self, open: usize, end: usize) -> Option<usize> {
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

/// Whether a result type is a placeholder: `auto` under qualifiers, a
/// reference or a pointer.
fn placeholder(t: &TypeName) -> bool {
    match t {
        TypeName::Auto => true,
        TypeName::Qualified(_, inner)
        | TypeName::LvalueReference(inner)
        | TypeName::RvalueReference(inner)
        | TypeName::Pointer(inner) => placeholder(inner),
        _ => false,
    }
}
