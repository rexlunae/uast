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
        let EntityKind::Function(f) = &self.entity(ctx.scope).kind else {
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
        Some(Ok(self.resolve_type(&p.ty, ctx)))
    }

    /// The result type `result` of the function `f` names in `ctx`: an
    /// `auto` one (`auto`, `const auto&`, `auto*`, `auto&&`) deduced from
    /// the first of its `return` statements whose operand has a type.
    pub(crate) fn result_type(&mut self, f: EntityId, result: &TypeName, ctx: &Context) -> TypeId {
        if !placeholder(result) {
            return self.resolve_type(result, ctx);
        }
        let failed = self.intern(Type::Unknown("auto".into()));
        if self.deducing_returns.contains(&f) {
            return failed;
        }
        let Some(body) = self.with_body(f) else {
            return failed;
        };
        let EntityKind::Function(func) = &self.entity(body).kind else {
            return failed;
        };
        let Definition::Body(tokens) = func.definition.clone() else {
            return failed;
        };
        // The definition's template parameters stand for the
        // declaration's.
        let mut env = ctx.env.clone();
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
            env = Some(std::rc::Rc::new(e));
        }
        let ctx = Context::new(body, env);
        self.deducing_returns.push(f);
        let mut deduced = None;
        for (start, end) in self.returns_in(tokens) {
            if start == end {
                let void = self.intern(Type::Builtin(super::Builtin::Void));
                deduced = Some((void, Category::PRValue));
                break;
            }
            if let Ok(typed) = self.expression_type(start..end, &ctx) {
                deduced = Some(typed);
                break;
            }
        }
        self.deducing_returns.pop();
        let Some(deduced) = deduced else {
            return failed;
        };
        let deduced = match deduced {
            (t, _) if matches!(self.ty(t), Type::Builtin(super::Builtin::Void)) => {
                return t;
            }
            d => d,
        };
        self.substitute_placeholder(result, deduced, ctx.clone())
    }

    /// `result` with its `auto` made what a return of `value` deduces.
    fn substitute_placeholder(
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
            TypeName::Pointer(_) => self.decay(t),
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
                && self.tokens[i - 1].kind != crate::TokenKind::Identifier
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
        for i in open..end {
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
