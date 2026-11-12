use std::rc::Rc;

use super::{Arg, Context, Env, EvalError, Sema};
use crate::syntax::{TemplateArgument, Tokens};

/// A fold expression's parts: `(pattern op ...)`, `(... op pattern)`,
/// `(pattern op ... op init)` or `(init op ... op pattern)`.
#[derive(Debug, Clone)]
pub(crate) struct Fold {
    pub op: Rc<str>,
    pub pattern: Tokens,
    pub init: Option<Tokens>,
    /// Whether it folds from the right, `(e op ...)`.
    pub right: bool,
}

/// The binary operators a fold expression may fold with.
fn folds_with(op: &str) -> bool {
    matches!(
        op,
        "+" | "-"
            | "*"
            | "/"
            | "%"
            | "^"
            | "&"
            | "|"
            | "="
            | "<"
            | ">"
            | "<<"
            | ">>"
            | "+="
            | "-="
            | "*="
            | "/="
            | "%="
            | "^="
            | "&="
            | "|="
            | "<<="
            | ">>="
            | "=="
            | "!="
            | "<="
            | ">="
            | "&&"
            | "||"
            | ","
            | ".*"
            | "->*"
    )
}

impl Sema {
    /// The fold expression the tokens inside parentheses are, if they are
    /// one.
    pub(crate) fn fold_in(&mut self, inner: Tokens, ctx: &Context) -> Option<Fold> {
        let tokens = &self.tokens;
        let mut depth = 0i32;
        let mut dots = None;
        for i in inner.clone() {
            match &*tokens[i].text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "..." if depth == 0 => {
                    let before = i > inner.start && folds_with(&tokens[i - 1].text);
                    let after = i + 1 < inner.end && folds_with(&tokens[i + 1].text);
                    if (before && (i + 1 == inner.end || after)) || (i == inner.start && after) {
                        dots = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let d = dots?;
        if d == inner.start {
            return Some(Fold {
                op: tokens[d + 1].text.clone(),
                pattern: d + 2..inner.end,
                init: None,
                right: false,
            });
        }
        let op = tokens[d - 1].text.clone();
        let left = inner.start..d - 1;
        if d + 1 == inner.end {
            return Some(Fold {
                op,
                pattern: left,
                init: None,
                right: true,
            });
        }
        let right = d + 2..inner.end;
        let arg = TemplateArgument::Expression(left.clone());
        if !self.packs_in_argument(&arg, ctx).is_empty() {
            Some(Fold {
                op,
                pattern: left,
                init: Some(right),
                right: true,
            })
        } else {
            Some(Fold {
                op,
                pattern: right,
                init: Some(left),
                right: false,
            })
        }
    }

    /// The environments a pack expansion's pattern is read in, one for
    /// each element of the packs it names.
    pub(crate) fn expansion_envs(
        &mut self,
        pattern: Tokens,
        ctx: &Context,
    ) -> Result<Vec<Rc<Env>>, EvalError> {
        let arg = TemplateArgument::Expression(pattern);
        let packs = self.packs_in_argument(&arg, ctx);
        let Some((_, n)) = packs.first().copied() else {
            return Err(EvalError::Dependent);
        };
        let mut out = vec![];
        for k in 0..n {
            let mut env = ctx.env.as_ref().map(|e| (**e).clone()).unwrap_or_default();
            for (p, _) in &packs {
                if let Some(Arg::Pack(items)) = ctx.env.as_ref().and_then(|e| e.get(*p)).cloned()
                    && let Some(item) = items.get(k)
                {
                    env.bindings.insert(*p, item.clone());
                }
            }
            out.push(Rc::new(env));
        }
        Ok(out)
    }
}
