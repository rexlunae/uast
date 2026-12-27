//! Translation units lowered together, as a linker joins them: a function
//! or variable with external linkage that one unit declares and another
//! defines is the defining unit's, under one name in the program.
//!
//! Each unit keeps its own [`Sema`](crate::sema::Sema), and one is lowered
//! at a time: [`ProgramLowering::in_unit`] makes another unit the current
//! one for a while. Declarations are matched across units by their linkage
//! spelling: qualified name and parameter types, or the bare name of one
//! with C linkage.

use std::collections::HashMap;
use std::rc::Rc;

use super::linked_arg::LinkedArg;
use super::linked_type::LinkedType;
use super::{LowerError, ProgramLowering};
use crate::sema::{Arg, EntityId, EntityKind, Env, Type, TypeId, Value};
use crate::syntax::Definition;

type Result<T> = std::result::Result<T, LowerError>;

impl ProgramLowering<'_> {
    /// Runs `f` with unit `unit` current, then makes the unit current
    /// before current again. An error from within is placed in `unit`.
    pub(crate) fn in_unit<T>(
        &mut self,
        unit: usize,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        if unit == self.unit {
            return f(self);
        }
        let was = self.unit;
        self.switch_to(unit);
        let r = f(self);
        self.switch_to(was);
        r.map_err(|e| e.in_unit(unit))
    }

    fn switch_to(&mut self, unit: usize) {
        let incoming = self.parked[unit].take().expect("a unit parked");
        let outgoing = std::mem::replace(&mut self.sema, incoming);
        self.parked[self.unit] = Some(outgoing);
        self.unit = unit;
    }

    /// Whether more than one unit is lowered.
    fn linked(&self) -> bool {
        self.parked.len() > 1
    }

    /// Whether declaration `e` is reached from the unit only through an
    /// anonymous namespace or a function's body: it has no linkage.
    fn unit_local(&mut self, e: EntityId) -> bool {
        let mut current = self.sema.entity(e).parent;
        while let Some(c) = current {
            match &self.sema.entity(c).kind {
                EntityKind::Namespace { .. } if self.sema.entity(c).name.is_empty() => {
                    return true;
                }
                EntityKind::Function(_) => return true,
                _ => {}
            }
            current = self.sema.entity(c).parent;
        }
        false
    }

    /// Whether `e` is in an `extern "C"` block.
    fn has_c_linkage(&self, e: EntityId) -> bool {
        self.sema.c_linkage(e)
    }

    /// Whether `e`'s parent is a namespace, the unit, or a linkage block.
    fn at_namespace_scope(&self, e: EntityId) -> bool {
        self.sema.entity(e).parent.is_some_and(|p| {
            matches!(
                self.sema.entity(p).kind,
                EntityKind::Namespace { .. } | EntityKind::Unit | EntityKind::Linkage(_)
            )
        })
    }

    /// The spelling another unit's declaration of function `f` matches by,
    /// when `f` has external linkage and is not a template's.
    pub(crate) fn function_linkage(&mut self, f: EntityId) -> Option<String> {
        let EntityKind::Function(func) = self.sema.entity(f).kind.clone() else {
            return None;
        };
        if func.parameters.is_some() || self.sema.in_template_pattern(f) || self.unit_local(f) {
            return None;
        }
        let namespace_scope = self.at_namespace_scope(f);
        if namespace_scope {
            // A redeclaration has the linkage the first declaration gives:
            // `static`, or `extern "C"`.
            let signature = self.sema.signature(f);
            let mut redeclarations = vec![f];
            for g in self.namespace_redeclarations(f) {
                if matches!(self.sema.entity(g).kind, EntityKind::Function(_))
                    && self.sema.signature(g) == signature
                {
                    redeclarations.push(g);
                }
            }
            let is_static = |s: &crate::sema::Sema, g: EntityId| matches!(&s.entity(g).kind, EntityKind::Function(h) if h.is_static);
            if redeclarations.iter().any(|g| is_static(self.sema, *g)) {
                return None;
            }
            if redeclarations.iter().any(|g| self.has_c_linkage(*g)) {
                return Some(format!("c {}", self.sema.entity(f).name));
            }
        }
        let spelling = if self.sema.is_hidden_friend(f) {
            self.sema.friend_spelling(f)
        } else {
            self.sema.linkage_spelling(f)
        };
        let signature = self.sema.signature(f)?;
        Some(format!("fn {spelling} {signature:?}"))
    }

    /// Whether function `f`'s symbol is C's: it has C linkage (on it or on
    /// a same-signature redeclaration) or an explicit C `asm("...")` label.
    pub(crate) fn c_abi(&mut self, f: EntityId) -> bool {
        if self.sema.c_linkage(f) {
            return true;
        }
        if self.at_namespace_scope(f)
            && let Some(signature) = self.sema.signature(f)
        {
            for g in self.namespace_redeclarations(f) {
                if self.sema.c_linkage(g) && self.sema.signature(g).as_ref() == Some(&signature) {
                    return true;
                }
            }
        }
        self.c_asm_label(f).is_some()
    }

    /// The unmangled C `asm("...")` symbol label of namespace-scope
    /// declaration `f` or any matching same-signature redeclaration in the
    /// same namespace (as glibc's `<string.h>` and `<wchar.h>` write for their
    /// `extern "C++"` overloads of `strrchr`, `memchr`, etc.).
    pub(crate) fn c_asm_label(&mut self, f: EntityId) -> Option<String> {
        let asm_of = |sema: &crate::sema::Sema, e: EntityId| -> Option<String> {
            let entity = sema.entity(e);
            let at_ns = entity.parent.is_some_and(|p| {
                matches!(
                    sema.entity(p).kind,
                    EntityKind::Namespace { .. } | EntityKind::Unit | EntityKind::Linkage(_)
                )
            });
            if !at_ns {
                return None;
            }
            match &entity.kind {
                EntityKind::Function(func) => func
                    .asm_label
                    .as_deref()
                    .filter(|s| !s.is_empty() && !s.starts_with("_Z") && !s.starts_with('?'))
                    .map(str::to_string),
                _ => None,
            }
        };
        if let Some(label) = asm_of(self.sema, f) {
            return Some(label);
        }
        let sig = self.sema.signature(f)?;
        for g in self.namespace_redeclarations(f) {
            if let Some(label) = asm_of(self.sema, g)
                && self.sema.signature(g).as_ref() == Some(&sig)
            {
                return Some(label);
            }
        }
        None
    }

    /// The spelling another unit's declaration of function template `f`
    /// matches by (for explicitly instantiated templates defined in another
    /// translation unit), when `f` has external linkage and is not inside a
    /// class template pattern.
    pub(crate) fn function_template_linkage(&mut self, f: EntityId) -> Option<String> {
        let EntityKind::Function(func) = self.sema.entity(f).kind.clone() else {
            return None;
        };
        func.parameters?;
        if self
            .sema
            .entity(f)
            .parent
            .is_some_and(|p| self.sema.in_template_pattern(p))
            || self.unit_local(f)
        {
            return None;
        }
        let identity = self.template_identity(f)?;
        if self.at_namespace_scope(f) {
            // A redeclaration inherits `static` internal linkage from any
            // matching earlier declaration of the same function template.
            let mut redeclarations = vec![f];
            for g in self.namespace_redeclarations(f) {
                if matches!(self.sema.entity(g).kind, EntityKind::Function(_))
                    && self.template_identity(g).as_deref() == Some(identity.as_str())
                {
                    redeclarations.push(g);
                }
            }
            let is_static = |s: &crate::sema::Sema, g: EntityId| matches!(&s.entity(g).kind, EntityKind::Function(h) if h.is_static);
            if redeclarations.iter().any(|g| is_static(self.sema, *g)) {
                return None;
            }
        }
        let spelling = if self.sema.is_hidden_friend(f) {
            self.sema.friend_spelling(f)
        } else {
            self.sema.linkage_spelling(f)
        };
        Some(format!("tpl {spelling} {identity}"))
    }

    /// Position-normalized identity of function template `f`: its template
    /// parameter kinds/types/packs/constraints, return type, ordinary function
    /// signature, template-head `requires` constraint, and trailing `requires`
    /// constraint, independent of template and function parameter names.
    fn template_identity(&mut self, f: EntityId) -> Option<String> {
        let EntityKind::Function(func) = self.sema.entity(f).kind.clone() else {
            return None;
        };
        let params = func.parameters?;
        let crate::syntax::TypeName::Function(ft) = &*func.ty else {
            return None;
        };
        let tpl_params: Vec<(String, usize)> = params
            .iter()
            .enumerate()
            .filter_map(|(idx, p)| {
                let name = self.sema.entity(*p).name.to_string();
                (!name.is_empty()).then_some((name, idx))
            })
            .collect();
        let fn_params: Vec<(String, usize)> = ft
            .parameters
            .iter()
            .enumerate()
            .filter_map(|(idx, p)| {
                let name = p.name.as_deref()?;
                (!name.is_empty()).then_some((name.to_string(), idx))
            })
            .collect();
        let ctx = self.sema.context_of(f);
        let was = std::mem::replace(&mut self.sema.parameters_by_place, true);
        let mut tpl_parts = Vec::with_capacity(params.len());
        for (idx, p) in params.iter().enumerate() {
            // Inside template parameter `idx`'s own type-constraint or type,
            // only earlier template parameters (`0..idx`) are in scope.
            let prior_tpl: Vec<(String, usize)> = tpl_params
                .iter()
                .filter(|(_, i)| *i < idx)
                .cloned()
                .collect();
            let EntityKind::TemplateParameter(tp) = self.sema.entity(*p).kind.clone() else {
                self.sema.parameters_by_place = was;
                return None;
            };
            let kind = match tp.kind {
                crate::sema::ParameterKind::Type => {
                    let constraint = self
                        .sema
                        .type_constraints
                        .get(p)
                        .cloned()
                        .map(|r| normalize_type_constraint(self.sema, ctx.scope, r, &prior_tpl))
                        .unwrap_or_default();
                    format!("T({constraint})")
                }
                crate::sema::ParameterKind::Value => {
                    let ty = tp
                        .ty
                        .as_ref()
                        .map(|t| {
                            let resolved = self.sema.resolve_type(t, &ctx);
                            let c = self.sema.canonical(resolved);
                            let u = self.sema.unqualified(c);
                            self.spell_identity_type(u, ctx.scope, &prior_tpl, &[])
                        })
                        .unwrap_or_default();
                    format!("V({ty})")
                }
                crate::sema::ParameterKind::Template => {
                    let arity = self.sema.entity(*p).children.len();
                    format!("TT({arity})")
                }
            };
            if tp.pack {
                tpl_parts.push(format!("{kind}..."));
            } else {
                tpl_parts.push(kind);
            }
        }
        let ret_ty = self.sema.resolve_type(&ft.result, &ctx);
        let ret_ty = self.sema.canonical(ret_ty);
        let ret = self.spell_identity_type(ret_ty, ctx.scope, &tpl_params, &fn_params);
        let mut param_types = Vec::with_capacity(ft.parameters.len());
        for (idx, p) in ft.parameters.iter().enumerate() {
            let t = self.sema.resolve_type(&p.ty, &ctx);
            let t = self.sema.canonical(t);
            let t = self.sema.unqualified(t);
            let t = match self.sema.ty(t).clone() {
                crate::sema::Type::ConstantArray { element, .. }
                | crate::sema::Type::IncompleteArray(element) => {
                    self.sema.intern(crate::sema::Type::Pointer(element))
                }
                crate::sema::Type::Function { .. } => {
                    self.sema.intern(crate::sema::Type::Pointer(t))
                }
                _ => t,
            };
            let prior_fn: Vec<(String, usize)> = fn_params
                .iter()
                .filter(|(_, i)| *i < idx)
                .cloned()
                .collect();
            param_types.push(self.spell_identity_type(t, ctx.scope, &tpl_params, &prior_fn));
        }
        self.sema.parameters_by_place = was;
        let qualifiers = format!("{:?} {:?}", ft.qualifiers, ft.reference);
        let head_requires = self
            .sema
            .constraints
            .get(&f)
            .cloned()
            .map(|r| normalize_token_range(self.sema, ctx.scope, r, &tpl_params, &[]))
            .unwrap_or_default();
        let trailing_requires = func
            .trailing_requires
            .as_ref()
            .map(|r| {
                normalize_token_range(self.sema, ctx.scope, r.clone(), &tpl_params, &fn_params)
            })
            .unwrap_or_default();
        Some(format!(
            "<{}> -> {ret} ({param_types:?}, {}, {qualifiers}) req({head_requires}) treq({trailing_requires})",
            tpl_parts.join(","),
            ft.variadic,
        ))
    }

    /// Spells `ty` for template linkage identity, normalizing bound template
    /// and function parameter names inside dependent expressions (`decltype`,
    /// dependent array bounds, dependent template arguments) while keeping
    /// non-parameter names distinct.
    fn spell_identity_type(
        &mut self,
        ty: crate::sema::TypeId,
        scope: EntityId,
        tpl_params: &[(String, usize)],
        fn_params: &[(String, usize)],
    ) -> String {
        let ty = self.sema.canonical(ty);
        match self.sema.ty(ty).clone() {
            crate::sema::Type::Decltype(s) | crate::sema::Type::Unknown(s) => {
                normalize_expr_text(self.sema, scope, &s, tpl_params, fn_params)
            }
            crate::sema::Type::Qualified {
                inner,
                constant,
                volatile,
            } => format!(
                "qual({constant},{volatile},{})",
                self.spell_identity_type(inner, scope, tpl_params, fn_params)
            ),
            crate::sema::Type::Pointer(inner) => format!(
                "ptr({})",
                self.spell_identity_type(inner, scope, tpl_params, fn_params)
            ),
            crate::sema::Type::LValueReference(inner) => format!(
                "lref({})",
                self.spell_identity_type(inner, scope, tpl_params, fn_params)
            ),
            crate::sema::Type::RValueReference(inner) => format!(
                "rref({})",
                self.spell_identity_type(inner, scope, tpl_params, fn_params)
            ),
            crate::sema::Type::MemberPointer { class, pointee } => format!(
                "mptr({},{})",
                self.spell_identity_type(class, scope, tpl_params, fn_params),
                self.spell_identity_type(pointee, scope, tpl_params, fn_params)
            ),
            crate::sema::Type::ConstantArray { element, size } => format!(
                "arr({},{size})",
                self.spell_identity_type(element, scope, tpl_params, fn_params)
            ),
            crate::sema::Type::IncompleteArray(element) => format!(
                "arr({})",
                self.spell_identity_type(element, scope, tpl_params, fn_params)
            ),
            crate::sema::Type::DependentArray { element, size } => format!(
                "darr({},{})",
                self.spell_identity_type(element, scope, tpl_params, fn_params),
                normalize_token_range(self.sema, scope, size, tpl_params, fn_params)
            ),
            crate::sema::Type::Specialization {
                template,
                arguments,
                ..
            } => {
                let name = self.sema.qualified_spelling(template);
                let args = self.spell_identity_args(&arguments, scope, tpl_params, fn_params);
                format!("spec({name}<{args}>)")
            }
            crate::sema::Type::DependentName {
                qualifier,
                name,
                arguments,
            } => {
                let q = self.spell_identity_type(qualifier, scope, tpl_params, fn_params);
                match arguments {
                    Some(a) => {
                        let a = self.spell_identity_args(&a, scope, tpl_params, fn_params);
                        format!("dep({q}::{name}<{a}>)")
                    }
                    None => format!("dep({q}::{name})"),
                }
            }
            crate::sema::Type::Function {
                result,
                parameters,
                variadic,
            } => {
                let r = self.spell_identity_type(result, scope, tpl_params, fn_params);
                let ps: Vec<String> = parameters
                    .iter()
                    .map(|p| self.spell_identity_type(*p, scope, tpl_params, fn_params))
                    .collect();
                format!("fn({r};{};{variadic})", ps.join(","))
            }
            crate::sema::Type::Atomic(inner) => format!(
                "atomic({})",
                self.spell_identity_type(inner, scope, tpl_params, fn_params)
            ),
            crate::sema::Type::Vector { element, bytes } => format!(
                "vec({},{bytes})",
                self.spell_identity_type(element, scope, tpl_params, fn_params)
            ),
            _ => self.sema.spelling(ty),
        }
    }

    fn spell_identity_args(
        &mut self,
        args: &[crate::sema::Arg],
        scope: EntityId,
        tpl_params: &[(String, usize)],
        fn_params: &[(String, usize)],
    ) -> String {
        args.iter()
            .map(|a| match a {
                crate::sema::Arg::Type(t) => {
                    self.spell_identity_type(*t, scope, tpl_params, fn_params)
                }
                crate::sema::Arg::Dependent(tokens, _) => {
                    normalize_token_range(self.sema, scope, tokens.clone(), tpl_params, fn_params)
                }
                crate::sema::Arg::Pack(items) => {
                    format!(
                        "[{}]",
                        self.spell_identity_args(items, scope, tpl_params, fn_params)
                    )
                }
                other => self.sema.argument_spelling(other),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The spelling another unit's declaration of variable `e` matches by,
    /// when `e` has external linkage and more than one unit is lowered.
    pub(crate) fn variable_linkage(&mut self, e: EntityId) -> Option<String> {
        if !self.linked() {
            return None;
        }
        let EntityKind::Variable(v) = self.sema.entity(e).kind.clone() else {
            return None;
        };
        if v.parameters.is_some()
            || v.constexpr
            || self.sema.in_template_pattern(e)
            || self.unit_local(e)
        {
            return None;
        }
        let parent = self.sema.entity(e).parent?;
        let external = match self.sema.entity(parent).kind {
            EntityKind::Namespace { .. } | EntityKind::Unit | EntityKind::Linkage(_) => {
                // The first declaration gives the linkage, which the later
                // ones keep: `static`, or `const` (not `volatile`) and
                // neither `extern` nor `inline`, is the unit's own.
                let first = self
                    .variable_redeclarations(e)
                    .into_iter()
                    .chain([e])
                    .min()
                    .unwrap_or(e);
                let EntityKind::Variable(w) = self.sema.entity(first).kind.clone() else {
                    return None;
                };
                !w.is_static && (w.is_extern || w.is_inline || !self.is_const_object(first))
            }
            EntityKind::Record(_) => v.is_static,
            _ => false,
        };
        if !external {
            return None;
        }
        if self.at_namespace_scope(e)
            && (self.has_c_linkage(e)
                || self
                    .variable_redeclarations(e)
                    .into_iter()
                    .any(|d| self.has_c_linkage(d)))
        {
            return Some(format!("c {}", self.sema.entity(e).name));
        }
        Some(format!("var {}", self.sema.linkage_spelling(e)))
    }

    /// `Some` when variable template `e`'s specializations have external
    /// linkage and more than one unit is lowered: when it is not `static`
    /// and not reached through an anonymous namespace or a function.
    pub(crate) fn specialization_linkage(&mut self, e: EntityId) -> Option<()> {
        if !self.linked() || self.unit_local(e) {
            return None;
        }
        let parent = self.sema.entity(e).parent?;
        let external = match self.sema.entity(parent).kind {
            EntityKind::Namespace { .. } | EntityKind::Unit | EntityKind::Linkage(_) => {
                // The first declaration gives the linkage. A `const`
                // variable template is not the unit's own, as a `const`
                // variable is: that rule is for variables not templates.
                let first = self
                    .variable_redeclarations(e)
                    .into_iter()
                    .chain([e])
                    .min()
                    .unwrap_or(e);
                !matches!(&self.sema.entity(first).kind, EntityKind::Variable(w) if w.is_static)
            }
            EntityKind::Record(_) => true,
            _ => false,
        };
        external.then_some(())
    }

    /// Whether a template argument names a class, enumeration or template
    /// of the unit's own, at any depth: one reached only through an
    /// anonymous namespace or a function. An unnamed class given a name by
    /// a typedef is not, unless it is reached so.
    pub(crate) fn arguments_unit_local(&mut self, args: &[crate::sema::Arg]) -> bool {
        use crate::sema::Arg;
        args.iter().any(|a| match a {
            Arg::Type(t) => self.type_unit_local(*t),
            Arg::Template(e) => self.unit_local(*e),
            // A value is not, even an enumerator of a unit's own
            // enumeration: GCC and Clang both give `slot<Tag::value>`
            // one object across units then, mangling the value with its
            // type yet linking it weakly.
            Arg::Pack(items) => self.arguments_unit_local(items),
            _ => false,
        })
    }

    /// Whether class or enumeration `e` is the unit's own: reached only
    /// through an anonymous namespace or a function, or unnamed at
    /// namespace scope with no typedef naming it.
    fn type_declaration_unit_local(&mut self, e: EntityId) -> bool {
        if self.unit_local(e) {
            return true;
        }
        let entity = self.sema.entity(e);
        if !entity.name.is_empty() || self.sema.unnamed.contains_key(&e) {
            return false;
        }
        let Some(parent) = entity.parent else {
            return false;
        };
        if !self.at_namespace_scope(e) {
            return false;
        }
        let siblings = self.sema.entity(parent).children.clone();
        !siblings.into_iter().any(|c| {
            matches!(&self.sema.entity(c).kind, EntityKind::Alias(a) if a.parameters.is_none())
                && self.sema.alias_type(c).is_some_and(|t| {
                    let t = self.sema.canonical(t);
                    matches!(self.sema.ty(t), crate::sema::Type::Record(r) | crate::sema::Type::Enum(r) if *r == e)
                })
        })
    }

    /// [`arguments_unit_local`](Self::arguments_unit_local) for type `t`.
    fn type_unit_local(&mut self, t: crate::sema::TypeId) -> bool {
        use crate::sema::Type;
        match self.sema.ty(t).clone() {
            Type::Qualified { inner: t, .. }
            | Type::Pointer(t)
            | Type::LValueReference(t)
            | Type::RValueReference(t)
            | Type::ConstantArray { element: t, .. }
            | Type::IncompleteArray(t)
            | Type::Atomic(t)
            | Type::Typedef { underlying: t, .. }
            | Type::Elaborated { named: t, .. }
            | Type::Substituted { replacement: t, .. } => self.type_unit_local(t),
            Type::MemberPointer { class, pointee } => {
                self.type_unit_local(class) || self.type_unit_local(pointee)
            }
            Type::Function {
                result, parameters, ..
            } => {
                self.type_unit_local(result) || parameters.iter().any(|p| self.type_unit_local(*p))
            }
            Type::Record(e) => {
                let arguments = match &self.sema.entity(e).kind {
                    EntityKind::Record(r) => r.arguments.clone(),
                    _ => None,
                };
                self.type_declaration_unit_local(e)
                    || arguments.is_some_and(|args| self.arguments_unit_local(&args))
            }
            Type::Enum(e) => self.type_declaration_unit_local(e),
            Type::Specialization {
                template,
                arguments,
                aliased,
            } => {
                self.unit_local(template)
                    || self.arguments_unit_local(&arguments)
                    || aliased.is_some_and(|t| self.type_unit_local(t))
            }
            _ => false,
        }
    }

    /// The other declarations of namespace-scope variable `e` in its
    /// namespace.
    fn variable_redeclarations(&mut self, e: EntityId) -> Vec<EntityId> {
        self.namespace_redeclarations(e)
            .into_iter()
            .filter(|d| matches!(self.sema.entity(*d).kind, EntityKind::Variable(_)))
            .collect()
    }

    /// The other declarations of namespace-scope `e`'s name in its
    /// namespace, `extern "C"` blocks seen through.
    pub(crate) fn namespace_redeclarations(&mut self, e: EntityId) -> Vec<EntityId> {
        let name = self.sema.entity(e).name.clone();
        let mut scope = self.sema.entity(e).parent;
        while let Some(s) = scope
            && matches!(self.sema.entity(s).kind, EntityKind::Linkage(_))
        {
            scope = self.sema.entity(s).parent;
        }
        let Some(scope) = scope else {
            return vec![];
        };
        let mut out = vec![];
        for d in self.sema.lookup_in(scope, &name) {
            for d in self.sema.follow(d) {
                if d != e && !out.contains(&d) {
                    out.push(d);
                }
            }
        }
        out
    }

    /// Whether variable `e`'s type is `const` and not `volatile`, or an
    /// array of such.
    fn is_const_object(&mut self, e: EntityId) -> bool {
        let t = self.sema.declared_type(e);
        let mut t = self.sema.canonical(t);
        loop {
            match self.sema.ty(t).clone() {
                Type::Qualified {
                    constant, volatile, ..
                } => return constant && !volatile,
                Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                    t = element;
                }
                _ => return false,
            }
        }
    }

    /// Whether variable `e` is one at namespace scope with external C++
    /// linkage that this unit only declares (`extern int n;`, with no
    /// declaration of it here that defines it): another unit has to
    /// define it. One with C linkage is the C library's, as a function
    /// with C linkage is.
    pub(crate) fn declared_only(&mut self, e: EntityId) -> bool {
        let EntityKind::Variable(v) = self.sema.entity(e).kind.clone() else {
            return false;
        };
        if !self.at_namespace_scope(e)
            || !v.is_extern
            || v.constexpr
            || self.has_c_linkage(e)
            || self.unit_local(e)
            || self.sema.in_template_pattern(e)
        {
            return false;
        }
        let redeclarations = self.variable_redeclarations(e);
        !std::iter::once(e)
            .chain(redeclarations)
            .any(|d| self.defines_here(d))
    }

    /// Whether this unit defines variable `e`: it has an initializer or a
    /// definition outside its class or namespace, or, at namespace scope,
    /// it is not declared `extern`. A redeclaration that defines it is
    /// found by its own linkage spelling.
    pub(crate) fn defines_here(&mut self, e: EntityId) -> bool {
        let EntityKind::Variable(v) = self.sema.entity(e).kind.clone() else {
            return false;
        };
        v.initializer.is_some()
            || v.defined_outside.is_some()
            || self.at_namespace_scope(e) && !v.is_extern
    }

    /// The declarations in the current unit with external linkage, by
    /// their linkage spelling.
    fn linkage_index(&mut self) -> &HashMap<String, Vec<EntityId>> {
        if self.linkage[self.unit].is_none() {
            let mut index: HashMap<String, Vec<EntityId>> = HashMap::new();
            for i in 0..self.sema.entities.len() {
                let e = EntityId(i as u32);
                let spelling = match &self.sema.entity(e).kind {
                    EntityKind::Function(_) => self
                        .function_linkage(e)
                        .or_else(|| self.function_template_linkage(e)),
                    EntityKind::Variable(_) => self.variable_linkage(e),
                    _ => None,
                };
                if let Some(s) = spelling {
                    index.entry(s).or_default().push(e);
                }
            }
            self.linkage[self.unit] = Some(index);
        }
        self.linkage[self.unit].as_ref().expect("made above")
    }

    /// The declarations matching `spelling` in unit `unit`.
    pub(crate) fn declared_in(&mut self, unit: usize, spelling: &str) -> Result<Vec<EntityId>> {
        self.in_unit(unit, |p| {
            Ok(p.linkage_index().get(spelling).cloned().unwrap_or_default())
        })
    }

    /// The unit other than the current one that defines what `spelling`
    /// names, a function when `function`, and its defining declaration.
    pub(crate) fn defined_elsewhere(
        &mut self,
        spelling: &str,
        function: bool,
    ) -> Result<Option<(usize, EntityId)>> {
        for unit in 0..self.parked.len() {
            if unit == self.unit {
                continue;
            }
            for d in self.declared_in(unit, spelling)? {
                let defines = self.in_unit(unit, |p| {
                    Ok(if function {
                        matches!(
                            &p.sema.entity(d).kind,
                            EntityKind::Function(f) if matches!(f.definition, Definition::Body(_))
                        )
                    } else {
                        p.defines_here(d)
                    })
                })?;
                if defines {
                    return Ok(Some((unit, d)));
                }
            }
        }
        Ok(None)
    }

    /// Whether another unit defines function `f`, declared here, as
    /// `= default`.
    pub(crate) fn defaulted_elsewhere(&mut self, f: EntityId) -> bool {
        if !self.linked() {
            return false;
        }
        let Some(spelling) = self.function_linkage(f) else {
            return false;
        };
        for unit in 0..self.parked.len() {
            if unit == self.unit {
                continue;
            }
            let Ok(declared) = self.declared_in(unit, &spelling) else {
                continue;
            };
            for d in declared {
                let defaulted = self.in_unit(unit, |p| {
                    Ok(matches!(
                        &p.sema.entity(d).kind,
                        EntityKind::Function(f) if f.definition == Definition::Default
                    ))
                });
                if matches!(defaulted, Ok(true)) {
                    return true;
                }
            }
        }
        false
    }

    /// Whether another unit defines function `f`, declared here.
    pub(crate) fn defined_in_another_unit(&mut self, f: EntityId) -> bool {
        if !self.linked() {
            return false;
        }
        let Some(spelling) = self.function_linkage(f) else {
            return false;
        };
        matches!(self.defined_elsewhere(&spelling, true), Ok(Some(_)))
    }

    /// The name a call of function `f`, declared here and not defined,
    /// uses when another unit defines it.
    pub(crate) fn linked_function(&mut self, f: EntityId) -> Result<Option<String>> {
        self.linked_function_with(f, None)
    }

    /// [`linked_function`](Self::linked_function), also linking a function
    /// template declared here and defined (explicitly instantiated) in another
    /// unit using the caller's template-argument bindings `env`.
    pub(crate) fn linked_function_with(
        &mut self,
        f: EntityId,
        env: Option<&Env>,
    ) -> Result<Option<String>> {
        if !self.linked() {
            return Ok(None);
        }
        if let Some(spelling) = self.function_linkage(f) {
            let Some((unit, def)) = self.defined_elsewhere(&spelling, true)? else {
                return Ok(None);
            };
            return self
                .in_unit(unit, |p| {
                    let env = p.sema.env_of(def);
                    p.function(def, env)
                })
                .map(Some);
        }
        let Some(src_env) = env else {
            return Ok(None);
        };
        let Some(spelling) = self.function_template_linkage(f) else {
            return Ok(None);
        };
        let EntityKind::Function(func) = self.sema.entity(f).kind.clone() else {
            return Ok(None);
        };
        let Some(src_params) = func.parameters else {
            return Ok(None);
        };
        let mut src_args = Vec::with_capacity(src_params.len());
        for p in &src_params {
            let Some(arg) = src_env.get(*p) else {
                return Ok(None);
            };
            let Some(described) = self.describe_arg(arg) else {
                return Ok(None);
            };
            src_args.push(described);
        }
        let Some((unit, def)) = self.defined_elsewhere(&spelling, true)? else {
            return Ok(None);
        };
        self.in_unit(unit, |p| {
            let EntityKind::Function(def_func) = p.sema.entity(def).kind.clone() else {
                return Ok(None);
            };
            let Some(def_params) = def_func.parameters else {
                return Ok(None);
            };
            if def_params.len() != src_args.len() {
                return Ok(None);
            }
            let mut def_env = p.sema.env_of(def).map(|e| (*e).clone()).unwrap_or_default();
            for (param, desc) in def_params.into_iter().zip(&src_args) {
                let Some(arg) = p.materialize_arg(desc) else {
                    return Ok(None);
                };
                def_env.bindings.insert(param, arg);
            }
            p.function(def, Some(Rc::new(def_env))).map(Some)
        })
    }

    /// A unit-independent description of template argument `arg` in the
    /// current unit, for re-binding in another unit.
    fn describe_arg(&mut self, arg: &Arg) -> Option<LinkedArg> {
        match arg {
            Arg::Value(v) | Arg::Written(v, _) => match *v {
                Value::Integer(bits, ty) => Some(LinkedArg::Integer(bits, self.describe_type(ty)?)),
                Value::Null => Some(LinkedArg::Null),
                Value::Address(e) => {
                    let key = self
                        .variable_linkage(e)
                        .or_else(|| self.function_linkage(e))?;
                    Some(LinkedArg::Address(key))
                }
                Value::Object(_) => None,
            },
            Arg::Type(t) => Some(LinkedArg::Type(self.describe_type(*t)?)),
            Arg::Pack(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items.iter() {
                    out.push(self.describe_arg(item)?);
                }
                Some(LinkedArg::Pack(out))
            }
            _ => None,
        }
    }

    fn describe_type(&mut self, t: TypeId) -> Option<LinkedType> {
        let c = self.sema.canonical(t);
        match self.sema.ty(c).clone() {
            Type::Builtin(b) => Some(LinkedType::Builtin(b)),
            Type::Qualified {
                inner,
                constant,
                volatile,
            } => Some(LinkedType::Qualified {
                inner: Box::new(self.describe_type(inner)?),
                constant,
                volatile,
            }),
            Type::Pointer(inner) => Some(LinkedType::Pointer(Box::new(self.describe_type(inner)?))),
            Type::LValueReference(inner) => Some(LinkedType::LValueReference(Box::new(
                self.describe_type(inner)?,
            ))),
            Type::RValueReference(inner) => Some(LinkedType::RValueReference(Box::new(
                self.describe_type(inner)?,
            ))),
            Type::ConstantArray { element, size } => Some(LinkedType::ConstantArray {
                element: Box::new(self.describe_type(element)?),
                size,
            }),
            Type::IncompleteArray(element) => Some(LinkedType::IncompleteArray(Box::new(
                self.describe_type(element)?,
            ))),
            Type::Record(e) | Type::Enum(e) => {
                if self.type_declaration_unit_local(e) {
                    return None;
                }
                if let EntityKind::Record(r) = &self.sema.entity(e).kind
                    && r.arguments.is_some()
                {
                    return None;
                }
                let path = self
                    .sema
                    .qualified_spelling(e)
                    .split("::")
                    .map(str::to_string)
                    .collect();
                Some(LinkedType::Named(path))
            }
            _ => None,
        }
    }

    /// Re-creates a template argument described by `desc` in the current unit.
    fn materialize_arg(&mut self, desc: &LinkedArg) -> Option<Arg> {
        match desc {
            LinkedArg::Integer(bits, ty) => {
                let t = self.materialize_type(ty)?;
                Some(Arg::Value(Value::Integer(*bits, t)))
            }
            LinkedArg::Null => Some(Arg::Value(Value::Null)),
            LinkedArg::Address(key) => {
                for i in 0..self.sema.entities.len() {
                    let e = EntityId(i as u32);
                    let matched = match self.sema.entity(e).kind {
                        EntityKind::Variable(_) => {
                            self.variable_linkage(e).as_deref() == Some(key.as_str())
                        }
                        EntityKind::Function(_) => {
                            self.function_linkage(e).as_deref() == Some(key.as_str())
                        }
                        _ => false,
                    };
                    if matched {
                        return Some(Arg::Value(Value::Address(e)));
                    }
                }
                None
            }
            LinkedArg::Type(ty) => Some(Arg::Type(self.materialize_type(ty)?)),
            LinkedArg::Pack(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.materialize_arg(item)?);
                }
                Some(Arg::Pack(Rc::from(out)))
            }
        }
    }

    fn materialize_type(&mut self, desc: &LinkedType) -> Option<TypeId> {
        match desc {
            LinkedType::Builtin(b) => Some(self.sema.intern(Type::Builtin(*b))),
            LinkedType::Qualified {
                inner,
                constant,
                volatile,
            } => {
                let inner = self.materialize_type(inner)?;
                Some(self.sema.intern(Type::Qualified {
                    inner,
                    constant: *constant,
                    volatile: *volatile,
                }))
            }
            LinkedType::Pointer(inner) => {
                let inner = self.materialize_type(inner)?;
                Some(self.sema.intern(Type::Pointer(inner)))
            }
            LinkedType::LValueReference(inner) => {
                let inner = self.materialize_type(inner)?;
                Some(self.sema.intern(Type::LValueReference(inner)))
            }
            LinkedType::RValueReference(inner) => {
                let inner = self.materialize_type(inner)?;
                Some(self.sema.intern(Type::RValueReference(inner)))
            }
            LinkedType::ConstantArray { element, size } => {
                let element = self.materialize_type(element)?;
                Some(self.sema.intern(Type::ConstantArray {
                    element,
                    size: *size,
                }))
            }
            LinkedType::IncompleteArray(element) => {
                let element = self.materialize_type(element)?;
                Some(self.sema.intern(Type::IncompleteArray(element)))
            }
            LinkedType::Named(path) => {
                let mut scope = EntityId::UNIT;
                for (idx, part) in path.iter().enumerate() {
                    let found = self.sema.lookup_in(scope, part);
                    let next = found.into_iter().find(|&cand| {
                        let c = self.sema.follow(cand).first().copied().unwrap_or(cand);
                        if idx + 1 == path.len() {
                            matches!(
                                self.sema.entity(c).kind,
                                EntityKind::Record(_) | EntityKind::Enumeration(_)
                            )
                        } else {
                            matches!(
                                self.sema.entity(c).kind,
                                EntityKind::Namespace { .. } | EntityKind::Record(_)
                            )
                        }
                    })?;
                    scope = self.sema.follow(next).first().copied().unwrap_or(next);
                }
                match self.sema.entity(scope).kind {
                    EntityKind::Record(_) => Some(self.sema.intern(Type::Record(scope))),
                    EntityKind::Enumeration(_) => Some(self.sema.intern(Type::Enum(scope))),
                    _ => None,
                }
            }
        }
    }
}

