//! Name lookup over a unit's entities.

use std::{collections::HashSet, rc::Rc};

use super::{EntityId, EntityKind, FunctionKind, Sema, Type};
use crate::syntax::{Name, UnqualifiedName};

impl Sema {
    /// What an unqualified name means where `from` is: the entities found
    /// in the innermost scope that declares it, from `from` outwards.
    pub fn lookup(&mut self, name: &str, from: EntityId) -> Vec<EntityId> {
        self.lookup_before(name, from, None)
    }

    /// [`lookup`](Self::lookup) at token `before`: declarations written
    /// after it are not found, as an expression's lookup sees only what
    /// precedes it.
    pub(crate) fn lookup_before(
        &mut self,
        name: &str,
        from: EntityId,
        before: Option<usize>,
    ) -> Vec<EntityId> {
        let limit = self.member_lookup_limit(from);
        let mut current = Some(from);
        while let Some(e) = current {
            let mut found = self.lookup_at(name, e, from, limit, before);
            found.retain(|f| !self.declaring_aliases.contains(f));
            if !found.is_empty() {
                return found;
            }
            current = self.entity(e).parent;
        }
        vec![]
    }

    /// What a name before `::` names: lookup that sees only namespaces,
    /// types and templates, passing over functions and variables.
    pub(crate) fn lookup_prefix(&mut self, name: &str, from: EntityId) -> Vec<EntityId> {
        let limit = self.member_lookup_limit(from);
        let mut current = Some(from);
        while let Some(e) = current {
            let mut found = self.lookup_at(name, e, from, limit, None);
            found.retain(|f| !self.declaring_aliases.contains(f));
            let mut kept = vec![];
            for f in found {
                let names_scope = self.follow(f).iter().any(|g| {
                    matches!(
                        self.entity(*g).kind,
                        EntityKind::Namespace { .. }
                            | EntityKind::NamespaceAlias(_)
                            | EntityKind::Record(_)
                            | EntityKind::Enumeration(_)
                            | EntityKind::Alias(_)
                            | EntityKind::TemplateParameter(_)
                    )
                });
                if names_scope {
                    kept.push(f);
                }
            }
            if !kept.is_empty() {
                return kept;
            }
            current = self.entity(e).parent;
        }
        vec![]
    }

    /// When `from` is a non-complete-class member declaration inside a class
    /// (a static data member without an out-of-class initializer, a field, a
    /// type alias, an enumeration, or an enumerator — not a local inside a
    /// function body), returns its declaration token position so enclosing
    /// classes hide members declared after it.
    fn member_lookup_limit(&self, from: EntityId) -> Option<usize> {
        let mut in_record = false;
        let mut cursor = self.entity(from).parent;
        while let Some(c) = cursor {
            match self.entity(c).kind {
                EntityKind::Function(_) => return None,
                EntityKind::Record(_) => {
                    in_record = true;
                    break;
                }
                EntityKind::Namespace { .. } | EntityKind::Unit => break,
                _ => cursor = self.entity(c).parent,
            }
        }
        if !in_record {
            return None;
        }
        match &self.entity(from).kind {
            EntityKind::Variable(v) => {
                if let Some(outside) = v.defined_outside
                    && v.initializer.as_ref().is_some_and(|i| i.start >= outside)
                {
                    return None;
                }
                self.entity(from).at
            }
            EntityKind::Field(_)
            | EntityKind::Alias(_)
            | EntityKind::Enumeration(_)
            | EntityKind::Enumerator { .. } => self.entity(from).at,
            _ => None,
        }
    }

