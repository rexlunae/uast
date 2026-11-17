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

use super::{LowerError, ProgramLowering};
use crate::sema::{EntityId, EntityKind, Type};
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
        let spelling = self.sema.qualified_spelling(f);
        let signature = self.sema.signature(f)?;
        Some(format!("fn {spelling} {signature:?}"))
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
        Some(format!("var {}", self.sema.qualified_spelling(e)))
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
    fn namespace_redeclarations(&mut self, e: EntityId) -> Vec<EntityId> {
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
                    EntityKind::Function(_) => self.function_linkage(e),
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
        if !self.linked() {
            return Ok(None);
        }
        let Some(spelling) = self.function_linkage(f) else {
            return Ok(None);
        };
        let Some((unit, def)) = self.defined_elsewhere(&spelling, true)? else {
            return Ok(None);
        };
        self.in_unit(unit, |p| {
            let env = p.sema.env_of(def);
            p.function(def, env)
        })
        .map(Some)
    }
}
