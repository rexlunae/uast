use crate::checked_in::CheckedIn;
use crate::fall_through::FallThrough;
use crate::*;
use std::collections::{BTreeSet, HashMap, HashSet};
use uast_core::Span;

/// A callable's signature: a defined function's or a declared one's.
type Signature<'a> = (&'a [Parameter], ValueType);

struct Checker<'a> {
    program: &'a Program,
    functions: HashMap<&'a str, Signature<'a>>,
    /// Declared functions that take more arguments than their parameters.
    variadic: HashSet<&'a str>,
    scopes: Vec<HashMap<String, SymbolId>>,
    /// The labels of the body being checked, and its enclosing loops' labels
    /// (`None` for an unlabelled loop), innermost last.
    labels: HashSet<String>,
    loops: Vec<Option<String>>,
    analysis: Analysis,
    errors: Vec<Diagnostic>,
    /// Whether the name being checked is where a reference is reached or
    /// compared with the zero of its type, the uses that do not copy it.
    reaching: bool,
    /// The value a `Let` binds or a `Return` gives, being checked: the
    /// one place a value with a finalizer is made.
    placed: Option<*const Expression>,
    /// The value a `Return` gives, until it is checked: a variable that
    /// holds a value with a finalizer is moved out of there.
    given: Option<*const Expression>,
    /// Whether the place being checked is lent, which the target of a
    /// reference to an interface may be and nothing else.
    lent: bool,
    /// The names interface methods are called by.
    methods: HashSet<&'a str>,
    /// The interface and record of each implementation.
    implemented: HashMap<(TypeId, TypeId), usize>,
    /// What is being read.
    within: CheckedIn,
    /// The place of each field of each record or object among its
    /// fields, by its name: the first so named, found in one reading of
    /// the fields the first time one is asked for.
    named: std::cell::RefCell<HashMap<ValueType, HashMap<&'a str, usize>>>,
    /// Where the fields of each record a place is lent of lie, by name,
    /// and the layout of each record and array, found once.
    offsets: crate::references::Offsets,
    /// What each fault was found in.
    faulted: BTreeSet<CheckedIn>,
    /// Each function of the program by its name, the first of a name.
    defined: HashMap<&'a str, &'a Function>,
    /// The records with a finalizer, and the types that hold an owner,
    /// read once.
    owners: crate::Owners,
    /// Effects of the function currently being checked.
    current_effects: FunctionEffects,
    /// Number of generic type parameters currently in scope.
    current_type_params: usize,
    /// Whether currently inside a `Defer` block (which may not `Return`).
    in_defer: bool,
    /// Addresses of `Statement::Match` nodes proven exhaustive against their
    /// scrutinee's static type (`Enum`, `Optional`, `Boolean`, or catch-all).
    exhaustive_matches: HashSet<usize>,
}
pub(crate) fn check(program: &Program) -> Result<Analysis, Vec<Diagnostic>> {
    let c = checked(program);
    if c.errors.is_empty() {
        Ok(c.analysis)
    } else {
        Err(c.errors)
    }
}
/// What each fault of `program` was found in; none where it checks.
pub(crate) fn faults(program: &Program) -> Option<BTreeSet<CheckedIn>> {
    let c = checked(program);
    (!c.errors.is_empty()).then_some(c.faulted)
}
fn checked(program: &Program) -> Checker<'_> {
    let mut c = Checker {
        program,
        functions: HashMap::new(),
        variadic: HashSet::new(),
        scopes: vec![],
        labels: HashSet::new(),
        loops: vec![],
        analysis: Analysis {
            symbols: vec![],
            references: vec![],
        },
        errors: vec![],
        reaching: false,
        placed: None,
        given: None,
        lent: false,
        methods: HashSet::new(),
        implemented: program.implementation_index(),
        within: CheckedIn::Elsewhere,
        named: std::cell::RefCell::new(HashMap::new()),
        offsets: crate::references::Offsets::default(),
        faulted: BTreeSet::new(),
        defined: HashMap::new(),
        owners: crate::Owners::new(program),
        current_effects: FunctionEffects::default(),
        current_type_params: 0,
        in_defer: false,
        exhaustive_matches: HashSet::new(),
    };
    for f in &program.functions {
        c.defined.entry(f.name.as_str()).or_insert(f);
    }
    for (index, f) in program.functions.iter().enumerate() {
        c.within = CheckedIn::Function(index);
        if f.name.is_empty()
            || c.functions
                .insert(&f.name, (&f.parameters, f.return_type))
                .is_some()
        {
            c.error(f.span, "empty or duplicate function name");
        }
    }
    for (index, f) in program.functions.iter().enumerate() {
        c.within = CheckedIn::Function(index);
        c.current_type_params = program
            .function_meta
            .get(&f.name)
            .map_or(0, |m| m.type_parameters.len());
        for p in &f.parameters {
            c.check_type(p.value_type, p.span);
        }
        c.check_type(f.return_type, f.span);
        c.current_type_params = 0;
    }
    c.within = CheckedIn::Elsewhere;
    c.members();
    c.finalized();
    for d in &program.declarations {
        let mut names = HashSet::new();
        for p in &d.parameters {
            c.check_type(p.value_type, p.span);
            if p.name.is_empty() || !names.insert(p.name.as_str()) {
                c.error(
                    p.span,
                    &format!("empty or duplicate parameter {:?}", p.name),
                );
            }
        }
        c.check_type(d.return_type, d.span);
        if d.kind == crate::DeclarationKind::VariadicFunction {
            c.variadic.insert(&d.name);
        }
        // A constant is read by name, as a global is; see below.
        if !d.kind.is_function() {
            if !d.parameters.is_empty() || d.name.is_empty() {
                c.error(d.span, "a declared constant has a name and no parameters");
            }
            continue;
        }
        if d.name.is_empty()
            || c.functions
                .insert(&d.name, (&d.parameters, d.return_type))
                .is_some()
        {
            c.error(d.span, "empty or duplicate function name");
        }
    }
    c.types();
    c.check_modules_and_meta();
    c.within = CheckedIn::Elsewhere;
    c.implementations();
    c.within = CheckedIn::Elsewhere;
    // Globals are the outermost scope: every body sees them, and may hide them.
    c.scopes.push(HashMap::new());
    for d in program
        .declarations
        .iter()
        .filter(|d| !d.kind.is_function())
    {
        c.declare(&d.name, d.return_type, d.span);
    }
    for g in &program.globals {
        c.check_type(g.value_type, g.span);
        c.declare(&g.name, g.value_type, g.span);
    }
    // What a global's initial value may name: the system's constants, and
    // the program's own named constants that come before it, as globals
    // take their values in order.
    let mut named: HashSet<&str> = program
        .declarations
        .iter()
        .filter(|d| !d.kind.is_function())
        .map(|d| d.name.as_str())
        .collect();
    for g in &program.globals {
        c.expect(&g.value, g.value_type);
        let runtime_init = program
            .global_meta
            .get(&g.name)
            .is_some_and(|m| matches!(m.init_order, GlobalInit::Runtime { .. }));
        if !runtime_init && !constant(&g.value, true, &named) {
            c.error(
                g.value.span,
                &format!("the initial value of global {:?} is not a constant", g.name),
            );
        }
        if g.constant {
            named.insert(&g.name);
        }
    }
    for (index, f) in program.functions.iter().enumerate() {
        c.within = CheckedIn::Function(index);
        let meta = program.function_meta.get(&f.name);
        c.current_effects = meta.map_or_else(FunctionEffects::default, |m| m.effects);
        c.current_type_params = meta.map_or(0, |m| m.type_parameters.len());
        c.collect_labels(&f.body, f.span);
        c.scopes.push(HashMap::new());
        for p in &f.parameters {
            c.declare(&p.name, p.value_type, p.span);
            if c.owned(p.value_type) {
                c.held(&p.name, &f.body, p.span);
            }
        }
        c.block(&f.body, Some(f.return_type), false);
        let unit_generator = c.current_effects.is_generator
            && matches!(
                f.return_type,
                ValueType::Aggregate(id) | ValueType::Reference(id)
                    if matches!(
                        c.program.definition(id),
                        Some(TypeDefinition::Generator { returned: ValueType::Unit, .. })
                    )
            );
        if f.return_type != ValueType::Unit
            && !unit_generator
            && !c.current_effects.no_return
            && f.return_type != ValueType::Never
            && FallThrough::falls_off(&f.body, &c.exhaustive_matches)
        {
            c.error(f.span, "not all paths return a value");
        }
        c.scopes.pop();
        c.current_effects = FunctionEffects::default();
        c.current_type_params = 0;
    }
    c.within = CheckedIn::Body;
    c.collect_labels(&program.body, Span::EMPTY);
    c.block(&program.body, None, true);
    c
}
impl<'a> Checker<'a> {
    fn error(&mut self, span: Span, message: &str) {
        self.faulted.insert(self.within);
        self.errors.push(Diagnostic {
            span,
            message: message.into(),
        });
    }
    /// Reports a type no value can have: a `Fixed` integer without bits, or an
    /// aggregate the program does not define.
    fn check_type(&mut self, ty: ValueType, span: Span) {
        match ty {
            ValueType::Fixed { bits: 0, .. } => {
                self.error(span, "a fixed integer has at least one bit");
            }
            ValueType::Vector { lanes, bits, .. } if lanes == 0 || bits == 0 => {
                self.error(span, "a vector has at least one lane of at least one bit");
            }
            ValueType::FloatVector { lanes, .. } if lanes == 0 || !lanes.is_power_of_two() => {
                self.error(
                    span,
                    "a float vector has a positive power-of-two number of lanes",
                );
            }
            ValueType::Decimal { precision, scale } if precision == 0 || scale > precision => {
                self.error(
                    span,
                    "a decimal requires positive precision and scale <= precision",
                );
            }
            ValueType::TypeParam(idx) if usize::from(idx) >= self.current_type_params => {
                self.error(
                    span,
                    &format!("type parameter T{idx} is not declared in scope"),
                );
            }
            ValueType::Aggregate(id)
                if !matches!(
                    self.program.definition(id),
                    Some(
                        TypeDefinition::Record { .. }
                            | TypeDefinition::Array { .. }
                            | TypeDefinition::Enum { .. }
                            | TypeDefinition::Optional { .. }
                            | TypeDefinition::Tuple { .. }
                            | TypeDefinition::Mapping { .. }
                            | TypeDefinition::Set { .. }
                            | TypeDefinition::Function { .. }
                            | TypeDefinition::Cell { .. }
                            | TypeDefinition::Future { .. }
                            | TypeDefinition::Generator { .. }
                            | TypeDefinition::Channel { .. }
                            | TypeDefinition::ThreadHandle { .. }
                            | TypeDefinition::GenericInstance { .. }
                    )
                ) =>
            {
                self.error(
                    span,
                    &format!(
                        "type {} is not a defined record or array or value aggregate",
                        id.0
                    ),
                );
            }
            ValueType::Reference(id)
                if !matches!(
                    self.program.definition(id),
                    Some(
                        TypeDefinition::Object { .. }
                            | TypeDefinition::List { .. }
                            | TypeDefinition::Access { .. }
                            | TypeDefinition::Mapping { .. }
                            | TypeDefinition::Set { .. }
                            | TypeDefinition::Function { .. }
                            | TypeDefinition::Future { .. }
                            | TypeDefinition::Generator { .. }
                            | TypeDefinition::Channel { .. }
                            | TypeDefinition::ThreadHandle { .. }
                            | TypeDefinition::GenericInstance { .. }
                    )
                ) =>
            {
                self.error(
                    span,
                    &format!("type {} is not a defined referenceable type", id.0),
                );
            }
            _ => {}
        }
    }
    /// Validates `Program::modules` and per-item metadata tables (`type_meta`,
    /// `function_meta`, `global_meta`, `declaration_meta`).
    fn check_modules_and_meta(&mut self) {
        let mod_count = self.program.modules.len();
        for (idx, m) in self.program.modules.iter().enumerate() {
            if m.name.is_empty() {
                self.error(Span::EMPTY, "module name must not be empty");
            }
            if let Some(parent) = m.parent {
                if parent.0 as usize >= mod_count {
                    self.error(
                        Span::EMPTY,
                        &format!("module {:?} references unknown parent {}", m.name, parent.0),
                    );
                } else {
                    // Check for parent cycles.
                    let mut cur = Some(parent);
                    let mut steps = 0;
                    while let Some(pid) = cur {
                        if pid.0 as usize == idx || steps > mod_count {
                            self.error(
                                Span::EMPTY,
                                &format!("module {:?} has a cyclic parent chain", m.name),
                            );
                            break;
                        }
                        steps += 1;
                        cur = self
                            .program
                            .modules
                            .get(pid.0 as usize)
                            .and_then(|pm| pm.parent);
                    }
                }
            }
            for imp in &m.imports {
                if let Some(src) = imp.source_module
                    && src.0 as usize >= mod_count
                {
                    self.error(
                        Span::EMPTY,
                        &format!("module {:?} imports unknown module {}", m.name, src.0),
                    );
                }
            }
        }
        for (&tid, meta) in &self.program.type_meta {
            if tid.0 as usize >= self.program.types.len() {
                self.error(
                    Span::EMPTY,
                    &format!("type_meta references unknown type {}", tid.0),
                );
                continue;
            }
            if let Some(mid) = meta.module
                && mid.0 as usize >= mod_count
            {
                self.error(
                    Span::EMPTY,
                    &format!("type {} references unknown module {}", tid.0, mid.0),
                );
            }
            for &sup in &meta.super_types {
                if sup.0 as usize >= self.program.types.len() {
                    self.error(
                        Span::EMPTY,
                        &format!("type {} has unknown super type {}", tid.0, sup.0),
                    );
                }
            }
            for tp in &meta.type_parameters {
                for &bound in &tp.bounds {
                    if !matches!(
                        self.program.definition(bound),
                        Some(TypeDefinition::Interface { .. })
                    ) {
                        self.error(
                            Span::EMPTY,
                            &format!(
                                "type parameter {:?} bound {} is not an interface",
                                tp.name, bound.0
                            ),
                        );
                    }
                }
            }
        }
        for (name, meta) in &self.program.function_meta {
            if let Some(mid) = meta.module
                && mid.0 as usize >= mod_count
            {
                self.error(
                    Span::EMPTY,
                    &format!("function {name:?} references unknown module {}", mid.0),
                );
            }
            for tp in &meta.type_parameters {
                for &bound in &tp.bounds {
                    if !matches!(
                        self.program.definition(bound),
                        Some(TypeDefinition::Interface { .. })
                    ) {
                        self.error(Span::EMPTY, &format!("function {name:?} type parameter {:?} bound {} is not an interface", tp.name, bound.0));
                    }
                }
            }
            if let Some(yield_ty) = meta.effects.yield_type {
                self.current_type_params = meta.type_parameters.len();
                self.check_type(yield_ty, Span::EMPTY);
                self.current_type_params = 0;
            }
            if let Some(throws_ty) = meta.effects.throws {
                self.current_type_params = meta.type_parameters.len();
                self.check_type(throws_ty, Span::EMPTY);
                self.current_type_params = 0;
            }
        }
        for (name, meta) in &self.program.global_meta {
            if let Some(mid) = meta.module
                && mid.0 as usize >= mod_count
            {
                self.error(
                    Span::EMPTY,
                    &format!("global {name:?} references unknown module {}", mid.0),
                );
            }
        }
    }
    /// Checks the type definitions: records and objects have distinct names and
    /// fields, and every record and array has a layout, so none contains itself.
    /// An object or list may reach itself through references.
    fn types(&mut self) {
        let mut records = HashSet::new();
        for (index, definition) in self.program.types.iter().enumerate() {
            let tid = TypeId(index as u32);
            self.within = CheckedIn::Type(tid);
            self.current_type_params = self
                .program
                .type_meta
                .get(&tid)
                .map_or(0, |m| m.type_parameters.len());
            let span = match definition {
                TypeDefinition::Object { name, fields, span } => {
                    if name.is_empty() || !records.insert(name.as_str()) {
                        self.error(*span, &format!("empty or duplicate object name {name:?}"));
                    }
                    let mut names = HashSet::new();
                    for field in fields {
                        self.check_type(field.value_type, *span);
                        if field.name.is_empty() || !names.insert(field.name.as_str()) {
                            self.error(
                                *span,
                                &format!("empty or duplicate field {:?} in {name:?}", field.name),
                            );
                        }
                    }
                    continue;
                }
                TypeDefinition::List { element } => {
                    self.check_type(*element, Span::EMPTY);
                    continue;
                }
                TypeDefinition::Run {
                    element,
                    terminated,
                    utf8,
                } => {
                    self.check_type(*element, Span::EMPTY);
                    match self.layout(*element) {
                        None => self.error(
                            Span::EMPTY,
                            &format!(
                                "type {index} is a run of {element:?}, which no variable holds in place"
                            ),
                        ),
                        // Elements that take no room are not told apart
                        // by where they are, nor counted by the room a
                        // run takes.
                        Some(layout) if layout.size == 0 => self.error(
                            Span::EMPTY,
                            &format!(
                                "type {index} is a run of {element:?}, which has no size"
                            ),
                        ),
                        Some(_) => {}
                    }
                    if *utf8
                        && !(*terminated && matches!(element, ValueType::Fixed { bits: 8, .. }))
                    {
                        self.error(
                            Span::EMPTY,
                            &format!(
                                "type {index} is a run of {element:?} said to be UTF-8, which only 8-bit elements that end at a zero are"
                            ),
                        );
                    }
                    if *terminated && !matches!(element, ValueType::Fixed { .. }) {
                        self.error(
                            Span::EMPTY,
                            &format!(
                                "type {index} is a run of {element:?} that ends at a zero, which only a fixed integer is"
                            ),
                        );
                    }
                    continue;
                }
                TypeDefinition::Interface {
                    name,
                    methods,
                    span,
                } => {
                    if name.is_empty() || !records.insert(name.as_str()) {
                        self.error(
                            *span,
                            &format!("empty or duplicate interface name {name:?}"),
                        );
                    }
                    let mut names = HashSet::new();
                    for method in methods {
                        if method.name.is_empty() || !names.insert(method.name.as_str()) {
                            self.error(
                                *span,
                                &format!("empty or duplicate method {:?} in {name:?}", method.name),
                            );
                        }
                        let mut parameters = HashSet::new();
                        for p in &method.parameters {
                            self.check_type(p.value_type, p.span);
                            if p.name.is_empty()
                                || !parameters.insert(p.name.as_str())
                                || p.default.is_some()
                                || p.kind != crate::ParameterKind::Positional
                            {
                                self.error(
                                    p.span,
                                    &format!(
                                        "empty, duplicate or optional parameter {:?} of a method",
                                        p.name
                                    ),
                                );
                            }
                        }
                        self.check_type(method.return_type, *span);
                        let receiver = method.parameters.first().is_some_and(|p| {
                            matches!(p.value_type, ValueType::Reference(id) if matches!(
                                self.program.definition(id),
                                Some(TypeDefinition::Access {
                                    target: ValueType::Aggregate(of),
                                    hold: Hold::Borrowed { .. },
                                    nullable: false,
                                }) if of.0 as usize == index
                            ))
                        });
                        if !receiver {
                            self.error(
                                *span,
                                &format!(
                                    "method {:?} of {name:?} takes first a borrow of its interface that reaches one",
                                    method.name
                                ),
                            );
                        }
                        if method.function.is_empty()
                            || self
                                .functions
                                .insert(&method.function, (&method.parameters, method.return_type))
                                .is_some()
                        {
                            self.error(*span, "empty or duplicate function name");
                        }
                        self.methods.insert(&method.function);
                    }
                    continue;
                }
                TypeDefinition::Access { target, .. }
                    if self.program.interface(*target).is_some() =>
                {
                    // Interfaces may be borrowed (&dyn I), owned (Box<dyn I>),
                    // shared (Rc/Arc<dyn I>), weak, or managed.
                    continue;
                }
                TypeDefinition::Access { target, hold, .. } if self.run(*target).is_some() => {
                    if self.terminated(*target) && *hold != (Hold::Borrowed { mutable: false }) {
                        self.error(
                            Span::EMPTY,
                            &format!(
                                "type {index} writes or owns a run that ends at its first zero, which is only read"
                            ),
                        );
                    }
                    continue;
                }
                TypeDefinition::Access { target, .. } => {
                    self.check_type(*target, Span::EMPTY);
                    let opaque_value = matches!(
                        target,
                        ValueType::Aggregate(id)
                            if matches!(
                                self.program.definition(*id),
                                Some(
                                    TypeDefinition::Cell { .. }
                                        | TypeDefinition::Mapping { .. }
                                        | TypeDefinition::Set { .. }
                                        | TypeDefinition::Function { .. }
                                        | TypeDefinition::Future { .. }
                                        | TypeDefinition::Generator { .. }
                                        | TypeDefinition::Channel { .. }
                                        | TypeDefinition::ThreadHandle { .. }
                                        | TypeDefinition::GenericInstance { .. }
                                )
                            )
                    );
                    if self.layout(*target).is_none() && !opaque_value {
                        self.error(
                            Span::EMPTY,
                            &format!(
                                "type {index} reaches a {target:?}, which no variable holds in place"
                            ),
                        );
                    }
                    continue;
                }
                TypeDefinition::Record {
                    name, fields, span, ..
                } => {
                    if name.is_empty() || !records.insert(name.as_str()) {
                        self.error(*span, &format!("empty or duplicate record name {name:?}"));
                    }
                    let mut names = HashSet::new();
                    for field in fields {
                        self.check_type(field.value_type, *span);
                        if field.name.is_empty() || !names.insert(field.name.as_str()) {
                            self.error(
                                *span,
                                &format!("empty or duplicate field {:?} in {name:?}", field.name),
                            );
                        }
                    }
                    *span
                }
                TypeDefinition::Array { element, .. } => {
                    self.check_type(*element, Span::EMPTY);
                    Span::EMPTY
                }
                TypeDefinition::Enum {
                    name,
                    variants,
                    discriminant,
                    span,
                } => {
                    if name.is_empty() || !records.insert(name.as_str()) {
                        self.error(*span, &format!("empty or duplicate enum name {name:?}"));
                    }
                    if let Some(disc) = discriminant {
                        self.check_type(*disc, *span);
                        if !matches!(disc, ValueType::Fixed { .. } | ValueType::Integer) {
                            self.error(*span, "an enum discriminant must be an integer type");
                        }
                    }
                    let mut vnames = HashSet::new();
                    for v in variants {
                        if v.name.is_empty() || !vnames.insert(v.name.as_str()) {
                            self.error(
                                *span,
                                &format!("empty or duplicate variant {:?} in {name:?}", v.name),
                            );
                        }
                        let mut fnames = HashSet::new();
                        for f in &v.fields {
                            self.check_type(f.value_type, *span);
                            if f.name.is_empty() || !fnames.insert(f.name.as_str()) {
                                self.error(
                                    *span,
                                    &format!(
                                        "empty or duplicate field {:?} in variant {}::{}",
                                        f.name, name, v.name
                                    ),
                                );
                            }
                        }
                    }
                    continue;
                }
                TypeDefinition::Optional { value } => {
                    self.check_type(*value, Span::EMPTY);
                    continue;
                }
                TypeDefinition::Tuple { elements } => {
                    for el in elements {
                        self.check_type(*el, Span::EMPTY);
                    }
                    continue;
                }
                TypeDefinition::Mapping { key, value, .. } => {
                    self.check_type(*key, Span::EMPTY);
                    self.check_type(*value, Span::EMPTY);
                    continue;
                }
                TypeDefinition::Set { element, .. } => {
                    self.check_type(*element, Span::EMPTY);
                    continue;
                }
                TypeDefinition::Function {
                    parameters,
                    return_type,
                    ..
                } => {
                    for p in parameters {
                        self.check_type(*p, Span::EMPTY);
                    }
                    self.check_type(*return_type, Span::EMPTY);
                    continue;
                }
                TypeDefinition::Cell { inner, .. } => {
                    self.check_type(*inner, Span::EMPTY);
                    continue;
                }
                TypeDefinition::Future { output } => {
                    self.check_type(*output, Span::EMPTY);
                    continue;
                }
                TypeDefinition::Generator { yielded, returned } => {
                    self.check_type(*yielded, Span::EMPTY);
                    self.check_type(*returned, Span::EMPTY);
                    continue;
                }
                TypeDefinition::Channel { element, .. } => {
                    self.check_type(*element, Span::EMPTY);
                    continue;
                }
                TypeDefinition::ThreadHandle { result } => {
                    self.check_type(*result, Span::EMPTY);
                    continue;
                }
                TypeDefinition::GenericInstance { base, arguments } => {
                    if self.program.definition(*base).is_none() {
                        self.error(
                            Span::EMPTY,
                            &format!("generic instance references unknown base type {}", base.0),
                        );
                    }
                    if let Some(meta) = self.program.type_meta.get(base)
                        && !meta.type_parameters.is_empty()
                        && meta.type_parameters.len() != arguments.len()
                    {
                        self.error(
                            Span::EMPTY,
                            &format!(
                                "generic type {} expects {} arguments, got {}",
                                base.0,
                                meta.type_parameters.len(),
                                arguments.len()
                            ),
                        );
                    }
                    for arg in arguments {
                        self.check_type(*arg, Span::EMPTY);
                    }
                    continue;
                }
            };
            let id = TypeId(u32::try_from(index).unwrap_or(u32::MAX));
            if self.current_type_params == 0 && self.layout(ValueType::Aggregate(id)).is_none() {
                self.error(
                    span,
                    &format!(
                        "type {index} cannot be held in memory: it contains itself, a value \
                         memory does not hold, or more bytes than an address reaches"
                    ),
                );
            }
        }
        self.current_type_params = 0;
        // A parameter of a method is named as a parameter of a function
        // is: the method written out passes it on by name to the
        // function that implements it, and a name that something called
        // has would be that function's there. Every name called is
        // known now.
        for definition in &self.program.types {
            let TypeDefinition::Interface { name, methods, .. } = definition else {
                continue;
            };
            for method in methods {
                for p in &method.parameters {
                    if self.functions.contains_key(p.name.as_str()) {
                        self.error(
                            p.span,
                            &format!(
                                "function-conflicting parameter {:?} of method {:?} of {name:?}",
                                p.name, method.name
                            ),
                        );
                    }
                }
            }
        }
    }
    /// The record definition of `ty`, with its fields.
    fn record(&self, ty: ValueType) -> Option<(&'a [Field], bool)> {
        let program: &'a Program = self.program;
        match ty {
            ValueType::Aggregate(id) => match program.definition(id)? {
                TypeDefinition::Record {
                    fields,
                    overlapping,
                    ..
                } => Some((fields.as_slice(), *overlapping)),
                _ => None,
            },
            ValueType::Reference(id) => match program.definition(id)? {
                TypeDefinition::Object { fields, .. } => Some((fields.as_slice(), false)),
                _ => None,
            },
            _ => None,
        }
    }
    /// The element type and length of `ty`, an array.
    fn array(&self, ty: ValueType) -> Option<(ValueType, u64)> {
        match ty {
            // A vector is indexed and built by its lanes, as an array is.
            ValueType::Vector {
                lanes,
                bits,
                signedness,
            } => Some((ValueType::Fixed { bits, signedness }, u64::from(lanes))),
            ValueType::Aggregate(id) => match self.program.definition(id)? {
                TypeDefinition::Array { element, length } => Some((*element, *length)),
                _ => None,
            },
            _ => None,
        }
    }
    /// The element type of `ty`, a run.
    fn run(&self, ty: ValueType) -> Option<ValueType> {
        match ty {
            ValueType::Aggregate(id) => match self.program.definition(id)? {
                TypeDefinition::Run { element, .. } => Some(*element),
                _ => None,
            },
            _ => None,
        }
    }
    /// Whether `ty` is a run that ends at its first zero.
    fn utf8(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Aggregate(id) if matches!(
            self.program.definition(id),
            Some(TypeDefinition::Run { utf8: true, .. })
        ))
    }

    fn terminated(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Aggregate(id) if matches!(
            self.program.definition(id),
            Some(TypeDefinition::Run { terminated: true, .. })
        ))
    }
    /// The element type of `ty`, a reference to a list.
    fn list(&self, ty: ValueType) -> Option<ValueType> {
        match ty {
            ValueType::Reference(id) => match self.program.definition(id)? {
                TypeDefinition::List { element } => Some(*element),
                _ => None,
            },
            _ => None,
        }
    }
    /// The field of the record or object `ty` named `name`: the first so
    /// named.
    fn named_field(&self, ty: ValueType, name: &str) -> Option<&'a Field> {
        let (fields, _) = self.record(ty)?;
        self.field_place(ty, name).map(|at| &fields[at])
    }
    /// The place among the fields of the record or object `ty` of the
    /// field named `name`: the first so named.
    fn field_place(&self, ty: ValueType, name: &str) -> Option<usize> {
        let (fields, _) = self.record(ty)?;
        let mut named = self.named.borrow_mut();
        let places = named.entry(ty).or_insert_with(|| {
            let mut places = HashMap::with_capacity(fields.len());
            for (at, field) in fields.iter().enumerate() {
                places.entry(field.name.as_str()).or_insert(at);
            }
            places
        });
        places.get(name).copied()
    }
    /// The type of the part of a value of type `ty` that `field` names.
    fn field(&mut self, ty: ValueType, field: &str, span: Span) -> Option<ValueType> {
        if self.record(ty).is_none() {
            self.error(span, &format!("{ty:?} is not a record or object"));
            return None;
        }
        match self.named_field(ty, field) {
            Some(f) => Some(f.value_type),
            None => {
                self.error(span, &format!("no field {field:?} in {ty:?}"));
                None
            }
        }
    }
    /// The element type of `ty`, an array or list indexed by `index`.
    fn element(&mut self, ty: ValueType, index: &Expression, span: Span) -> Option<ValueType> {
        let index_type = self.expression(index);
        if let Some(element) = self.list(ty) {
            if let Some(t) = index_type
                && !matches!(t, ValueType::Fixed { .. } | ValueType::Integer)
            {
                self.error(index.span, "a list index is an integer");
            }
            return Some(element);
        }
        if let Some(t) = index_type
            && !matches!(t, ValueType::Fixed { .. })
        {
            self.error(index.span, "an array index is a fixed integer");
        }
        match self.array(ty).map(|(element, _)| element).or(self.run(ty)) {
            Some(element) => Some(element),
            None => {
                self.error(span, &format!("{ty:?} is not an array, run or list"));
                None
            }
        }
    }
    /// The element at `index` of a `Tuple`.
    fn tuple_element(&mut self, ty: ValueType, index: usize, span: Span) -> Option<ValueType> {
        let elements = match ty {
            ValueType::Aggregate(id) | ValueType::Reference(id) => {
                match self.program.definition(id) {
                    Some(TypeDefinition::Tuple { elements }) => Some(elements),
                    _ => None,
                }
            }
            _ => None,
        };
        let Some(elements) = elements else {
            self.error(span, &format!("{ty:?} is not a tuple"));
            return None;
        };
        match elements.get(index) {
            Some(el) => Some(*el),
            None => {
                self.error(
                    span,
                    &format!(
                        "tuple index {index} out of bounds for length {}",
                        elements.len()
                    ),
                );
                None
            }
        }
    }
    /// The type of a place.
    fn place(&mut self, place: &Place, span: Span) -> Option<ValueType> {
        Some(self.place_reached(place, span)?.0)
    }
    /// The type of a place, and whether its path goes through a reference, so
    /// it is part of a shared object or list rather than of the variable.
    fn place_reached(&mut self, place: &Place, span: Span) -> Option<(ValueType, bool)> {
        let lent = std::mem::take(&mut self.lent);
        let mut ty = self.lookup(&place.root, span)?;
        let mut shared = false;
        for step in &place.path {
            shared |= matches!(ty, ValueType::Reference(_));
            ty = match step {
                Projection::Field(name) => self.field(ty, name, span)?,
                Projection::Index(index) => self.element(ty, index, span)?,
                Projection::Target => self.access(ty, span)?.0,
                Projection::TupleIndex(index) => self.tuple_element(ty, *index, span)?,
            };
        }
        if !lent && self.program.interface(ty).is_some() {
            self.error(
                span,
                "the target of a reference to an interface is lent, and nothing else",
            );
            return None;
        }
        Some((ty, shared))
    }
    /// The target of `ty`, a reference to an access, how it is held and
    /// whether it may reach nothing.
    fn access(&mut self, ty: ValueType, span: Span) -> Option<(ValueType, Hold, bool)> {
        if let ValueType::Reference(id) = ty
            && let Some(TypeDefinition::Access {
                target,
                hold,
                nullable,
            }) = self.program.definition(id)
        {
            return Some((*target, *hold, *nullable));
        }
        self.error(span, &format!("{ty:?} is not a reference to an access"));
        None
    }
    /// Holds the owner `name`, bound at `span` before `rest`, to being moved
    /// out once at most on any path and not used after.
    fn held(&mut self, name: &str, rest: &[Statement], span: Span) {
        let rooted = |e: &Expression| match &e.kind {
            ExpressionKind::Name(n) => n == name,
            ExpressionKind::Address(place)
            | ExpressionKind::Borrow { place, .. }
            | ExpressionKind::Count { place, .. }
            | ExpressionKind::Duplicate { place, .. } => place.root == name,
            _ => false,
        };
        let moves = |e: &Expression| matches!(&e.kind, ExpressionKind::Move { place } if place.root == name);
        let named = |n: &str| n == name;
        if crate::life::Life::after(rest, &moves, &rooted, &named, &|_| false).is_none() {
            self.error(
                span,
                "an owner is moved once at most on any path, outside loops, and not used after",
            );
        }
    }
    /// Whether a value of type `ty` is a record with a finalizer
    /// ([`Program::finalized`]), read from the records found once.
    fn has_finalizer(&self, ty: ValueType) -> bool {
        self.owners.finalized(ty)
    }

    /// Whether a value of type `ty` holds an owner
    /// ([`Program::holds_owner`]), from the types read once.
    fn holds_owner(&self, ty: ValueType) -> bool {
        self.owners.holds_owner(ty)
    }

    /// Reports a read of a whole value of type `ty` that holds an owner,
    /// unless it is only reached through (`reaching`).
    fn uncopied(&mut self, ty: ValueType, reaching: bool, span: Span) {
        if !reaching && self.holds_owner(ty) {
            self.error(
                span,
                "an owner is not copied: it is reached, or what it reaches is borrowed",
            );
        }
    }
    /// Whether `ty` is a reference that owns what it reaches.
    /// Whether `ty` owns a run and is never null: its zero is the empty
    /// run.
    fn owns_a_run(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Reference(id) if matches!(
            self.program.definition(id),
            Some(TypeDefinition::Access { target, hold: Hold::Owned, nullable: false })
                if self.run(*target).is_some()
        ))
    }

    fn owned(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Reference(id) if matches!(
            self.program.definition(id),
            Some(TypeDefinition::Access { hold: Hold::Owned, .. })
        ))
    }
    /// The type of the variable `name`, when it is in scope.
    fn root_type(&self, name: &str) -> Option<ValueType> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .map(|symbol| self.analysis.symbols[symbol.0 as usize].value_type)
    }
    /// Whether a write to `place` goes through a reference that only reads.
    fn read_only(&self, place: &Place) -> bool {
        let Some(mut ty) = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(&place.root))
            .map(|symbol| self.analysis.symbols[symbol.0 as usize].value_type)
        else {
            return false;
        };
        for step in &place.path {
            let next = match (step, ty) {
                (Projection::Target, ValueType::Reference(id)) => {
                    match self.program.definition(id) {
                        Some(TypeDefinition::Access { target, hold, .. }) => {
                            if !hold.writes() {
                                return true;
                            }
                            Some(*target)
                        }
                        _ => None,
                    }
                }
                (Projection::Field(name), _) => self.named_field(ty, name).map(|f| f.value_type),
                (Projection::Index(_), _) => self
                    .list(ty)
                    .or_else(|| self.array(ty).map(|(element, _)| element))
                    .or_else(|| self.run(ty)),
                (
                    Projection::TupleIndex(idx),
                    ValueType::Aggregate(id) | ValueType::Reference(id),
                ) => match self.program.definition(id) {
                    Some(TypeDefinition::Tuple { elements }) => elements.get(*idx).copied(),
                    _ => None,
                },
                _ => None,
            };
            match next {
                Some(next) => ty = next,
                None => return false,
            }
        }
        false
    }
    /// Gathers the labels of one body, so a `Goto` may jump forward.
    fn collect_labels(&mut self, body: &[Statement], span: Span) {
        fn walk(body: &[Statement], labels: &mut Vec<String>) {
            for statement in body {
                match statement {
                    Statement::Label { name } => labels.push(name.clone()),
                    Statement::If {
                        then_body,
                        else_body,
                        ..
                    } => {
                        walk(then_body, labels);
                        walk(else_body, labels);
                    }
                    Statement::While { body, .. }
                    | Statement::ForEach { body, .. }
                    | Statement::Defer { body } => walk(body, labels),
                    Statement::Match { arms, .. } => {
                        for arm in arms {
                            walk(&arm.body, labels);
                        }
                    }
                    Statement::TypedTry {
                        body,
                        handlers,
                        finally_body,
                    } => {
                        walk(body, labels);
                        for h in handlers {
                            walk(&h.body, labels);
                        }
                        walk(finally_body, labels);
                    }
                    Statement::Select { arms, default_body } => {
                        for arm in arms {
                            walk(&arm.body, labels);
                        }
                        if let Some(d) = default_body {
                            walk(d, labels);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut found = Vec::new();
        walk(body, &mut found);
        self.labels.clear();
        for label in found {
            if label.is_empty() || !self.labels.insert(label.clone()) {
                self.error(span, &format!("empty or duplicate label {label:?}"));
            }
        }
    }
    /// Whether a `Break` or `Continue` with `label` has a loop to act on.
    fn check_loop_exit(&mut self, label: &Option<String>, what: &str) {
        let found = match label {
            None => !self.loops.is_empty(),
            Some(label) => self.loops.iter().any(|l| l.as_ref() == Some(label)),
        };
        if !found {
            self.error(Span::EMPTY, &format!("{what} outside a loop it can name"));
        }
    }
    fn declare(&mut self, name: &str, ty: ValueType, span: Span) {
        if name.is_empty()
            || self.scopes.last().is_some_and(|s| s.contains_key(name))
            || self.functions.contains_key(name)
        {
            self.error(
                span,
                &format!("empty, duplicate, or function-conflicting binding {name:?}"),
            );
            return;
        }
        let Ok(index) = u32::try_from(self.analysis.symbols.len()) else {
            self.error(span, "too many symbols");
            return;
        };
        let id = SymbolId(index);
        self.analysis.symbols.push(Symbol {
            id,
            name: name.into(),
            value_type: ty,
            declaration: span,
        });
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.into(), id);
        }
    }
    fn lookup(&mut self, name: &str, span: Span) -> Option<ValueType> {
        for scope in self.scopes.iter().rev() {
            if let Some(&symbol) = scope.get(name) {
                self.analysis.references.push(ResolvedName { span, symbol });
                return Some(self.analysis.symbols[symbol.0 as usize].value_type);
            }
        }
        self.error(span, &format!("unresolved name {name:?}"));
        None
    }
    fn expect(&mut self, value: &Expression, expected: ValueType) {
        if let Some(actual) = self.expression(value)
            && actual != expected
            && actual != ValueType::Never
        {
            self.error(
                value.span,
                &format!("expected {expected:?}, found {actual:?}"),
            );
        }
    }
    /// Checks a `Pattern` against `scrutinee_ty`, declaring any pattern bindings
    /// into the current lexical scope.
    fn check_pattern(&mut self, pattern: &Pattern, scrutinee_ty: ValueType, span: Span) {
        match pattern {
            Pattern::Wildcard => {}
            Pattern::Binding(name) => {
                self.declare(name, scrutinee_ty, span);
            }
            Pattern::Literal(lit) => {
                let lit_expr = Expression::new(ExpressionKind::Literal(lit.clone()), span);
                if let Some(lt) = self.expression(&lit_expr)
                    && lt != scrutinee_ty
                {
                    self.error(
                        span,
                        &format!(
                            "pattern literal {lt:?} does not match scrutinee {scrutinee_ty:?}"
                        ),
                    );
                }
            }
            Pattern::Range { start, end, .. } => {
                let s_expr = Expression::new(ExpressionKind::Literal(start.clone()), span);
                let e_expr = Expression::new(ExpressionKind::Literal(end.clone()), span);
                if let (Some(st), Some(et)) = (self.expression(&s_expr), self.expression(&e_expr))
                    && (st != scrutinee_ty || et != scrutinee_ty)
                {
                    self.error(
                        span,
                        &format!(
                            "range pattern bounds ({st:?}, {et:?}) do not match {scrutinee_ty:?}"
                        ),
                    );
                }
            }
            Pattern::Variant { variant, bindings } => {
                let variants = match scrutinee_ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.program.definition(id) {
                            Some(TypeDefinition::Enum { variants, .. }) => Some(variants),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let Some(variants) = variants else {
                    self.error(
                        span,
                        &format!(
                            "variant pattern {variant:?} requires an enum scrutinee, got {scrutinee_ty:?}"
                        ),
                    );
                    return;
                };
                let Some(v) = variants.iter().find(|v| v.name == *variant) else {
                    self.error(span, &format!("unknown variant {variant:?}"));
                    return;
                };
                for (fname, subpat) in bindings {
                    match v.fields.iter().find(|f| f.name == *fname) {
                        Some(f) => self.check_pattern(subpat, f.value_type, span),
                        None => {
                            self.error(span, &format!("variant {variant:?} has no field {fname:?}"))
                        }
                    }
                }
            }
            Pattern::Some(inner) => {
                let inner_ty = match scrutinee_ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.program.definition(id) {
                            Some(TypeDefinition::Optional { value }) => Some(*value),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                match inner_ty {
                    Some(t) => self.check_pattern(inner, t, span),
                    None => self.error(
                        span,
                        &format!(
                            "Some pattern requires an Optional scrutinee, got {scrutinee_ty:?}"
                        ),
                    ),
                }
            }
            Pattern::None => {
                let is_opt = matches!(
                    scrutinee_ty,
                    ValueType::Aggregate(id) | ValueType::Reference(id)
                        if matches!(self.program.definition(id), Some(TypeDefinition::Optional { .. }))
                );
                if !is_opt {
                    self.error(
                        span,
                        &format!(
                            "None pattern requires an Optional scrutinee, got {scrutinee_ty:?}"
                        ),
                    );
                }
            }
            Pattern::Tuple(pats) => {
                let elements = match scrutinee_ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.program.definition(id) {
                            Some(TypeDefinition::Tuple { elements }) => Some(elements),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let Some(elements) = elements else {
                    self.error(
                        span,
                        &format!("tuple pattern requires a Tuple scrutinee, got {scrutinee_ty:?}"),
                    );
                    return;
                };
                if elements.len() != pats.len() {
                    self.error(
                        span,
                        &format!(
                            "tuple pattern arity {} does not match tuple length {}",
                            pats.len(),
                            elements.len()
                        ),
                    );
                    return;
                }
                for (p, &el_ty) in pats.iter().zip(elements) {
                    self.check_pattern(p, el_ty, span);
                }
            }
            Pattern::Or(pats) => {
                if pats.is_empty() {
                    self.error(span, "empty or-pattern");
                    return;
                }
                let mut first_bindings: Option<HashMap<String, (SymbolId, ValueType)>> = None;
                for p in pats {
                    self.scopes.push(HashMap::new());
                    self.check_pattern(p, scrutinee_ty, span);
                    let branch = self.scopes.pop().unwrap_or_default();
                    let branch_typed: HashMap<String, (SymbolId, ValueType)> = branch
                        .into_iter()
                        .map(|(name, sym)| {
                            let ty = self.analysis.symbols[sym.0 as usize].value_type;
                            (name, (sym, ty))
                        })
                        .collect();
                    if let Some(expected) = &first_bindings {
                        for (name, &(_, ty)) in expected {
                            match branch_typed.get(name) {
                                Some(&(_, other_ty)) if other_ty == ty => {}
                                Some(&(_, other_ty)) => self.error(
                                    span,
                                    &format!(
                                        "or-pattern binds `{name}` with conflicting types {ty:?} and {other_ty:?}"
                                    ),
                                ),
                                None => self.error(
                                    span,
                                    &format!("or-pattern alternative does not bind `{name}`"),
                                ),
                            }
                        }
                        for name in branch_typed.keys() {
                            if !expected.contains_key(name) {
                                self.error(
                                    span,
                                    &format!(
                                        "or-pattern alternative binds `{name}` not bound by earlier alternatives"
                                    ),
                                );
                            }
                        }
                    } else {
                        first_bindings = Some(branch_typed);
                    }
                }
                if let Some(bindings) = first_bindings {
                    for (name, (sym, _)) in bindings {
                        let dup = self
                            .scopes
                            .last()
                            .is_some_and(|scope| scope.contains_key(&name));
                        if dup {
                            self.error(span, &format!("`{name}` is already bound in this pattern"));
                        } else if let Some(scope) = self.scopes.last_mut() {
                            scope.insert(name, sym);
                        }
                    }
                }
            }
        }
    }

    /// Whether the unguarded `arms` of a `Statement::Match` exhaustively cover
    /// every possible value of `scrutinee_ty`.
    fn match_is_exhaustive(&self, scrutinee_ty: ValueType, arms: &[crate::MatchArm]) -> bool {
        fn is_irrefutable(p: &Pattern) -> bool {
            match p {
                Pattern::Wildcard | Pattern::Binding(_) => true,
                Pattern::Tuple(ps) => ps.iter().all(is_irrefutable),
                Pattern::Or(ps) => ps.iter().any(is_irrefutable),
                _ => false,
            }
        }
        fn collect_leaves<'a>(p: &'a Pattern, out: &mut Vec<&'a Pattern>) {
            match p {
                Pattern::Or(ps) => {
                    for sub in ps {
                        collect_leaves(sub, out);
                    }
                }
                other => out.push(other),
            }
        }
        let mut leaves = Vec::new();
        for arm in arms {
            if arm.guard.is_none() {
                if is_irrefutable(&arm.pattern) {
                    return true;
                }
                collect_leaves(&arm.pattern, &mut leaves);
            }
        }
        match scrutinee_ty {
            ValueType::Never => true,
            ValueType::Boolean => {
                let has_true = leaves
                    .iter()
                    .any(|p| matches!(p, Pattern::Literal(Literal::Boolean(true))));
                let has_false = leaves
                    .iter()
                    .any(|p| matches!(p, Pattern::Literal(Literal::Boolean(false))));
                has_true && has_false
            }
            ValueType::Aggregate(id) | ValueType::Reference(id) => {
                match self.program.definition(id) {
                    Some(TypeDefinition::Optional { .. }) => {
                        let has_some = leaves
                            .iter()
                            .any(|p| matches!(p, Pattern::Some(inner) if is_irrefutable(inner)));
                        let has_none = leaves.iter().any(|p| matches!(p, Pattern::None));
                        has_some && has_none
                    }
                    Some(TypeDefinition::Enum { variants, .. }) => variants.iter().all(|v| {
                        leaves.iter().any(|p| match p {
                            Pattern::Variant { variant, bindings } if variant == &v.name => {
                                bindings.iter().all(|(_, sub)| is_irrefutable(sub))
                            }
                            _ => false,
                        })
                    }),
                    _ => false,
                }
            }
            _ => false,
        }
    }
    fn block(&mut self, body: &[Statement], returns: Option<ValueType>, scoped: bool) {
        if scoped {
            self.scopes.push(HashMap::new());
        }
        for (at, statement) in body.iter().enumerate() {
            match statement {
                Statement::Let {
                    name,
                    value_type,
                    value,
                    span,
                } => {
                    if let Some(annotated) = value_type {
                        self.check_type(*annotated, *span);
                    }
                    // What a function's variable holds may have a
                    // finalizer, which runs where the variable ends.
                    if returns.is_some() {
                        self.placed = Some(value);
                    }
                    if let Some(actual) = self.expression(value) {
                        if value_type.is_some_and(|t| t != actual) {
                            self.error(*span, "binding annotation does not match initializer");
                        }
                        self.declare(name, value_type.unwrap_or(actual), *span);
                        if self.has_finalizer(actual) && !self.labels.is_empty() {
                            self.error(
                                *span,
                                "a function with a jump to a label holds no value with a \
                                 finalizer",
                            );
                        }
                        if self.owned(value_type.unwrap_or(actual)) {
                            self.held(name, &body[at + 1..], *span);
                        }
                    }
                }
                Statement::Set { place, value, span } => {
                    if self.read_only(place) {
                        self.error(*span, "writes through a reference that only reads");
                    }
                    if let Some(ty) = self.place(place, *span) {
                        if self.run(ty).is_some() {
                            self.error(*span, "a run is not written whole: its elements are");
                        }
                        self.expect(value, ty);
                    } else {
                        self.expression(value);
                    }
                }
                Statement::Push { list, value } => match self.expression(list) {
                    Some(ty) => match self.list(ty) {
                        Some(element) => self.expect(value, element),
                        None => {
                            self.error(list.span, &format!("pushes onto a {ty:?}, not a list"));
                            self.expression(value);
                        }
                    },
                    None => {
                        self.expression(value);
                    }
                },
                Statement::Assign { name, value, span } => {
                    let expected = self.lookup(name, *span);
                    let actual = self.expression(value);
                    if expected.is_some() && actual.is_some() && expected != actual {
                        self.error(*span, "assignment changes binding type");
                    }
                }
                Statement::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    self.expect(condition, ValueType::Boolean);
                    self.block(then_body, returns, true);
                    self.block(else_body, returns, true);
                }
                Statement::While {
                    condition,
                    body,
                    label,
                } => {
                    self.expect(condition, ValueType::Boolean);
                    if label
                        .as_ref()
                        .is_some_and(|l| l.is_empty() || self.loops.contains(&Some(l.clone())))
                    {
                        self.error(condition.span, "empty or shadowing loop label");
                    }
                    self.loops.push(label.clone());
                    self.block(body, returns, true);
                    self.loops.pop();
                }
                Statement::Return { value } => {
                    if self.in_defer {
                        self.error(value.span, "return is not allowed inside a defer block");
                    } else if let Some(ty) = returns {
                        self.placed = Some(value);
                        self.given = Some(value);
                        self.expect(value, ty);
                    } else {
                        self.error(value.span, "return outside function");
                    }
                }
                Statement::Print { values } => {
                    for value in values {
                        self.expression(value);
                    }
                }
                Statement::Assert { condition } => self.expect(condition, ValueType::Boolean),
                // A resize gives no value: it is a statement of its own.
                Statement::Evaluate { value }
                    if matches!(value.kind, ExpressionKind::Resize { .. }) =>
                {
                    self.resize(value);
                }
                Statement::Evaluate { value } => {
                    self.expression(value);
                }
                Statement::Store {
                    address,
                    value,
                    order,
                } => {
                    self.expect(address, ValueType::Pointer);
                    if let Some(ty) = self.expression(value) {
                        if !self.storable(ty) {
                            self.error(value.span, &format!("cannot store a {ty:?}"));
                        } else if order.is_some() != wider_than_a_byte(ty) {
                            self.error(value.span, "byte order stated for one byte, or missing");
                        }
                    }
                }
                Statement::Break { label } => self.check_loop_exit(label, "break"),
                Statement::Continue { label } => self.check_loop_exit(label, "continue"),
                Statement::Goto { label } => {
                    if !self.labels.contains(label) {
                        self.error(Span::EMPTY, &format!("goto unknown label {label:?}"));
                    }
                }
                Statement::Label { .. } => {}
                Statement::ForEach {
                    name,
                    iterable,
                    body,
                    label,
                } => {
                    let elem_ty = self.expression(iterable).and_then(|ty| match ty {
                        ValueType::String => Some(ValueType::Char),
                        ValueType::Bytes => Some(ValueType::Fixed {
                            bits: 8,
                            signedness: Signedness::Unsigned,
                        }),
                        ValueType::Aggregate(id) | ValueType::Reference(id) => {
                            match self.program.definition(id) {
                                Some(TypeDefinition::Array { element, .. })
                                | Some(TypeDefinition::List { element })
                                | Some(TypeDefinition::Run { element, .. })
                                | Some(TypeDefinition::Set { element, .. }) => Some(*element),
                                Some(TypeDefinition::Mapping { key, .. }) => Some(*key),
                                Some(TypeDefinition::Generator { yielded, .. }) => Some(*yielded),
                                Some(TypeDefinition::Access { target, .. }) => self.run(*target),
                                _ => None,
                            }
                        }
                        _ => None,
                    });
                    if let Some(elem_ty) = elem_ty {
                        if label
                            .as_ref()
                            .is_some_and(|l| l.is_empty() || self.loops.contains(&Some(l.clone())))
                        {
                            self.error(iterable.span, "empty or shadowing loop label");
                        }
                        self.loops.push(label.clone());
                        self.scopes.push(HashMap::new());
                        self.declare(name, elem_ty, iterable.span);
                        self.block(body, returns, false);
                        self.scopes.pop();
                        self.loops.pop();
                    } else {
                        self.error(
                            iterable.span,
                            "for-each over a dynamic or non-iterable value has no static types; only an evaluator runs it",
                        );
                    }
                }
                Statement::Match { scrutinee, arms } => {
                    let sty = self.expression(scrutinee);
                    if let Some(sty) = sty
                        && self.match_is_exhaustive(sty, arms)
                    {
                        self.exhaustive_matches
                            .insert(statement as *const Statement as usize);
                    }
                    for arm in arms {
                        self.scopes.push(HashMap::new());
                        if let Some(sty) = sty {
                            self.check_pattern(&arm.pattern, sty, scrutinee.span);
                        }
                        if let Some(guard) = &arm.guard {
                            self.expect(guard, ValueType::Boolean);
                        }
                        self.block(&arm.body, returns, false);
                        self.scopes.pop();
                    }
                }
                Statement::Defer { body } => {
                    let prev = self.in_defer;
                    self.in_defer = true;
                    self.block(body, returns, true);
                    self.in_defer = prev;
                }
                Statement::TypedTry {
                    body,
                    handlers,
                    finally_body,
                } => {
                    self.block(body, returns, true);
                    for h in handlers {
                        self.scopes.push(HashMap::new());
                        if let Some(ex_ty) = h.exception_type {
                            self.check_type(ex_ty, Span::EMPTY);
                            if let Some(name) = &h.name {
                                self.declare(name, ex_ty, Span::EMPTY);
                            }
                        } else if let Some(name) = &h.name {
                            self.declare(name, ValueType::Dynamic, Span::EMPTY);
                        }
                        self.block(&h.body, returns, false);
                        self.scopes.pop();
                    }
                    self.block(finally_body, returns, true);
                }
                Statement::TypedRaise { value } => {
                    self.expression(value);
                }
                Statement::VolatileStore {
                    address,
                    value,
                    order,
                } => {
                    self.expect(address, ValueType::Pointer);
                    if let Some(ty) = self.expression(value) {
                        if !self.storable(ty) {
                            self.error(value.span, &format!("cannot volatile-store a {ty:?}"));
                        } else if order.is_some() != wider_than_a_byte(ty) {
                            self.error(value.span, "byte order stated for one byte, or missing");
                        }
                    }
                }
                Statement::Fence { .. } => {}
                Statement::MapInsert { map, key, value } => {
                    if let Some(ty) = self.expression(map) {
                        match ty {
                            ValueType::Aggregate(id) | ValueType::Reference(id) => {
                                if let Some(TypeDefinition::Mapping {
                                    key: kt,
                                    value: vt,
                                    ..
                                }) = self.program.definition(id)
                                {
                                    let (kt, vt) = (*kt, *vt);
                                    self.expect(key, kt);
                                    self.expect(value, vt);
                                } else {
                                    self.error(map.span, &format!("{ty:?} is not a mapping"));
                                    self.expression(key);
                                    self.expression(value);
                                }
                            }
                            _ => {
                                self.error(map.span, &format!("{ty:?} is not a mapping"));
                                self.expression(key);
                                self.expression(value);
                            }
                        }
                    } else {
                        self.expression(key);
                        self.expression(value);
                    }
                }
                Statement::SetInsert { set, value } => {
                    if let Some(ty) = self.expression(set) {
                        match ty {
                            ValueType::Aggregate(id) | ValueType::Reference(id) => {
                                if let Some(TypeDefinition::Set { element, .. }) =
                                    self.program.definition(id)
                                {
                                    let element = *element;
                                    self.expect(value, element);
                                } else {
                                    self.error(set.span, &format!("{ty:?} is not a set"));
                                    self.expression(value);
                                }
                            }
                            _ => {
                                self.error(set.span, &format!("{ty:?} is not a set"));
                                self.expression(value);
                            }
                        }
                    } else {
                        self.expression(value);
                    }
                }
                Statement::ContainerRemove { container, key } => {
                    if let Some(ty) = self.expression(container) {
                        match ty {
                            ValueType::Aggregate(id) | ValueType::Reference(id) => {
                                match self.program.definition(id) {
                                    Some(TypeDefinition::Mapping { key: kt, .. }) => {
                                        let kt = *kt;
                                        self.expect(key, kt);
                                    }
                                    Some(TypeDefinition::Set { element, .. }) => {
                                        let element = *element;
                                        self.expect(key, element);
                                    }
                                    _ => {
                                        self.error(
                                            container.span,
                                            &format!("{ty:?} is not a mapping or set"),
                                        );
                                        self.expression(key);
                                    }
                                }
                            }
                            _ => {
                                self.error(
                                    container.span,
                                    &format!("{ty:?} is not a mapping or set"),
                                );
                                self.expression(key);
                            }
                        }
                    } else {
                        self.expression(key);
                    }
                }
                Statement::Select { arms, default_body } => {
                    for arm in arms {
                        let elem = self.expression(&arm.channel).and_then(|ty| match ty {
                            ValueType::Aggregate(id) | ValueType::Reference(id) => {
                                match self.program.definition(id) {
                                    Some(TypeDefinition::Channel { element, .. }) => Some(*element),
                                    _ => None,
                                }
                            }
                            _ => None,
                        });
                        if elem.is_none() {
                            self.error(arm.channel.span, "select arm requires a channel");
                        }
                        if let Some(send_val) = &arm.send_value {
                            if let Some(el) = elem {
                                self.expect(send_val, el);
                            } else {
                                self.expression(send_val);
                            }
                        }
                        self.scopes.push(HashMap::new());
                        if let (Some(binding), Some(el)) = (&arm.binding, elem) {
                            self.declare(binding, el, arm.channel.span);
                        }
                        self.block(&arm.body, returns, false);
                        self.scopes.pop();
                    }
                    if let Some(default) = default_body {
                        self.block(default, returns, true);
                    }
                }
                Statement::Try { .. }
                | Statement::Raise { .. }
                | Statement::Remove { .. }
                | Statement::Spread { .. }
                | Statement::Unbind { .. } => self.error(
                    Span::EMPTY,
                    "a dynamic statement (try, raise, remove, spread, unbind) has no static types; only an evaluator runs it",
                ),
            }
        }
        if scoped {
            self.scopes.pop();
        }
    }

    /// Checks that each implementation is of an interface by a record,
    /// once, and names for each method a function of the program that
    /// takes a borrow of the record and then what the method takes, and
    /// gives what it gives.
    fn implementations(&mut self) {
        let program = self.program;
        let mut seen = HashSet::new();
        // The first function of each name, found once for them all.
        let mut named: HashMap<&str, &Function> = HashMap::new();
        for f in program.functions.iter().rev() {
            named.insert(&f.name, f);
        }
        for implementation in &program.implementations {
            self.within = CheckedIn::Implementation(implementation.interface);
            let Some(TypeDefinition::Interface { name, methods, .. }) =
                program.definition(implementation.interface)
            else {
                self.error(Span::EMPTY, "an implementation is of an interface");
                continue;
            };
            if !matches!(
                program.definition(implementation.of),
                Some(TypeDefinition::Record { .. })
            ) {
                self.error(
                    Span::EMPTY,
                    &format!("{name:?} is implemented by what is not a record"),
                );
                continue;
            }
            if !seen.insert((implementation.interface, implementation.of)) {
                self.error(
                    Span::EMPTY,
                    &format!("a record implements {name:?} more than once"),
                );
            }
            if implementation.functions.len() != methods.len() {
                self.error(
                    Span::EMPTY,
                    &format!("an implementation of {name:?} names a function for each method"),
                );
                continue;
            }
            for (method, function) in methods.iter().zip(&implementation.functions) {
                let Some(f) = named.get(function.as_str()).copied() else {
                    self.error(
                        Span::EMPTY,
                        &format!(
                            "{function:?}, which implements {name:?}, is no function of the program"
                        ),
                    );
                    continue;
                };
                // Whether a borrow writes, for one that always reaches
                // a value of `target`.
                let borrow = |ty: ValueType, target: TypeId| match ty {
                    ValueType::Reference(id) => match program.definition(id) {
                        Some(TypeDefinition::Access {
                            target: ValueType::Aggregate(reached),
                            hold: Hold::Borrowed { mutable },
                            nullable: false,
                        }) if *reached == target => Some(*mutable),
                        _ => None,
                    },
                    _ => None,
                };
                let receiver = match (method.parameters.first(), f.parameters.first()) {
                    (Some(of), Some(by)) => {
                        match (
                            borrow(of.value_type, implementation.interface),
                            borrow(by.value_type, implementation.of),
                        ) {
                            (Some(may), Some(does)) => may || !does,
                            _ => false,
                        }
                    }
                    _ => false,
                };
                let rest = method.parameters.len() == f.parameters.len()
                    && method
                        .parameters
                        .iter()
                        .zip(&f.parameters)
                        .skip(1)
                        .all(|(of, by)| of.value_type == by.value_type);
                if !receiver || !rest || method.return_type != f.return_type {
                    self.error(
                        f.span,
                        &format!(
                            "{function:?} implements {:?} of {name:?}: it takes a borrow of its record, which writes only where the method's receiver does, then what the method takes, and gives what it gives",
                            method.name
                        ),
                    );
                }
            }
        }
    }

    /// Checks that each member is a function of the program that belongs
    /// to one record, under a name no other member of that record has,
    /// with the parameters and result its role says.
    fn members(&mut self) {
        let mut functions = HashSet::new();
        let mut names = HashSet::new();
        let mut finalized = HashSet::new();
        for member in &self.program.members {
            let record = matches!(
                self.program.definition(member.of),
                Some(TypeDefinition::Record { .. })
            );
            if !record {
                self.error(
                    Span::EMPTY,
                    &format!("member {:?} belongs to what is not a record", member.name),
                );
                continue;
            }
            if member.name.is_empty() || !names.insert((member.of, member.name.as_str())) {
                self.error(
                    Span::EMPTY,
                    &format!("empty or duplicate member name {:?}", member.name),
                );
            }
            let Some(function) = self.defined.get(member.function.as_str()).copied() else {
                self.error(
                    Span::EMPTY,
                    &format!("member {:?} is no function of the program", member.function),
                );
                continue;
            };
            if !functions.insert(member.function.as_str()) {
                self.error(
                    function.span,
                    &format!("{:?} is a member more than once", member.function),
                );
            }
            let of = ValueType::Aggregate(member.of);
            // The hold of the borrow of the record a parameter is.
            let borrow = |ty: ValueType| match ty {
                ValueType::Reference(id) => match self.program.definition(id) {
                    Some(TypeDefinition::Access {
                        target,
                        hold: Hold::Borrowed { mutable },
                        nullable,
                    }) if *target == of => Some((*mutable, *nullable)),
                    _ => None,
                },
                _ => None,
            };
            let first = function.parameters.first().map(|p| p.value_type);
            let fits = match member.role {
                MemberRole::Method | MemberRole::Initializer | MemberRole::Destructor => first
                    .is_some_and(|first| first == ValueType::Pointer || borrow(first).is_some()),
                MemberRole::Associated => true,
                MemberRole::Constructor => {
                    function.return_type == of
                        || matches!(function.return_type, ValueType::Reference(id) if matches!(
                            self.program.definition(id),
                            Some(TypeDefinition::Access { target, hold: Hold::Owned, .. })
                                if *target == of
                        ))
                }
                MemberRole::Finalizer => {
                    function.parameters.len() == 1
                        && first
                            .and_then(borrow)
                            .is_some_and(|(_, nullable)| !nullable)
                        && function.return_type == ValueType::Unit
                }
            };
            if !fits {
                let wanted = match member.role {
                    MemberRole::Method | MemberRole::Initializer | MemberRole::Destructor => {
                        "a method's first parameter is a borrow of its record"
                    }
                    MemberRole::Associated => "",
                    MemberRole::Constructor => {
                        "a constructor gives its record, or a new owner of it"
                    }
                    MemberRole::Finalizer => {
                        "a finalizer takes one borrow of its record, which reaches one, and gives nothing"
                    }
                };
                self.error(function.span, wanted);
            }
            if member.role == MemberRole::Finalizer && !finalized.insert(member.of) {
                self.error(function.span, "a record has one finalizer");
            }
        }
    }

    /// Checks that a record with a finalizer is held by nothing but a
    /// variable: it is no part of another value, no parameter and no
    /// global, and nothing owns it.
    fn finalized(&mut self) {
        let program = self.program;
        if !self.owners.any_finalized() {
            return;
        }
        let part = "a record with a finalizer is held by a variable, not as a part of a value, \
                    a parameter, a global or what an owner reaches";
        for definition in &program.types {
            let parts: Vec<ValueType> = match definition {
                TypeDefinition::Record { fields, .. } | TypeDefinition::Object { fields, .. } => {
                    fields.iter().map(|f| f.value_type).collect()
                }
                TypeDefinition::Enum { variants, .. } => variants
                    .iter()
                    .flat_map(|v| v.fields.iter().map(|f| f.value_type))
                    .collect(),
                TypeDefinition::Tuple { elements } => elements.clone(),
                TypeDefinition::Mapping { key, value, .. } => vec![*key, *value],
                TypeDefinition::Optional { value } => vec![*value],
                TypeDefinition::Cell { inner, .. } => vec![*inner],
                TypeDefinition::Array { element, .. }
                | TypeDefinition::Run { element, .. }
                | TypeDefinition::List { element }
                | TypeDefinition::Set { element, .. }
                | TypeDefinition::Channel { element, .. } => vec![*element],
                TypeDefinition::Future { output } => vec![*output],
                TypeDefinition::Generator { yielded, returned } => vec![*yielded, *returned],
                TypeDefinition::ThreadHandle { result } => vec![*result],
                TypeDefinition::Function {
                    parameters,
                    return_type,
                    ..
                } => {
                    let mut p = parameters.clone();
                    p.push(*return_type);
                    p
                }
                TypeDefinition::GenericInstance { arguments, .. } => arguments.clone(),
                TypeDefinition::Access {
                    target,
                    hold: Hold::Owned,
                    ..
                } => vec![*target],
                TypeDefinition::Access { .. } | TypeDefinition::Interface { .. } => vec![],
            };
            if parts.iter().any(|ty| self.has_finalizer(*ty)) {
                self.error(Span::EMPTY, part);
            }
        }
        for g in &program.globals {
            if self.has_finalizer(g.value_type) {
                self.error(g.span, part);
            }
        }
        for f in &program.functions {
            for p in &f.parameters {
                if self.has_finalizer(p.value_type) {
                    self.error(p.span, part);
                }
            }
        }
    }

    /// Checks a [`Resize`](ExpressionKind::Resize), which stands where a
    /// statement evaluates it for nothing.
    fn resize(&mut self, expression: &Expression) {
        let ExpressionKind::Resize {
            place,
            count,
            value,
        } = &expression.kind
        else {
            return;
        };
        let Some(ty) = self.place(place, expression.span) else {
            return;
        };
        let element = match self.access(ty, expression.span) {
            Some((target, Hold::Owned, false)) => self.run(target),
            _ => None,
        };
        if element.is_some() && self.read_only(place) {
            self.error(
                expression.span,
                "an owner reached through a reference that only reads is not resized",
            );
        }
        match element {
            Some(element) => self.each(value, element),
            None => {
                self.error(
                    expression.span,
                    "only a variable or a field that owns a run, and always holds one, is resized",
                );
                self.expression(value);
            }
        }
        if let Some(counted) = self.expression(count)
            && !matches!(counted, ValueType::Fixed { .. })
        {
            self.error(count.span, "a count is a fixed integer");
        }
    }

    /// Checks `value`, what each new element of a run of `element`s is.
    /// It is one value, copied to each; an element that holds an owner
    /// has one holder and is not copied, so each is then the element's
    /// zero, which holds nothing.
    fn each(&mut self, value: &Expression, element: ValueType) {
        if self.holds_owner(element)
            && !matches!(value.kind, ExpressionKind::Zero(ty) if ty == element)
        {
            self.error(
                value.span,
                "each new element of a run whose elements hold owners is the element's zero",
            );
        }
        self.expect(value, element);
    }

    fn expression(&mut self, expression: &Expression) -> Option<ValueType> {
        let placed = self.placed.take() == Some(expression as *const Expression);
        let given = self.given.take() == Some(expression as *const Expression);
        let ty = self.computed(expression)?;
        // A value with a finalizer is held by a variable from where it
        // is made, or given to the caller, who holds it so.
        let read = matches!(
            expression.kind,
            ExpressionKind::Name(_)
                | ExpressionKind::Field { .. }
                | ExpressionKind::Index { .. }
                | ExpressionKind::Target { .. }
        );
        if self.has_finalizer(ty)
            && !read
            && (!placed || (matches!(expression.kind, ExpressionKind::Move { .. }) && !given))
        {
            self.error(
                expression.span,
                "a value with a finalizer is made where a variable of a function is bound \
                 to it or a function returns it, and is not moved",
            );
        }
        Some(ty)
    }

    /// The type of `expression`, checked.
    fn computed(&mut self, expression: &Expression) -> Option<ValueType> {
        use ValueType as T;
        match &expression.kind {
            ExpressionKind::Literal(value) => Some(match value {
                Literal::Integer(s) => {
                    let digits = s.strip_prefix('-').unwrap_or(s);
                    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                        self.error(expression.span, "invalid decimal integer literal");
                    }
                    T::Integer
                }
                Literal::Float(s) => {
                    if !s.parse::<f64>().is_ok_and(f64::is_finite) {
                        self.error(expression.span, "invalid finite binary64 literal");
                    }
                    T::Float
                }
                Literal::Boolean(_) => T::Boolean,
                Literal::String(_) => T::String,
                Literal::Bytes(_) => T::Bytes,
                Literal::Unit => T::Unit,
                Literal::Fixed {
                    value,
                    bits,
                    signedness,
                } => {
                    let ty = T::Fixed {
                        bits: *bits,
                        signedness: *signedness,
                    };
                    if !fits(value, *bits, *signedness) {
                        self.error(expression.span, &format!("{value:?} does not fit {ty:?}"));
                    }
                    ty
                }
                Literal::Char(_) => T::Char,
                Literal::Decimal {
                    value,
                    precision,
                    scale,
                } => {
                    let s = value.strip_prefix('-').unwrap_or(value);
                    let valid = !s.is_empty()
                        && s.split('.').count() <= 2
                        && s.bytes().all(|b| b.is_ascii_digit() || b == b'.');
                    if !valid || *precision == 0 || *scale > *precision {
                        self.error(expression.span, "invalid decimal literal");
                    }
                    T::Decimal {
                        precision: *precision,
                        scale: *scale,
                    }
                }
            }),
            ExpressionKind::Name(name) => {
                let reaching = std::mem::take(&mut self.reaching);
                let ty = self.lookup(name, expression.span)?;
                if !reaching && self.holds_owner(ty) {
                    self.error(
                        expression.span,
                        "an owner is not copied: it is reached, or what it reaches is borrowed",
                    );
                }
                Some(ty)
            }
            ExpressionKind::Call {
                function,
                arguments,
            } => {
                if self.scopes.iter().rev().any(|s| s.contains_key(function)) {
                    self.error(expression.span, "a local binding is not callable");
                    return None;
                }
                let Some((parameters, return_type)) =
                    self.functions.get(function.as_str()).copied()
                else {
                    self.error(expression.span, &format!("unknown function {function:?}"));
                    return None;
                };
                let variadic = self.variadic.contains(function.as_str());
                if parameters.len() != arguments.len()
                    && !(variadic && arguments.len() > parameters.len())
                {
                    self.error(expression.span, "function argument count mismatch");
                }
                for (index, arg) in arguments.iter().enumerate() {
                    if let Some(param) = parameters.get(index) {
                        self.expect(arg, param.value_type);
                    } else {
                        self.expression(arg);
                    }
                }
                Some(return_type)
            }
            ExpressionKind::FunctionAddress { name } => {
                if self.methods.contains(name.as_str()) {
                    self.error(
                        expression.span,
                        &format!("{name:?} is a method of an interface, which has no address"),
                    );
                }
                if !self.functions.contains_key(name.as_str()) {
                    self.error(expression.span, &format!("unknown function {name:?}"));
                }
                Some(T::Pointer)
            }
            ExpressionKind::CallAddress {
                address,
                arguments,
                return_type,
            } => {
                self.expect(address, T::Pointer);
                for argument in arguments {
                    self.expression(argument);
                }
                self.check_type(*return_type, expression.span);
                Some(*return_type)
            }
            ExpressionKind::Convert { to, value } => {
                self.check_type(*to, expression.span);
                let from = self.expression(value)?;
                let allowed = match (from, *to) {
                    (a, b) if a == b => true,
                    (T::Fixed { .. }, T::Fixed { .. } | T::Boolean | T::Pointer) => true,
                    // Between vectors and integers of the same width, every bit stays.
                    (T::Vector { .. } | T::Fixed { .. }, T::Vector { .. } | T::Fixed { .. }) => {
                        total_bits(from) == total_bits(*to)
                    }
                    (T::Boolean | T::Integer | T::Pointer, T::Fixed { .. }) => true,
                    (T::Integer, T::Boolean) => true,
                    // Between integers and floats: the value rounded to a
                    // float, or a float's truncated and cut to the width.
                    (T::Boolean | T::Integer | T::Fixed { .. }, T::Float | T::Float32) => true,
                    (T::Float | T::Float32, T::Integer | T::Fixed { .. }) => true,
                    // Between the two widths of float: rounded, or exact.
                    (T::Float, T::Float32) | (T::Float32, T::Float) => true,
                    // A reference that is never null, as one that may be.
                    (T::Reference(from), T::Reference(to)) => matches!(
                        (self.program.definition(from), self.program.definition(to)),
                        (
                            Some(TypeDefinition::Access {
                                target: have,
                                hold: held,
                                nullable: false,
                            }),
                            Some(TypeDefinition::Access {
                                target: want,
                                hold: wanted,
                                nullable: true,
                            }),
                        ) if have == want && held == wanted
                    ),
                    _ => false,
                };
                if !allowed {
                    self.error(
                        expression.span,
                        &format!("no conversion from {from:?} to {to:?}"),
                    );
                    return None;
                }
                Some(*to)
            }
            ExpressionKind::Load {
                value_type,
                address,
                order,
            } => {
                if self.storable(*value_type) && order.is_some() != wider_than_a_byte(*value_type) {
                    self.error(
                        expression.span,
                        "byte order stated for one byte, or missing",
                    );
                }
                self.expect(address, T::Pointer);
                if !self.storable(*value_type) {
                    self.error(expression.span, &format!("cannot load a {value_type:?}"));
                }
                Some(*value_type)
            }
            // A part of a variable is reached through it, which copies
            // nothing; the part itself, read whole, is copied.
            ExpressionKind::Field { value, field } => {
                let reaching = std::mem::take(&mut self.reaching);
                self.reaching = placed(value);
                let ty = self.expression(value)?;
                let part = self.field(ty, field, expression.span)?;
                self.uncopied(part, reaching, expression.span);
                Some(part)
            }
            ExpressionKind::Index { value, index } => {
                let reaching = std::mem::take(&mut self.reaching);
                self.reaching = placed(value);
                let ty = self.expression(value)?;
                let part = self.element(ty, index, expression.span)?;
                self.uncopied(part, reaching, expression.span);
                Some(part)
            }
            ExpressionKind::Record { value_type, fields } => {
                self.check_type(*value_type, expression.span);
                let Some((declared, overlapping)) = self.record(*value_type) else {
                    self.error(expression.span, &format!("{value_type:?} is not a record"));
                    return None;
                };
                if overlapping && fields.len() > 1 {
                    self.error(expression.span, "a union value names at most one field");
                }
                let mut next = 0;
                for (name, value) in fields {
                    match self.field_place(*value_type, name) {
                        Some(position) if position >= next => {
                            next = position + 1;
                            self.expect(value, declared[position].value_type);
                        }
                        _ => {
                            self.error(
                                value.span,
                                &format!("field {name:?} is unknown, repeated or out of order"),
                            );
                            self.expression(value);
                        }
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::Array {
                value_type,
                elements,
            } => {
                self.check_type(*value_type, expression.span);
                let Some((element, length)) = self.array(*value_type) else {
                    self.error(expression.span, &format!("{value_type:?} is not an array"));
                    return None;
                };
                let mut next = 0u64;
                for (index, value) in elements {
                    if *index < next || *index >= length {
                        self.error(
                            value.span,
                            &format!(
                                "element {index} is outside the array, repeated or out of order"
                            ),
                        );
                    }
                    next = index.saturating_add(1);
                    self.expect(value, element);
                }
                Some(*value_type)
            }
            ExpressionKind::Target { reference } => {
                let reaching = std::mem::take(&mut self.reaching);
                self.reaching = placed(reference);
                let ty = self.expression(reference)?;
                let target = self.access(ty, expression.span)?.0;
                if self.program.interface(target).is_some() {
                    self.error(
                        expression.span,
                        "the target of a reference to an interface is lent, and nothing else",
                    );
                    return None;
                }
                self.uncopied(target, reaching, expression.span);
                if !reaching && self.run(target).is_some() {
                    self.error(
                        expression.span,
                        "a run is not read whole: its elements are, or it is borrowed",
                    );
                }
                Some(target)
            }
            ExpressionKind::Move { place } => {
                let ty = self.place(place, expression.span)?;
                // A part of a variable is left holding nothing, which only
                // an owner that may hold nothing can be.
                let left = place.path.is_empty()
                    || matches!(self.access(ty, expression.span), Some((_, _, true)));
                // A variable that holds a value with a finalizer is
                // moved out of whole, where its function returns it.
                let ended = self.has_finalizer(ty) && place.path.is_empty();
                if !ended && (!self.owned(ty) || !left) {
                    self.error(
                        expression.span,
                        "only a variable that owns its value, or a part that may hold nothing, is moved out of",
                    );
                }
                Some(ty)
            }
            ExpressionKind::Own { value, value_type } => {
                self.check_type(*value_type, expression.span);
                let (target, hold, _) = self.access(*value_type, expression.span)?;
                if hold != Hold::Owned {
                    self.error(
                        expression.span,
                        "a new value is held by an owner, not by a borrow",
                    );
                }
                match &value.kind {
                    // A new run: so many of one value.
                    ExpressionKind::Repeat {
                        value: each,
                        count,
                        value_type: made,
                    } => {
                        match self.run(*made) {
                            Some(element) if *made == target => self.each(each, element),
                            _ => {
                                self.error(
                                    value.span,
                                    &format!("makes a {made:?} for an owner of a {target:?}"),
                                );
                                self.expression(each);
                            }
                        }
                        if let Some(counted) = self.expression(count)
                            && !matches!(counted, T::Fixed { .. })
                        {
                            self.error(count.span, "a count is a fixed integer");
                        }
                    }
                    _ if self.run(target).is_some() => {
                        self.error(
                            value.span,
                            "an owner of a run is made with a count of one value",
                        );
                        self.expression(value);
                    }
                    _ => self.expect(value, target),
                }
                Some(*value_type)
            }
            ExpressionKind::Resize { .. } => {
                self.error(
                    expression.span,
                    "a resize is a statement of its own, evaluated for no value",
                );
                self.resize(expression);
                Some(T::Unit)
            }
            ExpressionKind::Repeat { value, count, .. } => {
                self.error(
                    expression.span,
                    "a run is made only where an owner takes it",
                );
                self.expression(value);
                self.expression(count);
                None
            }
            ExpressionKind::Borrow { place, value_type } => {
                self.check_type(*value_type, expression.span);
                let read_only = self.read_only(place);
                self.lent = true;
                let ty = self.place(place, expression.span);
                self.lent = false;
                if let Some(root) = self.root_type(&place.root)
                    && crate::references::overlaps(self.program, &self.offsets, root, &place.path)
                {
                    self.error(
                        expression.span,
                        "borrows a part of a record whose fields overlap, which another field reaches too",
                    );
                }
                let (target, hold, _) = self.access(*value_type, expression.span)?;
                let Hold::Borrowed { mutable } = hold else {
                    self.error(
                        expression.span,
                        "a borrow is of a place; an owner is made with a new value",
                    );
                    return Some(*value_type);
                };
                if mutable && read_only {
                    self.error(
                        expression.span,
                        "borrows to write through a reference that only reads",
                    );
                }
                // A run is lent as it is, and so are the elements of an
                // array, and one value as a run of one.
                // What ends at a zero is lent only as what is known to.
                let several = !self.terminated(target)
                    && self.run(target).is_some_and(|element| {
                        ty.is_some_and(|ty| {
                            ty == element
                                || (matches!(ty, ValueType::Aggregate(_))
                                    && self.array(ty).is_some_and(|(of, _)| of == element))
                        })
                    });
                // A value of a record that implements an interface is
                // lent as the interface.
                let implements = matches!(
                    (target, ty),
                    (ValueType::Aggregate(interface), Some(ValueType::Aggregate(of)))
                        if self.program.interface(target).is_some()
                            && self.implemented.contains_key(&(interface, of))
                );
                if let Some(ty) = ty
                    && ty != target
                    && !several
                    && !implements
                {
                    self.error(
                        expression.span,
                        &format!("borrows a {ty:?} as a {target:?}"),
                    );
                }
                Some(*value_type)
            }
            ExpressionKind::Text { bytes, value_type } => {
                self.check_type(*value_type, expression.span);
                let reached = match self.access(*value_type, expression.span) {
                    Some((target, Hold::Borrowed { mutable: false }, false)) => {
                        self.run(target).map(|element| (target, element))
                    }
                    _ => None,
                };
                match reached {
                    Some((target, ValueType::Fixed { bits: 8, .. })) => {
                        if self.terminated(target) && bytes.contains(&0) {
                            self.error(
                                expression.span,
                                "text with a zero in it does not end at its first zero",
                            );
                        }
                        if self.utf8(target) && std::str::from_utf8(bytes).is_err() {
                            self.error(
                                expression.span,
                                "text that is not well-formed UTF-8 is given as UTF-8",
                            );
                        }
                    }
                    _ => self.error(
                        expression.span,
                        "text is a borrow that only reads of a run of 8-bit elements",
                    ),
                }
                Some(*value_type)
            }
            ExpressionKind::Measure { place, value_type } => {
                let ty = self.place(place, expression.span);
                let element = ty.and_then(|ty| {
                    self.run(ty)
                        .or_else(|| self.array(ty).map(|(element, _)| element))
                });
                if ty.is_some() && !matches!(element, Some(ValueType::Fixed { .. })) {
                    self.error(
                        expression.span,
                        "only a run or an array of fixed integers is measured to its first zero",
                    );
                }
                if !matches!(value_type, T::Fixed { bits: 1.., .. }) {
                    self.error(expression.span, "a measure is a fixed integer");
                }
                Some(*value_type)
            }
            ExpressionKind::Count { place, value_type } => {
                if let Some(ty) = self.place(place, expression.span) {
                    let run = match self.access(ty, expression.span) {
                        Some((target, _, false)) => self.run(target),
                        _ => None,
                    };
                    if run.is_none() {
                        self.error(
                            expression.span,
                            "only a run an owner or a borrow always reaches is counted",
                        );
                    }
                }
                if !matches!(value_type, T::Fixed { bits: 1.., .. }) {
                    self.error(expression.span, "a count is a fixed integer");
                }
                Some(*value_type)
            }
            ExpressionKind::Duplicate { place, value_type } => {
                if let Some(ty) = self.place(place, expression.span) {
                    let element = match self.access(ty, expression.span) {
                        Some((target, Hold::Owned, false)) => self.run(target),
                        _ => None,
                    };
                    match element {
                        None => self.error(
                            expression.span,
                            "only an owner that always holds a run is duplicated",
                        ),
                        Some(element) if self.holds_owner(element) => self.error(
                            expression.span,
                            "a run whose elements hold owners is not duplicated",
                        ),
                        Some(_) if ty != *value_type => self.error(
                            expression.span,
                            &format!("a duplicate of a {ty:?} given as a {value_type:?}"),
                        ),
                        Some(_) => {}
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::Zero(value_type) if self.nullable(*value_type) => Some(*value_type),
            // The zero of an owner of a run that is never null is the
            // empty run.
            ExpressionKind::Zero(value_type) if self.owns_a_run(*value_type) => Some(*value_type),
            ExpressionKind::Zero(value_type) => {
                self.check_type(*value_type, expression.span);
                if self.layout(*value_type).is_none() && *value_type != T::Boolean {
                    self.error(
                        expression.span,
                        &format!("{value_type:?} has no zero value"),
                    );
                }
                Some(*value_type)
            }
            ExpressionKind::Address(place) => {
                let (ty, shared) = self.place_reached(place, expression.span)?;
                if shared {
                    self.error(
                        expression.span,
                        "a part of a shared object or list is not held in memory, so it has no address",
                    );
                } else if self.layout(ty).is_none() {
                    self.error(
                        expression.span,
                        &format!("a {ty:?} is not held in memory, so it has no address"),
                    );
                }
                Some(T::Pointer)
            }
            ExpressionKind::New { value_type, fields } => {
                self.check_type(*value_type, expression.span);
                let declared = match *value_type {
                    T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Object { fields, .. }) => Some(fields),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(declared) = declared else {
                    self.error(expression.span, &format!("{value_type:?} is not an object"));
                    for (_, value) in fields {
                        self.expression(value);
                    }
                    return None;
                };
                if declared.len() != fields.len()
                    || declared
                        .iter()
                        .zip(fields)
                        .any(|(d, (name, _))| d.name != *name)
                {
                    self.error(
                        expression.span,
                        "a new object gives every field, once each, in the object's order",
                    );
                }
                for (name, value) in fields {
                    match self.named_field(*value_type, name) {
                        Some(d) => self.expect(value, d.value_type),
                        None => {
                            self.expression(value);
                        }
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::Sequence {
                value_type,
                elements,
            } => {
                self.check_type(*value_type, expression.span);
                let Some(element) = self.list(*value_type) else {
                    self.error(expression.span, &format!("{value_type:?} is not a list"));
                    for value in elements {
                        self.expression(value);
                    }
                    return None;
                };
                for value in elements {
                    self.expect(value, element);
                }
                Some(*value_type)
            }
            ExpressionKind::Length { value, value_type } => {
                if let Some(ty) = self.expression(value)
                    && self.list(ty).is_none()
                {
                    self.error(value.span, &format!("the length of a {ty:?}, not a list"));
                }
                if !matches!(value_type, T::Integer | T::Fixed { bits: 1.., .. }) {
                    self.error(expression.span, "a length is an integer");
                }
                Some(*value_type)
            }
            ExpressionKind::Conditional {
                condition,
                then_value,
                else_value,
            } => {
                self.expect(condition, T::Boolean);
                let a = self.expression(then_value);
                let b = self.expression(else_value);
                match (a, b) {
                    (Some(T::Never), Some(other)) | (Some(other), Some(T::Never)) => Some(other),
                    (Some(x), Some(y)) if x == y => Some(x),
                    (Some(x), Some(y)) => {
                        self.error(
                            expression.span,
                            &format!("conditional branches have different types: {x:?} vs {y:?}"),
                        );
                        None
                    }
                    _ => None,
                }
            }
            ExpressionKind::Slice {
                value,
                start,
                stop,
                step,
            } => {
                let vty = self.expression(value);
                for bound in [start, stop, step].into_iter().flatten() {
                    if let Some(bt) = self.expression(bound)
                        && !matches!(bt, T::Integer | T::Fixed { .. })
                    {
                        self.error(bound.span, "a slice bound is an integer");
                    }
                }
                match vty {
                    Some(ty @ (T::String | T::Bytes)) => Some(ty),
                    Some(ty @ T::Reference(id))
                        if matches!(
                            self.program.definition(id),
                            Some(TypeDefinition::List { .. })
                        ) =>
                    {
                        Some(ty)
                    }
                    Some(ty @ T::Reference(id))
                        if matches!(
                            self.program.definition(id),
                            Some(TypeDefinition::Access { target, .. }) if self.run(*target).is_some()
                        ) =>
                    {
                        Some(ty)
                    }
                    Some(other) => {
                        self.error(expression.span, &format!("cannot slice a {other:?}"));
                        None
                    }
                    None => None,
                }
            }
            ExpressionKind::CheckedBinary {
                op,
                left,
                right,
                mode,
                result_type,
            } => {
                let a = self.expression(left);
                let b = self.expression(right);
                let (Some(a), Some(b)) = (a, b) else {
                    return None;
                };
                if a != b || !matches!(a, T::Fixed { .. }) {
                    self.error(
                        expression.span,
                        "checked binary arithmetic requires matching fixed-width integer operands",
                    );
                    return None;
                }
                if !matches!(
                    op,
                    BinaryOp::Add
                        | BinaryOp::Subtract
                        | BinaryOp::Multiply
                        | BinaryOp::Divide
                        | BinaryOp::Remainder
                        | BinaryOp::ShiftLeft
                        | BinaryOp::ShiftRight
                ) {
                    self.error(
                        expression.span,
                        "checked arithmetic only applies to arithmetic or shift operators",
                    );
                    return None;
                }
                if *mode == ArithmeticMode::Checked {
                    let Some(rt) = result_type else {
                        self.error(
                            expression.span,
                            "ArithmeticMode::Checked requires result_type to be an Optional",
                        );
                        return None;
                    };
                    self.check_type(*rt, expression.span);
                    let ok = matches!(
                        *rt,
                        T::Aggregate(id) | T::Reference(id)
                            if matches!(self.program.definition(id), Some(TypeDefinition::Optional { value }) if *value == a)
                    );
                    if !ok {
                        self.error(
                            expression.span,
                            &format!("checked result_type must be Optional<{a:?}>"),
                        );
                    }
                    Some(*rt)
                } else {
                    Some(result_type.unwrap_or(a))
                }
            }
            ExpressionKind::CheckedUnary {
                op,
                operand,
                mode,
                result_type,
            } => {
                let ty = self.expression(operand)?;
                if !matches!(ty, T::Fixed { .. }) || *op != UnaryOp::Negate {
                    self.error(
                        expression.span,
                        "checked unary arithmetic requires negation of a fixed-width integer",
                    );
                    return None;
                }
                if *mode == ArithmeticMode::Checked {
                    let Some(rt) = result_type else {
                        self.error(
                            expression.span,
                            "ArithmeticMode::Checked requires result_type to be an Optional",
                        );
                        return None;
                    };
                    self.check_type(*rt, expression.span);
                    Some(*rt)
                } else {
                    Some(result_type.unwrap_or(ty))
                }
            }
            ExpressionKind::Variant {
                value_type,
                variant,
                fields,
            } => {
                self.check_type(*value_type, expression.span);
                let declared = match *value_type {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Enum { variants, .. }) => {
                            variants.iter().find(|v| v.name == *variant)
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let Some(v) = declared else {
                    self.error(
                        expression.span,
                        &format!("{value_type:?} has no variant {variant:?}"),
                    );
                    for (_, f) in fields {
                        self.expression(f);
                    }
                    return None;
                };
                for (fname, fexpr) in fields {
                    match v.fields.iter().find(|f| f.name == *fname) {
                        Some(fd) => self.expect(fexpr, fd.value_type),
                        None => {
                            self.error(
                                fexpr.span,
                                &format!("variant {variant:?} has no field {fname:?}"),
                            );
                            self.expression(fexpr);
                        }
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::Some { value_type, value } => {
                self.check_type(*value_type, expression.span);
                let inner = match *value_type {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Optional { value }) => Some(*value),
                        _ => None,
                    },
                    _ => None,
                };
                match inner {
                    Some(t) => self.expect(value, t),
                    None => {
                        self.error(
                            expression.span,
                            &format!("{value_type:?} is not an Optional"),
                        );
                        self.expression(value);
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::None { value_type } => {
                self.check_type(*value_type, expression.span);
                let is_opt = matches!(
                    *value_type,
                    T::Aggregate(id) | T::Reference(id)
                        if matches!(self.program.definition(id), Some(TypeDefinition::Optional { .. }))
                );
                if !is_opt {
                    self.error(
                        expression.span,
                        &format!("{value_type:?} is not an Optional"),
                    );
                }
                Some(*value_type)
            }
            ExpressionKind::Closure {
                function,
                value_type,
                captures,
            } => {
                self.check_type(*value_type, expression.span);
                if !self.functions.contains_key(function.as_str()) {
                    self.error(
                        expression.span,
                        &format!("closure references unknown function {function:?}"),
                    );
                }
                let is_fn_ty = matches!(
                    *value_type,
                    T::Aggregate(id) | T::Reference(id)
                        if matches!(self.program.definition(id), Some(TypeDefinition::Function { .. }))
                );
                if !is_fn_ty {
                    self.error(
                        expression.span,
                        &format!("{value_type:?} is not a function type"),
                    );
                }
                for cap in captures {
                    self.lookup(&cap.name, expression.span);
                }
                Some(*value_type)
            }
            ExpressionKind::CallValue { callee, arguments } => {
                let cty = self.expression(callee);
                let sig = cty.and_then(|ty| match ty {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Function {
                            parameters,
                            return_type,
                            variadic,
                            ..
                        }) => Some((parameters.clone(), *return_type, *variadic)),
                        _ => None,
                    },
                    _ => None,
                });
                let Some((params, ret, variadic)) = sig else {
                    if cty.is_some() {
                        self.error(callee.span, "callee is not a typed function or closure");
                    }
                    for arg in arguments {
                        self.expression(arg);
                    }
                    return None;
                };
                if (!variadic && arguments.len() != params.len())
                    || (variadic && arguments.len() < params.len())
                {
                    self.error(
                        expression.span,
                        &format!(
                            "expected {} arguments, got {}",
                            params.len(),
                            arguments.len()
                        ),
                    );
                }
                for (arg, &pt) in arguments.iter().zip(&params) {
                    self.expect(arg, pt);
                }
                for arg in arguments.iter().skip(params.len()) {
                    self.expression(arg);
                }
                Some(ret)
            }
            ExpressionKind::Share { value, value_type } => {
                self.check_type(*value_type, expression.span);
                match self.access(*value_type, expression.span) {
                    Some((target, Hold::Shared { .. } | Hold::Managed, _)) => {
                        self.expect(value, target);
                    }
                    _ => {
                        self.error(
                            expression.span,
                            "Share requires a Shared or Managed access reference type",
                        );
                        self.expression(value);
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::CloneRef { reference } => {
                let rty = self.expression(reference)?;
                match self.access(rty, expression.span) {
                    Some((_, Hold::Shared { .. } | Hold::Weak { .. } | Hold::Managed, _)) => {
                        Some(rty)
                    }
                    _ => {
                        self.error(
                            expression.span,
                            "CloneRef requires a Shared, Weak, or Managed reference",
                        );
                        None
                    }
                }
            }
            ExpressionKind::Downgrade {
                reference,
                value_type,
            } => {
                self.check_type(*value_type, expression.span);
                let rty = self.expression(reference);
                let src = rty.and_then(|t| self.access(t, reference.span));
                let dst = self.access(*value_type, expression.span);
                match (src, dst) {
                    (
                        Some((st, Hold::Shared { atomic: a1 }, _)),
                        Some((dt, Hold::Weak { atomic: a2 }, _)),
                    ) if st == dt && a1 == a2 => {}
                    _ => {
                        self.error(
                            expression.span,
                            "Downgrade converts a Shared reference to a matching Weak reference",
                        );
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::Upgrade {
                reference,
                value_type,
            } => {
                self.check_type(*value_type, expression.span);
                let rty = self.expression(reference);
                let src = rty.and_then(|t| self.access(t, reference.span));
                let ok = match src {
                    Some((st, Hold::Weak { atomic }, _)) => match *value_type {
                        T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                            Some(TypeDefinition::Optional { value }) => {
                                matches!(
                                    self.access(*value, expression.span),
                                    Some((dt, Hold::Shared { atomic: a2 }, _)) if dt == st && a2 == atomic
                                )
                            }
                            Some(TypeDefinition::Access {
                                target,
                                hold: Hold::Shared { atomic: a2 },
                                nullable: true,
                            }) => *target == st && *a2 == atomic,
                            _ => false,
                        },
                        _ => false,
                    },
                    _ => false,
                };
                if !ok {
                    self.error(
                        expression.span,
                        "Upgrade converts a Weak reference to a nullable or Optional Shared reference",
                    );
                }
                Some(*value_type)
            }
            ExpressionKind::CellNew { value, value_type } => {
                self.check_type(*value_type, expression.span);
                let inner = match *value_type {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Cell { inner, .. }) => Some(*inner),
                        _ => None,
                    },
                    _ => None,
                };
                match inner {
                    Some(t) => self.expect(value, t),
                    None => {
                        self.error(expression.span, &format!("{value_type:?} is not a Cell"));
                        self.expression(value);
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::CellGet { cell } => {
                let cty = self.expression(cell)?;
                let cell_ty = match cty {
                    T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Access { target, .. }) => *target,
                        _ => cty,
                    },
                    other => other,
                };
                match cell_ty {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Cell { inner, .. }) => Some(*inner),
                        _ => {
                            self.error(cell.span, &format!("{cty:?} is not a Cell"));
                            None
                        }
                    },
                    _ => {
                        self.error(cell.span, &format!("{cty:?} is not a Cell"));
                        None
                    }
                }
            }
            ExpressionKind::CellSet { cell, value } => {
                let cty = self.expression(cell);
                let cell_ty = cty.map(|t| match t {
                    T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Access { target, .. }) => *target,
                        _ => t,
                    },
                    other => other,
                });
                let inner = cell_ty.and_then(|t| match t {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Cell { inner, .. }) => Some(*inner),
                        _ => None,
                    },
                    _ => None,
                });
                match inner {
                    Some(t) => self.expect(value, t),
                    None => {
                        if cty.is_some() {
                            self.error(cell.span, "CellSet requires a Cell");
                        }
                        self.expression(value);
                    }
                }
                Some(T::Unit)
            }
            ExpressionKind::IsInstance { value, target } => {
                self.expression(value);
                self.check_type(*target, expression.span);
                Some(T::Boolean)
            }
            ExpressionKind::Downcast {
                value,
                target,
                result_type,
            } => {
                self.expression(value);
                self.check_type(*target, expression.span);
                self.check_type(*result_type, expression.span);
                Some(*result_type)
            }
            ExpressionKind::Await { future } => {
                if !self.current_effects.is_async {
                    self.error(
                        expression.span,
                        "await is only allowed inside an async function",
                    );
                }
                let fty = self.expression(future)?;
                match fty {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Future { output }) => Some(*output),
                        _ => {
                            self.error(future.span, &format!("{fty:?} is not a Future"));
                            None
                        }
                    },
                    _ => {
                        self.error(future.span, &format!("{fty:?} is not a Future"));
                        None
                    }
                }
            }
            ExpressionKind::Yield { value } => {
                if !self.current_effects.is_generator {
                    self.error(
                        expression.span,
                        "yield is only allowed inside a generator function",
                    );
                }
                if let Some(yt) = self.current_effects.yield_type {
                    self.expect(value, yt);
                } else {
                    self.expression(value);
                }
                Some(T::Unit)
            }
            ExpressionKind::Atomic {
                op,
                address,
                value,
                expected,
                ordering,
                failure_ordering,
                value_type,
            } => {
                self.check_type(*value_type, expression.span);
                self.expect(address, T::Pointer);
                if matches!(
                    failure_ordering,
                    Some(MemoryOrdering::Release | MemoryOrdering::AcqRel)
                ) {
                    self.error(
                        expression.span,
                        "atomic failure ordering cannot be Release or AcqRel",
                    );
                }
                if !matches!(value_type, T::Fixed { .. } | T::Pointer | T::Boolean) {
                    self.error(
                        expression.span,
                        "atomic operations require a Fixed, Pointer, or Boolean value type",
                    );
                }
                match op {
                    AtomicOp::Load => {
                        if matches!(ordering, MemoryOrdering::Release | MemoryOrdering::AcqRel) {
                            self.error(
                                expression.span,
                                "atomic load ordering cannot be Release or AcqRel",
                            );
                        }
                        if failure_ordering.is_some() {
                            self.error(
                                expression.span,
                                "atomic load cannot specify a failure ordering",
                            );
                        }
                        if value.is_some() || expected.is_some() {
                            self.error(expression.span, "atomic load takes no value or expected");
                        }
                        Some(*value_type)
                    }
                    AtomicOp::Store => {
                        if matches!(ordering, MemoryOrdering::Acquire | MemoryOrdering::AcqRel) {
                            self.error(
                                expression.span,
                                "atomic store ordering cannot be Acquire or AcqRel",
                            );
                        }
                        if failure_ordering.is_some() {
                            self.error(
                                expression.span,
                                "atomic store cannot specify a failure ordering",
                            );
                        }
                        match value {
                            Some(v) => self.expect(v, *value_type),
                            None => self.error(expression.span, "atomic store requires a value"),
                        }
                        Some(T::Unit)
                    }
                    AtomicOp::CompareExchange => {
                        if let Some(fail) = failure_ordering {
                            let stronger = matches!(
                                (fail, ordering),
                                (MemoryOrdering::SeqCst, o) if *o != MemoryOrdering::SeqCst
                            ) || matches!(
                                (fail, ordering),
                                (
                                    MemoryOrdering::Acquire,
                                    MemoryOrdering::Relaxed | MemoryOrdering::Release
                                )
                            );
                            if stronger {
                                self.error(
                                    expression.span,
                                    "atomic compare-exchange failure ordering cannot be stronger than success ordering",
                                );
                            }
                        }
                        match expected {
                            Some(e) => self.expect(e, *value_type),
                            None => self.error(
                                expression.span,
                                "atomic compare-exchange requires an expected value",
                            ),
                        }
                        match value {
                            Some(v) => self.expect(v, *value_type),
                            None => self.error(
                                expression.span,
                                "atomic compare-exchange requires a new value",
                            ),
                        }
                        Some(*value_type)
                    }
                    AtomicOp::Exchange
                    | AtomicOp::FetchAdd
                    | AtomicOp::FetchSub
                    | AtomicOp::FetchAnd
                    | AtomicOp::FetchOr
                    | AtomicOp::FetchXor => {
                        match value {
                            Some(v) => self.expect(v, *value_type),
                            None => self.error(expression.span, "atomic RMW requires a value"),
                        }
                        Some(*value_type)
                    }
                }
            }
            ExpressionKind::VolatileLoad {
                value_type,
                address,
                order,
            } => {
                self.check_type(*value_type, expression.span);
                self.expect(address, T::Pointer);
                if !self.storable(*value_type) {
                    self.error(
                        expression.span,
                        &format!("cannot volatile-load a {value_type:?}"),
                    );
                } else if order.is_some() != wider_than_a_byte(*value_type) {
                    self.error(
                        expression.span,
                        "byte order stated for one byte, or missing",
                    );
                }
                Some(*value_type)
            }
            ExpressionKind::Spawn {
                callee,
                arguments,
                result_type,
            } => {
                self.check_type(*result_type, expression.span);
                let cty = self.expression(callee);
                let sig = cty.and_then(|ty| match ty {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Function {
                            parameters,
                            return_type,
                            ..
                        }) => Some((parameters.clone(), *return_type)),
                        _ => None,
                    },
                    _ => None,
                });
                if let Some((params, ret)) = sig {
                    if arguments.len() != params.len() {
                        self.error(expression.span, "spawn argument count mismatch");
                    }
                    for (arg, &pt) in arguments.iter().zip(&params) {
                        self.expect(arg, pt);
                    }
                    let handle_ok = matches!(
                        *result_type,
                        T::Aggregate(id) | T::Reference(id)
                            if matches!(self.program.definition(id), Some(TypeDefinition::ThreadHandle { result }) if *result == ret)
                    );
                    if !handle_ok {
                        self.error(
                            expression.span,
                            &format!("spawn result_type must be ThreadHandle<{ret:?}>"),
                        );
                    }
                } else {
                    if cty.is_some() {
                        self.error(
                            callee.span,
                            "spawn callee must be a typed function or closure",
                        );
                    }
                    for arg in arguments {
                        self.expression(arg);
                    }
                }
                Some(*result_type)
            }
            ExpressionKind::Join { handle } => {
                let hty = self.expression(handle)?;
                match hty {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::ThreadHandle { result }) => Some(*result),
                        _ => {
                            self.error(handle.span, &format!("{hty:?} is not a ThreadHandle"));
                            None
                        }
                    },
                    _ => {
                        self.error(handle.span, &format!("{hty:?} is not a ThreadHandle"));
                        None
                    }
                }
            }
            ExpressionKind::ChannelNew { value_type } => {
                self.check_type(*value_type, expression.span);
                let is_ch = matches!(
                    *value_type,
                    T::Aggregate(id) | T::Reference(id)
                        if matches!(self.program.definition(id), Some(TypeDefinition::Channel { .. }))
                );
                if !is_ch {
                    self.error(expression.span, &format!("{value_type:?} is not a Channel"));
                }
                Some(*value_type)
            }
            ExpressionKind::Send { channel, value } => {
                let elem = self.expression(channel).and_then(|ty| match ty {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Channel { element, .. }) => Some(*element),
                        _ => None,
                    },
                    _ => None,
                });
                match elem {
                    Some(el) => self.expect(value, el),
                    None => {
                        self.error(channel.span, "Send requires a Channel");
                        self.expression(value);
                    }
                }
                Some(T::Unit)
            }
            ExpressionKind::Receive {
                channel,
                result_type,
            } => {
                self.check_type(*result_type, expression.span);
                let elem = self.expression(channel).and_then(|ty| match ty {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Channel { element, .. }) => Some(*element),
                        _ => None,
                    },
                    _ => None,
                });
                if let Some(el) = elem {
                    let ok = *result_type == el
                        || matches!(
                            *result_type,
                            T::Aggregate(id) | T::Reference(id)
                                if matches!(self.program.definition(id), Some(TypeDefinition::Optional { value }) if *value == el)
                        );
                    if !ok {
                        self.error(
                            expression.span,
                            &format!("Receive result_type must be {el:?} or Optional<{el:?}>"),
                        );
                    }
                } else {
                    self.error(channel.span, "Receive requires a Channel");
                }
                Some(*result_type)
            }
            ExpressionKind::TypedTuple {
                value_type,
                elements,
            } => {
                self.check_type(*value_type, expression.span);
                let declared = match *value_type {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Tuple { elements }) => Some(elements.clone()),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(declared) = declared {
                    if declared.len() != elements.len() {
                        self.error(expression.span, "tuple literal length mismatch");
                    }
                    for (el, &dt) in elements.iter().zip(&declared) {
                        self.expect(el, dt);
                    }
                } else {
                    self.error(expression.span, &format!("{value_type:?} is not a Tuple"));
                    for el in elements {
                        self.expression(el);
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::TypedMap {
                value_type,
                entries,
            } => {
                self.check_type(*value_type, expression.span);
                let kv = match *value_type {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Mapping { key, value, .. }) => Some((*key, *value)),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some((kt, vt)) = kv {
                    for (k, v) in entries {
                        self.expect(k, kt);
                        self.expect(v, vt);
                    }
                } else {
                    self.error(expression.span, &format!("{value_type:?} is not a Mapping"));
                    for (k, v) in entries {
                        self.expression(k);
                        self.expression(v);
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::SetLiteral {
                value_type,
                elements,
            } => {
                self.check_type(*value_type, expression.span);
                let el_ty = match *value_type {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Set { element, .. }) => Some(*element),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(et) = el_ty {
                    for el in elements {
                        self.expect(el, et);
                    }
                } else {
                    self.error(expression.span, &format!("{value_type:?} is not a Set"));
                    for el in elements {
                        self.expression(el);
                    }
                }
                Some(*value_type)
            }
            ExpressionKind::MapGet {
                map,
                key,
                result_type,
            } => {
                self.check_type(*result_type, expression.span);
                let kv = self.expression(map).and_then(|ty| match ty {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Mapping { key, value, .. }) => Some((*key, *value)),
                        _ => None,
                    },
                    _ => None,
                });
                if let Some((kt, vt)) = kv {
                    self.expect(key, kt);
                    let ok = matches!(
                        *result_type,
                        T::Aggregate(id) | T::Reference(id)
                            if matches!(self.program.definition(id), Some(TypeDefinition::Optional { value }) if *value == vt)
                    );
                    if !ok {
                        self.error(
                            expression.span,
                            &format!("MapGet result_type must be Optional<{vt:?}>"),
                        );
                    }
                } else {
                    self.error(map.span, "MapGet requires a Mapping");
                    self.expression(key);
                }
                Some(*result_type)
            }
            ExpressionKind::MapContains { container, key } => {
                let kt = self.expression(container).and_then(|ty| match ty {
                    T::Aggregate(id) | T::Reference(id) => match self.program.definition(id) {
                        Some(TypeDefinition::Mapping { key, .. }) => Some(*key),
                        Some(TypeDefinition::Set { element, .. }) => Some(*element),
                        _ => None,
                    },
                    _ => None,
                });
                match kt {
                    Some(k) => self.expect(key, k),
                    None => {
                        self.error(container.span, "MapContains requires a Mapping or Set");
                        self.expression(key);
                    }
                }
                Some(T::Boolean)
            }
            ExpressionKind::ContainerLen {
                container,
                value_type,
            } => {
                if let Some(ty) = self.expression(container) {
                    let ok = matches!(ty, T::String | T::Bytes)
                        || matches!(
                            ty,
                            T::Aggregate(id) | T::Reference(id)
                                if matches!(
                                    self.program.definition(id),
                                    Some(
                                        TypeDefinition::Mapping { .. }
                                            | TypeDefinition::Set { .. }
                                            | TypeDefinition::Tuple { .. }
                                            | TypeDefinition::List { .. }
                                            | TypeDefinition::Array { .. }
                                    )
                                )
                        );
                    if !ok {
                        self.error(container.span, &format!("{ty:?} has no container length"));
                    }
                }
                if !matches!(value_type, T::Integer | T::Fixed { bits: 1.., .. }) {
                    self.error(expression.span, "a container length is an integer");
                }
                Some(*value_type)
            }
            ExpressionKind::Map { .. }
            | ExpressionKind::Tuple { .. }
            | ExpressionKind::Function { .. }
            | ExpressionKind::Invoke { .. }
            | ExpressionKind::Import { .. }
            | ExpressionKind::Namespace { .. }
            | ExpressionKind::Class { .. }
            | ExpressionKind::Bound { .. }
            | ExpressionKind::Assign { .. } => {
                self.error(
                    expression.span,
                    "a dynamic expression has no static type; only an evaluator runs it",
                );
                None
            }
            ExpressionKind::Unary { op, operand } => {
                let ty = self.expression(operand)?;
                if !matches!(
                    (op, ty),
                    (
                        UnaryOp::Negate,
                        T::Integer
                            | T::Float
                            | T::Float32
                            | T::Float16
                            | T::Float128
                            | T::Decimal { .. }
                            | T::Complex { .. }
                            | T::Fixed { .. }
                            | T::Vector { .. }
                            | T::FloatVector { .. }
                    ) | (UnaryOp::Not, T::Boolean)
                        | (UnaryOp::BitNot, T::Fixed { .. } | T::Vector { .. })
                ) {
                    self.error(expression.span, "invalid unary operand");
                    return None;
                }
                Some(ty)
            }
            ExpressionKind::Binary { op, left, right } => {
                let test = matches!(op, BinaryOp::Equal | BinaryOp::NotEqual);
                let zero = |e: &Expression| matches!(e.kind, ExpressionKind::Zero(_));
                self.reaching = test && placed(left) && zero(right);
                let a = self.expression(left);
                self.reaching = test && placed(right) && zero(left);
                let b = self.expression(right);
                self.reaching = false;
                let (Some(a), Some(b)) = (a, b) else {
                    return None;
                };
                use BinaryOp as B;
                // The operators whose operands may differ in type.
                match (op, a, b) {
                    (B::ShiftLeft | B::ShiftRight, T::Fixed { .. }, T::Fixed { .. }) => {
                        return Some(a);
                    }
                    // A vector shifts each lane by one amount, or each by its own.
                    (
                        B::ShiftLeft | B::ShiftRight,
                        T::Vector { .. },
                        T::Fixed { .. } | T::Vector { .. },
                    ) => {
                        if let T::Vector { lanes, .. } = b
                            && !matches!(a, T::Vector { lanes: l, .. } if l == lanes)
                        {
                            self.error(
                                expression.span,
                                "a vector shifted by a vector needs one amount per lane",
                            );
                            return None;
                        }
                        return Some(a);
                    }
                    (B::Add | B::Subtract, T::Pointer, T::Fixed { .. }) => return Some(a),
                    (B::Add, T::Fixed { .. }, T::Pointer) => return Some(b),
                    _ => {}
                }
                // Whether a reference reaches nothing: it is compared with
                // the zero of its type, and with nothing else.
                if a == b
                    && matches!(op, B::Equal | B::NotEqual)
                    && self.nullable(a)
                    && (matches!(left.kind, ExpressionKind::Zero(_))
                        || matches!(right.kind, ExpressionKind::Zero(_)))
                {
                    return Some(T::Boolean);
                }
                if a != b {
                    self.error(
                        expression.span,
                        "binary operands have different types; insert an explicit conversion",
                    );
                    return None;
                }
                // A vector's operators act on each lane; a comparison gives each lane
                // all ones where it holds.
                if let T::Vector { .. } = a {
                    return match op {
                        B::Add
                        | B::Subtract
                        | B::Multiply
                        | B::BitAnd
                        | B::BitOr
                        | B::BitXor
                        | B::Equal
                        | B::NotEqual
                        | B::Less
                        | B::LessEqual
                        | B::Greater
                        | B::GreaterEqual => Some(a),
                        _ => {
                            self.error(expression.span, "operator is not defined for vectors");
                            None
                        }
                    };
                }
                if let T::FloatVector { .. } = a {
                    return match op {
                        B::Add | B::Subtract | B::Multiply | B::Divide => Some(a),
                        B::Equal
                        | B::NotEqual
                        | B::Less
                        | B::LessEqual
                        | B::Greater
                        | B::GreaterEqual => Some(a),
                        _ => {
                            self.error(
                                expression.span,
                                "operator is not defined for float vectors",
                            );
                            None
                        }
                    };
                }
                let fixed = matches!(a, T::Fixed { .. });
                let numeric_ext = matches!(
                    a,
                    T::Float16 | T::Float128 | T::Decimal { .. } | T::Complex { .. }
                );
                let ty = match op {
                    B::Add
                        if matches!(a, T::Integer | T::Float | T::Float32 | T::String)
                            || fixed
                            || numeric_ext =>
                    {
                        a
                    }
                    B::Subtract | B::Multiply
                        if matches!(a, T::Integer | T::Float | T::Float32)
                            || fixed
                            || numeric_ext =>
                    {
                        a
                    }
                    B::Divide if matches!(a, T::Float | T::Float32) || fixed || numeric_ext => a,
                    B::FloorDivide | B::Modulo if a == T::Integer => a,
                    B::Remainder | B::BitAnd | B::BitOr | B::BitXor if fixed => a,
                    B::Equal | B::NotEqual if !matches!(a, T::Aggregate(_) | T::Reference(_)) => {
                        T::Boolean
                    }
                    B::Less | B::LessEqual | B::Greater | B::GreaterEqual
                        if matches!(
                            a,
                            T::Integer
                                | T::Float
                                | T::Float32
                                | T::Float16
                                | T::Float128
                                | T::Decimal { .. }
                                | T::Char
                                | T::String
                                | T::Pointer
                        ) || fixed =>
                    {
                        T::Boolean
                    }
                    B::And | B::Or if a == T::Boolean => T::Boolean,
                    _ => {
                        self.error(
                            expression.span,
                            "operator is not defined for these scalar types",
                        );
                        return None;
                    }
                };
                Some(ty)
            }
        }
    }
}

/// How many bits a `Fixed` integer or a vector holds in all.
fn total_bits(ty: ValueType) -> u32 {
    match ty {
        ValueType::Fixed { bits, .. } => u32::from(bits),
        ValueType::Vector { lanes, bits, .. } => u32::from(lanes) * u32::from(bits),
        _ => 0,
    }
}

/// Whether a value of this type spans more than one byte, so its byte order matters.
fn wider_than_a_byte(ty: ValueType) -> bool {
    match ty {
        ValueType::Fixed { bits, .. } => bits > 8,
        ValueType::Vector { lanes, bits, .. } => u32::from(lanes) * u32::from(bits) > 8,
        _ => true,
    }
}

impl Checker<'_> {
    /// Whether `ty` is a reference that may reach nothing.
    fn nullable(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Reference(id) if matches!(
            self.program.definition(id),
            Some(TypeDefinition::Access { nullable: true, .. })
        ))
    }
    /// Where a value of type `ty` sits in memory ([`Program::layout`]):
    /// a record's or an array's laid out once for the check, from those of
    /// its parts, so that a record nested in many others is laid out
    /// once, and not again for each that holds it.
    fn layout(&self, ty: ValueType) -> Option<Layout> {
        self.offsets.layout(self.program, ty)
    }
    /// Whether loads and stores move values of this type: numbers, pointers, and
    /// records and arrays memory can hold.
    fn storable(&self, ty: ValueType) -> bool {
        match ty {
            ValueType::Fixed { bits, .. } => bits > 0,
            ValueType::Vector { .. } => self.layout(ty).is_some(),
            ValueType::Pointer | ValueType::Float | ValueType::Float32 => true,
            ValueType::Aggregate(_) => self.layout(ty).is_some(),
            _ => false,
        }
    }
}

/// Whether `e` names a variable or a part of one, which reading a part of
/// reaches through without copying it.
fn placed(e: &Expression) -> bool {
    match &e.kind {
        ExpressionKind::Name(_) => true,
        ExpressionKind::Field { value, .. } | ExpressionKind::Index { value, .. } => placed(value),
        ExpressionKind::Target { reference } => placed(reference),
        _ => false,
    }
}

/// Whether `e` is a constant, the initial value a global may have. An address is
/// one only where a pointer is expected (`pointer`): as a value, an element of a
/// record or array, converted to a pointer, or moved by a constant offset. A
/// name is one when it is in `named`, the program's named constants.
fn constant(e: &Expression, pointer: bool, named: &HashSet<&str>) -> bool {
    match &e.kind {
        ExpressionKind::Literal(_)
        | ExpressionKind::Zero(_)
        | ExpressionKind::FunctionAddress { .. } => true,
        ExpressionKind::Record { fields, .. } => {
            fields.iter().all(|(_, f)| constant(f, true, named))
        }
        ExpressionKind::Array { elements, .. } => {
            elements.iter().all(|(_, x)| constant(x, true, named))
        }
        ExpressionKind::Address(place) => {
            pointer
                && place.path.iter().all(|step| match step {
                    Projection::Index(index) => constant(index, false, named),
                    Projection::Field(_) | Projection::TupleIndex(_) => true,
                    Projection::Target => false,
                })
        }
        ExpressionKind::Convert { to, value } => constant(value, *to == ValueType::Pointer, named),
        ExpressionKind::Binary {
            op: BinaryOp::Add | BinaryOp::Subtract,
            left,
            right,
        } => constant(left, pointer, named) && constant(right, pointer, named),
        ExpressionKind::Binary { left, right, .. } => {
            constant(left, false, named) && constant(right, false, named)
        }
        ExpressionKind::Unary { operand, .. } => constant(operand, false, named),
        ExpressionKind::Name(name) => named.contains(name.as_str()),
        ExpressionKind::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            constant(condition, false, named)
                && constant(then_value, pointer, named)
                && constant(else_value, pointer, named)
        }
        ExpressionKind::Variant { fields, .. } => {
            fields.iter().all(|(_, f)| constant(f, true, named))
        }
        ExpressionKind::Some { value, .. } => constant(value, true, named),
        ExpressionKind::None { .. } => true,
        ExpressionKind::TypedTuple { elements, .. } => {
            elements.iter().all(|e| constant(e, true, named))
        }
        ExpressionKind::CheckedBinary {
            left, right, mode, ..
        } => {
            matches!(mode, ArithmeticMode::Wrapping | ArithmeticMode::Saturating)
                && constant(left, false, named)
                && constant(right, false, named)
        }
        ExpressionKind::CheckedUnary { operand, mode, .. } => {
            matches!(mode, ArithmeticMode::Wrapping | ArithmeticMode::Saturating)
                && constant(operand, false, named)
        }
        ExpressionKind::Call { .. }
        | ExpressionKind::CallAddress { .. }
        | ExpressionKind::Load { .. }
        | ExpressionKind::Field { .. }
        | ExpressionKind::Index { .. }
        | ExpressionKind::Target { .. }
        | ExpressionKind::Own { .. }
        | ExpressionKind::Repeat { .. }
        | ExpressionKind::Resize { .. }
        | ExpressionKind::Text { .. }
        | ExpressionKind::Measure { .. }
        | ExpressionKind::Count { .. }
        | ExpressionKind::Duplicate { .. }
        | ExpressionKind::Move { .. }
        | ExpressionKind::Borrow { .. }
        | ExpressionKind::New { .. }
        | ExpressionKind::Sequence { .. }
        | ExpressionKind::Length { .. }
        | ExpressionKind::Map { .. }
        | ExpressionKind::Tuple { .. }
        | ExpressionKind::Function { .. }
        | ExpressionKind::Invoke { .. }
        | ExpressionKind::Slice { .. }
        | ExpressionKind::Import { .. }
        | ExpressionKind::Namespace { .. }
        | ExpressionKind::Class { .. }
        | ExpressionKind::Bound { .. }
        | ExpressionKind::Assign { .. }
        | ExpressionKind::Closure { .. }
        | ExpressionKind::CallValue { .. }
        | ExpressionKind::Share { .. }
        | ExpressionKind::CloneRef { .. }
        | ExpressionKind::Downgrade { .. }
        | ExpressionKind::Upgrade { .. }
        | ExpressionKind::CellNew { .. }
        | ExpressionKind::CellGet { .. }
        | ExpressionKind::CellSet { .. }
        | ExpressionKind::IsInstance { .. }
        | ExpressionKind::Downcast { .. }
        | ExpressionKind::Await { .. }
        | ExpressionKind::Yield { .. }
        | ExpressionKind::Atomic { .. }
        | ExpressionKind::VolatileLoad { .. }
        | ExpressionKind::Spawn { .. }
        | ExpressionKind::Join { .. }
        | ExpressionKind::ChannelNew { .. }
        | ExpressionKind::Send { .. }
        | ExpressionKind::Receive { .. }
        | ExpressionKind::TypedMap { .. }
        | ExpressionKind::SetLiteral { .. }
        | ExpressionKind::MapGet { .. }
        | ExpressionKind::MapContains { .. }
        | ExpressionKind::ContainerLen { .. } => false,
    }
}

/// Whether the decimal `value` fits a `bits`-wide integer of this signedness.
fn fits(value: &str, bits: u16, signedness: Signedness) -> bool {
    let (negative, digits) = match value.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, value),
    };
    if bits == 0 || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    // Compare as decimal digit strings, so any width fits.
    let limit = |power: u16, minus_one: bool| {
        let mut digits = vec![1u8];
        for _ in 0..power {
            let mut carry = 0;
            for digit in digits.iter_mut() {
                let doubled = *digit * 2 + carry;
                *digit = doubled % 10;
                carry = doubled / 10;
            }
            if carry > 0 {
                digits.push(carry);
            }
        }
        if minus_one {
            // 2^n ends in 2, 4, 6 or 8, never 0, for n > 0, and is 1 for n = 0.
            digits[0] -= 1;
        }
        let text: String = digits.iter().rev().map(|d| char::from(b'0' + d)).collect();
        text
    };
    let digits = digits.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let at_most = |max: &str| (digits.len(), digits) <= (max.len(), max);
    match (signedness, negative) {
        (Signedness::Unsigned, true) => digits == "0",
        (Signedness::Unsigned, false) => at_most(&limit(bits, true)),
        (Signedness::Signed, false) => at_most(&limit(bits - 1, true)),
        (Signedness::Signed, true) => at_most(&limit(bits - 1, false)),
    }
}