/// Normalizes a template parameter's type-constraint (`C` or `ns::C<Args...>`):
/// the leading concept name is looked up in the enclosing scope and is never a
/// template parameter, while template arguments inside `<...>` normalize any
/// references to earlier template parameters (`prior_tpl`).
fn normalize_type_constraint(
    sema: &mut crate::sema::Sema,
    scope: EntityId,
    range: crate::syntax::Tokens,
    prior_tpl: &[(String, usize)],
) -> String {
    let tokens: Vec<(String, bool)> = range
        .map(|i| {
            let tok = &sema.tokens[i];
            (
                tok.text.to_string(),
                tok.kind == crate::TokenKind::Identifier,
            )
        })
        .collect();
    canonicalize_tokens(sema, scope, &tokens, prior_tpl, &[], true)
}

/// Normalizes a token range in a `requires` clause or dependent expression,
/// replacing bound function parameter names with `$idx` (which shadow template
/// parameters) and template parameter names with `#idx`, skipping member and
/// qualified names following `.`, `->`, or `::`, and canonicalizing nested
/// template-argument `>>` closers to `> >`.
fn normalize_token_range(
    sema: &mut crate::sema::Sema,
    scope: EntityId,
    range: crate::syntax::Tokens,
    tpl_params: &[(String, usize)],
    fn_params: &[(String, usize)],
) -> String {
    let tokens: Vec<(String, bool)> = range
        .map(|i| {
            let tok = &sema.tokens[i];
            (
                tok.text.to_string(),
                tok.kind == crate::TokenKind::Identifier,
            )
        })
        .collect();
    canonicalize_tokens(sema, scope, &tokens, tpl_params, fn_params, false)
}