    /// The names a single scope gives, without looking outwards.
    fn lookup_at(
        &mut self,
        name: &str,
        e: EntityId,
        from: EntityId,
        limit: Option<usize>,
        before: Option<usize>,
    ) -> Vec<EntityId> {
        match &self.entity(e).kind {
            EntityKind::Record(_) => {
                if let Some(def) = self.definition(e) {
                    let found = self.lookup_member_before(def, name, from, limit);
                    if !found.is_empty() {
                        return found;
                    }
                }
                if *self.entity(e).name == *name {
                    return vec![e];
                }
                if let Some(p) = self.find_parameter(e, name) {
                    return vec![p];
                }
                self.find_outer_parameter(e, name).into_iter().collect()
            }
            EntityKind::Namespace { first, .. } => {
                let first = *first;
                self.lookup_namespace_before(first, name, before)
            }
            EntityKind::Unit => self.lookup_namespace_before(EntityId::UNIT, name, before),
            // Inside an enumeration, its enumerators.
            EntityKind::Enumeration(_) => self
                .scopes
                .get(&e)
                .and_then(|t| t.names.get(name))
                .cloned()
                .unwrap_or_default(),
            EntityKind::Function(_) => self
                .find_parameter(e, name)
                .or_else(|| self.find_header_parameter(e, name))
                .into_iter()
                .collect(),
            EntityKind::Concept => self.find_parameter(e, name).into_iter().collect(),
            EntityKind::Block => {
                let limit = match (self.block_lookup_pos, before) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                self.scopes
                    .get(&e)
                    .and_then(|t| t.names.get(name))
                    .map(|ids| {
                        ids.iter()
                            .copied()
                            .filter(|&id| match (limit, self.entity(id).at) {
                                (Some(at), Some(decl_at)) => decl_at < at,
                                _ => true,
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            }
            EntityKind::Alias(_) | EntityKind::Variable(_) | EntityKind::Using(_) => {
                // A local alias (or using-declaration) is the scope of
                // what follows it.
                if let Some(ids) = self.scopes.get(&e).and_then(|t| t.names.get(name)) {
                    return ids.clone();
                }
                self.find_parameter(e, name).into_iter().collect()
            }
            _ => vec![],
        }
    }

    /// The template parameter named `name` of a template, or of the
    /// template a specialization was made from.
    pub(crate) fn find_parameter(&self, e: EntityId, name: &str) -> Option<EntityId> {
        self.parameters_of(e)?
            .iter()
            .copied()
            .find(|p| *self.entity(*p).name == *name)
    }

    /// The enclosing template's parameter that a member class defined
    /// outside it names `name` in its template header.
    fn find_outer_parameter(&self, e: EntityId, name: &str) -> Option<EntityId> {
        let mut at = e;
        loop {
            if let Some(header) = self.outer_parameters.get(&at) {
                let i = header.iter().position(|p| *self.entity(*p).name == *name)?;
                let enclosing = self.entity(at).parent?;
                return self.parameters_of(enclosing)?.get(i).copied();
            }
            at = self.record(at)?.instance_of?;
        }
    }

    /// The enclosing class template's parameter that a member function
    /// defined outside it names `name` in its template header, or its
    /// copy's in a specialization.
    fn find_header_parameter(&self, e: EntityId, name: &str) -> Option<EntityId> {
        let header = self
            .outer_parameters
            .get(&e)
            .or_else(|| self.outer_parameters.get(&self.entity(e).pattern?))?;
        let i = header.iter().position(|p| *self.entity(*p).name == *name)?;
        // The header's parameters are those of the class templates around
        // the function, outermost first.
        let mut classes = vec![];
        let mut at = self.entity(e).parent;
        while let Some(c) = at {
            if !matches!(self.entity(c).kind, EntityKind::Record(_)) {
                break;
            }
            if let Some(p) = self.parameters_of(c) {
                classes.push(p);
            }
            at = self.entity(c).parent;
        }
        classes.into_iter().rev().flatten().nth(i).copied()
    }

    /// A template's parameters: its own, or those of what a made
    /// specialization was made from.
    pub(crate) fn parameters_of(&self, e: EntityId) -> Option<&[EntityId]> {
        match &self.entity(e).kind {
            EntityKind::Record(r) => match (&r.parameters, r.instance_of) {
                (Some(p), _) => Some(p),
                (None, Some(pattern)) => self.parameters_of(pattern),
                _ => None,
            },
            EntityKind::Alias(a) => a.parameters.as_deref(),
            EntityKind::Function(f) => f.parameters.as_deref(),
            EntityKind::Variable(v) => v.parameters.as_deref(),
            EntityKind::Concept => self.concepts.get(&e).map(|(p, _)| &**p),
            _ => None,
        }
    }

    /// A namespace's members named `name`, with its inline namespaces'
    /// and those of the namespaces it uses.
    pub fn lookup_namespace(&self, first: EntityId, name: &str) -> Vec<EntityId> {
        self.lookup_namespace_before(first, name, None)
    }

    /// [`lookup_namespace`](Self::lookup_namespace) as seen from token
    /// `before`: only what is declared, and namespaces used, before it.
    pub(crate) fn lookup_namespace_before(
        &self,
        first: EntityId,
        name: &str,
        before: Option<usize>,
    ) -> Vec<EntityId> {
        let mut seen = vec![];
        let mut out = self.namespace_members(first, name, &mut seen, false, before);
        if out.is_empty() {
            let mut seen = vec![];
            out = self.namespace_members(first, name, &mut seen, true, before);
        }
        out
    }

    /// [`lookup_namespace_before`](Self::lookup_namespace_before) for
    /// argument-dependent lookup, which ignores using-directives in
    /// associated namespaces ([basic.lookup.argdep]/4.1).
    pub(crate) fn lookup_namespace_adl(
        &self,
        first: EntityId,
        name: &str,
        before: Option<usize>,
    ) -> Vec<EntityId> {
        let mut seen = vec![];
        self.namespace_members(first, name, &mut seen, false, before)
    }

    fn namespace_members(
        &self,
        first: EntityId,
        name: &str,
        seen: &mut Vec<EntityId>,
        using: bool,
        before: Option<usize>,
    ) -> Vec<EntityId> {
        if seen.contains(&first) {
            return vec![];
        }
        seen.push(first);
        let Some(table) = self.scopes.get(&first) else {
            return vec![];
        };
        let visible = |at: Option<usize>| match (at, before) {
            (Some(at), Some(before)) => at < before,
            _ => true,
        };
        let mut out: Vec<EntityId> = table
            .names
            .get(name)
            .map(|ids| {
                ids.iter()
                    .copied()
                    .filter(|&i| visible(self.entity(i).at))
                    .collect()
            })
            .unwrap_or_default();
        for &i in &table.inline {
            out.extend(self.namespace_members(i, name, seen, using, before));
        }
        if using && out.is_empty() {
            for &(u, at) in &table.using {
                if visible(at) {
                    out.extend(self.namespace_members(u, name, seen, true, before));
                }
            }
        }
        out
    }

    /// `candidates` of a call written at token `at`, without the
    /// redeclarations written at or after it: a default argument such a
    /// declaration adds is not yet seen there, and the earlier
    /// declaration of the same function stays.
    pub(crate) fn seen_at(&mut self, candidates: &mut Vec<EntityId>, at: usize) {
        let earlier: Vec<EntityId> = candidates
            .iter()
            .copied()
            .filter(|&f| self.entity(f).at.is_none_or(|a| a < at))
            .collect();
        let mut kept = vec![];
        for &f in candidates.iter() {
            let later = self.entity(f).at.is_some_and(|a| a >= at);
            if !later || !self.redeclares_any(f, &earlier) {
                kept.push(f);
            }
        }
        *candidates = kept;
    }

    /// Whether `g` is a function (not a template) declared again among
    /// `functions`: the same type, declared in the same namespace.
    fn redeclares_any(&mut self, g: EntityId, functions: &[EntityId]) -> bool {
        let Some(gt) = self.plain_function_type(g) else {
            return false;
        };
        let home = self.declaring_namespace(g);
        for &f in functions {
            if let Some(ft) = self.plain_function_type(f)
                && self.same_function_type(gt, ft)
                && home.is_some()
                && self.declaring_namespace(f) == home
            {
                return true;
            }
        }
        false
    }

    /// The namespace (its first declaration) an entity is declared in,
    /// through `extern "C"` blocks.
    fn declaring_namespace(&mut self, e: EntityId) -> Option<EntityId> {
        let mut p = self.entity(e).parent?;
        while matches!(self.entity(p).kind, EntityKind::Linkage(_)) {
            p = self.entity(p).parent?;
        }
        self.namespace_first(p)
    }

    /// A function's type, none for a template or anything else.
    fn plain_function_type(&mut self, f: EntityId) -> Option<super::TypeId> {
        let EntityKind::Function(func) = self.entity(f).kind.clone() else {
            return None;
        };
        if func.parameters.is_some() || self.typing_functions.contains(&f) {
            return None;
        }
        self.typing_functions.push(f);
        let ctx = self.context_of(f);
        let t = self.resolve_type(&func.ty, &ctx);
        self.typing_functions.retain(|g| *g != f);
        Some(t)
    }

    /// The first declaration of the namespace `scope` names: itself, the
    /// unit, or an alias's target. None for anything else.
    fn namespace_first(&mut self, scope: EntityId) -> Option<EntityId> {
        match &self.entity(scope).kind {
            EntityKind::Namespace { first, .. } => Some(*first),
            EntityKind::Unit => Some(EntityId::UNIT),
            EntityKind::NamespaceAlias(target) => {
                let target = target.clone();
                let parent = self.entity(scope).parent.unwrap_or(EntityId::UNIT);
                let ns = self.find_namespace(&target, parent)?;
                self.namespace_first(ns)
            }
            _ => None,
        }
    }

    /// `std::strong_ordering` or another comparison category, the class
    /// a built-in `<=>` gives: none when `<compare>` does not declare it.
    pub(crate) fn comparison_category(&mut self, name: &str) -> Option<super::TypeId> {
        let std = self
            .lookup_namespace(EntityId::UNIT, "std")
            .into_iter()
            .find_map(|e| match self.entity(e).kind {
                EntityKind::Namespace { first, .. } => Some(first),
                _ => None,
            })?;
        let class = self
            .lookup_namespace(std, name)
            .into_iter()
            .find(|e| matches!(self.entity(*e).kind, EntityKind::Record(_)))?;
        Some(self.type_of_entity(class))
    }

    /// A class's members named `name`, with those of its bases when it
    /// declares none itself. Constructors are not found by name.
    pub fn lookup_member(&mut self, record: EntityId, name: &str) -> Vec<EntityId> {
        self.lookup_member_before(record, name, EntityId::UNIT, None)
    }

    /// Like [`lookup_member`](Self::lookup_member), but when `limit` is given
    /// only considers own members of `record` declared before token `limit`
    /// (plus `from` itself); base classes are already complete and unrestricted.
    fn lookup_member_before(
        &mut self,
        record: EntityId,
        name: &str,
        from: EntityId,
        limit: Option<usize>,
    ) -> Vec<EntityId> {
        let mut own = self.own_members(record, name);
        own.retain(|i| {
            !self.declaring_aliases.contains(i)
                && limit.is_none_or(|l| *i == from || self.entity(*i).at.is_none_or(|a| a < l))
        });
        if !own.is_empty() || self.resolving_bases.contains(&record) {
            return own;
        }
        let bases = self.bases(record);
        for base in bases.iter() {
            let Some(b) = self.record_of(*base) else {
                continue;
            };
            let Some(def) = self.definition(b) else {
                continue;
            };
            if def == record {
                continue;
            }
            // A base's injected-class-name: `typename D::B` in `D`, a
            // class derived from `B<...>`, names that base, unless the
            // base declares a member of its own name, which hides it.
            if *self.entity(def).name == *name && self.own_members(def, name).is_empty() {
                return vec![b];
            }
            let found = self.lookup_member(def, name);
            if !found.is_empty() {
                return found;
            }
        }
        vec![]
    }

    /// Whether a class's own scope has `b`, a base class, under its
    /// injected-class-name: the base itself, an alias, or `Base`, names
    /// that base where a name is read.
    pub(crate) fn names_base(&mut self, record: EntityId, name: &str, b: EntityId) -> bool {
        let ids = self.qualifier_members(record, name);
        ids.into_iter().any(|i| self.entity_names_base(i, b))
    }

    /// Merge lookup sets by subobject, discarding a declaration only when
    /// its subobject is a base of one that declares another candidate.
    fn qualifier_members(&mut self, record: EntityId, name: &str) -> Vec<EntityId> {
        let mut pending = vec![(vec![record], vec![record])];
        let mut seen = HashSet::new();
        let mut found = vec![];
        while let Some((path, ancestors)) = pending.pop() {
            if !seen.insert(path.clone()) {
                continue;
            }
            let current = *path.last().expect("a subobject has a class");
            let mut own = self.own_members(current, name);
            own.retain(|i| !self.declaring_aliases.contains(i) && self.names_qualifier(*i));
            if !own.is_empty() {
                found.extend(own.into_iter().map(|id| (id, path.clone())));
            } else if current != record && *self.entity(current).name == *name {
                found.push((current, path));
            } else {
                pending.extend(self.base_subobjects(&path, &ancestors));
            }
        }
        let mut out = vec![];
        for (i, (id, path)) in found.iter().enumerate() {
            let hidden = found.iter().enumerate().any(|(j, (_, other))| {
                i != j && path != other && self.is_base_subobject(other, path)
            });
            if !hidden && !out.contains(id) {
                out.push(*id);
            }
        }
        out
    }

    fn names_qualifier(&mut self, id: EntityId) -> bool {
        match self.entity(id).kind {
            EntityKind::Record(_)
            | EntityKind::Enumeration(_)
            | EntityKind::Alias(_)
            | EntityKind::TemplateParameter(_) => true,
            EntityKind::Using(_) if !self.following.contains(&id) => {
                self.following.push(id);
                let named = self.using_named(id);
                let found = named.into_iter().any(|i| self.names_qualifier(i));
                self.following.pop();
                found
            }
            _ => false,
        }
    }

    fn base_subobjects(
        &mut self,
        path: &[EntityId],
        ancestors: &[EntityId],
    ) -> Vec<(Vec<EntityId>, Vec<EntityId>)> {
        let current = *path.last().expect("a subobject has a class");
        let bases = self.bases(current);
        let virtual_ = self.virtual_flags(current);
        let mut out = vec![];
        for (i, base) in bases.iter().enumerate() {
            let Some(def) = self.record_of(*base).and_then(|r| self.definition(r)) else {
                continue;
            };
            if ancestors.contains(&def) {
                continue;
            }
            // A virtual edge reaches the same subobject from every path;
            // nonvirtual edges retain the path to their containing object.
            let mut next = if virtual_.get(i).copied().unwrap_or(false) {
                vec![]
            } else {
                path.to_vec()
            };
            next.push(def);
            let mut parents = ancestors.to_vec();
            parents.push(def);
            out.push((next, parents));
        }
        out
    }

    fn is_base_subobject(&mut self, derived: &[EntityId], base: &[EntityId]) -> bool {
        let mut pending = vec![(derived.to_vec(), derived.to_vec())];
        let mut seen = HashSet::new();
        while let Some((path, ancestors)) = pending.pop() {
            if !seen.insert(path.clone()) {
                continue;
            }
            for (next, parents) in self.base_subobjects(&path, &ancestors) {
                if next == base {
                    return true;
                }
                pending.push((next, parents));
            }
        }
        false
    }

    fn entity_names_base(&mut self, id: EntityId, b: EntityId) -> bool {
        if id == b {
            return true;
        }
        match self.entity(id).kind {
            EntityKind::Using(_) if !self.following.contains(&id) => {
                self.following.push(id);
                let named = self.using_named(id);
                let found = named.into_iter().any(|i| self.entity_names_base(i, b));
                self.following.pop();
                found
            }
            EntityKind::Alias(_) => {
                let t = self.type_of_entity(id);
                let c = self.canonical(t);
                self.record_of(c)
                    .is_some_and(|rec| self.definition(rec) == Some(b) || rec == b)
            }
            _ => false,
        }
    }

    /// What a using-declaration `using Q::name;` brings into its scope:
    /// the members of `Q` named `name`, `Q` named as a type (`Base`,
    /// `btree::btree_container`), which a base's injected-class-name may
    /// stand for.
    pub(crate) fn using_named(&mut self, u: EntityId) -> Vec<EntityId> {
        let EntityKind::Using(d) = &self.entity(u).kind else {
            return vec![];
        };
        let d = d.clone();
        let Some((last, prefix)) = d.name.parts.split_last() else {
            return vec![];
        };
        let UnqualifiedName::Identifier(ident) = &last.name else {
            return vec![];
        };
        let scope = self.entity(u).parent.unwrap_or(EntityId::UNIT);
        let member_of = if prefix.is_empty() {
            None
        } else {
            let ctx = self.context_of(scope);
            let written = crate::syntax::TypeName::Named(Name {
                global: d.name.global,
                parts: prefix.to_vec(),
            });
            let t = self.resolve_type(&written, &ctx);
            let c = self.canonical(t);
            if matches!(self.ty(c), Type::Unknown(_)) {
                None
            } else {
                self.record_of(c)
            }
        };
        if let Some(r) = member_of {
            return match self.definition(r) {
                Some(def) => self.lookup_in(def, ident),
                None => vec![],
            };
        }
        if prefix.iter().any(|part| part.arguments.is_some()) {
            return vec![];
        }
        let prefix = Name {
            global: d.name.global,
            parts: prefix.to_vec(),
        };
        self.find_scope_entity(&prefix, scope)
            .map(|s| self.lookup_in(s, ident))
            .unwrap_or_default()
    }

    /// The members a class itself declares named `name`, not its bases'.
    /// Constructors are not found by name.
    fn own_members(&mut self, record: EntityId, name: &str) -> Vec<EntityId> {
        self.instantiate_members(record);
        self.scopes
            .get(&record)
            .and_then(|t| t.names.get(name))
            .map(|ids| {
                ids.iter()
                    .copied()
                    .filter(|i| {
                        !matches!(&self.entity(*i).kind,
                            EntityKind::Function(f) if f.kind == FunctionKind::Constructor)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The members of a namespace, class or enumeration named `name`.
    pub fn lookup_in(&mut self, scope: EntityId, name: &str) -> Vec<EntityId> {
        match &self.entity(scope).kind {
            EntityKind::Namespace { first, .. } => {
                let first = *first;
                self.lookup_namespace(first, name)
            }
            EntityKind::Unit => self.lookup_namespace(EntityId::UNIT, name),
            EntityKind::Record(_) => match self.definition(scope) {
                Some(def) => self.lookup_member(def, name),
                None => vec![],
            },
            EntityKind::Enumeration(_) => match self.definition(scope) {
                Some(def) => self
                    .scopes
                    .get(&def)
                    .and_then(|t| t.names.get(name))
                    .cloned()
                    .unwrap_or_default(),
                None => vec![],
            },
            EntityKind::NamespaceAlias(target) => {
                let target = target.clone();
                let parent = self.entity(scope).parent.unwrap_or(EntityId::UNIT);
                match self.find_namespace(&target, parent) {
                    Some(ns) => self.lookup_namespace(ns, name),
                    None => vec![],
                }
            }
            _ => vec![],
        }
    }

    /// What a using-declaration brings in, or the entity itself.
    pub fn follow(&mut self, id: EntityId) -> Vec<EntityId> {
        match &self.entity(id).kind {
            EntityKind::Using(_) if self.following.contains(&id) => vec![],
            EntityKind::Using(_) => {
                self.following.push(id);
                let out = self.follow_using(id);
                self.following.retain(|f| *f != id);
                out
            }
            _ => vec![id],
        }
    }

    fn follow_using(&mut self, id: EntityId) -> Vec<EntityId> {
        match &self.entity(id).kind {
            EntityKind::Using(d) => {
                let d = d.clone();
                let parent = self.entity(id).parent.unwrap_or(EntityId::UNIT);
                // `using ::x;` names the global one.
                if d.name.parts.len() < 2 && !d.name.global {
                    return vec![];
                }
                let prefix = Name {
                    global: d.name.global,
                    parts: d.name.parts[..d.name.parts.len() - 1].to_vec(),
                };
                let Some(scope) = self.find_scope_entity(&prefix, parent) else {
                    return vec![];
                };
                let UnqualifiedName::Identifier(last) = &d.name.last().name else {
                    return vec![];
                };
                let last = last.clone();
                // From a namespace, only what it declares before the
                // using-declaration: a reopening later adds nothing.
                let found = match self.namespace_first(scope) {
                    Some(ns) => {
                        let mut found = self.lookup_namespace_before(ns, &last, self.entity(id).at);
                        // A later redeclaration of a function imported is
                        // the same function, with the default arguments it
                        // adds.
                        for g in self.lookup_namespace(ns, &last) {
                            if !found.contains(&g) && self.redeclares_any(g, &found) {
                                found.push(g);
                            }
                        }
                        found
                    }
                    None => self.lookup_in(scope, &last),
                };
                found
                    .into_iter()
                    .filter(|f| *f != id)
                    .flat_map(|f| self.follow(f))
                    .collect()
            }
            _ => vec![id],
        }
    }

    /// The scope a qualified name's qualifier names, read as
    /// [`resolve_name`](Self::resolve_name) reads it where `ctx` is: a
    /// namespace, or a class (a template's specialization, not the
    /// template). None for an unqualified name.
    pub(crate) fn qualifier_scope(
        &mut self,
        name: &Name,
        ctx: &super::Context,
    ) -> Option<EntityId> {
        if name.parts.len() < 2 {
            return name.global.then_some(EntityId::UNIT);
        }
        let q = match self.resolve_qualifier(name, ctx)? {
            super::Found::Entity(q) => q,
            super::Found::Type(t) => self.record_of(t)?,
        };
        Some(self.definition(q).unwrap_or(q))
    }

    /// What a qualified name's last part finds in the scope its qualifier
    /// names ([`qualifier_scope`](Self::qualifier_scope)). In a namespace,
    /// only what is declared before the name is written: a namespace
    /// reopened later adds nothing to an earlier call.
    pub(crate) fn qualified_lookup(&mut self, name: &Name, ctx: &super::Context) -> Vec<EntityId> {
        let Some(part) = name.parts.last() else {
            return vec![];
        };
        let last = super::builder::spelling(name).to_string();
        if last.is_empty() {
            return vec![];
        }
        let Some(q) = self.qualifier_scope(name, ctx) else {
            return vec![];
        };
        match self.namespace_first(q) {
            Some(ns) => self.lookup_namespace_before(ns, &last, Some(part.at)),
            None => self.lookup_in(q, &last),
        }
    }

    /// The namespace or class a name without template arguments names,
    /// looked up as a nested-name-specifier is: as its first declaration
    /// for a namespace, its definition (or first declaration) for a
    /// class.
    pub fn find_scope_entity(&mut self, name: &Name, from: EntityId) -> Option<EntityId> {
        let mut scope: Option<EntityId> = if name.global {
            Some(EntityId::UNIT)
        } else {
            None
        };
        for part in &name.parts {
            let UnqualifiedName::Identifier(id) = &part.name else {
                return None;
            };
            let found = match scope {
                None => self.lookup_prefix(id, from),
                Some(s) => self.lookup_in(s, id),
            };
            let mut next = None;
            for f in found {
                for f in self.follow(f) {
                    match &self.entity(f).kind {
                        EntityKind::Namespace { first, .. } => next = Some(*first),
                        EntityKind::NamespaceAlias(target) => {
                            let target = target.clone();
                            let parent = self.entity(f).parent.unwrap_or(EntityId::UNIT);
                            next = self.find_namespace(&target, parent);
                        }
                        EntityKind::Record(_) | EntityKind::Enumeration(_) => {
                            next = Some(self.definition(f).unwrap_or(f));
                        }
                        EntityKind::Alias(_) => {
                            let ty = self.alias_type(f);
                            next = ty.and_then(|t| self.record_of(t));
                        }
                        _ => {}
                    }
                    if next.is_some() {
                        break;
                    }
                }
                if next.is_some() {
                    break;
                }
            }
            scope = Some(next?);
        }
        scope
    }

    /// The first declaration of the namespace a name names.
    pub fn find_namespace(&mut self, name: &Name, from: EntityId) -> Option<EntityId> {
        let e = self.find_scope_entity(name, from)?;
        match &self.entity(e).kind {
            EntityKind::Namespace { first, .. } => Some(*first),
            EntityKind::Unit => Some(e),
            _ => None,
        }
    }

    /// The class or enumeration a name names, without template arguments.
    pub fn find_type_entity(&mut self, name: &Name, from: EntityId) -> Option<EntityId> {
        let e = self.find_scope_entity(name, from)?;
        matches!(
            self.entity(e).kind,
            EntityKind::Record(_) | EntityKind::Enumeration(_)
        )
        .then_some(e)
    }

    /// Whether an entity lies in a template's pattern, where what it
    /// means depends on arguments not yet given: a class template's
    /// members, or a nested class of one.
    pub fn in_template_pattern(&self, id: EntityId) -> bool {
        let mut at = Some(id);
        while let Some(e) = at {
            let parameters = match &self.entity(e).kind {
                EntityKind::Record(_) => self.record(e).and_then(|r| r.parameters.as_ref()),
                EntityKind::Function(f) => f.parameters.as_ref(),
                _ => None,
            };
            if parameters.is_some_and(|p| !p.is_empty()) {
                return true;
            }
            at = self.entity(e).parent;
        }
        false
    }

    pub fn is_class_template(&self, id: EntityId) -> bool {
        self.record(id)
            .is_some_and(|r| r.parameters.is_some() && r.written_arguments.is_none())
    }

    /// The first declaration of the class template `name` seen from `from`.
    pub(crate) fn find_class_template(&mut self, name: &str, from: EntityId) -> Option<EntityId> {
        let found = self.lookup(name, from);
        let mut followed = vec![];
        for f in found {
            followed.extend(self.follow(f));
        }
        followed
            .into_iter()
            .find(|f| self.is_class_template(*f))
            .map(|f| self.record(f).map(|r| r.first).unwrap_or(f))
    }

    /// All declarations of a class template, first first.
    pub(crate) fn template_declarations(&self, template: EntityId) -> Vec<EntityId> {
        let e = self.entity(template);
        let Some(parent) = e.parent else {
            return vec![template];
        };
        let scope = self.scope_key(parent);
        let name: Rc<str> = e.name.clone();
        let mut out: Vec<EntityId> = self
            .scopes
            .get(&scope)
            .and_then(|t| t.names.get(&name))
            .map(|ids| {
                ids.iter()
                    .copied()
                    .filter(|i| self.is_class_template(*i))
                    .collect()
            })
            .unwrap_or_default();
        if out.is_empty() {
            out.push(template);
        }
        out
    }
}
