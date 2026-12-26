//! Class templates specialized: arguments completed with defaults,
//! partial specializations matched, members made for the arguments.

use std::collections::HashMap;
use std::rc::Rc;

use super::{
    Arg, Builtin, Context, Entity, EntityId, EntityKind, Env, ParameterKind, Record, Sema, Type,
    TypeId, Value,
};
use crate::syntax::TemplateArgument;

impl Sema {
    /// A class template's arguments, canonical, one for each of its
    /// parameters (a pack's as one pack), defaults filled in. None when an
    /// argument is missing.
    pub fn complete_arguments(
        &mut self,
        template: EntityId,
        args: &[Arg],
        ctx: &Context,
    ) -> Option<Rc<[Arg]>> {
        let _ = ctx;
        let declarations = self.template_declarations(template);
        let primary = self.definition(template).unwrap_or(template);
        let params = self.parameters_of(primary)?.to_vec();
        let outer = self.env_of(template);
        let mut out: Vec<Arg> = vec![];
        let mut i = 0;
        for (k, p) in params.iter().enumerate() {
            let (pack, kind) = match &self.entity(*p).kind {
                EntityKind::TemplateParameter(tp) => (tp.pack, tp.kind),
                _ => (false, ParameterKind::Type),
            };
            if pack {
                let rest: Vec<Arg> = args.get(i..).unwrap_or(&[]).to_vec();
                let items: Vec<Arg> = match rest.as_slice() {
                    [Arg::Pack(items)] => items.to_vec(),
                    _ => rest,
                };
                let items: Vec<Arg> = items.iter().map(|a| self.canonical_arg(a)).collect();
                out.push(Arg::Pack(Rc::from(items)));
                i = args.len();
                continue;
            }
            let arg = match args.get(i) {
                Some(a) => {
                    i += 1;
                    self.canonical_arg(a)
                }
                None => {
                    let mut found = None;
                    for d in &declarations {
                        let Some(dparams) = self.parameters_of(*d).map(|p| p.to_vec()) else {
                            continue;
                        };
                        let Some(dp) = dparams.get(k).copied() else {
                            continue;
                        };
                        let EntityKind::TemplateParameter(tp) = self.entity(dp).kind.clone() else {
                            continue;
                        };
                        let mut env = outer.as_ref().map(|e| (**e).clone()).unwrap_or_default();
                        for (j, a) in out.iter().enumerate() {
                            if let Some(q) = dparams.get(j) {
                                env.bindings.insert(*q, a.clone());
                            }
                        }
                        let dctx = Context::new(*d, Some(Rc::new(env)));
                        if let Some(t) = &tp.default_type {
                            let t = self.resolve_type(t, &dctx);
                            found = Some(Arg::Type(self.canonical(t)));
                        } else if let Some(v) = &tp.default_value {
                            match self.evaluate(v.clone(), &dctx) {
                                Ok(v) => found = Some(Arg::Value(self.canonical_value(v))),
                                Err(_) => return None,
                            }
                        } else if let Some(n) = &tp.default_template {
                            let n = n.clone();
                            if let Some((super::Found::Entity(e), _)) = self.resolve_name(&n, &dctx)
                            {
                                let e = self.record(e).map(|r| r.first).unwrap_or(e);
                                found = Some(Arg::Template(e));
                            }
                        }
                        if found.is_some() {
                            break;
                        }
                    }
                    found?
                }
            };
            // A value is of its parameter's type.
            let arg = match (arg, kind) {
                (Arg::Value(Value::Integer(v, t)), ParameterKind::Value) => {
                    let ty = self
                        .parameter_type(*p, &params, &out, outer.clone())
                        .unwrap_or(t);
                    let v = convert(self, v, ty);
                    Arg::Value(Value::Integer(v, ty))
                }
                (a, _) => a,
            };
            out.push(arg);
        }
        Some(Rc::from(out))
    }

    /// A value parameter's type, canonical, with the parameters before it
    /// given their arguments.
    fn parameter_type(
        &mut self,
        p: EntityId,
        params: &[EntityId],
        before: &[Arg],
        outer: Option<Rc<Env>>,
    ) -> Option<TypeId> {
        let EntityKind::TemplateParameter(tp) = self.entity(p).kind.clone() else {
            return None;
        };
        let ty = tp.ty?;
        let mut env = outer.map(|e| (*e).clone()).unwrap_or_default();
        for (j, a) in before.iter().enumerate() {
            env.bindings.insert(params[j], a.clone());
        }
        let owner = self.entity(p).parent.unwrap_or(EntityId::UNIT);
        let t = self.resolve_type(&ty, &Context::new(owner, Some(Rc::new(env))));
        if self.is_dependent(t) || matches!(self.ty(t), Type::Unknown(_)) {
            return None;
        }
        Some(self.canonical(t))
    }

