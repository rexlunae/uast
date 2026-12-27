use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{CallingConvention, Program, Signedness, ValueType};

use super::initial::Initial;
use super::{Body, FunctionKey, LowerError, Lowered, Pending, PendingKind};
use crate::sema::{Builtin, EntityId, EntityKind, Env, Sema, Type, TypeId};

type Result<T> = std::result::Result<T, LowerError>;

/// Classes a lowering found it cannot lower as records, each by its
/// unit and definition and with why, shared with the lowering's caller.
pub(crate) type Declining = std::rc::Rc<std::cell::RefCell<Vec<((usize, EntityId), String)>>>;

/// The fields of a record, each by its name, with its offset in bytes
/// and its type, in order.
pub(crate) type RecordFields = Rc<[(String, u64, ValueType)]>;

/// The program being lowered: the functions lowered so far, those called
/// and still to lower, and the types and globals they use.
///
/// A program may be several translation units linked together. One unit
/// is lowered at a time, its [`Sema`] in `sema`; the others wait in
/// `parked`. A function or variable with external linkage that one unit
/// declares and another defines is the other's, under one name.
pub(crate) struct ProgramLowering<'s> {
    /// The unit being lowered.
    pub(crate) sema: &'s mut Sema,
    /// Its place among the units.
    pub(crate) unit: usize,
    /// The other units, each at its place.
    pub(crate) parked: Vec<Option<&'s mut Sema>>,
    /// Each unit's functions and variables with external linkage, by
    /// their linkage spelling: made the first time another unit looks.
    pub(crate) linkage: Vec<Option<HashMap<String, Vec<EntityId>>>>,
    /// The global holding each variable with external linkage, by its
    /// linkage spelling.
    linked_globals: HashMap<String, String>,
    pub(crate) program: Program,
    /// Each function's name, by what it is lowered from.
    functions: HashMap<FunctionKey, String>,
    /// The name a call uses for a function this unit declares and no unit
    /// linked with it defines, by its unit and declaration: the program
    /// declares it as the system's.
    pub(crate) unresolved_declarations: HashMap<(usize, EntityId), String>,
    /// Functions named and not yet lowered.
    queue: Vec<Pending>,
    /// The program's arrays, by element and length: among them the array
    /// of bytes a class object or array of each size is held in.
    pub(crate) arrays: HashMap<(ValueType, u64), uast_semantic::TypeId>,
    /// The global holding each variable at namespace scope or static
    /// member, by its unit and declaration.
    globals: HashMap<(usize, EntityId), String>,
    /// The global holding each variable template's specialization, by its
    /// unit and its name: the template's with its arguments.
    specialization_globals: HashMap<(usize, String), String>,
    /// The same globals by unit, the declaration each is made from and
    /// its parameters' values, which its initializer is lowered with.
    specialization_patterns: HashMap<(usize, EntityId, String), String>,
    /// The functions running globals' initializers, each with where its
    /// variable is declared: run before the entry function, in that
    /// order, as one translation unit runs them, the units in the order
    /// they are linked. Constant addresses first (`false`), as C++
    /// initializes them statically; then the rest.
    initializers: Vec<(bool, usize, usize, String)>,
    /// Every name given to a function or global.
    pub(crate) names: HashSet<String>,
    /// For each base a function or global was named from, the number
    /// put after it in the last name given so (1 for the base alone).
    name_numbers: HashMap<String, usize>,
    /// What each tag an object holds says of its part, by tag less one.
    pub(crate) tags: Vec<super::tag::Tag>,
    /// The number of the tag each part of a complete object holds where
    /// the object's class is the one that behaves, by unit, class and the
    /// part's offset: the first such in `tags`, found without reading the
    /// others.
    pub(crate) whole_tags: HashMap<(usize, EntityId, u64), u64>,
    /// The first tag of the parts of each class with virtual bases as a
    /// subobject of a complete object, by unit, the complete object's
    /// class, the subobject's offset and its class.
    pub(crate) contexts: HashMap<(usize, EntityId, u64, EntityId), u64>,
    /// The functions finding a virtual base from an object's tag, by the
    /// spelling of the base's type.
    pub(crate) virtual_base_functions: Vec<(String, String)>,
    /// The function giving the first tag of a subobject's parts.
    pub(crate) subobject_function: Option<String>,
    /// The virtual functions called, by unit, whether the call deletes,
    /// and the name of each one's dispatcher.
    pub(crate) dispatchers: Vec<(usize, EntityId, bool, String)>,
    /// Where each of `dispatchers` is, by its unit, function and
    /// whether it deletes.
    pub(crate) dispatcher_at: HashMap<(usize, EntityId, bool), usize>,
    /// The definitions, with their template arguments spelled, whose
    /// `auto` results are being deduced.
    pub(crate) deducing: Vec<(EntityId, String)>,
    /// What the `return` a deducing lowering stopped at returns: `None`
    /// within for `return;`.
    pub(crate) deduced: Option<Option<(crate::sema::TypeId, crate::sema::Category)>>,
    /// The enclosing locals a lambda's body names only in unevaluated
    /// operands (`sizeof(x)`), which it does not capture: by its unit and
    /// closure class, each with no value its body may read.
    pub(crate) unevaluated: HashMap<(usize, EntityId), Vec<super::Local>>,
    /// The class of the object enclosing a lambda that does not capture
    /// it, whose body may name its members only in unevaluated operands:
    /// by its unit and closure class.
    pub(crate) uncaptured_this: HashMap<(usize, EntityId), crate::sema::TypeId>,
    /// Whether classes are kept as records with their members
    /// ([`lower_classes`](super::lower_classes)).
    pub(crate) typed: bool,
    /// The record each class is held as where classes are kept, by its
    /// unit and definition: none for a class that is not plain.
    pub(crate) records: HashMap<(usize, EntityId), Option<ValueType>>,
    /// The interface each class is stated as where classes are kept, by
    /// its unit and definition: none for a class that is not one.
    pub(crate) interfaces: HashMap<(usize, EntityId), Option<ValueType>>,
    /// The classes not kept as records, though they could be, by unit
    /// and definition: those a lowering with them kept found it could
    /// not lower so ([`declining`](Self::declining)).
    pub(crate) unkept: HashSet<(usize, EntityId)>,
    /// The classes kept as records that this lowering found it cannot
    /// lower so, by unit and definition, each with why: shared with
    /// the caller, which reads it however the lowering ends and lowers
    /// again with them not kept.
    pub(crate) declining: Declining,
    /// The classes this lowering keeps as records, by unit and
    /// definition: shared with the caller, which reads those of the
    /// first lowering, where no class is left as bytes for another.
    pub(crate) kept: Rc<std::cell::RefCell<HashSet<(usize, EntityId)>>>,
    /// The classes the first lowering kept as records
    /// ([`kept`](Self::kept)): those that could be kept.
    pub(crate) first_kept: Rc<HashSet<(usize, EntityId)>>,
    /// The classes kept as records in the first lowering that this one
    /// leaves as bytes because they hold, in a member or an array, a
    /// class left as bytes, each with why: shared with the caller.
    pub(crate) holding_bytes: Declining,
    /// The names of the program's records and interfaces.
    pub(crate) type_names: HashSet<String>,
    /// For each spelling of a class as an identifier, the number put
    /// after it in the last name given a record or interface spelled
    /// so (1 for the spelling alone).
    pub(crate) type_numbers: HashMap<String, usize>,
    /// The classes kept as records that implement an interface: each
    /// by its unit and definition, with its record, the interface and
    /// the field its tag is in.
    pub(crate) implementing: BTreeMap<(usize, EntityId), super::implementing::Implementing>,
    /// The fields of each record an object is copied as field by field,
    /// each with its offset and type, found once for every copy.
    pub(crate) record_fields: HashMap<uast_semantic::TypeId, RecordFields>,
    /// The class each record that implements an interface is kept for,
    /// by the record: [`implementing`](Self::implementing) read the
    /// other way.
    pub(crate) implemented: HashMap<uast_semantic::TypeId, EntityId>,
    /// Whether a value of each record or array is or holds a record
    /// that implements an interface, found once for each.
    pub(crate) holding: HashMap<uast_semantic::TypeId, bool>,
    /// The array each function's `__func__` (or `__PRETTY_FUNCTION__`)
    /// names, one for every use: by its unit, scope and text.
    pub(crate) function_names: HashMap<(usize, EntityId, String), super::Operand>,
    /// The name of each member stated of each record, which another of
    /// its members may not have.
    pub(crate) member_names: HashSet<(uast_semantic::TypeId, String)>,
    /// For each record and name a member of it was to have, the number
    /// put after the name in the last name given one so (1 for the name
    /// alone).
    pub(crate) member_numbers: HashMap<(uast_semantic::TypeId, String), usize>,
    /// External declaration names pre-reserved on a retry pass so generated
    /// C++ function names (`fresh`) do not collide with emitted declarations.
    pub(crate) reserved_externals: HashSet<String>,
    /// External declaration names that collided with an already-allocated C++
    /// function name during this pass and must be reserved on retry.
    pub(crate) collided_externals: HashSet<String>,
}

