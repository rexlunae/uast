//! Parameter packs: a function template's pack parameter is one parameter
//! for each element its arguments deduce, and a pack expansion `p...` in
//! a call's arguments is its pattern once for each element, the packs it
//! names standing for that element.

use std::rc::Rc;

use uast_semantic::Statement;

use super::body::Result;
use super::conversions::constant;
use super::{Body, Expansion, Local, LowerError, Operand, Scope};
use crate::sema::{Arg, Builtin, Context, EntityId, TypeId};
use crate::syntax::{Parameter, TemplateArgument, Tokens, TypeName};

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