    /// The specialization of a class template for canonical, complete
    /// arguments: an explicit specialization, or one made from the
    /// template or its best matching partial specialization.
    pub fn specialize(&mut self, template: EntityId, args: Rc<[Arg]>) -> EntityId {
        self.know_explicit(template);
        if let Some(s) = self
            .specializations
            .get(&template)
            .and_then(|s| s.by_arguments.get(&args))
        {
            return *s;
        }
        // Named again while its partial specialization is being chosen
        // (a trait whose `decltype` reaches itself): incomplete there, so
        // what needs it fails to substitute, as it does in clang and GCC.
        // Every such name is the one class, which becomes the
        // specialization once its pattern is chosen.
        if let Some(k) = self
            .specializing
            .iter()
            .position(|(t, a, _)| *t == template && *a == args)
        {
            if let Some(id) = self.specializing[k].2 {
                return id;
            }
            let id = self.incomplete_specialization(template, args);
            self.specializing[k].2 = Some(id);
            return id;
        }
        self.specializing.push((template, args.clone(), None));
        let chosen = self.choose_partial(template, &args);
        let provisional = self.specializing.pop().and_then(|(_, _, id)| id);
        let outer = self.env_of(template);
        let (pattern, mut env) = match chosen {
            Some((p, env)) => (p, env),
            None => {
                let pattern = self.definition(template).unwrap_or(template);
                let params = self
                    .parameters_of(pattern)
                    .map(|p| p.to_vec())
                    .unwrap_or_default();
                let mut env = Env::default();
                for (p, a) in params.iter().zip(args.iter()) {
                    env.bindings.insert(*p, a.clone());
                }
                (pattern, env)
            }
        };
        if let Some(outer) = outer {
            for (k, v) in &outer.bindings {
                env.bindings.entry(*k).or_insert_with(|| v.clone());
            }
        }
        let pattern_entity = self.entity(pattern).clone();
        let Some(pr) = self.record(pattern).cloned() else {
            return template;
        };
        let id = provisional.unwrap_or(EntityId(self.entities.len() as u32));
        let entity = Entity {
            kind: EntityKind::Record(Box::new(Record {
                kind: pr.kind,
                bases: pr.bases.clone(),
                defined: pr.defined,
                pack: pr.pack,
                parameters: None,
                written_arguments: None,
                template: Some(template),
                arguments: Some(args.clone()),
                instance_of: Some(pattern),
                env: Some(Rc::new(env)),
                instantiated: false,
                first: id,
                final_: pr.final_,
                friend_declarations: vec![],
            })),
            name: self.entity(template).name.clone(),
            parent: self.entity(template).parent,
            at: pattern_entity.at,
            attributes: pattern_entity.attributes.clone(),
            children: vec![],
            pattern: Some(pattern),
        };
        match provisional {
            Some(id) => {
                *self.entity_mut(id) = entity;
                // What was worked out about it while it was incomplete
                // (no bases, no layout) is not what it is.
                self.forget(id);
            }
            None => {
                self.push(entity);
            }
        }
        self.specializations
            .entry(template)
            .or_default()
            .by_arguments
            .insert(args, id);
        id
    }

    /// Drops what is kept about class `id`, worked out from what it was
    /// before it was completed.
    fn forget(&mut self, id: EntityId) {
        self.scopes.remove(&id);
        self.definitions.remove(&id);
        self.layouts.remove(&id);
        self.values.remove(&id);
        self.resolved_bases.remove(&id);
        self.virtual_bases.remove(&id);
        self.outer_parameters.remove(&id);
        self.implicit_guides.remove(&id);
    }

    /// A specialization of class template `template` for `args` that is
    /// declared and never defined.
    fn incomplete_specialization(&mut self, template: EntityId, args: Rc<[Arg]>) -> EntityId {
        let pattern = self.definition(template).unwrap_or(template);
        let Some(pr) = self.record(pattern).cloned() else {
            return template;
        };
        let id = EntityId(self.entities.len() as u32);
        let at = self.entity(pattern).at;
        self.push(Entity {
            kind: EntityKind::Record(Box::new(Record {
                kind: pr.kind,
                bases: Rc::from(vec![]),
                defined: false,
                pack: pr.pack,
                parameters: None,
                written_arguments: None,
                template: Some(template),
                arguments: Some(args),
                instance_of: None,
                env: None,
                instantiated: true,
                first: id,
                final_: pr.final_,
                friend_declarations: vec![],
            })),
            name: self.entity(template).name.clone(),
            parent: self.entity(template).parent,
            at,
            attributes: Rc::from(vec![]),
            children: vec![],
            pattern: None,
        });
        id
    }