impl<'s> ProgramLowering<'s> {
    /// The lowering of the translation units `units`, linked in order.
    pub(crate) fn new(units: Vec<&'s mut Sema>) -> Self {
        let mut parked: Vec<Option<&'s mut Sema>> = units.into_iter().map(Some).collect();
        let sema = parked[0].take().expect("one unit at least");
        let linkage = parked.iter().map(|_| None).collect();
        Self {
            sema,
            unit: 0,
            parked,
            linkage,
            linked_globals: HashMap::new(),
            program: Program::default(),
            functions: HashMap::new(),
            unresolved_declarations: HashMap::new(),
            queue: vec![],
            arrays: HashMap::new(),
            globals: HashMap::new(),
            specialization_globals: HashMap::new(),
            specialization_patterns: HashMap::new(),
            initializers: vec![],
            names: HashSet::new(),
            name_numbers: HashMap::new(),
            tags: vec![],
            whole_tags: HashMap::new(),
            contexts: HashMap::new(),
            virtual_base_functions: vec![],
            subobject_function: None,
            dispatchers: vec![],
            dispatcher_at: HashMap::new(),
            deducing: vec![],
            deduced: None,
            unevaluated: HashMap::new(),
            uncaptured_this: HashMap::new(),
            typed: false,
            records: HashMap::new(),
            interfaces: HashMap::new(),
            unkept: HashSet::new(),
            declining: Default::default(),
            kept: Default::default(),
            first_kept: Default::default(),
            holding_bytes: Default::default(),
            type_names: HashSet::new(),
            type_numbers: HashMap::new(),
            implementing: BTreeMap::new(),
            record_fields: HashMap::new(),
            implemented: HashMap::new(),
            holding: HashMap::new(),
            function_names: HashMap::new(),
            member_names: HashSet::new(),
            member_numbers: HashMap::new(),
            reserved_externals: HashSet::new(),
            collided_externals: HashSet::new(),
        }
    }