/// Normalizes a dependent expression printed as text (such as `decltype(x+x)`),
/// lexing it with the C++ preprocessor lexer so Unicode identifiers, raw
/// string literals, and punctuators match the frontend exactly, then
/// replacing bound function/template parameter identifiers with `$idx` / `#idx`.
fn normalize_expr_text(
    sema: &mut crate::sema::Sema,
    scope: EntityId,
    text: &str,
    tpl_params: &[(String, usize)],
    fn_params: &[(String, usize)],
) -> String {
    let lexed = uast_preprocessor::lex(text.as_bytes());
    let owned: Vec<(String, bool)> = lexed
        .into_iter()
        .map(|(kind, tok)| (tok.to_string(), kind == uast_preprocessor::TokenKind::Ident))
        .collect();
    canonicalize_tokens(sema, scope, &owned, tpl_params, fn_params, false)
}

/// Maps C++ alternative operator tokens and digraphs to their primary
/// punctuation spellings, returning `(text, is_identifier)`.
fn normalize_alt_token(text: &str, is_ident: bool) -> (&str, bool) {
    if is_ident {
        match text {
            "and" => ("&&", false),
            "or" => ("||", false),
            "not" => ("!", false),
            "bitand" => ("&", false),
            "bitor" => ("|", false),
            "xor" => ("^", false),
            "compl" => ("~", false),
            "and_eq" => ("&=", false),
            "or_eq" => ("|=", false),
            "xor_eq" => ("^=", false),
            "not_eq" => ("!=", false),
            _ => (text, true),
        }
    } else {
        match text {
            "<:" => ("[", false),
            ":>" => ("]", false),
            "<%" => ("{", false),
            "%>" => ("}", false),
            _ => (text, false),
        }
    }
}