    /// The partial specialization of a template that best matches
    /// arguments, with what its parameters are.
    pub(crate) fn choose_partial(
        &mut self,
        template: EntityId,
        args: &[Arg],
    ) -> Option<(EntityId, Env)> {
        let partials = self
            .specializations
            .get(&template)
            .map(|s| s.partial.clone())
            .unwrap_or_default();
        let mut matches: Vec<(EntityId, Env)> = vec![];
        for p in partials {
            if let Some(env) = self.deduce(p, args)
                && self.constraint_satisfied(p, &env)
            {
                matches.push((p, env));
            }
        }
        if matches.len() > 1 {
            let mut best = 0;
            for k in 1..matches.len() {
                let (a, b) = (matches[k].0, matches[best].0);
                // Of two that match alike, the more constrained one.
                let alike = !self.more_specialized(b, a);
                if self.more_specialized(a, b) || alike && self.more_constrained(a, b) {
                    best = k;
                }
            }
            Some(matches.swap_remove(best))
        } else {
            matches.pop()
        }
    }

    /// A class or variable template specialization's arguments as written.
    pub(crate) fn written_arguments(&self, e: EntityId) -> Option<Rc<[TemplateArgument]>> {
        match &self.entity(e).kind {
            EntityKind::Record(r) => r.written_arguments.clone(),
            EntityKind::Variable(v) => v.written_arguments.clone(),
            _ => None,
        }
    }

    /// Reads the arguments of a template's explicit specializations.
    pub(crate) fn know_explicit(&mut self, template: EntityId) {
        let Some(set) = self.specializations.get_mut(&template) else {
            return;
        };
        if set.explicit_known {
            return;
        }
        set.explicit_known = true;
        let explicit = set.explicit.clone();
        for e in explicit {
            let Some(written) = self.written_arguments(e) else {
                continue;
            };
            let parent = self.entity(e).parent.unwrap_or(EntityId::UNIT);
            let parent = self.header_scopes.get(&e).copied().unwrap_or(parent);
            let ctx = Context::new(parent, self.env_of(parent));
            let args = self.resolve_arguments(&written, &ctx);
            if args.iter().any(|a| self.arg_is_dependent(a)) {
                continue;
            }
            let Some(args) = self.complete_arguments(template, &args, &ctx) else {
                continue;
            };
            if let Some(r) = self.record_mut(e) {
                r.arguments = Some(args.clone());
            }
            // A later declaration (a definition) wins over an earlier one.
            let defined = self.record(e).is_some_and(|r| r.defined);
            let set_entry = self.specializations[&template]
                .by_arguments
                .get(&args)
                .copied();
            let keep = match set_entry {
                Some(prev) => !self.record(prev).is_some_and(|r| r.defined) && defined,
                None => true,
            };
            if keep {
                let set = self.specializations.get_mut(&template).expect("known");
                set.by_arguments.insert(args, e);
            }
        }
    }

    /// The parameter values that make a partial specialization's arguments
    /// the given ones, if any do.
    fn deduce(&mut self, partial: EntityId, args: &[Arg]) -> Option<Env> {
        let written = self.written_arguments(partial)?;
        let params = self.parameters_of(partial)?.to_vec();
        let outer = self.env_of(partial);
        let header = self.header_scope(partial);
        let ctx = Context::new(header, outer.clone());
        let mut patterns: Vec<(Arg, bool)> = vec![];
        for w in written.iter() {
            let expansion = matches!(
                w,
                TemplateArgument::Pack(_)
                    | TemplateArgument::Type(crate::syntax::TypeName::Pack(_))
            );
            let a = self.resolve_argument(w, &ctx);
            patterns.push((a, expansion));
        }
        let concrete = self.flatten_known(args);
        let mut bindings: HashMap<EntityId, Arg> = HashMap::new();
        if !self.unify_list(&patterns, &concrete, &params, &mut bindings) {
            return None;
        }
        for p in &params {
            if !bindings.contains_key(p) {
                let pack = matches!(&self.entity(*p).kind,
                    EntityKind::TemplateParameter(tp) if tp.pack);
                if pack {
                    bindings.insert(*p, Arg::Pack(Rc::from(Vec::<Arg>::new())));
                } else {
                    return None;
                }
            }
        }
        // Substituting what was deduced must give the arguments back, and
        // must not fail: `enable_if_t<false>` or `void_t<T::missing>` keep a
        // partial specialization from matching.
        let mut env = Env { bindings };
        if let Some(outer) = &outer {
            for (k, v) in &outer.bindings {
                env.bindings.entry(*k).or_insert_with(|| v.clone());
            }
        }
        let env = Rc::new(env);
        let substituted =
            flatten(&self.resolve_arguments(&written, &Context::new(header, Some(env.clone()))));
        for (s, c) in substituted.iter().zip(concrete.iter()) {
            if self.arg_is_dependent(c) {
                continue;
            }
            if self.arg_failed(s) {
                return None;
            }
            let s = self.canonical_arg(s);
            if !self.same_arg(&s, c) {
                return None;
            }
        }
        Some((*env).clone())
    }