    /// Recovers the translation units in unit order for a retry pass.
    fn into_units(mut self) -> Vec<&'s mut Sema> {
        self.parked[self.unit] = Some(self.sema);
        self.parked
            .into_iter()
            .map(|u| u.expect("every unit present"))
            .collect()
    }

    /// Rebuilds a fresh lowering over the same units and `lower_classes` state,
    /// with `reserved` external symbol names kept out of `fresh`.
    fn retry_with_reserved(self, reserved: &HashSet<String>) -> Self {
        let typed = self.typed;
        let unkept = self.unkept.clone();
        let declining = Rc::clone(&self.declining);
        let kept = Rc::clone(&self.kept);
        let first_kept = Rc::clone(&self.first_kept);
        let holding_bytes = Rc::clone(&self.holding_bytes);
        declining.take();
        kept.take();
        holding_bytes.take();
        let mut next = Self::new(self.into_units());
        next.typed = typed;
        next.unkept = unkept;
        next.declining = declining;
        next.kept = kept;
        next.first_kept = first_kept;
        next.holding_bytes = holding_bytes;
        next.reserved_externals = reserved.clone();
        next.names.extend(reserved.iter().cloned());
        next
    }

    /// Lowers the entry function and every function it may call.
    pub(crate) fn run(mut self, entry: &str) -> Result<Lowered> {
        let mut reserved = HashSet::new();
        loop {
            let unit = self.unit;
            let result = self.lower_all(entry).map_err(|e| e.in_unit(unit))?;
            let newly_collided: Vec<String> = self
                .collided_externals
                .iter()
                .filter(|n| !reserved.contains(*n))
                .cloned()
                .collect();
            if newly_collided.is_empty() {
                return Ok(result);
            }
            reserved.extend(newly_collided);
            self = self.retry_with_reserved(&reserved);
        }
    }

    fn lower_all(&mut self, entry: &str) -> Result<Lowered> {
        let mut found = None;
        for unit in 0..self.parked.len() {
            if found.is_some() {
                break;
            }
            found = self.in_unit(unit, |p| {
                let mut found = None;
                for f in p.sema.lookup(entry, EntityId::UNIT) {
                    for f in p.sema.follow(f) {
                        if matches!(p.sema.entity(f).kind, EntityKind::Function(_))
                            && let Some(def) = p.sema.with_body(f)
                        {
                            found = Some((unit, def));
                        }
                    }
                }
                Ok(found)
            })?;
        }
        let (unit, def) =
            found.ok_or_else(|| LowerError::new(format!("no function `{entry}` is defined")))?;
        let name = self.in_unit(unit, |p| p.function(def, None))?;
        Ok(self.finish(name)?.0)
    }

    /// Lowers a library: every function its units define with external
    /// linkage in their own source files, and every function those may
    /// call. Each such function is one of the library's
    /// [`Lowered::exported`], under the name it was given; there is no
    /// entry. A library whose globals need code run before its first
    /// call (a dynamic initializer) is refused: no Rust code runs before
    /// a function of the library is called.
    pub(crate) fn run_library(mut self) -> Result<Lowered> {
        let mut reserved = HashSet::new();
        loop {
            let unit = self.unit;
            let result = self.lower_library().map_err(|e| e.in_unit(unit))?;
            let newly_collided: Vec<String> = self
                .collided_externals
                .iter()
                .filter(|n| !reserved.contains(*n))
                .cloned()
                .collect();
            if newly_collided.is_empty() {
                return Ok(result);
            }
            reserved.extend(newly_collided);
            self = self.retry_with_reserved(&reserved);
        }
    }

    fn lower_library(&mut self) -> Result<Lowered> {
        let mut exported = vec![];
        for unit in 0..self.parked.len() {
            let roots = self.in_unit(unit, |p| Ok(p.library_roots()))?;
            for def in roots {
                let name = self.in_unit(unit, |p| p.function(def, None))?;
                exported.push(name);
            }
        }
        if exported.is_empty() {
            return Err(LowerError::new(
                "the library defines no function with external linkage in its own sources",
            ));
        }
        for unit in 0..self.parked.len() {
            self.in_unit(unit, Self::refuse_startup_work)?;
        }
        let mut lowered = self.finish(String::new())?;
        if let Some((_, _, _, initializer)) = lowered.1.first() {
            return Err(LowerError::new(format!(
                "a library global needs code run before the library is first called \
                 (`{initializer}`), which Rust does not run"
            )));
        }
        // What calls into the library is outside the program: an exported
        // function keeps the signature it has.
        lowered.0.program.claims.exported = exported.iter().cloned().collect();
        lowered.0.exported = exported;
        Ok(lowered.0)
    }

    /// The functions this unit defines that a library exports: each with a
    /// body written in the unit's own source file (not a header it
    /// includes, whose functions every unit including it defines), at
    /// namespace scope, with external linkage (not `static`, not in an
    /// unnamed namespace), and not a template, whose specializations are
    /// made only where they are used.
    ///
    /// A function declared in one place and defined in another (`int
    /// n::f() {...}` after `namespace n { int f(); }`) is one function: the
    /// declaration, which has the definition's body, and is the library's
    /// when the definition is written in the unit's own file.
    fn library_roots(&mut self) -> Vec<EntityId> {
        let mut roots = vec![];
        let written_at: HashMap<EntityId, EntityId> = self
            .sema
            .attached
            .iter()
            .map(|(&def, &decl)| (decl, def))
            .collect();
        for i in 0..self.sema.entities.len() {
            let e = EntityId(i as u32);
            let EntityKind::Function(f) = &self.sema.entity(e).kind else {
                continue;
            };
            if self.sema.attached.contains_key(&e)
                || f.is_static
                || f.parameters.is_some()
                || !matches!(f.definition, crate::syntax::Definition::Body(_))
                || self.sema.in_template_pattern(e)
                || self.sema.entity(e).name.is_empty()
            {
                continue;
            }
            let written = written_at.get(&e).copied().unwrap_or(e);
            let in_own_file = self
                .sema
                .entity(written)
                .at
                .and_then(|at| self.sema.tokens.get(at))
                .is_some_and(|t| Some(t.file) == self.sema.main_file);
            if !in_own_file || !self.at_namespace_scope_with_linkage(e) {
                continue;
            }
            roots.push(e);
        }
        roots
    }

    /// Refuses a library a global of which needs code run before the
    /// library is first called that no initializer written for it shows:
    /// one defined without an initializer whose type (or element type) has
    /// a default constructor that does something, and a reference bound
    /// at startup, whose initializer may call a function for its effects.
    /// The globals with initializers are refused by `lower_library` once
    /// lowering has queued their initializers.
    fn refuse_startup_work(&mut self) -> Result<()> {
        for i in 0..self.sema.entities.len() {
            let e = EntityId(i as u32);
            let EntityKind::Variable(v) = self.sema.entity(e).kind.clone() else {
                continue;
            };
            if v.parameters.is_some() || v.constexpr || self.sema.in_template_pattern(e) {
                continue;
            }
            let Some(parent) = self.sema.entity(e).parent else {
                continue;
            };
            // A definition: at namespace scope, one not declared `extern`
            // (or `extern` with an initializer); a static data member, one
            // defined outside its class or `inline`.
            let defined = match &self.sema.entity(parent).kind {
                EntityKind::Namespace { .. } | EntityKind::Unit | EntityKind::Linkage(_) => {
                    !v.is_extern || v.initializer.is_some()
                }
                EntityKind::Record(r) => {
                    v.is_static
                        && r.template.is_none()
                        && r.parameters.is_none()
                        && (v.defined_outside.is_some() || v.is_inline)
                }
                _ => false,
            };
            if !defined {
                continue;
            }
            let at = self.sema.entity(e).at.unwrap_or(0);
            let ctx = self.sema.context_of(e);
            let ty = self.variable_type(e, &ctx, at)?;
            let mut c = self.sema.canonical(ty);
            let spelled = self.sema.qualified_spelling(e);
            if matches!(
                self.sema.ty(c),
                Type::LValueReference(_) | Type::RValueReference(_)
            ) {
                if let Some(tokens) = v.initializer.clone()
                    && !self.binds_static_object(tokens, &ctx, c)
                {
                    return Err(LowerError::at(
                        at,
                        format!(
                            "a library global reference `{spelled}` is bound when the program \
                             starts, which may call code Rust does not run before the library \
                             is first called"
                        ),
                    ));
                }
                continue;
            }
            if v.initializer.is_some() {
                continue;
            }
            while let Type::ConstantArray { element, .. } | Type::IncompleteArray(element) =
                self.sema.ty(self.sema.unqualified(c)).clone()
            {
                c = self.sema.canonical(element);
            }
            if !self.sema.trivially_constructible(c, &[]) && !self.sema.zero_constructed(c) {
                return Err(LowerError::at(
                    at,
                    format!(
                        "a library global `{spelled}` is constructed by a default constructor \
                         that runs code before the library is first called, which Rust does \
                         not run"
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Whether the initializer `tokens` of a reference of type `reference`
    /// names, alone, a variable of the type it refers to (no conversion,
    /// no temporary) that is not a reference and has static storage:
    /// binding to it runs no code (`static int& alias = value;`).
    fn binds_static_object(
        &mut self,
        tokens: crate::syntax::Tokens,
        ctx: &crate::sema::Context,
        reference: TypeId,
    ) -> bool {
        let (Type::LValueReference(referred) | Type::RValueReference(referred)) =
            self.sema.ty(reference).clone()
        else {
            return false;
        };
        let tokens = self.sema.unbraced(tokens);
        let Some(crate::syntax::TypeName::Named(name)) =
            crate::Parser::type_in(&self.sema.tokens, tokens)
        else {
            return false;
        };
        let Some((crate::sema::Found::Entity(e), _)) = self.sema.resolve_name(&name, ctx) else {
            return false;
        };
        let EntityKind::Variable(v) = self.sema.entity(e).kind.clone() else {
            return false;
        };
        let Some(parent) = self.sema.entity(e).parent else {
            return false;
        };
        let static_storage = match &self.sema.entity(parent).kind {
            EntityKind::Namespace { .. } | EntityKind::Unit | EntityKind::Linkage(_) => true,
            EntityKind::Record(_) => v.is_static,
            _ => false,
        };
        if !static_storage {
            return false;
        }
        let at = self.sema.entity(e).at.unwrap_or(0);
        let target_ctx = self.sema.context_of(e);
        let Ok(ty) = self.variable_type(e, &target_ctx, at) else {
            return false;
        };
        let c = self.sema.canonical(ty);
        if matches!(
            self.sema.ty(c),
            Type::LValueReference(_) | Type::RValueReference(_)
        ) {
            return false;
        }
        let referred = self.sema.canonical(referred);
        self.sema.unqualified(referred) == self.sema.unqualified(c)
    }

    /// Whether every scope around `e` is a namespace with a name (or the
    /// unit, or a linkage specification): what is declared there has
    /// external linkage unless declared `static`.
    fn at_namespace_scope_with_linkage(&self, e: EntityId) -> bool {
        let mut scope = self.sema.entity(e).parent;
        while let Some(s) = scope {
            match &self.sema.entity(s).kind {
                EntityKind::Unit => return true,
                EntityKind::Linkage(_) => {}
                EntityKind::Namespace { .. } if !self.sema.entity(s).name.is_empty() => {}
                _ => return false,
            }
            scope = self.sema.entity(s).parent;
        }
        true
    }

    /// Lowers what is queued after the entry `name` (empty for a library)
    /// and every global initializer, and gives the program with the
    /// initializers that were not run from an entry.
    #[allow(clippy::type_complexity)]
    fn finish(&mut self, name: String) -> Result<(Lowered, Vec<(bool, usize, usize, String)>)> {
        // Every global with an initializer runs it, used or not: it may
        // have effects.
        for unit in 0..self.parked.len() {
            self.in_unit(unit, Self::initialize_all_globals)?;
        }
        // The dispatchers are made once nothing is left to lower, and made
        // again when making them reached more functions or classes.
        loop {
            while let Some(pending) = self.queue.pop() {
                let (function, linkage_key, c_abi) = self.in_unit(pending.unit, |p| {
                    let function = Body::function(p, &pending)?;
                    p.describe(&pending, &function);
                    let (linkage_key, c_abi) = if pending.kind == PendingKind::Function {
                        (
                            p.function_linkage(pending.definition),
                            p.c_abi(pending.definition),
                        )
                    } else {
                        (None, false)
                    };
                    Ok((function, linkage_key, c_abi))
                })?;
                let meta = self
                    .program
                    .function_meta
                    .entry(function.name.clone())
                    .or_default();
                if let Some(linkage_key) = linkage_key {
                    meta.linkage_key = Some(linkage_key);
                    // A function with external linkage keeps its symbol
                    // across translation units, as C's does.
                    meta.linkage = uast_semantic::Linkage::External;
                }
                meta.calling_convention = if c_abi {
                    CallingConvention::C
                } else {
                    CallingConvention::Cxx
                };
                self.program.functions.push(function);
            }
            let known = (self.tags.len(), self.dispatchers.len());
            let made = Body::dispatchers(self)?;
            if self.queue.is_empty() && known == (self.tags.len(), self.dispatchers.len()) {
                self.state_dispatch(&made);
                self.program.functions.extend(made);
                let found = Body::virtual_base_functions(self)?;
                self.program.functions.extend(found);
                break;
            }
        }
        let (entry, left) = if name.is_empty() {
            (name, std::mem::take(&mut self.initializers))
        } else {
            (self.run_initializers_first(&name), vec![])
        };
        // A variable was named before every function there would be was
        // known: one that has the name of something called gets its own.
        self.program.name_variables_apart();
        // The C library's functions that give and take back memory, and
        // the models' own names for them, where the program calls them
        // and does not define them: for the inference to check.
        if self.typed {
            use uast_semantic::MemoryRole;
            for (name, role) in [
                ("malloc", MemoryRole::Allocates { size: 0 }),
                ("calloc", MemoryRole::AllocatesZeroed { count: 0, size: 1 }),
                ("free", MemoryRole::Releases { pointer: 0 }),
                (
                    "realloc",
                    MemoryRole::Resizes {
                        pointer: 0,
                        size: 1,
                    },
                ),
                ("strlen", MemoryRole::Measures { pointer: 0 }),
                ("__uast_run_release", MemoryRole::Releases { pointer: 0 }),
                (
                    "__uast_run_resize",
                    MemoryRole::Resizes {
                        pointer: 0,
                        size: 1,
                    },
                ),
                (
                    "__uast_run_count",
                    MemoryRole::Counts {
                        pointer: 0,
                        size: 1,
                    },
                ),
            ] {
                if self.program.declarations.iter().any(|d| d.name == name)
                    && !self.program.functions.iter().any(|f| f.name == name)
                {
                    self.program.claims.roles.insert(name.to_string(), role);
                }
            }
        }
        Ok((
            Lowered {
                program: std::mem::take(&mut self.program),
                entry,
                declined: vec![],
                exported: vec![],
            },
            left,
        ))
    }

    /// Makes the global of every variable at namespace scope with an
    /// initializer, queuing those its initializer must run for.
    fn initialize_all_globals(&mut self) -> Result<()> {
        for i in 0..self.sema.entities.len() {
            let e = EntityId(i as u32);
            let EntityKind::Variable(v) = &self.sema.entity(e).kind else {
                continue;
            };
            // A `constexpr` one is initialized by a constant, with no
            // effects: it is made where it is used.
            if v.initializer.is_none() || v.parameters.is_some() || v.constexpr {
                continue;
            }
            let Some(parent) = self.sema.entity(e).parent else {
                continue;
            };
            // At namespace scope, or a static data member of a class that
            // is not a template's specialization, whose members are made
            // only where used.
            let scope = match &self.sema.entity(parent).kind {
                EntityKind::Namespace { .. } | EntityKind::Unit | EntityKind::Linkage(_) => true,
                EntityKind::Record(r) => {
                    v.is_static && r.template.is_none() && r.parameters.is_none()
                }
                _ => false,
            };
            if !scope || self.sema.in_template_pattern(e) {
                continue;
            }
            // A reference names an object; one bound to a constant is
            // read as the constant.
            let at = self.sema.entity(e).at.unwrap_or(0);
            let ctx = self.sema.context_of(e);
            let ty = self.variable_type(e, &ctx, at)?;
            let c = self.sema.canonical(ty);
            if matches!(
                self.sema.ty(c),
                Type::LValueReference(_) | Type::RValueReference(_)
            ) {
                continue;
            }
            self.global(e, at)?;
        }
        Ok(())
    }

    /// The function the program starts at: one that runs the globals'
    /// initializers, then calls the entry function with its arguments and
    /// gives its result; the entry function itself when none has one.
    fn run_initializers_first(&mut self, entry: &str) -> String {
        if self.initializers.is_empty() {
            return entry.to_string();
        }
        let mut initializers = std::mem::take(&mut self.initializers);
        initializers.sort();
        let Some(f) = self.program.functions.iter().find(|f| f.name == entry) else {
            return entry.to_string();
        };
        let parameters = f.parameters.clone();
        let return_type = f.return_type;
        let call = |function: String, arguments| {
            uast_semantic::Expression::new(
                uast_semantic::ExpressionKind::Call {
                    function,
                    arguments,
                },
                Span::EMPTY,
            )
        };
        let mut body: Vec<uast_semantic::Statement> = initializers
            .into_iter()
            .map(|(_, _, _, function)| uast_semantic::Statement::Evaluate {
                value: call(function, vec![]),
            })
            .collect();
        let arguments = parameters
            .iter()
            .map(|p| super::conversions::name(&p.name))
            .collect();
        body.push(uast_semantic::Statement::Return {
            value: call(entry.to_string(), arguments),
        });
        let name = self.fresh(&format!("{entry}::start"));
        self.program.functions.push(uast_semantic::Function {
            name: name.clone(),
            parameters,
            return_type,
            body,
            span: Span::EMPTY,
        });
        name
    }

    /// Whether an initializer is an address constant as written: `&name`
    /// or `&a::b`, or string literals.
    fn address_constant(&self, tokens: crate::syntax::Tokens) -> bool {
        let t = &self.sema.tokens[tokens];
        let name = |t: &[crate::Token]| {
            !t.is_empty()
                && t.iter()
                    .all(|t| t.kind == crate::TokenKind::Identifier || t.is("::"))
        };
        match t {
            [amp, rest @ ..] if amp.is("&") => name(rest),
            _ => !t.is_empty() && t.iter().all(|t| t.kind == crate::TokenKind::String),
        }
    }

    /// Queues the function running the initializer of the global variable
    /// `def`, whose storage starts zeroed.
    fn initialize_at_start(&mut self, def: EntityId, spelling: &str, dynamic: bool) {
        let env = self.sema.env_of(def);
        self.initialize_at_start_in(def, env, spelling, dynamic);
    }

    /// [`initialize_at_start`](Self::initialize_at_start), with `env`
    /// giving its template's parameters their values.
    fn initialize_at_start_in(
        &mut self,
        def: EntityId,
        env: Option<Rc<Env>>,
        spelling: &str,
        dynamic: bool,
    ) {
        let name = self.fresh(&format!("{spelling}::initializer"));
        // Where its definition is: outside its class, for a member
        // defined there.
        let at = match &self.sema.entity(def).kind {
            EntityKind::Variable(v) if v.defined_outside.is_some() => v.defined_outside,
            _ => self.sema.entity(def).at,
        }
        .unwrap_or(0);
        self.initializers
            .push((dynamic, self.unit, at, name.clone()));
        self.queue.push(Pending {
            name,
            unit: self.unit,
            definition: def,
            kind: PendingKind::GlobalInitializer,
            env,
        });
    }

    /// The name a call of `def` (a declaration with a body) made for
    /// `env` uses; the first call queues its body to be lowered.
    pub(crate) fn function(&mut self, def: EntityId, env: Option<Rc<Env>>) -> Result<String> {
        let key = FunctionKey {
            unit: self.unit,
            definition: def,
            arguments: self.arguments_spelling(env.as_deref()),
        };
        if let Some(name) = self.functions.get(&key) {
            return Ok(name.clone());
        }
        let mut spelling = self.sema.qualified_spelling(def);
        if !key.arguments.is_empty() {
            spelling.push('<');
            spelling.push_str(&key.arguments);
            spelling.push('>');
        }
        let name = self.fresh(&spelling);
        self.functions.insert(key, name.clone());
        self.queue.push(Pending {
            name: name.clone(),
            unit: self.unit,
            definition: def,
            kind: PendingKind::Function,
            env,
        });
        Ok(name)
    }

    /// The name of the default constructor or destructor (`kind`) made
    /// for the class defined by `def`, whose first use queues it to be
    /// lowered.
    pub(crate) fn implicit(&mut self, def: EntityId, kind: PendingKind) -> String {
        let what = match kind {
            PendingKind::DefaultDestructor => "default_destructor",
            PendingKind::MemberInitializer => "default_member_initializer",
            PendingKind::BaseDefaultConstructor => "base_default_constructor",
            PendingKind::CopyConstructor { moving: false } => "copy_constructor",
            PendingKind::CopyConstructor { moving: true } => "move_constructor",
            PendingKind::Assignment { moving: false } => "copy_assignment",
            PendingKind::Assignment { moving: true } => "move_assignment",
            _ => "default_constructor",
        };
        let key = FunctionKey {
            unit: self.unit,
            definition: def,
            arguments: format!("({what})"),
        };
        if let Some(name) = self.functions.get(&key) {
            return name.clone();
        }
        let spelling = format!("{}::{what}", self.sema.qualified_spelling(def));
        let name = self.fresh(&spelling);
        self.functions.insert(key, name.clone());
        let env = self.sema.env_of(def);
        self.queue.push(Pending {
            name: name.clone(),
            unit: self.unit,
            definition: def,
            kind,
            env,
        });
        name
    }

    /// The name of the constructor `class` inherits from constructor `f`
    /// of a base, through its base `via`, made for template arguments
    /// `env`; its first use queues it to be lowered.
    pub(crate) fn inheriting(
        &mut self,
        class: EntityId,
        via: EntityId,
        f: EntityId,
        env: Option<Rc<Env>>,
    ) -> String {
        let key = FunctionKey {
            unit: self.unit,
            definition: f,
            arguments: format!(
                "(inherited by {}) {}",
                class.0,
                self.arguments_spelling(env.as_deref())
            ),
        };
        if let Some(name) = self.functions.get(&key) {
            return name.clone();
        }
        let spelling = format!(
            "{}::inherited {}",
            self.sema.qualified_spelling(class),
            self.sema.qualified_spelling(f)
        );
        let name = self.fresh(&spelling);
        self.functions.insert(key, name.clone());
        self.queue.push(Pending {
            name: name.clone(),
            unit: self.unit,
            definition: f,
            kind: PendingKind::InheritingConstructor { class, via },
            env,
        });
        name
    }

    /// The template arguments of an environment, in a fixed order, spelled
    /// with their inline namespaces: two classes in different inline
    /// namespaces of one namespace both spell `N::X` without them, and
    /// their specializations are distinct bodies.
    fn arguments_spelling(&mut self, env: Option<&Env>) -> String {
        self.sema.env_spelling(env)
    }

    /// A name no function or global has, made from a C++ spelling.
    pub(crate) fn fresh(&mut self, spelling: &str) -> String {
        let mut base = String::new();
        for c in spelling.chars() {
            if c == '~' {
                base.push_str("_destructor_");
            } else if c.is_ascii_alphanumeric() || c == '_' {
                base.push(c);
            } else if !base.ends_with('_') {
                base.push('_');
            }
        }
        let base = base.trim_matches('_').to_string();
        // The number last put after each base is kept, so that each of
        // many functions of one spelling is named from the next number,
        // where each tried every number given before it: no name is
        // ever let go, so those are all still taken.
        let mut n = self.name_numbers.get(&base).copied().unwrap_or(0);
        let name = loop {
            n += 1;
            let name = match n {
                1 => base.clone(),
                _ => format!("{base}_{n}"),
            };
            if self.names.insert(name.clone()) {
                break name;
            }
        };
        self.name_numbers.insert(base, n);
        name
    }

    /// The scalar value type a C++ type's values are, if it is a scalar.
    pub(crate) fn scalar(&mut self, t: TypeId) -> Option<ValueType> {
        let c = self.sema.canonical(t);
        let u = self.sema.unqualified(c);
        let fixed = |bits: u16, signed: bool| ValueType::Fixed {
            bits,
            signedness: if signed {
                Signedness::Signed
            } else {
                Signedness::Unsigned
            },
        };
        match self.sema.ty(u).clone() {
            Type::Builtin(b) => Some(match b {
                Builtin::Bool => ValueType::Boolean,
                Builtin::Char | Builtin::SignedChar => fixed(8, true),
                Builtin::UnsignedChar | Builtin::Char8 => fixed(8, false),
                Builtin::Short => fixed(16, true),
                Builtin::UnsignedShort | Builtin::Char16 => fixed(16, false),
                Builtin::Int | Builtin::WChar => fixed(32, true),
                Builtin::UnsignedInt | Builtin::Char32 => fixed(32, false),
                Builtin::Long | Builtin::LongLong => fixed(64, true),
                Builtin::UnsignedLong | Builtin::UnsignedLongLong => fixed(64, false),
                Builtin::Int128 => fixed(128, true),
                Builtin::UnsignedInt128 => fixed(128, false),
                Builtin::Double => ValueType::Float,
                Builtin::Float => ValueType::Float32,
                Builtin::NullPtr => ValueType::Pointer,
                _ => return None,
            }),
            Type::Pointer(_) => Some(ValueType::Pointer),
            Type::Enum(e) => {
                let under = self.sema.enum_underlying(e);
                self.scalar(under)
            }
            // An atomic scalar is held as the scalar: the program runs on
            // one thread, so its operations are the plain ones.
            Type::Atomic(inner) => self.scalar(inner),
            _ => None,
        }
    }

    /// Whether a type is a class.
    pub(crate) fn is_class(&mut self, t: TypeId) -> bool {
        let c = self.sema.canonical(t);
        let u = self.sema.unqualified(c);
        matches!(self.sema.ty(u), Type::Record(_))
    }

    /// Whether a type is `void`.
    pub(crate) fn is_void(&mut self, t: TypeId) -> bool {
        let c = self.sema.canonical(t);
        let u = self.sema.unqualified(c);
        matches!(self.sema.ty(u), Type::Builtin(Builtin::Void))
    }

    /// The size of a complete object type.
    pub(crate) fn size_of(&mut self, t: TypeId, at: usize) -> Result<u64> {
        match self.sema.size_align(t) {
            Some((size, _)) => Ok(size),
            None => {
                let spelled = self.sema.spelling(t);
                Err(LowerError::at(at, format!("`{spelled}` has no known size")))
            }
        }
    }

    /// The value type an object of type `t` that is not a scalar is held
    /// in: an array of its bytes, or the record a class is kept as.
    pub(crate) fn storage(&mut self, t: TypeId, at: usize) -> Result<ValueType> {
        if let Some(record) = self.record(t) {
            return Ok(record);
        }
        let size = self.size_of(t, at)?.max(1);
        let byte = ValueType::Fixed {
            bits: 8,
            signedness: Signedness::Unsigned,
        };
        let id = self.array(byte, size);
        Ok(ValueType::Aggregate(id))
    }

    /// The type of the object the variable `def` defines: its declared
    /// type, or, for an array it defines without a bound, the array of
    /// the bound another declaration of it in the same scope gives, as
    /// C++ completes it (`extern int a[3];` then `int a[];`).
    fn completed_type(&mut self, def: EntityId, at: usize) -> Result<TypeId> {
        let ctx = self.sema.context_of(def);
        let ty = self.variable_type(def, &ctx, at)?;
        let c = self.sema.canonical(ty);
        let u = self.sema.unqualified(c);
        let Type::IncompleteArray(element) = self.sema.ty(u).clone() else {
            return Ok(ty);
        };
        let element = self.sema.canonical(element);
        let name = self.sema.entity(def).name.clone();
        let Some(parent) = self.sema.entity(def).parent else {
            return Ok(ty);
        };
        for other in self.sema.lookup_in(parent, &name) {
            if other == def || !matches!(self.sema.entity(other).kind, EntityKind::Variable(_)) {
                continue;
            }
            let declared = self.sema.declared_type(other);
            let c = self.sema.canonical(declared);
            let u = self.sema.unqualified(c);
            if let Type::ConstantArray { element: of, .. } = self.sema.ty(u).clone()
                && self.sema.canonical(of) == element
            {
                return Ok(declared);
            }
        }
        Ok(ty)
    }

    /// The global holding a variable at namespace scope or a static data
    /// member, made with its constant initial value the first time.
    pub(crate) fn global(&mut self, e: EntityId, at: usize) -> Result<String> {
        if let Some(name) = self.globals.get(&(self.unit, e)) {
            return Ok(name.clone());
        }
        let EntityKind::Variable(v) = self.sema.entity(e).kind.clone() else {
            return Err(LowerError::at(at, "not a variable"));
        };
        // One with external linkage is one global in every unit, made in
        // the unit that defines it.
        let linkage = self.variable_linkage(e);
        if let Some(spelling) = &linkage {
            if let Some(name) = self.linked_globals.get(spelling).cloned() {
                self.globals.insert((self.unit, e), name.clone());
                return Ok(name);
            }
            if !self.defines_here(e)
                && let Some((unit, def)) = self.defined_elsewhere(spelling, false)?
            {
                let def_at = self.parked[unit]
                    .as_ref()
                    .and_then(|s| s.entity(def).at)
                    .unwrap_or(0);
                let name = self.in_unit(unit, |p| p.global(def, def_at))?;
                self.globals.insert((self.unit, e), name.clone());
                return Ok(name);
            }
        }
        // Declared here and defined in no unit lowered with it: the
        // program needs a unit that defines it.
        if self.declared_only(e) {
            let spelled = self.sema.qualified_spelling(e);
            let mut error = LowerError::at(
                at,
                format!("uses `{spelled}`, which is declared but not defined here"),
            );
            error.undefined = Some(spelled);
            return Err(error);
        }
        // The declaration that defines it, with its initializer; with no
        // initializer anywhere, the one not declared `extern`.
        let mut def = e;
        if v.initializer.is_none() {
            let name = self.sema.entity(e).name.clone();
            if let Some(parent) = self.sema.entity(e).parent {
                let mut bare = None;
                for other in self.sema.lookup_in(parent, &name) {
                    if let EntityKind::Variable(o) = &self.sema.entity(other).kind {
                        if o.initializer.is_some() {
                            def = other;
                        } else if !o.is_extern && bare.is_none() {
                            bare = Some(other);
                        }
                    }
                }
                if def == e
                    && v.is_extern
                    && let Some(bare) = bare
                {
                    def = bare;
                }
            }
        }
        // Made already where it was named by the declaration that defines
        // it: one object, whichever declaration names it.
        if let Some(name) = self.globals.get(&(self.unit, def)).cloned() {
            self.globals.insert((self.unit, e), name.clone());
            return Ok(name);
        }
        let ty = self.completed_type(def, at)?;
        let spelling = self.sema.qualified_spelling(def);
        let name = self.fresh(&spelling);
        let ctx = self.sema.context_of(def);
        let initializer = match &self.sema.entity(def).kind {
            EntityKind::Variable(v) => v.initializer.clone(),
            _ => None,
        };
        let mut dynamic = false;
        let mut constant_address = false;
        let value = match self.scalar(ty) {
            Some(vt) => {
                let value = match initializer {
                    None => None,
                    Some(tokens) => match self.scalar_initial(tokens, &ctx) {
                        Initial::Zero => None,
                        Initial::Constant(i) => Some(i),
                        Initial::Address => {
                            constant_address = true;
                            None
                        }
                        Initial::Dynamic => {
                            dynamic = true;
                            None
                        }
                    },
                };
                let expression = match value {
                    None => uast_semantic::Expression::new(
                        uast_semantic::ExpressionKind::Zero(vt),
                        Span::EMPTY,
                    ),
                    Some(i) => super::conversions::constant(i, vt, at)?,
                };
                (vt, expression)
            }
            None => {
                // `X x{};` or `X x = {};` of a class built trivially is all
                // zeros, as a global without an initializer is.
                let empty = initializer
                    .clone()
                    .is_some_and(|tokens| self.sema.unbraced(tokens).is_empty());
                let trivial = empty && self.sema.trivially_constructible(ty, &[]);
                // Any other is built when the program starts.
                dynamic = initializer.is_some() && !trivial;
                let vt = self.storage(ty, at)?;
                (
                    vt,
                    uast_semantic::Expression::new(
                        uast_semantic::ExpressionKind::Zero(vt),
                        Span::EMPTY,
                    ),
                )
            }
        };
        self.program.globals.push(uast_semantic::Global {
            name: name.clone(),
            value_type: value.0,
            value: value.1,
            span: Span::EMPTY,
            constant: false,
        });
        self.globals.insert((self.unit, e), name.clone());
        self.globals.insert((self.unit, def), name.clone());
        if let Some(spelling) = linkage {
            self.linked_globals.insert(spelling, name.clone());
        }
        if dynamic || constant_address {
            self.initialize_at_start(def, &spelling, dynamic);
        }
        Ok(name)
    }

    /// The global holding the specialization of variable template
    /// `template` for `arguments` (completed and canonical), made from
    /// the declaration `pattern` with `env`: one object for each distinct
    /// specialization, made when first named and initialized when the
    /// program starts unless its value is a constant.
    pub(crate) fn specialization_global(
        &mut self,
        template: EntityId,
        arguments: &[crate::sema::Arg],
        pattern: EntityId,
        env: Rc<Env>,
        at: usize,
    ) -> Result<String> {
        // Named by the template and its arguments, not by the declaration
        // it is made from: a partial or explicit specialization's own
        // parameters do not tell its specializations apart.
        let spelling = format!(
            "{}<{}>",
            self.sema.qualified_spelling(template),
            self.sema.arguments_spelling(arguments)
        );
        let key = (self.unit, spelling.clone());
        if let Some(name) = self.specialization_globals.get(&key) {
            return Ok(name.clone());
        }
        let pattern_key = (self.unit, pattern, self.arguments_spelling(Some(&env)));
        // A specialization is one object in the program, whichever unit
        // names it, when its template has external linkage and no argument
        // names a type of the unit's own (a closure's, or one in an
        // anonymous namespace or a function).
        let linkage = self
            .specialization_linkage(template)
            .filter(|_| !spelling.contains("(lambda") && !self.arguments_unit_local(arguments))
            .map(|_| format!("var {spelling}"));
        if let Some(linkage) = &linkage
            && let Some(name) = self.linked_globals.get(linkage).cloned()
        {
            self.specialization_globals.insert(key, name.clone());
            self.specialization_patterns
                .insert(pattern_key, name.clone());
            return Ok(name);
        }
        let ctx = crate::sema::Context::new(pattern, Some(env.clone()));
        let ty = self.variable_type(pattern, &ctx, at)?;
        let initializer = match &self.sema.entity(pattern).kind {
            EntityKind::Variable(v) => v.initializer.clone(),
            _ => return Err(LowerError::at(at, "not a variable template")),
        };
        let name = self.fresh(&spelling);
        let mut dynamic = false;
        let mut constant_address = false;
        let value = match self.scalar(ty) {
            Some(vt) => {
                let initial = match initializer.clone() {
                    None => Initial::Zero,
                    Some(tokens) => self.scalar_initial(tokens, &ctx),
                };
                match initial {
                    Initial::Constant(i) => (vt, super::conversions::constant(i, vt, at)?),
                    other => {
                        dynamic = other == Initial::Dynamic;
                        constant_address = other == Initial::Address;
                        (
                            vt,
                            uast_semantic::Expression::new(
                                uast_semantic::ExpressionKind::Zero(vt),
                                Span::EMPTY,
                            ),
                        )
                    }
                }
            }
            None => {
                let empty = initializer
                    .clone()
                    .is_some_and(|tokens| self.sema.unbraced(tokens).is_empty());
                dynamic =
                    initializer.is_some() && !(empty && self.sema.trivially_constructible(ty, &[]));
                let vt = self.storage(ty, at)?;
                (
                    vt,
                    uast_semantic::Expression::new(
                        uast_semantic::ExpressionKind::Zero(vt),
                        Span::EMPTY,
                    ),
                )
            }
        };
        self.program.globals.push(uast_semantic::Global {
            name: name.clone(),
            value_type: value.0,
            value: value.1,
            span: Span::EMPTY,
            constant: false,
        });
        self.specialization_globals.insert(key, name.clone());
        self.specialization_patterns
            .insert(pattern_key, name.clone());
        if let Some(linkage) = linkage {
            self.linked_globals.insert(linkage, name.clone());
        }
        if dynamic || constant_address {
            self.initialize_at_start_in(pattern, Some(env), &spelling, dynamic);
        }
        Ok(name)
    }

    /// The global [`specialization_global`](Self::specialization_global)
    /// made from declaration `pattern` with `env`, for its initializer.
    pub(crate) fn specialization_global_made(
        &mut self,
        pattern: EntityId,
        env: &Env,
        at: usize,
    ) -> Result<String> {
        let key = (self.unit, pattern, self.arguments_spelling(Some(env)));
        self.specialization_patterns
            .get(&key)
            .cloned()
            .ok_or_else(|| LowerError::at(at, "a variable template's specialization never named"))
    }

    /// How a scalar global's initializer `tokens` sets its value: a
    /// constant, an address set before any other initializer runs, or a
    /// value worked out when the program starts.
    fn scalar_initial(
        &mut self,
        tokens: crate::syntax::Tokens,
        ctx: &crate::sema::Context,
    ) -> Initial {
        let tokens = self.sema.unbraced(tokens);
        if tokens.is_empty() {
            return Initial::Zero;
        }
        let calls = self.sema.nonconstant_calls;
        let evaluated = self.sema.evaluate(tokens.clone(), ctx);
        // A value that calls a function not `constexpr` is not a
        // constant: the call runs, its effects with it, when the program
        // starts.
        let constant = self.sema.nonconstant_calls == calls;
        match evaluated {
            Ok(v) => match v.integer() {
                Some(i) if constant => Initial::Constant(i),
                Some(_) => Initial::Dynamic,
                // A constant address.
                None => Initial::Address,
            },
            // An object's or function's address, or a string's, is a
            // constant too.
            Err(_) if self.address_constant(tokens) => Initial::Address,
            Err(_) => Initial::Dynamic,
        }
    }
}