/// Resolves scope entities reachable through `target` (following aliases and
/// typedefs to their underlying concrete record or class template so member
/// lookup finds nested templates without leaking primary-template members into
/// concrete specializations).
fn qualifier_scopes(sema: &mut crate::sema::Sema, target: EntityId) -> Vec<EntityId> {
    let mut scopes = Vec::new();
    for c in sema.follow(target) {
        match sema.entity(c).kind.clone() {
            EntityKind::Alias(a) => {
                let ctx = sema.context_of(c);
                let resolved = sema.resolve_type(&a.ty, &ctx);
                let canon = sema.canonical(resolved);
                match sema.ty(canon).clone() {
                    crate::sema::Type::Record(r) => scopes.push(r),
                    crate::sema::Type::Specialization {
                        template, aliased, ..
                    } => {
                        if let Some(aliased) = aliased {
                            let ac = sema.canonical(aliased);
                            if let crate::sema::Type::Record(r) = sema.ty(ac) {
                                scopes.push(*r);
                                continue;
                            }
                        }
                        scopes.push(template);
                    }
                    _ => {}
                }
            }
            _ => scopes.push(c),
        }
    }
    scopes
}

enum OpenerKind {
    None,
    Template,
    Concept(String),
}

/// Resolves `name` (optionally qualified by `qual_chain`, with `global_qual`
/// for a leading `::`) in `lookup_scope` to determine whether it opens a
/// `<...>` template argument list (and its canonical qualified spelling when
/// it names a concept). When `restrict_params_of` is `Some(fn_scope)`,
/// template parameters belonging to `fn_scope` that are not yet in `tpl_params`
/// are ignored so an in-progress parameter declaration cannot shadow an outer
/// name.
#[allow(clippy::too_many_arguments)]
fn classify_opener(
    sema: &mut crate::sema::Sema,
    lookup_scope: EntityId,
    restrict_params_of: Option<EntityId>,
    global_qual: bool,
    qual_chain: &[&str],
    name: &str,
    prev_prev: &str,
    tpl_params: &[(String, usize)],
    fn_params: &[(String, usize)],
) -> OpenerKind {
    if prev_prev == "template" {
        return OpenerKind::Template;
    }
    if !global_qual && qual_chain.is_empty() {
        if matches!(
            name,
            "static_cast" | "reinterpret_cast" | "const_cast" | "dynamic_cast"
        ) || crate::parser::BUILTIN_TEMPLATES.contains(&name)
        {
            return OpenerKind::Template;
        }
        if fn_params.iter().any(|(n, _)| n == name) {
            return OpenerKind::None;
        }
    }
    let lookup_unqualified = |sema: &mut crate::sema::Sema, ident: &str| -> Vec<EntityId> {
        let mut found = sema.lookup(ident, lookup_scope);
        if let Some(fn_scope) = restrict_params_of {
            let visible = tpl_params.iter().any(|(n, _)| n == ident);
            if !visible {
                found.retain(|&e| {
                    !(sema.entity(e).parent == Some(fn_scope)
                        && matches!(sema.entity(e).kind, EntityKind::TemplateParameter(_)))
                });
                if found.is_empty() {
                    let outer = sema.entity(fn_scope).parent.unwrap_or(EntityId::UNIT);
                    found = sema.lookup(ident, outer);
                }
            }
        }
        found
    };
    let found = if !global_qual && qual_chain.is_empty() {
        lookup_unqualified(sema, name)
    } else {
        let mut cur_scopes = if global_qual {
            vec![EntityId::UNIT]
        } else {
            let mut it = qual_chain.iter();
            let Some(&first) = it.next() else {
                return OpenerKind::None;
            };
            lookup_unqualified(sema, first)
        };
        let rest = if global_qual {
            qual_chain
        } else {
            &qual_chain[1..]
        };
        for &part in rest {
            let mut next = vec![];
            for s in cur_scopes {
                for target in qualifier_scopes(sema, s) {
                    next.extend(sema.lookup_in(target, part));
                }
            }
            cur_scopes = next;
        }
        let mut out = vec![];
        for s in cur_scopes {
            for target in qualifier_scopes(sema, s) {
                out.extend(sema.lookup_in(target, name));
            }
        }
        out
    };
    let mut is_template = false;
    for e in found {
        for c in sema.follow(e) {
            match &sema.entity(c).kind {
                EntityKind::Concept => {
                    return OpenerKind::Concept(sema.qualified_spelling(c));
                }
                EntityKind::Record(r) if r.parameters.is_some() || r.template.is_some() => {
                    is_template = true;
                }
                EntityKind::Alias(a) if a.parameters.is_some() => is_template = true,
                EntityKind::Variable(v) if v.parameters.is_some() => is_template = true,
                EntityKind::Function(f) if f.parameters.is_some() => is_template = true,
                EntityKind::TemplateParameter(tp)
                    if tp.kind == crate::sema::ParameterKind::Template =>
                {
                    is_template = true;
                }
                _ => {}
            }
        }
    }
    if is_template {
        OpenerKind::Template
    } else {
        OpenerKind::None
    }
}