    fn unify_list(
        &mut self,
        patterns: &[(Arg, bool)],
        concrete: &[Arg],
        params: &[EntityId],
        b: &mut HashMap<EntityId, Arg>,
    ) -> bool {
        let mut i = 0;
        for (k, (p, expansion)) in patterns.iter().enumerate() {
            if *expansion {
                // A pack expansion takes the rest.
                let rest = concrete.get(i..).unwrap_or(&[]).to_vec();
                if k + 1 != patterns.len() {
                    return false;
                }
                match p {
                    Arg::Type(t) => {
                        if let Type::Parameter(e) = *self.ty(*t)
                            && params.contains(&e)
                        {
                            b.insert(e, Arg::Pack(Rc::from(rest)));
                            return true;
                        }
                        return false;
                    }
                    Arg::Dependent(tokens, _) => {
                        let name = self.tokens.get(tokens.start).map(|t| t.text.clone());
                        if let Some(name) = name
                            && let Some(e) = params
                                .iter()
                                .copied()
                                .find(|e| self.entity(*e).name == name)
                        {
                            b.insert(e, Arg::Pack(Rc::from(rest)));
                            return true;
                        }
                        return false;
                    }
                    _ => return false,
                }
            }
            let Some(c) = concrete.get(i) else {
                return false;
            };
            if !self.unify_arg(p, c, params, b) {
                return false;
            }
            i += 1;
        }
        i == concrete.len()
    }

    fn unify_arg(
        &mut self,
        p: &Arg,
        c: &Arg,
        params: &[EntityId],
        b: &mut HashMap<EntityId, Arg>,
    ) -> bool {
        match (p, c) {
            (Arg::Type(p), Arg::Type(c)) => self.unify_type(*p, *c, params, b),
            (Arg::Value(v) | Arg::Written(v, _), Arg::Value(w)) => v.integer() == w.integer(),
            (Arg::Dependent(tokens, _), Arg::Value(w)) => {
                if tokens.len() == 1 {
                    let name = self.tokens[tokens.start].text.clone();
                    if let Some(e) = params
                        .iter()
                        .copied()
                        .find(|e| self.entity(*e).name == name)
                    {
                        return match b.get(&e) {
                            Some(Arg::Value(v)) => v.integer() == w.integer(),
                            Some(_) => false,
                            None => {
                                b.insert(e, Arg::Value(*w));
                                true
                            }
                        };
                    }
                }
                // Checked once the parameters are known.
                true
            }
            (Arg::Template(t), Arg::Template(u)) => {
                if params.contains(t) {
                    b.insert(*t, Arg::Template(*u));
                    true
                } else {
                    t == u
                }
            }
            (Arg::Type(t), Arg::Template(u)) => {
                // A template template parameter written as a name.
                if let Type::Parameter(e) = *self.ty(*t)
                    && params.contains(&e)
                {
                    b.insert(e, Arg::Template(*u));
                    return true;
                }
                false
            }
            (Arg::Pack(ps), Arg::Pack(cs)) => {
                let patterns: Vec<(Arg, bool)> = ps.iter().map(|p| (p.clone(), false)).collect();
                let cs = cs.to_vec();
                self.unify_list(&patterns, &cs, params, b)
            }
            _ => false,
        }
    }

    pub(crate) fn unify_type(
        &mut self,
        p: TypeId,
        c: TypeId,
        params: &[EntityId],
        b: &mut HashMap<EntityId, Arg>,
    ) -> bool {
        let c = self.canonical(c);
        // An alias template's specialization that depends on the
        // parameters: deduced through the alias's own type.
        let mut written = p;
        while let Type::Elaborated { named, .. } = *self.ty(written) {
            written = named;
        }
        if let Type::Specialization {
            template,
            arguments,
            ..
        } = self.ty(written).clone()
            && let EntityKind::Alias(alias) = self.entity(template).kind.clone()
            && let Some(own) = alias.parameters
            && self.is_dependent(written)
        {
            return self.unify_alias(template, &alias.ty, &own, &arguments, c, params, b);
        }
        let pc = self.canonical(p);
        // A `decltype` not worked out with the parameters unknown is not
        // deduced from, but checked once they are known.
        if let Type::Unknown(text) = self.ty(pc)
            && text.starts_with("decltype(")
        {
            return true;
        }
        if !self.is_dependent(pc) {
            return pc == c;
        }
        match self.ty(pc).clone() {
            Type::Parameter(e) if params.contains(&e) => match b.get(&e).cloned() {
                Some(Arg::Type(t)) => {
                    let t = self.canonical(t);
                    t == c
                }
                Some(_) => false,
                None => {
                    b.insert(e, Arg::Type(c));
                    true
                }
            },
            Type::Qualified {
                inner,
                constant,
                volatile,
            } => match self.ty(c).clone() {
                Type::Qualified {
                    inner: ci,
                    constant: cc,
                    volatile: cv,
                } if (!constant || cc) && (!volatile || cv) => {
                    let rest = self.qualify(ci, cc && !constant, cv && !volatile);
                    self.unify_type(inner, rest, params, b)
                }
                _ => false,
            },
            Type::Pointer(x) => match *self.ty(c) {
                Type::Pointer(y) => self.unify_type(x, y, params, b),
                _ => false,
            },
            Type::LValueReference(x) => match *self.ty(c) {
                Type::LValueReference(y) => self.unify_type(x, y, params, b),
                _ => false,
            },
            Type::RValueReference(x) => match *self.ty(c) {
                Type::RValueReference(y) => self.unify_type(x, y, params, b),
                _ => false,
            },
            Type::IncompleteArray(x) => match *self.ty(c) {
                Type::IncompleteArray(y) => self.unify_type(x, y, params, b),
                _ => false,
            },
            Type::ConstantArray { element, size } => match *self.ty(c) {
                Type::ConstantArray {
                    element: y,
                    size: s,
                } if s == size => self.unify_type(element, y, params, b),
                _ => false,
            },
            Type::DependentArray { element, size } => match *self.ty(c) {
                Type::ConstantArray {
                    element: y,
                    size: s,
                } => {
                    if size.len() == 1 {
                        let name = self.tokens[size.start].text.clone();
                        if let Some(e) = params
                            .iter()
                            .copied()
                            .find(|e| self.entity(*e).name == name)
                        {
                            let size_t = self.intern(Type::Builtin(Builtin::UnsignedLong));
                            b.entry(e)
                                .or_insert(Arg::Value(Value::Integer(s as i128, size_t)));
                        }
                    }
                    self.unify_type(element, y, params, b)
                }
                _ => false,
            },
            Type::MemberPointer { class, pointee } => match *self.ty(c) {
                Type::MemberPointer {
                    class: cc,
                    pointee: cp,
                } => {
                    self.unify_type(class, cc, params, b) && self.unify_type(pointee, cp, params, b)
                }
                _ => false,
            },
            Type::Function {
                result,
                parameters,
                variadic,
            } => {
                let Type::Function {
                    result: cr,
                    parameters: cp,
                    variadic: cv,
                } = self.ty(c).clone()
                else {
                    return false;
                };
                if cv != variadic || !self.unify_type(result, cr, params, b) {
                    return false;
                }
                // `R(Args...)`: a last parameter that is a pack takes the
                // rest.
                let pack = parameters.last().and_then(|l| match *self.ty(*l) {
                    Type::Parameter(e)
                        if params.contains(&e)
                            && matches!(&self.entity(e).kind,
                                EntityKind::TemplateParameter(tp) if tp.pack) =>
                    {
                        Some(e)
                    }
                    _ => None,
                });
                let fixed = parameters.len() - usize::from(pack.is_some());
                if cp.len() < fixed || (pack.is_none() && cp.len() != fixed) {
                    return false;
                }
                for (x, y) in parameters[..fixed].iter().zip(cp.iter()) {
                    if !self.unify_type(*x, *y, params, b) {
                        return false;
                    }
                }
                if let Some(e) = pack {
                    let rest: Vec<Arg> = cp[fixed..].iter().map(|t| Arg::Type(*t)).collect();
                    b.insert(e, Arg::Pack(Rc::from(rest)));
                }
                true
            }
            Type::Specialization {
                template,
                arguments,
                ..
            } => {
                let (ct, cargs) = match self.ty(c).clone() {
                    Type::Record(r) => match self.record(r) {
                        Some(rec) => match (rec.template, rec.arguments.clone()) {
                            (Some(t), Some(a)) => (t, a.to_vec()),
                            _ => return false,
                        },
                        None => return false,
                    },
                    Type::Specialization {
                        template,
                        arguments,
                        ..
                    } => (template, arguments.to_vec()),
                    _ => return false,
                };
                if params.contains(&template) {
                    b.insert(template, Arg::Template(ct));
                } else {
                    let t = self.record(template).map(|r| r.first).unwrap_or(template);
                    if t != ct {
                        return false;
                    }
                }
                let patterns: Vec<(Arg, bool)> = arguments
                    .iter()
                    .map(|a| match a {
                        Arg::Pack(items) if items.len() == 1 => (items[0].clone(), true),
                        a => (a.clone(), false),
                    })
                    .collect();
                let cargs = self.flatten_known(&cargs);
                // The pattern's arguments as written may leave defaults out.
                let n = patterns.len().min(cargs.len());
                let has_expansion = patterns.iter().any(|(_, e)| *e);
                let cs = if has_expansion {
                    cargs
                } else {
                    cargs[..n].to_vec()
                };
                self.unify_list(&patterns, &cs, params, b)
            }
            // Not deduced from: checked once the parameters are known.
            Type::DependentName { .. } | Type::Decltype(_) => true,
            _ => pc == c,
        }
    }