fn canonicalize_tokens(
    sema: &mut crate::sema::Sema,
    scope: EntityId,
    tokens: &[(String, bool)],
    tpl_params: &[(String, usize)],
    fn_params: &[(String, usize)],
    leading_concept: bool,
) -> String {
    let outer_scope = sema.entity(scope).parent.unwrap_or(EntityId::UNIT);
    let mut parts = Vec::with_capacity(tokens.len());
    let mut in_args = !leading_concept;
    let mut prev = "";
    let mut prev_prev = "";
    let mut prev_ident = false;
    let mut global_qual = false;
    let mut qual_chain: Vec<&str> = Vec::new();
    let mut angle_stack: Vec<usize> = vec![0];
    // Saved `(paren_depth, angle_depth_before_open, global_qual, qual_chain)`
    // for each open template-id so `Outer<int>::Inner<T>` restores `Outer` as
    // the qualifier when `>` closes `Outer<int>`.
    let mut opened_quals: Vec<(usize, usize, bool, Vec<&str>)> = Vec::new();
    let mut just_closed_qual: Option<(bool, Vec<&str>)> = None;
    for (raw_text, raw_is_ident) in tokens {
        let (text, is_ident) = normalize_alt_token(raw_text.as_str(), *raw_is_ident);
        let closed_for_scope = just_closed_qual.take();
        if text == "(" || text == "[" || text == "{" {
            angle_stack.push(0);
        } else if (text == ")" || text == "]" || text == "}") && angle_stack.len() > 1 {
            angle_stack.pop();
        } else if text == "<" && prev_ident {
            // A type-constraint's leading concept name is resolved in the
            // enclosing scope outside the function template (`template<C<...> C>`).
            let lookup_scope = if !in_args { outer_scope } else { scope };
            let restrict = leading_concept.then_some(scope);
            let opener = classify_opener(
                sema,
                lookup_scope,
                restrict,
                global_qual,
                &qual_chain,
                prev,
                prev_prev,
                tpl_params,
                fn_params,
            );
            if !matches!(opener, OpenerKind::None) {
                if let OpenerKind::Concept(canonical_name) = opener {
                    // Replace the written qualifier tokens + concept name with
                    // the concept's canonical qualified spelling (`N::C` == `C`).
                    let written_len = usize::from(global_qual) + qual_chain.len() * 2 + 1;
                    if parts.len() >= written_len {
                        parts.truncate(parts.len() - written_len);
                        parts.push(canonical_name);
                    }
                }
                let paren_depth = angle_stack.len();
                let before_depth = *angle_stack.last().expect("non-empty");
                let mut saved = qual_chain.clone();
                saved.push(prev);
                opened_quals.push((paren_depth, before_depth, global_qual, saved));
                *angle_stack.last_mut().expect("non-empty") = before_depth + 1;
            }
        } else if text == ";" {
            *angle_stack.last_mut().expect("non-empty") = 0;
        } else if text == ">" {
            let paren_depth = angle_stack.len();
            let depth = angle_stack.last_mut().expect("non-empty");
            *depth = depth.saturating_sub(1);
            let after_depth = *depth;
            if let Some(&(p, d, _, _)) = opened_quals.last()
                && p == paren_depth
                && d == after_depth
            {
                let (_, _, g, chain) = opened_quals.pop().expect("checked");
                just_closed_qual = Some((g, chain));
            }
        } else if text == ">>" {
            let paren_depth = angle_stack.len();
            let depth = angle_stack.last_mut().expect("non-empty");
            if *depth >= 2 {
                *depth -= 2;
                let after_depth = *depth;
                while let Some(&(p, d, _, _)) = opened_quals.last() {
                    if p == paren_depth && d >= after_depth {
                        let (_, _, g, chain) = opened_quals.pop().expect("checked");
                        if d == after_depth {
                            just_closed_qual = Some((g, chain));
                        }
                    } else {
                        break;
                    }
                }
                parts.push(">".to_string());
                parts.push(">".to_string());
                prev_prev = prev;
                prev = ">";
                prev_ident = false;
                global_qual = false;
                qual_chain.clear();
                continue;
            }
        }
        if !in_args {
            parts.push(text.to_string());
            if text == "<" {
                in_args = true;
            }
        } else {
            let after_member = matches!(prev, "." | "->" | "::");
            if is_ident && !after_member {
                if let Some((_, p)) = fn_params.iter().find(|(n, _)| n == text) {
                    parts.push(format!("${p}"));
                } else if let Some((_, p)) = tpl_params.iter().find(|(n, _)| n == text) {
                    parts.push(format!("#{p}"));
                } else {
                    parts.push(text.to_string());
                }
            } else {
                parts.push(text.to_string());
            }
        }
        // Maintain the active qualifier chain (`::ns::Outer<int>::`) leading
        // into the current identifier for `classify_opener`.
        if text == "::" {
            if let Some((g, chain)) = closed_for_scope {
                global_qual = g;
                qual_chain = chain;
            } else if prev_ident {
                qual_chain.push(prev);
            } else {
                global_qual = true;
                qual_chain.clear();
            }
        } else if !is_ident {
            global_qual = false;
            qual_chain.clear();
        }
        prev_prev = prev;
        prev = text;
        prev_ident = is_ident;
    }
    // Canonicalize a bare type-constraint concept with no `<...>` arguments
    // (`template<C T>` vs `template<N::C U>`).
    if leading_concept
        && !in_args
        && prev_ident
        && let OpenerKind::Concept(canonical_name) = classify_opener(
            sema,
            outer_scope,
            Some(scope),
            global_qual,
            &qual_chain,
            prev,
            prev_prev,
            tpl_params,
            fn_params,
        )
    {
        return canonical_name;
    }
    parts.join(" ")
}