    /// Deduces from `c` for the alias template `alias<arguments>`: the
    /// alias's own parameters, `own`, deduced from its type, and each
    /// argument as written given what its parameter was deduced as.
    #[allow(clippy::too_many_arguments)]
    fn unify_alias(
        &mut self,
        alias: EntityId,
        ty: &crate::syntax::TypeName,
        own: &[EntityId],
        arguments: &[Arg],
        c: TypeId,
        params: &[EntityId],
        b: &mut HashMap<EntityId, Arg>,
    ) -> bool {
        let ctx = Context::new(alias, self.env_of(alias));
        let aliased = self.resolve_type(ty, &ctx);
        let mut inner = HashMap::new();
        if !self.unify_type(aliased, c, own, &mut inner) {
            return false;
        }
        for (k, parameter) in own.iter().enumerate() {
            let Some(written) = arguments.get(k) else {
                break;
            };
            let Some(value) = inner.get(parameter).cloned() else {
                // Not deduced from the alias's type: not deduced here.
                continue;
            };
            let written = match written {
                Arg::Pack(items) if items.len() == 1 => items[0].clone(),
                a => a.clone(),
            };
            // An argument naming a parameter being deduced takes the
            // value; a type built from them is deduced from it.
            let named = match &written {
                Arg::Type(t) => match *self.ty(*t) {
                    Type::Parameter(e) if params.contains(&e) => Some(e),
                    _ => None,
                },
                Arg::Dependent(tokens, _) if tokens.len() == 1 => {
                    let name = self.tokens[tokens.start].text.clone();
                    params
                        .iter()
                        .copied()
                        .find(|e| self.entity(*e).name == name)
                }
                _ => None,
            };
            match (named, &written, &value) {
                (Some(e), _, _) => match b.get(&e).cloned() {
                    Some(existing) => {
                        let existing = self.canonical_arg(&existing);
                        let value = self.canonical_arg(&value);
                        if !self.same_arg(&existing, &value) {
                            return false;
                        }
                    }
                    None => {
                        b.insert(e, value);
                    }
                },
                (None, Arg::Type(p), Arg::Type(t)) if !self.unify_type(*p, *t, params, b) => {
                    return false;
                }
                _ => {}
            }
        }
        true
    }

    /// Whether partial specialization `a` is more specialized than `b`:
    /// `b` matches `a`'s arguments, and not the other way round.
    fn more_specialized(&mut self, a: EntityId, b: EntityId) -> bool {
        let args_a = self.partial_arguments(a);
        let args_b = self.partial_arguments(b);
        let b_matches_a = args_a.is_some_and(|args| self.deduce(b, &args).is_some());
        let a_matches_b = args_b.is_some_and(|args| self.deduce(a, &args).is_some());
        b_matches_a && !a_matches_b
    }

    fn partial_arguments(&mut self, p: EntityId) -> Option<Vec<Arg>> {
        let written = self.written_arguments(p)?;
        let ctx = Context::new(self.header_scope(p), self.env_of(p));
        let args = self.resolve_arguments(&written, &ctx);
        Some(args.iter().map(|a| self.canonical_arg(a)).collect())
    }

    /// Where the template header and arguments of the specialization
    /// `e` are read: `e` itself, or the stand-in that sees its parameters
    /// from where it was written when it was declared from outside its
    /// template's scope.
    pub(crate) fn header_scope(&self, e: EntityId) -> EntityId {
        self.header_scopes.get(&e).copied().unwrap_or(e)
    }

    /// Makes the members of a specialization made from a template, or of a
    /// class nested in one.
    pub fn instantiate_members(&mut self, record: EntityId) {
        let Some(r) = self.record(record) else { return };
        if r.instantiated {
            return;
        }
        let Some(pattern) = r.instance_of else { return };
        if let Some(r) = self.record_mut(record) {
            r.instantiated = true;
        }
        let mut pattern = self.definition(pattern).unwrap_or(pattern);
        // A member template of a made specialization is a copy made without
        // members; its members are those of the template it was copied from.
        while self.entity(pattern).children.is_empty()
            && let Some(original) = self.entity(pattern).pattern
            && self.is_template_entity(pattern)
        {
            pattern = self.definition(original).unwrap_or(original);
        }
        self.scopes.entry(record).or_default();
        let members = self.entity(pattern).children.clone();
        let mut made: HashMap<EntityId, EntityId> = HashMap::new();
        for m in members {
            let id = self.instantiate_member(m, record, &mut made);
            let name = self.entity(id).name.clone();
            let listed = !matches!(
                self.entity(id).kind,
                EntityKind::Friend | EntityKind::TemplateParameter(_)
            ) && !self.is_hidden_friend(id);
            let specialization = self
                .record(id)
                .is_some_and(|r| r.written_arguments.is_some());
            if listed && !specialization && !super::builder::inherits_constructors(self, id) {
                self.scopes.get_mut(&record).expect("made").add(&name, id);
            }
            // An anonymous struct or union's members are found here.
            if name.is_empty() && self.record(id).is_some() {
                self.instantiate_members(id);
                let names: Vec<(std::rc::Rc<str>, Vec<EntityId>)> = self
                    .scopes
                    .get(&id)
                    .map(|t| {
                        t.names
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                for (n, ids) in names {
                    for i in ids {
                        self.scopes.get_mut(&record).expect("made").add(&n, i);
                    }
                }
            }
            if let EntityKind::Enumeration(e) = &self.entity(id).kind
                && !e.scoped
            {
                for c in self.entity(id).children.clone() {
                    let n = self.entity(c).name.clone();
                    self.scopes.get_mut(&record).expect("made").add(&n, c);
                }
            }
        }
        let friends = self
            .record(pattern)
            .map(|r| r.friend_declarations.clone())
            .unwrap_or_default();
        let friends: Vec<EntityId> = friends
            .into_iter()
            .filter_map(|f| made.get(&f).copied())
            .collect();
        if let Some(r) = self.record_mut(record) {
            r.friend_declarations = friends.clone();
        }
        // The substituted friend declarations are its own: link each to
        // the namespace-scope definition that defines it.
        for f in friends {
            self.link_friend(f);
        }
    }

    fn instantiate_member(
        &mut self,
        m: EntityId,
        parent: EntityId,
        made: &mut HashMap<EntityId, EntityId>,
    ) -> EntityId {
        let mut e = self.entity(m).clone();
        e.parent = Some(parent);
        e.pattern = Some(m);
        e.children = vec![];
        let id = EntityId(self.entities.len() as u32);
        let env = self.record(parent).and_then(|r| r.env.clone());
        let mut enumerators = vec![];
        match &mut e.kind {
            EntityKind::Record(r) => {
                r.friend_declarations.clear();
                if r.parameters.is_some() && r.written_arguments.is_none() {
                    // A member template: the same template, a member of
                    // this specialization.
                    r.first = made.get(&r.first).copied().unwrap_or(id);
                    if r.defined {
                        self.definitions.insert(r.first, id);
                    }
                } else if r.written_arguments.is_some() {
                    r.template = r
                        .template
                        .and_then(|t| made.get(&t).copied())
                        .or(r.template);
                    r.first = id;
                } else {
                    r.instance_of = Some(m);
                    r.env = env.clone();
                    r.instantiated = false;
                    r.first = made.get(&r.first).copied().unwrap_or(id);
                    if r.defined {
                        self.definitions.insert(r.first, id);
                    }
                }
            }
            EntityKind::Enumeration(_) => {
                enumerators = self.entity(m).children.clone();
            }
            _ => {}
        }
        let first = self.record(m).map(|r| r.first);
        if let Some(first) = first {
            made.entry(first).or_insert(id);
        }
        made.insert(m, id);
        self.push(e);
        self.entity_mut(parent).children.push(id);
        // A member template's partial and explicit specializations.
        if let Some(r) = self.record(id).cloned()
            && r.written_arguments.is_some()
            && let Some(t) = r.template
        {
            let set = self.specializations.entry(t).or_default();
            if r.parameters.is_some() {
                set.partial.push(id);
            } else {
                set.explicit.push(id);
                set.explicit_known = false;
            }
        }
        if let EntityKind::Enumeration(en) = &self.entity(id).kind {
            if en.defined {
                self.definitions.insert(id, id);
            }
            self.scopes.insert(id, Default::default());
            for c in enumerators {
                let mut k = self.entity(c).clone();
                k.parent = Some(id);
                k.pattern = Some(c);
                if let EntityKind::Enumerator { previous, .. } = &mut k.kind {
                    *previous = previous.and_then(|p| made.get(&p).copied());
                }
                let name = k.name.clone();
                let kid = self.push(k);
                made.insert(c, kid);
                self.entity_mut(id).children.push(kid);
                self.scopes.get_mut(&id).expect("made").add(&name, kid);
            }
        }
        id
    }

    /// A class's bases, as types, read once.
    pub fn bases(&mut self, record: EntityId) -> Rc<[TypeId]> {
        if let Some(b) = self.resolved_bases.get(&record) {
            return b.clone();
        }
        let Some(r) = self.record(record) else {
            return Rc::from(Vec::new());
        };
        let written = r.bases.clone();
        let ctx = self.context_of(record);
        self.resolving_bases.push(record);
        let mut out = vec![];
        let mut virtual_ = vec![];
        for base in written.iter() {
            if base.pack {
                let arg = TemplateArgument::Pack(Box::new(TemplateArgument::Type(
                    crate::syntax::TypeName::Named(base.name.clone()),
                )));
                for a in self.resolve_arguments(&[arg], &ctx) {
                    if let Arg::Type(t) = a {
                        out.push(t);
                        virtual_.push(base.virtual_);
                    }
                }
            } else {
                out.push(self.resolve_type_name(&base.name, &ctx));
                virtual_.push(base.virtual_);
            }
        }
        self.resolving_bases.retain(|r| *r != record);
        let out: Rc<[TypeId]> = Rc::from(out);
        self.resolved_bases.insert(record, out.clone());
        self.virtual_bases.insert(record, Rc::from(virtual_));
        out
    }

    /// Which of a class's bases, as `bases` lists them, are virtual.
    pub fn virtual_flags(&mut self, record: EntityId) -> Rc<[bool]> {
        self.bases(record);
        self.virtual_bases
            .get(&record)
            .cloned()
            .unwrap_or_else(|| Rc::from(Vec::new()))
    }
}

impl Sema {
    /// Arguments with packs' elements spliced in, but for an expansion of
    /// a pack not known, which stays one argument.
    fn flatten_known(&mut self, args: &[Arg]) -> Vec<Arg> {
        let mut out = vec![];
        for a in args {
            match a {
                Arg::Pack(items) if items.len() == 1 && self.arg_is_dependent(&items[0]) => {
                    out.push(a.clone())
                }
                Arg::Pack(items) => out.extend(items.iter().cloned()),
                a => out.push(a.clone()),
            }
        }
        out
    }

    /// Whether an argument names something that is not there, as
    /// substituting into `T::missing` does.
    pub(crate) fn arg_failed(&mut self, a: &Arg) -> bool {
        match a {
            Arg::Type(t) => self.type_failed(*t),
            Arg::Pack(items) => items.iter().any(|i| self.arg_failed(i)),
            _ => false,
        }
    }

    pub(crate) fn type_failed(&mut self, t: TypeId) -> bool {
        match self.ty(t).clone() {
            Type::Unknown(_) => true,
            Type::Decltype(_) => false,
            Type::Builtin(_) | Type::Record(_) | Type::Enum(_) | Type::Parameter(_) => false,
            Type::InitList(items) => items.iter().any(|(i, _)| self.type_failed(*i)),
            Type::Overloaded(_) => false,
            Type::Qualified { inner, .. }
            | Type::Pointer(inner)
            | Type::LValueReference(inner)
            | Type::RValueReference(inner)
            | Type::IncompleteArray(inner)
            | Type::Atomic(inner)
            | Type::ConstantArray { element: inner, .. }
            | Type::DependentArray { element: inner, .. }
            | Type::Vector { element: inner, .. } => self.type_failed(inner),
            Type::MemberPointer { class, pointee } => {
                self.type_failed(class) || self.type_failed(pointee)
            }
            Type::Typedef { underlying, .. } => self.type_failed(underlying),
            Type::Elaborated { named, .. } => self.type_failed(named),
            Type::Substituted { replacement, .. } => self.type_failed(replacement),
            Type::DependentName { qualifier, .. } => self.type_failed(qualifier),
            Type::Specialization {
                arguments, aliased, ..
            } => {
                arguments.iter().any(|a| self.arg_failed(a))
                    || aliased.is_some_and(|a| self.type_failed(a))
            }
            Type::Function {
                result, parameters, ..
            } => self.type_failed(result) || parameters.iter().any(|p| self.type_failed(*p)),
        }
    }

    /// Whether two canonical arguments are the same.
    pub(crate) fn same_arg(&self, a: &Arg, b: &Arg) -> bool {
        match (a, b) {
            (Arg::Type(x), Arg::Type(y)) => x == y,
            (Arg::Value(v) | Arg::Written(v, _), Arg::Value(w) | Arg::Written(w, _)) => {
                v.integer() == w.integer()
            }
            (Arg::Template(x), Arg::Template(y)) => {
                let x = self.record(*x).map(|r| r.first).unwrap_or(*x);
                let y = self.record(*y).map(|r| r.first).unwrap_or(*y);
                x == y
            }
            (Arg::Pack(xs), Arg::Pack(ys)) => {
                xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| self.same_arg(x, y))
            }
            _ => false,
        }
    }
}

/// Template arguments with the last pack's elements spliced in.
pub(crate) fn flatten(args: &[Arg]) -> Vec<Arg> {
    let mut out = vec![];
    for a in args {
        match a {
            Arg::Pack(items) => out.extend(items.iter().cloned()),
            a => out.push(a.clone()),
        }
    }
    out
}

/// A value converted to an integer type's width and signedness.
fn convert(sema: &mut Sema, v: i128, ty: TypeId) -> i128 {
    let c = sema.canonical(ty);
    let b = match *sema.ty(c) {
        Type::Builtin(b) => b,
        Type::Enum(e) => {
            let u = sema.enum_underlying(e);
            match *sema.ty(u) {
                Type::Builtin(b) => b,
                _ => return v,
            }
        }
        _ => return v,
    };
    if b == Builtin::Bool {
        return (v != 0) as i128;
    }
    if !b.is_integer() {
        return v;
    }
    let bits = b.size_align().0 * 8;
    if bits >= 128 {
        return v;
    }
    let mask = (1i128 << bits) - 1;
    let u = v & mask;
    if b.is_signed() && u >> (bits - 1) & 1 == 1 {
        u - (1i128 << bits)
    } else {
        u
    }
}

pub(crate) fn convert_value(sema: &mut Sema, v: i128, ty: TypeId) -> i128 {
    convert(sema, v, ty)
}
