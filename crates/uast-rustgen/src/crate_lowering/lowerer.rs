#[allow(unused_imports)]
use super::*;
use uast_semantic::{TypeDefinition, TypeId};

/// Runs `f`, which descends into what a program nests, on more stack when
/// little is left: a program nests as deeply as it likes.
fn deeper<R>(f: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(256 * 1024, 4 * 1024 * 1024, f)
}

pub(crate) struct Lowerer<'a> {
    pub(crate) program: &'a Program,
    pub(crate) names: super::aggregates::Names,
    pub(crate) signatures: HashMap<&'a str, &'a Function>,
    /// Functions the program calls but does not define, by name.
    pub(crate) declared: HashMap<&'a str, &'a uast_semantic::Declaration>,
    pub(crate) unsafe_functions: HashSet<String>,
    pub(crate) scopes: Vec<HashMap<String, ValueType>>,
    /// The library vector operations go through.
    pub(crate) simd: crate::SimdBackend,
    /// Whether a vector operation was lowered through `simd`, which the crate's
    /// manifest then depends on.
    pub(crate) uses_simd: std::cell::Cell<bool>,
    /// Whether the function being lowered operates on vectors through a library
    /// that needs the SIMD level passed in (`fearless_simd`).
    pub(crate) needs_simd_level: std::cell::Cell<bool>,
    /// Whether an element of text that is UTF-8 was read, through the
    /// function the crate then holds for it.
    pub(crate) uses_text_element: std::cell::Cell<bool>,
    /// Whether any function lowered a [`Statement::Defer`] through the RAII
    /// `__UastDefer` guard item.
    pub(crate) uses_defer: std::cell::Cell<bool>,
    /// Monotonic counter for unique RAII defer guard bindings.
    pub(crate) defer_counter: std::cell::Cell<usize>,
    /// Monotonic counter for unique `TypedTry` temporaries.
    pub(crate) try_counter: std::cell::Cell<usize>,
    /// Return type of the function currently being lowered.
    pub(crate) current_return_type: ValueType,
    /// Whether `Statement::Return` currently exits a `TypedTry` closure
    /// returning `Result<Option<RetTy>, ErrTy>` instead of returning directly
    /// from the function.
    pub(crate) in_try_closure: bool,
    /// Whether the function currently being lowered returns `Result<T, E>`.
    pub(crate) current_returns_result: bool,
    /// The declared `FunctionEffects::throws` error type of the current function.
    pub(crate) current_declared_throws: Option<ValueType>,
    /// Functions that return `Result`: present means the function is fallible;
    /// the value is its declared error type (`None` uses `__UastException`).
    pub(crate) result_functions: HashMap<String, Option<ValueType>>,
    /// Exception payload types collected for the crate-level `__UastException`.
    pub(crate) exception_types: std::cell::RefCell<Vec<ValueType>>,
    /// Foreign crates whose `__UastException` this crate's error nests.
    pub(crate) foreign_exceptions: std::cell::RefCell<std::collections::BTreeSet<String>>,
    /// Where each module lies in the crate's module tree.
    pub(crate) module_paths: Vec<Vec<String>>,
    /// Managed access types that cross a spawned-thread or channel boundary.
    pub(crate) thread_managed: HashSet<TypeId>,
    /// Managed locals proven unique and non-escaping, promoted to owned `T`.
    pub(crate) promoted: HashSet<String>,
    /// Whether the current function body is lowered into a generator state machine.
    pub(crate) generator_mode: bool,
    /// Whether the program performs runtime type checks, so interfaces expose
    /// `__uast_any`.
    pub(crate) uses_runtime_type: bool,
    /// Whether any value of the IR's unbounded `Integer` type is lowered, so
    /// the crate depends on `num-bigint`.
    pub(crate) uses_integer: std::cell::Cell<bool>,
    /// Whether floor division of unbounded integers was lowered.
    pub(crate) uses_floor_div: std::cell::Cell<bool>,
    /// Whether floor modulo of unbounded integers was lowered.
    pub(crate) uses_floor_mod: std::cell::Cell<bool>,
    /// The crate-internal helper names for floor division and modulo.
    pub(crate) floor_div_helper: String,
    pub(crate) floor_mod_helper: String,
    /// Whether a float was printed with Python's formatting.
    pub(crate) uses_python_float: std::cell::Cell<bool>,
    /// The crate-root module holding `show_float`.
    pub(crate) python_float_module: String,
    /// Globals stored with `thread_local!`.
    pub(crate) tls_globals: HashSet<String>,
    /// Globals with runtime (lazy) initialization.
    pub(crate) runtime_globals: HashSet<String>,
    /// Runtime-initialized globals that are written (or have their address taken).
    pub(crate) mutable_runtime_globals: HashSet<String>,
    /// The name of the generated ordered-startup function, when the program
    /// has runtime-initialized globals.
    pub(crate) startup_function: Option<String>,
    /// State-machine field each live binding maps to in a generator, per
    /// lexical scope, so shadowed bindings get distinct fields.
    pub(crate) generator_bindings: Vec<HashMap<String, String>>,
    /// State-machine fields collected while lowering a generator body.
    pub(crate) generator_fields: Vec<(String, ValueType)>,
    /// Field identifiers already used in the generator's state struct.
    pub(crate) generator_fields_used: HashSet<String>,
    /// Generator fields wrapped in `Option` because their type has no
    /// valid zero value (callable function pointers).
    pub(crate) generator_optional_fields: HashSet<String>,
    /// `Option<fn()>` cleanup fields of the generator being lowered.
    pub(crate) generator_defer_fields: Vec<String>,
    /// The functions whose address the program takes: each is `extern
    /// "C"`, as those the system defines are, so that a call through an
    /// address calls either alike and an address passed to or from the
    /// system is the function's own.
    pub(crate) addressed: HashSet<String>,
    /// Where the program's spans lie in its source files, when it has any.
    pub(crate) positions: Option<&'a super::Positions>,
    /// The functions that belong to a record, by name.
    pub(crate) members: HashMap<&'a str, &'a uast_semantic::Member>,
    /// The methods whose first parameter is written `self`.
    pub(crate) receivers: HashSet<String>,
    /// The members that `value.name(..)` may not call, another method
    /// of the name being in reach of the value
    /// ([`called_by_path`](super::members::called_by_path)): each is called as
    /// `T::name(value, ..)`.
    pub(crate) by_path: HashSet<&'a str>,
    /// The name of the parameter written `self` in the function being
    /// lowered.
    pub(crate) receiver: Option<String>,
    /// Each interface method by the name it is called by, with its
    /// interface and where it is among the interface's methods: what
    /// every call is asked of.
    pub(crate) methods: HashMap<&'a str, (uast_semantic::TypeId, usize)>,
    /// Where each implementation is among the program's, by its
    /// interface and its record.
    pub(crate) implemented: HashMap<(uast_semantic::TypeId, uast_semantic::TypeId), usize>,
    /// The variables of the function being lowered whose storage, or a
    /// part of it, the function lends to write or takes the address of
    /// anywhere: a reference held apart from the variable's name may
    /// write them ([`Lowerer::lent_last`]).
    pub(crate) lent: HashSet<String>,
    /// Which records have a finalizer, and which types hold an owner,
    /// read from the program once.
    pub(crate) owners: uast_semantic::Owners,
    /// The records that have members.
    pub(crate) with_members: HashSet<uast_semantic::TypeId>,
    /// Items of other crates in a multi-crate workspace, reached by crate
    /// identifier.
    pub(crate) externals: Option<&'a super::ExternalCrates>,
}

impl<'a> Lowerer<'a> {
    /// What the program uses but does not define, from the system it runs
    /// on, as a module `sys`: the functions in one `unsafe extern "C"`
    /// block, each taking its parameters (and, when variadic, more after
    /// them) and returning as its declaration says; and the constants,
    /// kept by name, re-exported from the `libc` crate (Erica, 2026-11-14).
    /// Uses refer to them as `sys::name`.
    pub(crate) fn declaration_items(&self) -> Result<Vec<S>> {
        if self.program.declarations.is_empty() {
            return Ok(vec![]);
        }
        let mut items = vec![tok("{")];
        let mut functions = vec![tok("{")];
        for d in self
            .program
            .declarations
            .iter()
            .filter(|d| d.kind.is_function())
        {
            if d.kind == DeclarationKind::MachineFunction {
                // Its arguments are the lifted machine's registers, led by
                // the stack pointer: declaring it as C's would pass the
                // stack pointer where the first argument goes.
                bail!(
                    "`{}` is called from lifted machine code through the machine's registers, which no adapter yet passes to the system's function",
                    d.name
                );
            }
            let mut parameters = vec![tok("(")];
            for (i, p) in d.parameters.iter().enumerate() {
                if i > 0 {
                    parameters.push(tok(","));
                }
                parameters.push(S::node(
                    "parameter",
                    vec![
                        self.names.ident(&p.name)?.at("pattern"),
                        tok(":"),
                        self.ty(p.value_type)?.at("type"),
                    ],
                ));
            }
            if d.kind == DeclarationKind::VariadicFunction {
                if !d.parameters.is_empty() {
                    parameters.push(tok(","));
                }
                parameters.push(S::node("variadic_parameter", vec![tok("...")]));
            }
            parameters.push(tok(")"));
            // A name Rust spells apart keeps the system's symbol.
            if let Some(symbol) = self.symbol(&d.name)? {
                functions.push(symbol);
            }
            let mut signature = vec![
                S::node("visibility_modifier", vec![tok("pub")]),
                tok("fn"),
                self.names.ident(&d.name)?.at("name"),
                S::node("parameters", parameters).at("parameters"),
            ];
            if d.return_type != ValueType::Unit {
                signature.push(tok("->"));
                signature.push(self.ty(d.return_type)?.at("return_type"));
            }
            signature.push(tok(";"));
            functions.push(S::node("function_signature_item", signature));
        }
        functions.push(tok("}"));
        if functions.len() > 2 {
            items.push(S::node(
                "foreign_mod_item",
                vec![
                    tok("unsafe"),
                    S::node(
                        "extern_modifier",
                        vec![
                            tok("extern"),
                            S::node(
                                "string_literal",
                                vec![tok("\""), S::leaf("string_content", "C"), tok("\"")],
                            ),
                        ],
                    ),
                    S::node("declaration_list", functions).at("body"),
                ],
            ));
        }
        for d in self
            .program
            .declarations
            .iter()
            .filter(|d| !d.kind.is_function())
        {
            if d.kind == DeclarationKind::MutableGlobal {
                bail!(
                    "`{}` is an external mutable global defined in no translated unit and has no \
                     verified Rust form",
                    d.name
                );
            }
            let rust = self.names.identifier(&d.name)?;
            let kept = rust == d.name || rust == format!("r#{}", d.name);
            let path = S::node(
                "scoped_identifier",
                vec![
                    S::leaf("identifier", "libc").at("path"),
                    tok("::"),
                    S::leaf(
                        "identifier",
                        if kept { rust.clone() } else { d.name.clone() },
                    )
                    .at("name"),
                ],
            );
            // A name Rust spells apart is taken by the system's name.
            let argument = if kept {
                path
            } else {
                S::node(
                    "use_as_clause",
                    vec![
                        path.at("path"),
                        tok("as"),
                        S::leaf("identifier", rust).at("alias"),
                    ],
                )
            };
            items.push(S::node(
                "use_declaration",
                vec![
                    S::node("visibility_modifier", vec![tok("pub")]),
                    tok("use"),
                    argument.at("argument"),
                    tok(";"),
                ],
            ));
        }
        items.push(tok("}"));
        Ok(vec![S::node(
            "mod_item",
            vec![
                S::node("visibility_modifier", vec![tok("pub")]),
                tok("mod"),
                S::leaf("identifier", "sys").at("name"),
                S::node("declaration_list", items).at("body"),
            ],
        )])
    }

    /// `#[link_name = "name"]`, for a function the system defines whose
    /// name Rust spells otherwise than as itself or its raw identifier
    /// (one it keeps, [`super::KEPT`]): the declaration keeps the symbol
    /// the system's library exports, and calls and addresses of it use
    /// the spelling.
    fn symbol(&self, name: &str) -> Result<Option<S>> {
        let rust = self.names.identifier(name)?;
        if rust == name || rust == format!("r#{name}") {
            return Ok(None);
        }
        Ok(Some(S::node(
            "attribute_item",
            vec![
                tok("#"),
                tok("["),
                S::node(
                    "attribute",
                    vec![
                        S::leaf("identifier", "link_name"),
                        tok("="),
                        S::node(
                            "string_literal",
                            vec![tok("\""), S::leaf("string_content", name), tok("\"")],
                        )
                        .at("value"),
                    ],
                ),
                tok("]"),
            ],
        )))
    }

    /// Whether `name` is something the program takes from the system it
    /// runs on, reached as `sys::name`, rather than a local or global.
    pub(crate) fn declared_constant(&self, name: &str) -> Option<ValueType> {
        if self.scopes.iter().any(|s| s.contains_key(name)) {
            return None;
        }
        self.declared
            .get(name)
            .filter(|d| !d.kind.is_function())
            .map(|d| d.return_type)
    }

    /// Whether the program uses a constant of the system's, so the crate
    /// depends on `libc`, which names them.
    pub(crate) fn uses_system_constants(&self) -> bool {
        self.program
            .declarations
            .iter()
            .any(|d| !d.kind.is_function())
    }

    /// The path that names `function`: its own item when this program
    /// defines it, else the system's.
    pub(crate) fn callee(&self, function: &str) -> Result<S> {
        // A member is named through the type it belongs to, in this crate or
        // another (`alias::Type::method`), never as a free function.
        if let Some(path) = self.member_path(function)? {
            return Ok(path);
        }
        if let Some(externals) = self.externals
            && let Some(alias) = externals.functions.get(function)
        {
            let rust = self.names.identifier(function)?;
            let mut path: Vec<&str> = vec![alias.as_str()];
            if let Some(module) = self.function_module(function)
                && let Some(segments) = self.module_paths.get(module)
            {
                path.extend(segments.iter().map(String::as_str));
            }
            path.push(rust.as_str());
            return Ok(scoped(&path));
        }
        Ok(if self.signatures.contains_key(function) {
            if self.function_module(function).is_some() {
                let rust = self.names.identifier(function)?;
                self.function_reference(function, &rust)
            } else {
                self.names.ident(function)?
            }
        } else {
            // uast's own models of the C++ library keep their storage
            // through these, which no system has: a call left means the
            // storage stayed an address (spec 0006 §3).
            if function.starts_with("__uast_run_") {
                bail!(
                    "`{function}` is the storage of uast's model of a C++ library container, which stayed an address: its owner was not found (see the inference's reports)"
                );
            }
            scoped(&["sys", &self.names.identifier(function)?])
        })
    }

    /// The path to `function`, whose address is taken: its own item, or
    /// the system's. Calls through addresses go through `extern "C"`,
    /// which a variadic function cannot be called as.
    fn addressed(&self, function: &str) -> Result<S> {
        if self.signatures.contains_key(function)
            || self
                .externals
                .is_some_and(|externals| externals.functions.contains_key(function))
        {
            return self.callee(function);
        }
        let Some(declaration) = self.declared.get(function) else {
            bail!("the address of `{function}`, which is not defined");
        };
        if declaration.kind == uast_semantic::DeclarationKind::VariadicFunction {
            bail!(
                "the address of `{function}`, a variadic function defined elsewhere, which no Rust function type calls"
            );
        }
        self.callee(function)
    }

    /// `unsafe { transmute::<*mut u8, unsafe extern "C" fn(A, ..) -> R>(address)(args) }`:
    /// a call through a function's address, typed by the arguments and
    /// `return_type`, as the semantic layer types it.
    fn call_address(
        &self,
        address: &Expression,
        args: &[Expression],
        return_type: ValueType,
    ) -> Result<S> {
        let mut parameters = vec![tok("(")];
        let mut values = vec![];
        for (i, a) in args.iter().enumerate() {
            if i > 0 {
                parameters.push(tok(","));
            }
            parameters.push(self.ty(self.type_of(a)?)?);
            values.push(self.expression(a)?);
        }
        parameters.push(tok(")"));
        let mut function_type = vec![
            S::node("function_modifiers", vec![tok("unsafe"), extern_c()]),
            tok("fn"),
            S::node("parameters", parameters).at("parameters"),
        ];
        if return_type != ValueType::Unit {
            function_type.push(tok("->"));
            function_type.push(self.ty(return_type)?.at("return_type"));
        }
        let transmute = S::node(
            "generic_function",
            vec![
                scoped(&["std", "mem", "transmute"]).at("function"),
                tok("::"),
                S::node(
                    "type_arguments",
                    vec![
                        tok("<"),
                        rust_type(ValueType::Pointer)?,
                        tok(","),
                        S::node("function_type", function_type),
                        tok(">"),
                    ],
                )
                .at("type_arguments"),
            ],
        );
        let function = call(transmute, vec![self.expression(address)?]);
        Ok(unsafe_block(call(function, values)))
    }

    /// An argument of a call. A reference that may be null and writes
    /// (`Option<&mut T>`) is lent again, not moved, so that the caller can
    /// use it after the call; one to an interface is lent as one for the
    /// call ([`lent_as`](Self::lent_as)).
    pub(crate) fn argument(&self, e: &Expression) -> Result<S> {
        let value = self.expression(e)?;
        if let K::Name(_) = &e.kind
            && let Some((target, uast_semantic::Hold::Borrowed { mutable: true }, true)) =
                self.access(self.type_of(e)?)?
        {
            let lent = method(value, "as_deref_mut", vec![]);
            if let ValueType::Aggregate(interface) = target
                && self.program.interface(target).is_some()
            {
                return self.lent_as(lent, interface, true);
            }
            return Ok(lent);
        }
        Ok(value)
    }

    pub(crate) fn type_of(&self, e: &Expression) -> Result<ValueType> {
        deeper(|| self.type_of_inner(e))
    }

    #[inline(never)]
    fn type_of_inner(&self, e: &Expression) -> Result<ValueType> {
        Ok(match &e.kind {
            K::Literal(l) => match l {
                Literal::Fixed {
                    bits, signedness, ..
                } => ValueType::Fixed {
                    bits: *bits,
                    signedness: *signedness,
                },
                Literal::Boolean(_) => ValueType::Boolean,
                Literal::Unit => ValueType::Unit,
                Literal::Float(_) => ValueType::Float,
                Literal::Integer(_) => ValueType::Integer,
                Literal::String(_) => ValueType::String,
                Literal::Bytes(_) => ValueType::Bytes,
                Literal::Char(_) => ValueType::Char,
                Literal::Decimal {
                    precision, scale, ..
                } => ValueType::Decimal {
                    precision: *precision,
                    scale: *scale,
                },
            },
            K::Name(n) => match self.scopes.iter().rev().find_map(|s| s.get(n)) {
                Some(t) => *t,
                None => match self.declared_constant(n) {
                    Some(t) => t,
                    None => {
                        self.names
                            .globals
                            .get(n)
                            .with_context(|| format!("`{n}` is not in scope"))?
                            .1
                    }
                },
            },
            K::Field { value, field } => self.field_type(self.type_of(value)?, field)?.0,
            K::Index { value, index } => {
                let ty = self.type_of(value)?;
                match self.list_element(ty)? {
                    Some(element) => element,
                    None => match ty {
                        ValueType::Aggregate(id) => match self.definition(id)? {
                            TypeDefinition::Tuple { elements } => {
                                let at = match &index.kind {
                                    K::Literal(Literal::Integer(text))
                                    | K::Literal(Literal::Fixed { value: text, .. }) => {
                                        text.parse::<usize>().ok()
                                    }
                                    _ => None,
                                }
                                .context("a tuple index must be a non-negative integer literal")?;
                                *elements.get(at).context("tuple index out of range")?
                            }
                            _ => self.element_type(ty)?.0,
                        },
                        _ => self.element_type(ty)?.0,
                    },
                }
            }
            K::Record { value_type, .. }
            | K::Array { value_type, .. }
            | K::Text { value_type, .. }
            | K::Measure { value_type, .. }
            | K::Count { value_type, .. }
            | K::Duplicate { value_type, .. }
            | K::Zero(value_type)
            | K::New { value_type, .. }
            | K::Sequence { value_type, .. }
            | K::Length { value_type, .. } => *value_type,
            K::Address(_) | K::FunctionAddress { .. } => ValueType::Pointer,
            K::Borrow { value_type, .. }
            | K::Own { value_type, .. }
            | K::Repeat { value_type, .. } => *value_type,
            K::Resize { .. } => ValueType::Unit,
            K::Move { place } => self.place(place, e.span)?.2,
            K::Target { reference } => {
                let ty = self.type_of(reference)?;
                match self.access(ty)? {
                    Some((target, _, _)) => target,
                    None => bail!("{ty:?} is not a reference to an access"),
                }
            }
            K::CallAddress { return_type, .. } => *return_type,
            K::Call { function, .. } => match self.signatures.get(function.as_str()) {
                Some(f) => f.return_type,
                None if let Some((_, method)) = self.interface_method(function) => {
                    method.return_type
                }
                None => {
                    self.declared
                        .get(function.as_str())
                        .with_context(|| format!("`{function}` is not defined"))?
                        .return_type
                }
            },
            K::Convert { to, .. } => *to,
            K::Load { value_type, .. }
            | K::VolatileLoad { value_type, .. }
            | K::Variant { value_type, .. }
            | K::Some { value_type, .. }
            | K::None { value_type }
            | K::Closure { value_type, .. }
            | K::Share { value_type, .. }
            | K::Downgrade { value_type, .. }
            | K::Upgrade { value_type, .. }
            | K::CellNew { value_type, .. }
            | K::Atomic { value_type, .. }
            | K::ChannelNew { value_type }
            | K::TypedTuple { value_type, .. }
            | K::TypedMap { value_type, .. }
            | K::SetLiteral { value_type, .. }
            | K::ContainerLen { value_type, .. } => *value_type,
            K::Downcast { result_type, .. }
            | K::Spawn { result_type, .. }
            | K::Receive { result_type, .. }
            | K::MapGet { result_type, .. } => *result_type,
            K::Conditional { then_value, .. } => self.type_of(then_value)?,
            K::CheckedBinary {
                result_type, left, ..
            } => match result_type {
                Some(rt) => *rt,
                None => self.type_of(left)?,
            },
            K::CheckedUnary {
                result_type,
                operand,
                ..
            } => match result_type {
                Some(rt) => *rt,
                None => self.type_of(operand)?,
            },
            K::CloneRef { reference } => self.type_of(reference)?,
            K::CellGet { cell } => {
                let cty = self.type_of(cell)?;
                let cell_ty = match cty {
                    ValueType::Reference(id) => match self.definition(id)? {
                        TypeDefinition::Access { target, .. } => *target,
                        _ => cty,
                    },
                    other => other,
                };
                match cell_ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Cell { inner, .. } => *inner,
                            _ => bail!("{cty:?} is not a Cell"),
                        }
                    }
                    _ => bail!("{cty:?} is not a Cell"),
                }
            }
            K::CellSet { .. } | K::Send { .. } | K::Yield { .. } => ValueType::Unit,
            K::IsInstance { .. } | K::MapContains { .. } => ValueType::Boolean,
            K::CallValue { callee, .. } => {
                let cty = self.type_of(callee)?;
                match cty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Function { return_type, .. } => *return_type,
                            _ => bail!("{cty:?} is not a typed function"),
                        }
                    }
                    _ => bail!("{cty:?} is not a typed function"),
                }
            }
            K::Await { future } => {
                let fty = self.type_of(future)?;
                match fty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Future { output } => *output,
                            _ => bail!("{fty:?} is not a Future"),
                        }
                    }
                    _ => bail!("{fty:?} is not a Future"),
                }
            }
            K::Join { handle } => {
                let hty = self.type_of(handle)?;
                match hty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::ThreadHandle { result } => *result,
                            _ => bail!("{hty:?} is not a ThreadHandle"),
                        }
                    }
                    _ => bail!("{hty:?} is not a ThreadHandle"),
                }
            }
            K::Map { .. }
            | K::Tuple { .. }
            | K::Function { .. }
            | K::Invoke { .. }
            | K::Slice { .. }
            | K::Import { .. }
            | K::Namespace { .. }
            | K::Class { .. }
            | K::Bound { .. }
            | K::Assign { .. } => {
                bail!("a dynamic expression has no Rust form in this lowering")
            }
            K::Unary { operand, op } => match op {
                UnaryOp::Not => ValueType::Boolean,
                _ => self.type_of(operand)?,
            },
            // A vector's comparisons give a vector of lane masks.
            K::Binary { left, .. } if matches!(self.type_of(left)?, ValueType::Vector { .. }) => {
                self.type_of(left)?
            }
            K::Binary { op, left, right } => match op {
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                | BinaryOp::And
                | BinaryOp::Or => ValueType::Boolean,
                _ => {
                    let l = self.type_of(left)?;
                    if l == ValueType::Pointer || self.type_of(right)? != ValueType::Pointer {
                        l
                    } else {
                        ValueType::Pointer
                    }
                }
            },
        })
    }

    /// The items `f` lowers to: the function, or, when it operates on vectors
    /// through a library that chooses its instructions when the program runs, a
    /// function of the same signature that dispatches on the processor's SIMD
    /// level to the body, generic over that level.
    pub(crate) fn function(&mut self, f: &Function, public: bool, name: &str) -> Result<Vec<S>> {
        if self.is_generator(f) {
            return self.generator_items(f, public, name);
        }
        self.needs_simd_level.set(false);
        let item = self.function_item(f, public, name)?;
        if !self.needs_simd_level.get() {
            return Ok(vec![item]);
        }
        let mut inner = format!("{name}__simd");
        while self.signatures.contains_key(inner.as_str()) {
            inner.push('_');
        }
        super::vectors::dispatched(
            f,
            &self.names,
            item,
            &inner,
            self.unsafe_functions.contains(&f.name),
        )
    }

    /// A statement calling the generated ordered-startup function, when the
    /// program has runtime-initialized globals.
    pub(crate) fn startup_call(&self) -> Option<S> {
        self.startup_function
            .as_deref()
            .map(|name| statement(call(crate_item(name), vec![])))
    }

    /// Pushes a lexical scope and its parallel generator binding map.
    pub(crate) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
        self.generator_bindings.push(HashMap::new());
    }

    /// Pops a lexical scope and its parallel generator binding map.
    pub(crate) fn pop_scope(&mut self) {
        self.scopes.pop();
        self.generator_bindings.pop();
    }

    fn function_item(&mut self, f: &Function, public: bool, name: &str) -> Result<S> {
        let meta = self.program.function_meta.get(&f.name).cloned();
        let effects = meta
            .as_ref()
            .map_or_else(uast_semantic::FunctionEffects::default, |m| m.effects);
        let type_parameters = meta
            .as_ref()
            .map(|m| m.type_parameters.clone())
            .unwrap_or_default();
        self.scopes = vec![
            f.parameters
                .iter()
                .map(|p| (p.name.clone(), p.value_type))
                .collect(),
        ];
        self.promoted = promoted_locals(self.program, f, &self.thread_managed);
        self.current_declared_throws = effects.throws;
        self.current_returns_result =
            self.result_functions.contains_key(&f.name) || self.current_declared_throws.is_some();
        self.generator_mode = false;
        let mut children = vec![];
        if let Some(visibility) = self.function_visibility(f, public)? {
            children.push(visibility);
        }
        let mut modifiers = vec![];
        if effects.is_async {
            modifiers.push(tok("async"));
        }
        if self.unsafe_functions.contains(&f.name) {
            modifiers.push(tok("unsafe"));
        }
        if self.addressed.contains(&f.name) {
            modifiers.push(extern_c());
        }
        if !modifiers.is_empty() {
            children.push(S::node("function_modifiers", modifiers));
        }
        children.push(tok("fn"));
        children.push(S::leaf("identifier", name).at("name"));
        if let Some(params) = self.type_parameters_node(&type_parameters)? {
            children.push(params);
        }
        self.receiver = None;
        self.current_return_type = f.return_type;
        self.in_try_closure = false;
        self.lent = self.storage_lent(&f.body)?;
        let mut parameters = vec![tok("(")];
        for (i, p) in f.parameters.iter().enumerate() {
            if i > 0 {
                parameters.push(tok(","));
            }
            if i == 0 && self.receivers.contains(&f.name) {
                parameters.push(self.self_parameter(p.value_type)?);
                self.receiver = Some(p.name.clone());
                continue;
            }
            parameters.push(S::node(
                "parameter",
                vec![
                    S::leaf("mutable_specifier", "mut"),
                    self.names.ident(&p.name)?.at("pattern"),
                    tok(":"),
                    self.ty(p.value_type)?.at("type"),
                ],
            ));
        }
        parameters.push(tok(")"));
        children.push(S::node("parameters", parameters).at("parameters"));
        if self.current_returns_result {
            children.push(tok("->"));
            let returned = if f.return_type == ValueType::Unit {
                unit_type()
            } else {
                let mut returned = self.ty(f.return_type)?;
                let mut lent = false;
                for p in &f.parameters {
                    lent |= self.access(p.value_type)?.is_some();
                }
                if !lent
                    && matches!(
                        self.access(f.return_type)?,
                        Some((_, uast_semantic::Hold::Borrowed { .. }, _))
                    )
                {
                    outliving(&mut returned);
                }
                returned
            };
            let error = self.current_error_type()?;
            children.push(result_type(returned, error).at("return_type"));
        } else if f.return_type != ValueType::Unit {
            children.push(tok("->"));
            let mut returned = self.ty(f.return_type)?;
            // A borrow given by a function that is lent nothing reaches
            // what is there for the whole program.
            let mut lent = false;
            for p in &f.parameters {
                lent |= self.access(p.value_type)?.is_some();
            }
            if !lent
                && matches!(
                    self.access(f.return_type)?,
                    Some((_, uast_semantic::Hold::Borrowed { .. }, _))
                )
            {
                outliving(&mut returned);
            }
            children.push(returned.at("return_type"));
        }
        let mut body = self.statements(&f.body)?;
        if let Some(startup) = self.startup_call() {
            body.insert(0, startup);
        }
        if self.current_returns_result && f.return_type == ValueType::Unit {
            // Falling off the end is normal completion of the fallible function.
            body.push(call(S::leaf("identifier", "Ok"), vec![unit_expr()]));
        } else if f.return_type != ValueType::Unit
            && !matches!(f.body.last(), Some(Statement::Return { .. }))
        {
            // Reaching the end of a function that returns a value is
            // undefined in C when the value is used; here it stops the program.
            body.push(statement(S::node(
                "macro_invocation",
                vec![
                    S::leaf("identifier", "unreachable").at("macro"),
                    tok("!"),
                    S::node("token_tree", vec![tok("("), tok(")")]),
                ],
            )));
        }
        children.push(block(body).at("body"));
        Ok(S::node("function_item", children))
    }

    /// The declared exception type of the current function, or the crate-level
    /// `__UastException` when it is fallible without a declared type.
    fn current_error_type(&self) -> Result<S> {
        Ok(match self.current_declared_throws {
            Some(ty) => self.ty(ty)?,
            None => S::leaf("type_identifier", "__UastException"),
        })
    }

    pub(crate) fn statements(&mut self, body: &[Statement]) -> Result<Vec<S>> {
        self.push_scope();
        let mut out = Vec::with_capacity(body.len());
        for (i, s) in body.iter().enumerate() {
            if let Statement::Defer { body: defer_body } = s {
                out.push(self.lower_defer(defer_body, &body[i + 1..])?);
            } else {
                out.push(self.statement(s)?);
            }
        }
        self.pop_scope();
        Ok(out)
    }

    pub(crate) fn statement(&mut self, s: &Statement) -> Result<S> {
        deeper(|| self.statement_inner(s))
    }

    #[inline(never)]
    fn statement_inner(&mut self, s: &Statement) -> Result<S> {
        Ok(match s {
            Statement::Let {
                name,
                value_type,
                value,
                ..
            } => {
                let ty = match value_type {
                    Some(t) => *t,
                    None => self.type_of(value)?,
                };
                self.scopes
                    .last_mut()
                    .context("scope")?
                    .insert(name.clone(), ty);
                if self.generator_field(name) {
                    let value = self.expression(value)?;
                    let target = self.local(name)?;
                    return Ok(statement(S::node(
                        "assignment_expression",
                        vec![target.at("left"), tok("="), value.at("right")],
                    )));
                }
                let (binding_ty, value) = if self.promoted.contains(name)
                    && matches!(self.access(ty)?, Some((_, uast_semantic::Hold::Managed, _)))
                {
                    let Some((target, _, _)) = self.access(ty)? else {
                        unreachable!("checked above");
                    };
                    let value = match &value.kind {
                        K::Share { value: inner, .. } => self.expression(inner)?,
                        _ => self.expression(value)?,
                    };
                    (target, value)
                } else {
                    let value = self.expression(value)?;
                    (ty, value)
                };
                S::node(
                    "let_declaration",
                    vec![
                        tok("let"),
                        S::leaf("mutable_specifier", "mut"),
                        self.names.ident(name)?.at("pattern"),
                        tok(":"),
                        self.ty(binding_ty)?.at("type"),
                        tok("="),
                        value.at("value"),
                        tok(";"),
                    ],
                )
            }
            Statement::Assign { name, value, span } => self.set(
                &uast_semantic::Place {
                    root: name.clone(),
                    path: vec![],
                },
                value,
                *span,
            )?,
            Statement::Set { place, value, span } => self.set(place, value, *span)?,
            Statement::Push { list, value } => self.push(list, value)?,
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                let mut children = vec![
                    tok("if"),
                    self.expression(condition)?.at("condition"),
                    block(self.statements(then_body)?).at("consequence"),
                ];
                if !else_body.is_empty() {
                    children.push(
                        S::node(
                            "else_clause",
                            vec![tok("else"), block(self.statements(else_body)?)],
                        )
                        .at("alternative"),
                    );
                }
                statement(S::node("if_expression", children))
            }
            Statement::While {
                condition,
                body,
                label: name,
            } => {
                let mut children = vec![];
                if let Some(name) = name {
                    children.push(label(name));
                    children.push(tok(":"));
                }
                children.push(tok("while"));
                children.push(self.expression(condition)?.at("condition"));
                children.push(block(self.statements(body)?).at("body"));
                statement(S::node("while_expression", children))
            }
            Statement::Break { label: name } | Statement::Continue { label: name } => {
                let keyword = if matches!(s, Statement::Break { .. }) {
                    "break"
                } else {
                    "continue"
                };
                let mut children = vec![tok(keyword)];
                if let Some(name) = name {
                    children.push(label(name));
                }
                statement(S::node(&format!("{keyword}_expression"), children))
            }
            Statement::Return { value } => {
                let unit = matches!(value.kind, K::Literal(Literal::Unit));
                if self.in_try_closure {
                    let ret_val = if unit {
                        unit_expr()
                    } else {
                        self.expression(value)?
                    };
                    let some = call(S::leaf("identifier", "Some"), vec![ret_val]);
                    statement(S::node(
                        "return_expression",
                        vec![tok("return"), call(S::leaf("identifier", "Ok"), vec![some])],
                    ))
                } else if self.current_returns_result {
                    let ret_val = if unit {
                        unit_expr()
                    } else {
                        self.expression(value)?
                    };
                    statement(S::node(
                        "return_expression",
                        vec![
                            tok("return"),
                            call(S::leaf("identifier", "Ok"), vec![ret_val]),
                        ],
                    ))
                } else {
                    let mut children = vec![tok("return")];
                    if !unit {
                        children.push(self.expression(value)?);
                    }
                    statement(S::node("return_expression", children))
                }
            }
            // An owner moved out of its variable for nothing else: its
            // value ends here, by the prelude's `drop`, named by its path
            // so that a function of the program named so is not called.
            Statement::Evaluate { value } if matches!(value.kind, K::Move { .. }) => {
                statement(call(
                    scoped(&["core", "mem", "drop"]),
                    vec![self.expression(value)?],
                ))
            }
            Statement::Evaluate { value } => {
                let ty = self.type_of(value)?;
                let value = self.expression(value)?;
                if ty == ValueType::Unit {
                    statement(value)
                } else {
                    S::node(
                        "let_declaration",
                        vec![
                            tok("let"),
                            tok("_").at("pattern"),
                            tok("="),
                            value.at("value"),
                            tok(";"),
                        ],
                    )
                }
            }
            Statement::Store {
                address,
                value,
                order,
            } => {
                let ty = self.type_of(value)?;
                if let ValueType::Vector { .. } = ty {
                    if matches!(order, Some(ByteOrder::Big)) {
                        bail!("a vector stored in big-endian order has no Rust form here");
                    }
                    return Ok(statement(self.vector_store(address, value)?));
                }
                if let ValueType::Aggregate(_) = ty {
                    if matches!(order, Some(ByteOrder::Big)) {
                        bail!("a record or array stored in big-endian order has no Rust form here");
                    }
                    let target =
                        super::aggregates::cast_pointer(self.expression(address)?, self.ty(ty)?);
                    return Ok(statement(unsafe_block(method(
                        target,
                        "write_unaligned",
                        vec![self.expression(value)?],
                    ))));
                }
                let size = bytes(ty)?;
                let encoded = self.encode(value, ty, *order)?;
                let target = S::node(
                    "call_expression",
                    vec![
                        S::node(
                            "generic_function",
                            vec![
                                S::node(
                                    "field_expression",
                                    vec![
                                        operand(self.expression(address)?).at("value"),
                                        tok("."),
                                        S::leaf("field_identifier", "cast").at("field"),
                                    ],
                                )
                                .at("function"),
                                tok("::"),
                                byte_array_arguments(size),
                            ],
                        )
                        .at("function"),
                        arguments(vec![]),
                    ],
                );
                statement(unsafe_block(method(
                    target,
                    "write_unaligned",
                    vec![encoded],
                )))
            }
            Statement::Print { values } => self.print_statement(values)?,
            Statement::Assert { condition } => {
                let condition = self.expression(condition)?;
                let fail = block(vec![statement(call(
                    scoped(&["std", "process", "exit"]),
                    vec![S::leaf("integer_literal", "1i32")],
                ))]);
                statement(if_expr(
                    S::node("unary_expression", vec![tok("!"), operand(condition)]),
                    fail,
                    None,
                ))
            }
            Statement::Goto { .. } | Statement::Label { .. } => {
                bail!("goto has no Rust form in this lowering")
            }
            Statement::ForEach { .. }
            | Statement::Match { .. }
            | Statement::Defer { .. }
            | Statement::TypedTry { .. }
            | Statement::TypedRaise { .. }
            | Statement::VolatileStore { .. }
            | Statement::Fence { .. }
            | Statement::MapInsert { .. }
            | Statement::SetInsert { .. }
            | Statement::ContainerRemove { .. }
            | Statement::Select { .. } => self.extended_statement(s)?,
            Statement::Try { .. }
            | Statement::Raise { .. }
            | Statement::Remove { .. }
            | Statement::Spread { .. }
            | Statement::Unbind { .. } => {
                bail!("a dynamic statement has no Rust form in this lowering")
            }
        })
    }

    #[inline(never)]
    fn extended_statement(&mut self, s: &Statement) -> Result<S> {
        Ok(match s {
            Statement::ForEach {
                name,
                iterable,
                body,
                label: loop_label,
            } => {
                let iter_ty = self.type_of(iterable)?;
                let elem_ty = match iter_ty {
                    ValueType::String => ValueType::Char,
                    ValueType::Bytes => ValueType::Fixed {
                        bits: 8,
                        signedness: Signedness::Unsigned,
                    },
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Array { element, .. }
                            | TypeDefinition::List { element }
                            | TypeDefinition::Run { element, .. }
                            | TypeDefinition::Set { element, .. } => *element,
                            TypeDefinition::Mapping { key, .. } => *key,
                            TypeDefinition::Generator { yielded, .. } => *yielded,
                            _ => bail!("for-each over {iter_ty:?} has no Rust lowering"),
                        }
                    }
                    _ => bail!("for-each over {iter_ty:?} has no Rust lowering"),
                };
                let iter_expr = match iter_ty {
                    ValueType::String => method(self.expression(iterable)?, "chars", vec![]),
                    ValueType::Aggregate(id) | ValueType::Reference(id)
                        if matches!(self.definition(id)?, TypeDefinition::Mapping { .. }) =>
                    {
                        method(
                            method(self.expression(iterable)?, "keys", vec![]),
                            "cloned",
                            vec![],
                        )
                    }
                    _ => self.expression(iterable)?,
                };
                self.push_scope();
                self.scopes
                    .last_mut()
                    .context("scope")?
                    .insert(name.clone(), elem_ty);
                let body_stmts = self.statements(body)?;
                self.pop_scope();
                let mut children = vec![];
                if let Some(l) = loop_label {
                    children.push(label(l));
                    children.push(tok(":"));
                }
                children.extend([
                    tok("for"),
                    self.names.ident(name)?.at("pattern"),
                    tok("in"),
                    iter_expr.at("value"),
                    block(body_stmts).at("body"),
                ]);
                statement(S::node("for_expression", children))
            }
            Statement::Match { scrutinee, arms } => {
                let sty = self.type_of(scrutinee)?;
                let scrutinee_expr = self.expression(scrutinee)?;
                let mut arm_nodes = vec![tok("{")];
                for arm in arms {
                    self.push_scope();
                    let pat = self.render_pattern(&arm.pattern, sty)?;
                    let mut pat_children = vec![pat];
                    if let Some(guard) = &arm.guard {
                        pat_children.push(tok("if"));
                        pat_children.push(self.expression(guard)?);
                    }
                    let arm_body = self.statements(&arm.body)?;
                    self.pop_scope();
                    arm_nodes.push(S::node(
                        "match_arm",
                        vec![
                            S::node("match_pattern", pat_children).at("pattern"),
                            tok("=>"),
                            block(arm_body).at("value"),
                        ],
                    ));
                }
                arm_nodes.push(tok("}"));
                statement(S::node(
                    "match_expression",
                    vec![
                        tok("match"),
                        scrutinee_expr.at("value"),
                        S::node("match_block", arm_nodes).at("body"),
                    ],
                ))
            }
            Statement::Defer { .. } => {
                if self.generator_mode {
                    bail!(
                        "a defer inside a generator cannot be lowered here: its guard cannot be stored across yields on the state machine"
                    );
                }
                bail!("a defer statement is lowered only within a statement block")
            }
            Statement::TypedTry {
                body,
                handlers,
                finally_body,
            } => self.lower_typed_try(body, handlers, finally_body)?,
            Statement::TypedRaise { value } => self.raise_statement(value)?,
            Statement::VolatileStore {
                address,
                value,
                order,
            } => {
                let ty = self.type_of(value)?;
                let addr = self.expression(address)?;
                let val = self.expression(value)?;
                self.lower_volatile_store(addr, val, ty, *order)?
            }
            Statement::Fence { ordering } => {
                let ord = ordering_node(*ordering);
                statement(call(scoped(&["std", "sync", "atomic", "fence"]), vec![ord]))
            }
            Statement::MapInsert { map, key, value } => statement(method(
                self.container_receiver(map)?,
                "insert",
                vec![self.expression(key)?, self.expression(value)?],
            )),
            Statement::SetInsert { set, value } => statement(method(
                self.container_receiver(set)?,
                "insert",
                vec![self.expression(value)?],
            )),
            Statement::ContainerRemove { container, key } => statement(method(
                self.container_receiver(container)?,
                "remove",
                vec![S::node(
                    "reference_expression",
                    vec![tok("&"), self.expression(key)?.at("value")],
                )],
            )),
            Statement::Select { arms, default_body } => {
                self.lower_select(arms, default_body.as_deref())?
            }
            _ => unreachable!("dispatched from statement"),
        })
    }

    /// The place a mutating container statement operates on. A local `Name`
    /// is the variable itself, not the cloned read a value expression
    /// produces, so the mutation persists.
    fn container_receiver(&self, container: &Expression) -> Result<S> {
        match &container.kind {
            K::Name(name) if self.global(name).is_none() => self.local(name),
            _ => self.expression(container),
        }
    }

    /// The bytes of `value` in `order`, as `[u8; N]`.
    fn encode(&self, value: &Expression, ty: ValueType, order: Option<ByteOrder>) -> Result<S> {
        let value = self.expression(value)?;
        let value = if ty == ValueType::Pointer {
            cast(value, S::leaf("primitive_type", "usize"))
        } else {
            value
        };
        Ok(method(value, order_method(order, "to"), vec![]))
    }

    /// `x`, a value of type `ty` computed in its Rust holder, brought back to
    /// `ty`'s own width: a narrow unsigned integer keeps its low bits, a narrow
    /// signed one is sign-extended from its top bit. Values of a primitive's
    /// width are returned as they are.
    pub(crate) fn wrap(&self, x: S, ty: ValueType) -> Result<S> {
        let ValueType::Fixed { bits, signedness } = ty else {
            return Ok(x);
        };
        let width = holder(bits)?;
        if width == bits {
            return Ok(x);
        }
        Ok(paren(if signedness == Signedness::Signed {
            let shift = integer(&(width - bits).to_string(), "u32");
            binary_node(binary_node(x, "<<", shift.clone()), ">>", shift)
        } else {
            let mask = (1u128 << bits) - 1;
            binary_node(
                x,
                "&",
                integer(&format!("{mask:#x}"), &primitive(bits, signedness)?),
            )
        }))
    }

    /// Binds each capture that lives in a generator state field to a local
    /// of the capture's name before a closure is built, so the `move`
    /// closure captures that local instead of a bare name that does not
    /// exist in `next(&mut self)`. A copy-valued capture is copied out; a
    /// plain function-pointer state field is unwrapped in place because it
    /// is `Copy`; a boxed callable state field is taken; a shared reference
    /// handle is cloned as a read of it is. A capture that cannot be moved
    /// out safely is declined rather than emitted uncompilable.
    fn scope_generator_captures(&self, captures: &[uast_semantic::Capture], value: S) -> Result<S> {
        if !self.generator_mode {
            return Ok(value);
        }
        let mut bound = HashSet::new();
        let mut prelude = Vec::new();
        for cap in captures {
            if !bound.insert(cap.name.as_str()) {
                continue;
            }
            let Some(field) = self.generator_field_ident(&cap.name).map(str::to_string) else {
                continue;
            };
            let ty = self
                .scopes
                .iter()
                .rev()
                .find_map(|scope| scope.get(&cap.name).copied())
                .with_context(|| format!("captured variable `{}` is not in scope", cap.name))?;
            let place = self.local(&cap.name)?;
            let extracted = if self.generator_optional_fields.contains(&field) {
                match self.callable_capture(ty)? {
                    Some(uast_semantic::CaptureKind::None) => method(place, "unwrap", vec![]),
                    Some(_) => method(method(place, "take", vec![]), "unwrap", vec![]),
                    None => bail!(
                        "generator field `{field}` is wrapped in `Option` without a callable type"
                    ),
                }
            } else if is_copy_type(ty) {
                place
            } else if matches!(ty, ValueType::Reference(_)) && self.access(ty)?.is_none() {
                method(place, "clone", vec![])
            } else {
                bail!(
                    "closure capturing `{}` inside a generator cannot move it out of state field `{field}`",
                    cap.name
                );
            };
            prelude.push(let_decl_typed(
                &self.names.identifier(&cap.name)?,
                Some(self.ty(ty)?),
                extracted,
            ));
        }
        if prelude.is_empty() {
            return Ok(value);
        }
        let mut children = vec![tok("{")];
        children.extend(prelude);
        children.push(value);
        children.push(tok("}"));
        Ok(S::node("block", children))
    }

    pub(crate) fn expression(&self, e: &Expression) -> Result<S> {
        deeper(|| self.expression_inner(e))
    }

    #[inline(never)]
    fn expression_inner(&self, e: &Expression) -> Result<S> {
        Ok(match &e.kind {
            K::Literal(l) => self.literal(l)?,
            // The system's constant, as the type the program reads it as.
            K::Name(n) if self.declared_constant(n).is_some() => {
                let ty = self.type_of(e)?;
                if !matches!(ty, ValueType::Fixed { .. } | ValueType::Pointer) {
                    bail!("the system's constant `{n}` is read as a {ty:?}, which it cannot be");
                }
                paren(cast(
                    scoped(&["sys", &self.names.identifier(n)?]),
                    self.ty(ty)?,
                ))
            }
            K::Name(n) => match self.global(n) {
                Some((rust, _)) => self.global_read(n, rust.clone())?,
                // A promoted managed local holds the owned value.
                None if self.promoted.contains(n) => self.local(n)?,
                // A generator field wrapped in `Option` holds a callable that
                // is zeroed as `None`. A plain function pointer is `Copy`, so
                // reading unwraps it. A boxed callable is not `Clone`: a
                // direct invocation is lowered from `CallValue` through a
                // reference, and any other read has no non-cloning Rust form.
                None if self.generator_field_optional(n) => {
                    match self.callable_capture(self.type_of(e)?)? {
                        Some(uast_semantic::CaptureKind::None) => {
                            method(self.local(n)?, "unwrap", vec![])
                        }
                        Some(_) => bail!(
                            "reading boxed callable generator field `{n}` outside a direct call has no non-cloning Rust lowering"
                        ),
                        None => bail!(
                            "generator field `{n}` is wrapped in `Option` without a callable type"
                        ),
                    }
                }
                // Copying a reference copies the `Rc`, not what it reaches.
                None if matches!(self.type_of(e)?, ValueType::Reference(_))
                    && self.access(self.type_of(e)?)?.is_none() =>
                {
                    method(self.local(n)?, "clone", vec![])
                }
                None if self.clones_on_read(e)? => method(self.local(n)?, "clone", vec![]),
                None if self.generator_field(n) && !is_copy_type(self.type_of(e)?) => {
                    method(self.local(n)?, "clone", vec![])
                }
                None => self.local(n)?,
            },
            K::New { .. } | K::Sequence { .. } => self.allocation(e)?,
            K::Length { value, value_type } => self.length(value, *value_type)?,
            K::Field { .. }
            | K::Index { .. }
            | K::Record { .. }
            | K::Array { .. }
            | K::Zero(_)
            | K::Target { .. }
            | K::Own { .. }
            | K::Repeat { .. }
            | K::Resize { .. }
            | K::Text { .. }
            | K::Measure { .. }
            | K::Count { .. }
            | K::Duplicate { .. }
            | K::Move { .. }
            | K::Borrow { .. }
            | K::Address(_) => self.compound(e)?,
            K::Map { .. }
            | K::Tuple { .. }
            | K::Function { .. }
            | K::Invoke { .. }
            | K::Slice { .. }
            | K::Import { .. }
            | K::Namespace { .. }
            | K::Class { .. }
            | K::Bound { .. }
            | K::Assign { .. } => {
                bail!("a dynamic expression has no Rust form in this lowering")
            }
            K::FunctionAddress { name } => {
                cast(self.addressed(name)?, rust_type(ValueType::Pointer)?)
            }
            K::CallAddress {
                address,
                arguments: args,
                return_type,
            } => self.call_address(address, args, *return_type)?,
            K::Call {
                function,
                arguments: args,
            } if let Some((interface, method)) = self.interface_method(function) => {
                self.dispatch(interface, method, args)?
            }
            K::Call {
                function,
                arguments: args,
            } => {
                let lowered = |args: &[Expression]| {
                    args.iter()
                        .map(|a| self.argument(a))
                        .collect::<Result<Vec<_>>>()
                };
                let on = match args.split_first() {
                    Some((receiver, rest)) => {
                        self.method_call(function, receiver, lowered(rest)?)?
                    }
                    None => None,
                };
                let (lets, c) = match on {
                    Some(c) => (vec![], c),
                    None => {
                        let callee = self.callee(function)?;
                        match self.lent_last(function, &callee, args)? {
                            Some((lets, args)) => (lets, call(callee, args)),
                            None => (vec![], call(callee, lowered(args)?)),
                        }
                    }
                };
                let c = if self.unsafe_functions.contains(function)
                    || self
                        .externals
                        .is_some_and(|externals| externals.functions.contains_key(function))
                {
                    unsafe_block(c)
                } else {
                    c
                };
                let c =
                    if let Some(declared) = self.result_functions.get(function.as_str()).cloned() {
                        let callee_crate = self
                            .externals
                            .and_then(|externals| externals.functions.get(function))
                            .cloned();
                        self.propagate_result(c, declared, callee_crate.as_deref())?
                    } else {
                        c
                    };
                if lets.is_empty() {
                    c
                } else {
                    block(lets.into_iter().chain([c]).collect())
                }
            }
            K::Unary { op, operand: x } if matches!(self.type_of(x)?, ValueType::Vector { .. }) => {
                self.vector_unary(*op, x)?
            }
            K::Binary { op, left, right }
                if matches!(self.type_of(left)?, ValueType::Vector { .. }) =>
            {
                self.vector_binary(*op, left, right)?
            }
            K::Unary { op, operand: x } => {
                let ty = self.type_of(x)?;
                let x = self.expression(x)?;
                let result = match (op, ty) {
                    (UnaryOp::Negate, ValueType::Fixed { .. }) => method(x, "wrapping_neg", vec![]),
                    (UnaryOp::Negate, _) => S::node("unary_expression", vec![tok("-"), operand(x)]),
                    (UnaryOp::Not | UnaryOp::BitNot, _) => {
                        S::node("unary_expression", vec![tok("!"), operand(x)])
                    }
                };
                match op {
                    UnaryOp::Negate | UnaryOp::BitNot => self.wrap(result, ty)?,
                    UnaryOp::Not => result,
                }
            }
            // Whether a reference reaches nothing.
            K::Binary {
                op: op @ (BinaryOp::Equal | BinaryOp::NotEqual),
                left,
                right,
            } if matches!(self.access(self.type_of(left)?)?, Some((_, _, true))) => {
                let reference = match (&left.kind, &right.kind) {
                    (_, K::Zero(_)) => left,
                    (K::Zero(_), _) => right,
                    _ => bail!("a reference is compared only with the zero of its type"),
                };
                let test = if *op == BinaryOp::Equal {
                    "is_none"
                } else {
                    "is_some"
                };
                method(self.expression(reference)?, test, vec![])
            }
            K::Binary { op, left, right } => {
                let lt = self.type_of(left)?;
                let rt = self.type_of(right)?;
                let l = self.expression(left)?;
                let r = self.expression(right)?;
                if *op == BinaryOp::Add && lt == ValueType::String && rt == ValueType::String {
                    return Ok(binary_node(l, "+", method(r, "as_str", vec![])));
                }
                if lt == ValueType::Integer
                    && matches!(*op, BinaryOp::FloorDivide | BinaryOp::Modulo)
                {
                    return Ok(self.integer_floor(*op, l, r));
                }
                let fixed = matches!(lt, ValueType::Fixed { .. });
                let result = match op {
                    BinaryOp::Add | BinaryOp::Subtract
                        if lt == ValueType::Pointer || rt == ValueType::Pointer =>
                    {
                        let (pointer, offset) = if lt == ValueType::Pointer {
                            (l, r)
                        } else {
                            (r, l)
                        };
                        let offset = cast(offset, S::leaf("primitive_type", "isize"));
                        let offset = if *op == BinaryOp::Subtract {
                            method(offset, "wrapping_neg", vec![])
                        } else {
                            offset
                        };
                        method(pointer, "wrapping_offset", vec![offset])
                    }
                    BinaryOp::Add if fixed => method(l, "wrapping_add", vec![r]),
                    BinaryOp::Subtract if fixed => method(l, "wrapping_sub", vec![r]),
                    BinaryOp::Multiply if fixed => method(l, "wrapping_mul", vec![r]),
                    BinaryOp::FloorDivide | BinaryOp::Modulo => {
                        bail!("floor division has no Rust form in this lowering")
                    }
                    BinaryOp::Power
                    | BinaryOp::In
                    | BinaryOp::NotIn
                    | BinaryOp::Is
                    | BinaryOp::IsNot => {
                        bail!("the dynamic operator {op:?} has no Rust form in this lowering")
                    }
                    _ => {
                        let spelling = match op {
                            BinaryOp::Add => "+",
                            BinaryOp::Subtract => "-",
                            BinaryOp::Multiply => "*",
                            BinaryOp::Divide => "/",
                            BinaryOp::Remainder => "%",
                            BinaryOp::BitAnd => "&",
                            BinaryOp::BitOr => "|",
                            BinaryOp::BitXor => "^",
                            BinaryOp::ShiftLeft => "<<",
                            BinaryOp::ShiftRight => ">>",
                            BinaryOp::Equal => "==",
                            BinaryOp::NotEqual => "!=",
                            BinaryOp::Less => "<",
                            BinaryOp::LessEqual => "<=",
                            BinaryOp::Greater => ">",
                            BinaryOp::GreaterEqual => ">=",
                            BinaryOp::And => "&&",
                            BinaryOp::Or => "||",
                            BinaryOp::FloorDivide
                            | BinaryOp::Modulo
                            | BinaryOp::Power
                            | BinaryOp::In
                            | BinaryOp::NotIn
                            | BinaryOp::Is
                            | BinaryOp::IsNot => unreachable!(),
                        };
                        binary_node(l, spelling, r)
                    }
                };
                // What can carry a narrow integer past its width.
                match op {
                    BinaryOp::Add
                    | BinaryOp::Subtract
                    | BinaryOp::Multiply
                    | BinaryOp::Divide
                    | BinaryOp::ShiftLeft
                        if fixed && lt != ValueType::Pointer && rt != ValueType::Pointer =>
                    {
                        self.wrap(result, lt)?
                    }
                    _ => result,
                }
            }
            K::Convert { to, value } => {
                let from = self.type_of(value)?;
                let x = self.expression(value)?;
                if (from == ValueType::Integer || *to == ValueType::Integer)
                    && !matches!(from, ValueType::Vector { .. })
                    && !matches!(*to, ValueType::Vector { .. })
                {
                    return self.integer_convert(x, from, *to);
                }
                match (from, *to) {
                    (a, b) if a == b => x,
                    // A reference that is never null, as one that may be.
                    (ValueType::Reference(_), ValueType::Reference(_))
                        if matches!(self.access(from)?, Some((_, _, false)))
                            && matches!(self.access(*to)?, Some((_, _, true))) =>
                    {
                        call(S::leaf("identifier", "Some"), vec![x])
                    }
                    (ValueType::Vector { .. }, _) | (_, ValueType::Vector { .. }) => {
                        self.vector_convert(x, from, *to)?
                    }
                    (ValueType::Fixed { bits, signedness }, ValueType::Boolean) => {
                        let zero = integer("0", &primitive(bits, signedness)?);
                        paren(binary_node(x, "!=", zero))
                    }
                    (ValueType::Boolean | ValueType::Fixed { .. }, ValueType::Fixed { .. }) => {
                        self.wrap(cast(x, rust_type(*to)?), *to)?
                    }
                    (ValueType::Pointer, ValueType::Fixed { .. }) => self.wrap(
                        cast(cast(x, S::leaf("primitive_type", "usize")), rust_type(*to)?),
                        *to,
                    )?,
                    (ValueType::Fixed { .. }, ValueType::Pointer) => {
                        cast(cast(x, S::leaf("primitive_type", "usize")), rust_type(*to)?)
                    }
                    // `as` rounds an integer to the nearest float and
                    // truncates a float, saturating where C leaves it
                    // undefined.
                    (ValueType::Fixed { .. }, ValueType::Float | ValueType::Float32) => {
                        cast(x, rust_type(*to)?)
                    }
                    (ValueType::Boolean, ValueType::Float | ValueType::Float32) => {
                        cast(cast(x, S::leaf("primitive_type", "u8")), rust_type(*to)?)
                    }
                    (ValueType::Float | ValueType::Float32, ValueType::Fixed { .. }) => {
                        cast(x, rust_type(*to)?)
                    }
                    // `as` rounds an f64 to the nearest f32; an f32 widens
                    // exactly.
                    (ValueType::Float, ValueType::Float32)
                    | (ValueType::Float32, ValueType::Float) => cast(x, rust_type(*to)?),
                    (a, b) => bail!("no Rust conversion from {a:?} to {b:?} in this lowering"),
                }
            }
            K::Load {
                value_type,
                address,
                order,
            } => {
                if let ValueType::Vector { .. } = value_type {
                    if matches!(order, Some(ByteOrder::Big)) {
                        bail!("a vector loaded in big-endian order has no Rust form here");
                    }
                    return self.vector_load(address, *value_type);
                }
                if let ValueType::Aggregate(_) = value_type {
                    if matches!(order, Some(ByteOrder::Big)) {
                        bail!("a record or array loaded in big-endian order has no Rust form here");
                    }
                    let source = super::aggregates::cast_pointer(
                        self.expression(address)?,
                        self.ty(*value_type)?,
                    );
                    return Ok(unsafe_block(method(source, "read_unaligned", vec![])));
                }
                let size = bytes(*value_type)?;
                let read = unsafe_block(method(
                    S::node(
                        "call_expression",
                        vec![
                            S::node(
                                "generic_function",
                                vec![
                                    S::node(
                                        "field_expression",
                                        vec![
                                            operand(self.expression(address)?).at("value"),
                                            tok("."),
                                            S::leaf("field_identifier", "cast").at("field"),
                                        ],
                                    )
                                    .at("function"),
                                    tok("::"),
                                    byte_array_arguments(size),
                                ],
                            )
                            .at("function"),
                            arguments(vec![]),
                        ],
                    ),
                    "read_unaligned",
                    vec![],
                ));
                let (holder, after_pointer) = match value_type {
                    ValueType::Pointer => ("usize", true),
                    ValueType::Fixed { bits, signedness } => (
                        match (bits, signedness) {
                            (8, Signedness::Signed) => "i8",
                            (8, _) => "u8",
                            (16, Signedness::Signed) => "i16",
                            (16, _) => "u16",
                            (32, Signedness::Signed) => "i32",
                            (32, _) => "u32",
                            (64, Signedness::Signed) => "i64",
                            (64, _) => "u64",
                            (128, Signedness::Signed) => "i128",
                            _ => "u128",
                        },
                        false,
                    ),
                    ValueType::Float => ("f64", false),
                    ValueType::Float32 => ("f32", false),
                    other => bail!("cannot load a {other:?}"),
                };
                let decoded = call(scoped(&[holder, order_method(*order, "from")]), vec![read]);
                if after_pointer {
                    cast(decoded, rust_type(ValueType::Pointer)?)
                } else {
                    decoded
                }
            }
            K::Conditional { .. }
            | K::CheckedBinary { .. }
            | K::CheckedUnary { .. }
            | K::Variant { .. }
            | K::Some { .. }
            | K::None { .. }
            | K::Closure { .. }
            | K::CallValue { .. }
            | K::Share { .. }
            | K::CloneRef { .. }
            | K::Downgrade { .. }
            | K::Upgrade { .. }
            | K::CellNew { .. }
            | K::CellGet { .. }
            | K::CellSet { .. }
            | K::VolatileLoad { .. }
            | K::Await { .. }
            | K::Join { .. }
            | K::TypedTuple { .. }
            | K::TypedMap { .. }
            | K::SetLiteral { .. }
            | K::MapGet { .. }
            | K::MapContains { .. }
            | K::ContainerLen { .. }
            | K::IsInstance { .. }
            | K::Downcast { .. }
            | K::Yield { .. }
            | K::Atomic { .. }
            | K::Spawn { .. }
            | K::ChannelNew { .. }
            | K::Send { .. }
            | K::Receive { .. } => self.extended_expression(e)?,
        })
    }

    #[inline(never)]
    fn literal(&self, l: &Literal) -> Result<S> {
        Ok(match l {
            Literal::Integer(value) => self.integer_literal(value),
            Literal::Fixed {
                value,
                bits,
                signedness,
            } => {
                let suffix = primitive(*bits, *signedness)?;
                match value.strip_prefix('-') {
                    Some(magnitude) => S::node(
                        "unary_expression",
                        vec![tok("-"), integer(magnitude, &suffix)],
                    ),
                    None => integer(value, &suffix),
                }
            }
            Literal::Boolean(b) => {
                let word = if *b { "true" } else { "false" };
                S::node("boolean_literal", vec![tok(word)])
            }
            Literal::Unit => S::node("unit_expression", vec![tok("("), tok(")")]),
            // A binary64 constant: the checker holds it finite, and
            // Rust reads the shortest spelling that round-trips as the
            // same binary64, so the value is the source's exactly.
            Literal::Float(spelling) => {
                let value: f64 = spelling.parse().unwrap_or(f64::NAN);
                if !value.is_finite() {
                    bail!("the float literal `{spelling}` is not finite");
                }
                let magnitude = S::leaf("float_literal", format!("{:?}f64", value.abs()));
                if value.is_sign_negative() {
                    S::node("unary_expression", vec![tok("-"), magnitude])
                } else {
                    magnitude
                }
            }
            Literal::Char(c) => S::leaf("char_literal", format!("{c:?}")),
            Literal::String(s) => call(
                scoped(&["String", "from"]),
                vec![S::node(
                    "string_literal",
                    vec![
                        tok("\""),
                        S::leaf("string_content", s.escape_default().to_string()),
                        tok("\""),
                    ],
                )],
            ),
            other => bail!("literal {other:?} has no Rust form in this lowering"),
        })
    }

    #[inline(never)]
    fn clones_on_read(&self, e: &Expression) -> Result<bool> {
        Ok(match self.type_of(e)? {
            ValueType::Integer | ValueType::String | ValueType::Bytes => true,
            ValueType::Aggregate(id) => matches!(
                self.definition(id)?,
                TypeDefinition::Mapping { .. }
                    | TypeDefinition::Set { .. }
                    | TypeDefinition::Tuple { .. }
            ),
            _ => false,
        })
    }

    #[inline(never)]
    fn integer_floor(&self, op: BinaryOp, l: S, r: S) -> S {
        let (flag, helper) = if op == BinaryOp::FloorDivide {
            (&self.uses_floor_div, self.floor_div_helper.clone())
        } else {
            (&self.uses_floor_mod, self.floor_mod_helper.clone())
        };
        flag.set(true);
        call(S::leaf("identifier", helper), vec![l, r])
    }

    #[inline(never)]
    fn integer_literal(&self, value: &str) -> S {
        self.uses_integer.set(true);
        let (negative, digits) = match value.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, value),
        };
        let magnitude = if let Ok(small) = digits.parse::<i64>() {
            call(
                scoped(&["num_bigint", "BigInt", "from"]),
                vec![integer(&small.to_string(), "i64")],
            )
        } else if let Ok(small) = digits.parse::<u64>() {
            call(
                scoped(&["num_bigint", "BigInt", "from"]),
                vec![integer(&small.to_string(), "u64")],
            )
        } else {
            let open = S {
                text: Some("b\"".into()),
                ..tok("\"")
            };
            let bytes = S::node(
                "string_literal",
                vec![open, S::leaf("string_content", digits), tok("\"")],
            );
            let parsed = call(
                scoped(&["num_bigint", "BigInt", "parse_bytes"]),
                vec![bytes, S::leaf("integer_literal", "10u32")],
            );
            method(
                parsed,
                "expect",
                vec![super::string_literal("valid integer literal")],
            )
        };
        if negative {
            S::node("unary_expression", vec![tok("-"), magnitude])
        } else {
            magnitude
        }
    }

    #[inline(never)]
    fn integer_convert(&self, x: S, from: ValueType, to: ValueType) -> Result<S> {
        Ok(match (from, to) {
            (a, b) if a == b => x,
            (ValueType::Integer, ValueType::Boolean) => {
                self.uses_integer.set(true);
                let zero = call(
                    scoped(&["num_bigint", "BigInt", "from"]),
                    vec![S::leaf("integer_literal", "0i32")],
                );
                binary_node(x, "!=", zero)
            }
            (ValueType::Boolean, ValueType::Integer) => {
                self.uses_integer.set(true);
                let value = if_expr(
                    x,
                    block(vec![S::leaf("integer_literal", "1i64")]),
                    Some(block(vec![S::leaf("integer_literal", "0i64")])),
                );
                call(scoped(&["num_bigint", "BigInt", "from"]), vec![value])
            }
            (ValueType::Fixed { .. }, ValueType::Integer) => {
                self.uses_integer.set(true);
                call(scoped(&["num_bigint", "BigInt", "from"]), vec![x])
            }
            (ValueType::Integer, ValueType::Fixed { bits, signedness }) => {
                let primitive = primitive(bits, signedness)?;
                let converted = call(scoped(&[primitive.as_str(), "try_from"]), vec![x]);
                method(
                    converted,
                    "expect",
                    vec![super::string_literal("integer does not fit")],
                )
            }
            (ValueType::Integer, ValueType::Float | ValueType::Float32) => {
                bail!("converting an unbounded integer to {to:?} has no Rust form in this lowering")
            }
            (ValueType::Float | ValueType::Float32, ValueType::Integer) => {
                self.uses_integer.set(true);
                let truncated = cast(x, S::leaf("primitive_type", "i128"));
                call(scoped(&["num_bigint", "BigInt", "from"]), vec![truncated])
            }
            (a, b) => bail!("no Rust conversion from {a:?} to {b:?} in this lowering"),
        })
    }

    #[inline(never)]
    fn extended_expression(&self, e: &Expression) -> Result<S> {
        Ok(match &e.kind {
            K::Conditional {
                condition,
                then_value,
                else_value,
            } => S::node(
                "if_expression",
                vec![
                    tok("if"),
                    self.expression(condition)?.at("condition"),
                    block(vec![self.expression(then_value)?]).at("consequence"),
                    S::node(
                        "else_clause",
                        vec![tok("else"), block(vec![self.expression(else_value)?])],
                    )
                    .at("alternative"),
                ],
            ),
            K::CheckedBinary {
                op,
                left,
                right,
                mode,
                ..
            } => {
                let l = self.expression(left)?;
                let r = self.expression(right)?;
                let op_name = match op {
                    BinaryOp::Add => "add",
                    BinaryOp::Subtract => "sub",
                    BinaryOp::Multiply => "mul",
                    BinaryOp::Divide => "div",
                    BinaryOp::Remainder => "rem",
                    BinaryOp::ShiftLeft => "shl",
                    BinaryOp::ShiftRight => "shr",
                    _ => bail!("unsupported checked binary op {op:?}"),
                };
                match mode {
                    uast_semantic::ArithmeticMode::Wrapping
                    | uast_semantic::ArithmeticMode::UndefinedOnOverflow => {
                        method(l, &format!("wrapping_{op_name}"), vec![r])
                    }
                    uast_semantic::ArithmeticMode::Checked => {
                        method(l, &format!("checked_{op_name}"), vec![r])
                    }
                    uast_semantic::ArithmeticMode::Saturating => {
                        method(l, &format!("saturating_{op_name}"), vec![r])
                    }
                    uast_semantic::ArithmeticMode::Trapping => method(
                        method(l, &format!("checked_{op_name}"), vec![r]),
                        "expect",
                        vec![S::node(
                            "string_literal",
                            vec![
                                tok("\""),
                                S::leaf("string_content", "arithmetic overflow"),
                                tok("\""),
                            ],
                        )],
                    ),
                }
            }
            K::CheckedUnary {
                op,
                operand: x,
                mode,
                ..
            } => {
                let x = self.expression(x)?;
                if *op != UnaryOp::Negate {
                    bail!("unsupported checked unary op {op:?}");
                }
                match mode {
                    uast_semantic::ArithmeticMode::Wrapping
                    | uast_semantic::ArithmeticMode::UndefinedOnOverflow => {
                        method(x, "wrapping_neg", vec![])
                    }
                    uast_semantic::ArithmeticMode::Checked => method(x, "checked_neg", vec![]),
                    uast_semantic::ArithmeticMode::Saturating => {
                        method(x, "saturating_neg", vec![])
                    }
                    uast_semantic::ArithmeticMode::Trapping => method(
                        method(x, "checked_neg", vec![]),
                        "expect",
                        vec![S::node(
                            "string_literal",
                            vec![
                                tok("\""),
                                S::leaf("string_content", "arithmetic overflow"),
                                tok("\""),
                            ],
                        )],
                    ),
                }
            }
            K::Variant {
                value_type,
                variant,
                fields,
            } => {
                let ValueType::Aggregate(id) = *value_type else {
                    bail!("variant requires an Enum aggregate type");
                };
                let enum_name = self.names.types[id.0 as usize]
                    .clone()
                    .context("enum name")?;
                let vname = self.names.identifier(variant)?;
                if fields.is_empty() {
                    self.type_member_path(id, &enum_name, &vname)
                } else {
                    let path = self.type_member_type_path(id, &enum_name, &vname);
                    let mut body = vec![tok("{")];
                    for (i, (fname, fexpr)) in fields.iter().enumerate() {
                        if i > 0 {
                            body.push(tok(","));
                        }
                        body.push(S::node(
                            "field_initializer",
                            vec![
                                S::leaf("field_identifier", self.names.identifier(fname)?)
                                    .at("field"),
                                tok(":"),
                                self.expression(fexpr)?.at("value"),
                            ],
                        ));
                    }
                    body.push(tok("}"));
                    S::node(
                        "struct_expression",
                        vec![
                            path.at("name"),
                            S::node("field_initializer_list", body).at("body"),
                        ],
                    )
                }
            }
            K::Some { value, .. } => {
                call(S::leaf("identifier", "Some"), vec![self.expression(value)?])
            }
            K::None { .. } => S::leaf("identifier", "None"),
            K::Closure {
                function,
                value_type,
                captures,
            } => {
                let f = *self
                    .signatures
                    .get(function.as_str())
                    .with_context(|| format!("unknown closure function `{function}`"))?;
                let target = self.callee(function)?;
                let unsafe_target = self.unsafe_functions.contains(function.as_str());
                let call_target = |target: &S, args: Vec<S>| {
                    let call = call(target.clone(), args);
                    if unsafe_target {
                        unsafe_block(call)
                    } else {
                        call
                    }
                };
                let (is_plain, fn_param_count) = match *value_type {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Function {
                                parameters,
                                capture,
                                ..
                            } => (
                                *capture == uast_semantic::CaptureKind::None,
                                parameters.len(),
                            ),
                            _ => (false, f.parameters.len()),
                        }
                    }
                    _ => (false, f.parameters.len()),
                };
                let value = if captures.is_empty() && is_plain {
                    target
                } else if captures.is_empty() {
                    let mut params = vec![tok("|")];
                    let mut args = vec![];
                    for (i, p) in f.parameters.iter().enumerate() {
                        if i > 0 {
                            params.push(tok(","));
                        }
                        let pid = self.names.ident(&p.name)?;
                        params.push(pid.clone());
                        args.push(pid);
                    }
                    params.push(tok("|"));
                    let closure = S::node(
                        "closure_expression",
                        vec![
                            tok("move"),
                            S::node("closure_parameters", params).at("parameters"),
                            call_target(&target, args).at("body"),
                        ],
                    );
                    call(scoped(&["Box", "new"]), vec![closure])
                } else if f.parameters.len() == fn_param_count + captures.len() {
                    // Lambda-lifted target function: pass captured values as leading arguments.
                    let mut args = Vec::with_capacity(f.parameters.len());
                    for cap in captures {
                        let cid = self.names.ident(&cap.name)?;
                        match cap.mode {
                            uast_semantic::CaptureMode::ByValue
                            | uast_semantic::CaptureMode::ByShared => args.push(cid),
                            uast_semantic::CaptureMode::ByBorrow => {
                                bail!(
                                    "closure borrowing `{}` cannot satisfy `'static` boxed closure",
                                    cap.name
                                );
                            }
                            uast_semantic::CaptureMode::ByMutBorrow => {
                                bail!(
                                    "closure mutably borrowing `{}` cannot satisfy `'static` boxed closure",
                                    cap.name
                                );
                            }
                        }
                    }
                    let mut params = vec![tok("|")];
                    for (i, p) in f.parameters[captures.len()..].iter().enumerate() {
                        if i > 0 {
                            params.push(tok(","));
                        }
                        let pid = self.names.ident(&p.name)?;
                        params.push(pid.clone());
                        args.push(pid);
                    }
                    params.push(tok("|"));
                    let closure = S::node(
                        "closure_expression",
                        vec![
                            tok("move"),
                            S::node("closure_parameters", params).at("parameters"),
                            call_target(&target, args).at("body"),
                        ],
                    );
                    call(scoped(&["Box", "new"]), vec![closure])
                } else if f.parameters.len() == fn_param_count {
                    // Lexically-captured target function: inline `f.body` inside the closure
                    // with ONLY the listed captures + `f.parameters` in scope so captured
                    // locals shadow globals and are genuinely captured by the Rust closure.
                    let mut capture_scope = HashMap::new();
                    for cap in captures {
                        if matches!(
                            cap.mode,
                            uast_semantic::CaptureMode::ByBorrow
                                | uast_semantic::CaptureMode::ByMutBorrow
                        ) {
                            bail!(
                                "closure borrowing `{}` cannot satisfy `'static` boxed closure",
                                cap.name
                            );
                        }
                        let ty = self
                            .scopes
                            .iter()
                            .rev()
                            .find_map(|s| s.get(&cap.name).copied())
                            .with_context(|| {
                                format!("captured variable `{}` is not in scope", cap.name)
                            })?;
                        capture_scope.insert(cap.name.clone(), ty);
                    }
                    let mut param_scope = HashMap::new();
                    let mut params = vec![tok("|")];
                    for (i, p) in f.parameters.iter().enumerate() {
                        if i > 0 {
                            params.push(tok(","));
                        }
                        param_scope.insert(p.name.clone(), p.value_type);
                        params.push(S::node(
                            "parameter",
                            vec![
                                S::leaf("mutable_specifier", "mut"),
                                self.names.ident(&p.name)?.at("pattern"),
                                tok(":"),
                                self.ty(p.value_type)?.at("type"),
                            ],
                        ));
                    }
                    params.push(tok("|"));
                    let mut child = Lowerer {
                        program: self.program,
                        names: self.names.clone(),
                        signatures: self.signatures.clone(),
                        declared: self.declared.clone(),
                        unsafe_functions: self.unsafe_functions.clone(),
                        scopes: vec![capture_scope, param_scope],
                        simd: self.simd,
                        uses_simd: std::cell::Cell::new(self.uses_simd.get()),
                        needs_simd_level: std::cell::Cell::new(self.needs_simd_level.get()),
                        uses_text_element: std::cell::Cell::new(self.uses_text_element.get()),
                        uses_defer: std::cell::Cell::new(self.uses_defer.get()),
                        defer_counter: std::cell::Cell::new(self.defer_counter.get()),
                        try_counter: std::cell::Cell::new(self.try_counter.get()),
                        current_return_type: f.return_type,
                        in_try_closure: false,
                        current_returns_result: false,
                        current_declared_throws: None,
                        result_functions: self.result_functions.clone(),
                        exception_types: std::cell::RefCell::new(
                            self.exception_types.borrow().clone(),
                        ),
                        foreign_exceptions: std::cell::RefCell::new(
                            self.foreign_exceptions.borrow().clone(),
                        ),
                        module_paths: self.module_paths.clone(),
                        thread_managed: self.thread_managed.clone(),
                        promoted: self.promoted.clone(),
                        generator_mode: false,
                        uses_runtime_type: self.uses_runtime_type,
                        uses_integer: std::cell::Cell::new(self.uses_integer.get()),
                        uses_floor_div: std::cell::Cell::new(self.uses_floor_div.get()),
                        uses_floor_mod: std::cell::Cell::new(self.uses_floor_mod.get()),
                        floor_div_helper: self.floor_div_helper.clone(),
                        floor_mod_helper: self.floor_mod_helper.clone(),
                        uses_python_float: std::cell::Cell::new(self.uses_python_float.get()),
                        python_float_module: self.python_float_module.clone(),
                        tls_globals: self.tls_globals.clone(),
                        runtime_globals: self.runtime_globals.clone(),
                        mutable_runtime_globals: self.mutable_runtime_globals.clone(),
                        startup_function: self.startup_function.clone(),
                        generator_bindings: vec![],
                        generator_fields: vec![],
                        generator_fields_used: HashSet::new(),
                        generator_optional_fields: HashSet::new(),
                        generator_defer_fields: vec![],
                        addressed: self.addressed.clone(),
                        positions: self.positions,
                        externals: self.externals,
                        members: self.members.clone(),
                        receivers: self.receivers.clone(),
                        by_path: self.by_path.clone(),
                        receiver: None,
                        methods: self.methods.clone(),
                        implemented: self.implemented.clone(),
                        lent: self.storage_lent(&f.body)?,
                        owners: self.owners.clone(),
                        with_members: self.with_members.clone(),
                    };
                    let body_stmts = child.statements(&f.body)?;
                    self.uses_simd.set(child.uses_simd.get());
                    self.needs_simd_level.set(child.needs_simd_level.get());
                    self.uses_text_element.set(child.uses_text_element.get());
                    self.uses_defer.set(child.uses_defer.get());
                    self.defer_counter.set(child.defer_counter.get());
                    self.try_counter.set(child.try_counter.get());
                    self.uses_integer.set(child.uses_integer.get());
                    self.uses_floor_div.set(child.uses_floor_div.get());
                    self.uses_floor_mod.set(child.uses_floor_mod.get());
                    self.uses_python_float.set(child.uses_python_float.get());
                    self.exception_types
                        .borrow_mut()
                        .clone_from(&child.exception_types.borrow());
                    self.foreign_exceptions
                        .borrow_mut()
                        .clone_from(&child.foreign_exceptions.borrow());
                    // Every listed capture must be owned by the `move`
                    // closure from the moment it is created, even when the
                    // target never reads it: an unread capture is still
                    // dropped when the closure is dropped, and a finalizer
                    // runs there. Referencing each capture in listed order
                    // also fixes the closure's drop order to the capture list.
                    // Inside a generator, `scope_generator_captures` has
                    // already copied or moved each state-field capture into
                    // a local of this name around the closure expression, so
                    // the name resolves in `next(&mut self)`.
                    let mut forced_captures = Vec::with_capacity(captures.len());
                    for cap in captures {
                        forced_captures.push(S::node(
                            "let_declaration",
                            vec![
                                tok("let"),
                                tok("_").at("pattern"),
                                tok("="),
                                shared_ref(self.names.ident(&cap.name)?).at("value"),
                                tok(";"),
                            ],
                        ));
                    }
                    forced_captures.extend(body_stmts);
                    let mut closure_children = vec![
                        tok("move"),
                        S::node("closure_parameters", params).at("parameters"),
                    ];
                    if f.return_type != ValueType::Unit {
                        closure_children.push(tok("->"));
                        closure_children.push(self.ty(f.return_type)?.at("return_type"));
                    }
                    closure_children.push(block(forced_captures).at("body"));
                    let closure = S::node("closure_expression", closure_children);
                    call(scoped(&["Box", "new"]), vec![closure])
                } else {
                    bail!(
                        "closure function `{function}` parameter count does not match function type or captures"
                    );
                };
                self.scope_generator_captures(captures, value)?
            }
            K::CallValue { callee, arguments } => {
                if let Some(target) = self.generator_callable_callee(callee)? {
                    // Read or bind the callee before evaluating the arguments,
                    // as uast-eval does: an argument may overwrite the callable
                    // field through a pointer, and the call still uses the
                    // value the field held before the argument ran.
                    let id = self.try_counter.get();
                    self.try_counter.set(id + 1);
                    let callee_name = format!("__uast_call_callee_{id}");
                    let mut prelude = vec![let_decl_typed(&callee_name, None, target)];
                    let mut args = Vec::with_capacity(arguments.len());
                    for argument in arguments {
                        let id = self.try_counter.get();
                        self.try_counter.set(id + 1);
                        let name = format!("__uast_call_arg_{id}");
                        let value = self.expression(argument)?;
                        prelude.push(let_decl_typed(&name, None, value));
                        args.push(ident(&name));
                    }
                    let invocation = call(ident(&callee_name), args);
                    prelude.push(invocation);
                    block(prelude)
                } else {
                    let target = operand(self.expression(callee)?);
                    let args = arguments
                        .iter()
                        .map(|a| self.expression(a))
                        .collect::<Result<Vec<_>>>()?;
                    call(target, args)
                }
            }
            K::Share { value, value_type } => {
                let v = self.expression(value)?;
                match self.access(*value_type)? {
                    Some((_, uast_semantic::Hold::Shared { atomic: true }, _)) => {
                        call(scoped(&["std", "sync", "Arc", "new"]), vec![v])
                    }
                    Some((_, uast_semantic::Hold::Shared { atomic: false }, _)) => {
                        call(scoped(&["std", "rc", "Rc", "new"]), vec![v])
                    }
                    Some((_, uast_semantic::Hold::Managed, _)) => {
                        let id = match *value_type {
                            ValueType::Reference(id) | ValueType::Aggregate(id) => Some(id),
                            _ => None,
                        };
                        if id.is_some_and(|id| self.thread_managed.contains(&id)) {
                            call(
                                scoped(&["std", "sync", "Arc", "new"]),
                                vec![call(scoped(&["std", "sync", "Mutex", "new"]), vec![v])],
                            )
                        } else {
                            call(
                                scoped(&["std", "rc", "Rc", "new"]),
                                vec![call(scoped(&["std", "cell", "RefCell", "new"]), vec![v])],
                            )
                        }
                    }
                    _ => bail!("Share requires a Shared or Managed access type"),
                }
            }
            K::CloneRef { reference } => method(self.expression(reference)?, "clone", vec![]),
            K::Downgrade {
                reference,
                value_type,
            } => {
                let r = S::node(
                    "reference_expression",
                    vec![tok("&"), self.expression(reference)?.at("value")],
                );
                match self.access(*value_type)? {
                    Some((_, uast_semantic::Hold::Weak { atomic: true }, _)) => {
                        call(scoped(&["std", "sync", "Arc", "downgrade"]), vec![r])
                    }
                    _ => call(scoped(&["std", "rc", "Rc", "downgrade"]), vec![r]),
                }
            }
            K::Upgrade { reference, .. } => method(self.expression(reference)?, "upgrade", vec![]),
            K::CellNew { value, value_type } => {
                let v = self.expression(value)?;
                let kind = match *value_type {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Cell { kind, .. } => *kind,
                            _ => bail!("{value_type:?} is not a Cell"),
                        }
                    }
                    _ => bail!("{value_type:?} is not a Cell"),
                };
                let ctor = match kind {
                    uast_semantic::CellKind::Copy => scoped(&["std", "cell", "Cell", "new"]),
                    uast_semantic::CellKind::RuntimeChecked => {
                        scoped(&["std", "cell", "RefCell", "new"])
                    }
                    uast_semantic::CellKind::Mutex | uast_semantic::CellKind::Atomic => {
                        scoped(&["std", "sync", "Mutex", "new"])
                    }
                    uast_semantic::CellKind::RwLock => scoped(&["std", "sync", "RwLock", "new"]),
                };
                call(ctor, vec![v])
            }
            K::CellGet { cell } => {
                let cty = self.type_of(cell)?;
                let cell_ty = match cty {
                    ValueType::Reference(id) => match self.definition(id)? {
                        TypeDefinition::Access { target, .. } => *target,
                        _ => cty,
                    },
                    other => other,
                };
                let kind = match cell_ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Cell { kind, .. } => *kind,
                            _ => bail!("{cty:?} is not a Cell"),
                        }
                    }
                    _ => bail!("{cty:?} is not a Cell"),
                };
                let c = self.expression(cell)?;
                match kind {
                    uast_semantic::CellKind::Copy => method(c, "get", vec![]),
                    uast_semantic::CellKind::RuntimeChecked => {
                        method(method(c, "borrow", vec![]), "clone", vec![])
                    }
                    uast_semantic::CellKind::Mutex | uast_semantic::CellKind::Atomic => method(
                        method(method(c, "lock", vec![]), "unwrap", vec![]),
                        "clone",
                        vec![],
                    ),
                    uast_semantic::CellKind::RwLock => method(
                        method(method(c, "read", vec![]), "unwrap", vec![]),
                        "clone",
                        vec![],
                    ),
                }
            }
            K::CellSet { cell, value } => {
                let cty = self.type_of(cell)?;
                let cell_ty = match cty {
                    ValueType::Reference(id) => match self.definition(id)? {
                        TypeDefinition::Access { target, .. } => *target,
                        _ => cty,
                    },
                    other => other,
                };
                let kind = match cell_ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Cell { kind, .. } => *kind,
                            _ => bail!("{cty:?} is not a Cell"),
                        }
                    }
                    _ => bail!("{cty:?} is not a Cell"),
                };
                let c = self.expression(cell)?;
                let v = self.expression(value)?;
                match kind {
                    uast_semantic::CellKind::Copy => method(c, "set", vec![v]),
                    uast_semantic::CellKind::RuntimeChecked => block(vec![statement(S::node(
                        "assignment_expression",
                        vec![
                            S::node(
                                "unary_expression",
                                vec![tok("*"), method(c, "borrow_mut", vec![])],
                            )
                            .at("left"),
                            tok("="),
                            v.at("right"),
                        ],
                    ))]),
                    uast_semantic::CellKind::Mutex | uast_semantic::CellKind::Atomic => {
                        block(vec![statement(S::node(
                            "assignment_expression",
                            vec![
                                S::node(
                                    "unary_expression",
                                    vec![
                                        tok("*"),
                                        method(method(c, "lock", vec![]), "unwrap", vec![]),
                                    ],
                                )
                                .at("left"),
                                tok("="),
                                v.at("right"),
                            ],
                        ))])
                    }
                    uast_semantic::CellKind::RwLock => block(vec![statement(S::node(
                        "assignment_expression",
                        vec![
                            S::node(
                                "unary_expression",
                                vec![
                                    tok("*"),
                                    method(method(c, "write", vec![]), "unwrap", vec![]),
                                ],
                            )
                            .at("left"),
                            tok("="),
                            v.at("right"),
                        ],
                    ))]),
                }
            }
            K::VolatileLoad {
                value_type,
                address,
                order,
            } => {
                let addr = self.expression(address)?;
                self.lower_volatile_load(addr, *value_type, *order)?
            }
            K::Await { future } => S::node(
                "await_expression",
                vec![operand(self.expression(future)?), tok("."), tok("await")],
            ),
            K::Join { handle } => method(
                method(self.expression(handle)?, "join", vec![]),
                "unwrap",
                vec![],
            ),
            K::TypedTuple { elements, .. } => {
                let mut children = vec![tok("(")];
                for (i, el) in elements.iter().enumerate() {
                    if i > 0 {
                        children.push(tok(","));
                    }
                    children.push(self.expression(el)?);
                }
                if elements.len() == 1 {
                    children.push(tok(","));
                }
                children.push(tok(")"));
                S::node("tuple_expression", children)
            }
            K::TypedMap {
                value_type,
                entries,
            } => {
                let ordered = matches!(
                    *value_type,
                    ValueType::Aggregate(id) | ValueType::Reference(id)
                        if matches!(self.definition(id)?, TypeDefinition::Mapping { ordered: true, .. })
                );
                let path = if ordered {
                    scoped(&["std", "collections", "BTreeMap", "from"])
                } else {
                    scoped(&["std", "collections", "HashMap", "from"])
                };
                let mut elems = vec![tok("[")];
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        elems.push(tok(","));
                    }
                    elems.push(S::node(
                        "tuple_expression",
                        vec![
                            tok("("),
                            self.expression(k)?,
                            tok(","),
                            self.expression(v)?,
                            tok(")"),
                        ],
                    ));
                }
                elems.push(tok("]"));
                call(path, vec![S::node("array_expression", elems)])
            }
            K::SetLiteral {
                value_type,
                elements,
            } => {
                let ordered = matches!(
                    *value_type,
                    ValueType::Aggregate(id) | ValueType::Reference(id)
                        if matches!(self.definition(id)?, TypeDefinition::Set { ordered: true, .. })
                );
                let path = if ordered {
                    scoped(&["std", "collections", "BTreeSet", "from"])
                } else {
                    scoped(&["std", "collections", "HashSet", "from"])
                };
                let mut elems = vec![tok("[")];
                for (i, el) in elements.iter().enumerate() {
                    if i > 0 {
                        elems.push(tok(","));
                    }
                    elems.push(self.expression(el)?);
                }
                elems.push(tok("]"));
                call(path, vec![S::node("array_expression", elems)])
            }
            K::MapGet { map, key, .. } => method(
                method(
                    self.expression(map)?,
                    "get",
                    vec![S::node(
                        "reference_expression",
                        vec![tok("&"), self.expression(key)?.at("value")],
                    )],
                ),
                "cloned",
                vec![],
            ),
            K::MapContains { container, key } => {
                let cty = self.type_of(container)?;
                let method_name = match cty {
                    ValueType::Aggregate(id) | ValueType::Reference(id)
                        if matches!(self.definition(id)?, TypeDefinition::Mapping { .. }) =>
                    {
                        "contains_key"
                    }
                    _ => "contains",
                };
                method(
                    self.expression(container)?,
                    method_name,
                    vec![S::node(
                        "reference_expression",
                        vec![tok("&"), self.expression(key)?.at("value")],
                    )],
                )
            }
            K::ContainerLen {
                container,
                value_type,
            } => {
                let cty = self.type_of(container)?;
                if let ValueType::Aggregate(id) = cty
                    && let TypeDefinition::Tuple { elements } = self.definition(id)?
                {
                    let count = elements.len().to_string();
                    return Ok(match value_type {
                        ValueType::Integer => {
                            self.uses_integer.set(true);
                            call(
                                scoped(&["num_bigint", "BigInt", "from"]),
                                vec![integer(&count, "i64")],
                            )
                        }
                        ValueType::Fixed { bits, signedness } => {
                            integer(&count, &primitive(*bits, *signedness)?)
                        }
                        other => bail!("a tuple length as {other:?} has no Rust form"),
                    });
                }
                let length = method(self.expression(container)?, "len", vec![]);
                if *value_type == ValueType::Integer {
                    self.uses_integer.set(true);
                    call(scoped(&["num_bigint", "BigInt", "from"]), vec![length])
                } else {
                    cast(length, self.ty(*value_type)?)
                }
            }
            K::IsInstance { value, target } => self.lower_is_instance(value, *target)?,
            K::Downcast {
                value,
                target,
                result_type,
            } => self.lower_downcast(value, *target, *result_type)?,
            K::Yield { .. } => {
                bail!("yield is lowered only inside a generator state machine")
            }
            K::Atomic {
                op,
                address,
                value,
                expected,
                ordering,
                failure_ordering,
                value_type,
            } => self.lower_atomic(
                *op,
                address,
                value.as_deref(),
                expected.as_deref(),
                *ordering,
                *failure_ordering,
                *value_type,
            )?,
            K::Spawn {
                callee, arguments, ..
            } => self.lower_spawn(callee, arguments)?,
            K::ChannelNew { value_type } => self.lower_channel_new(*value_type)?,
            K::Send { channel, value } => self.lower_send(channel, value)?,
            K::Receive {
                channel,
                result_type,
            } => self.lower_receive(channel, *result_type)?,
            _ => unreachable!("dispatched from expression"),
        })
    }

    /// Lowers an atomic memory operation on the address of a scalar.
    #[allow(clippy::too_many_arguments)]
    fn lower_atomic(
        &self,
        op: uast_semantic::AtomicOp,
        address: &Expression,
        value: Option<&Expression>,
        expected: Option<&Expression>,
        ordering: uast_semantic::MemoryOrdering,
        failure_ordering: Option<uast_semantic::MemoryOrdering>,
        value_type: ValueType,
    ) -> Result<S> {
        let (atomic_name, pointer_ty) = match value_type {
            ValueType::Boolean => ("AtomicBool", self.ty(ValueType::Boolean)?),
            ValueType::Fixed { bits, signedness } => {
                let width = holder(bits)?;
                let name = match (width, signedness) {
                    (8, Signedness::Signed) => "AtomicI8",
                    (8, Signedness::Unsigned) => "AtomicU8",
                    (16, Signedness::Signed) => "AtomicI16",
                    (16, Signedness::Unsigned) => "AtomicU16",
                    (32, Signedness::Signed) => "AtomicI32",
                    (32, Signedness::Unsigned) => "AtomicU32",
                    (64, Signedness::Signed) => "AtomicI64",
                    (64, Signedness::Unsigned) => "AtomicU64",
                    _ => bail!("a {bits}-bit atomic says no Rust primitive atomic type"),
                };
                (name, self.ty(value_type)?)
            }
            other => bail!("atomic operations on {other:?} have no Rust lowering"),
        };
        let addr = self.expression(address)?;
        let pointer = super::aggregates::cast_pointer(addr, pointer_ty);
        let receiver = call(
            scoped(&["std", "sync", "atomic", atomic_name, "from_ptr"]),
            vec![pointer],
        );
        let ord = ordering_node(ordering);
        let result = match op {
            uast_semantic::AtomicOp::Load => method(receiver, "load", vec![ord]),
            uast_semantic::AtomicOp::Store => {
                let Some(value) = value else {
                    bail!("atomic store requires a value");
                };
                let value = self.expression(value)?;
                method(receiver, "store", vec![value, ord])
            }
            uast_semantic::AtomicOp::Exchange => {
                let Some(value) = value else {
                    bail!("atomic exchange requires a value");
                };
                let value = self.expression(value)?;
                method(receiver, "swap", vec![value, ord])
            }
            uast_semantic::AtomicOp::CompareExchange => {
                let (Some(value), Some(expected)) = (value, expected) else {
                    bail!("atomic compare-exchange requires an expected and a new value");
                };
                let value = self.expression(value)?;
                let expected = self.expression(expected)?;
                let fail = failure_ordering.unwrap_or(match ordering {
                    uast_semantic::MemoryOrdering::SeqCst => uast_semantic::MemoryOrdering::SeqCst,
                    uast_semantic::MemoryOrdering::Acquire
                    | uast_semantic::MemoryOrdering::AcqRel => {
                        uast_semantic::MemoryOrdering::Acquire
                    }
                    uast_semantic::MemoryOrdering::Release
                    | uast_semantic::MemoryOrdering::Relaxed => {
                        uast_semantic::MemoryOrdering::Relaxed
                    }
                });
                let compare = method(
                    receiver,
                    "compare_exchange",
                    vec![expected, value, ord, ordering_node(fail)],
                );
                let closure = S::node(
                    "closure_expression",
                    vec![
                        S::node(
                            "closure_parameters",
                            vec![tok("|"), S::leaf("identifier", "v"), tok("|")],
                        )
                        .at("parameters"),
                        S::leaf("identifier", "v").at("body"),
                    ],
                );
                method(compare, "unwrap_or_else", vec![closure])
            }
            fetch => {
                let Some(value) = value else {
                    bail!("atomic read-modify-write requires a value");
                };
                let value = self.expression(value)?;
                let name = match fetch {
                    uast_semantic::AtomicOp::FetchAdd => "fetch_add",
                    uast_semantic::AtomicOp::FetchSub => "fetch_sub",
                    uast_semantic::AtomicOp::FetchAnd => "fetch_and",
                    uast_semantic::AtomicOp::FetchOr => "fetch_or",
                    uast_semantic::AtomicOp::FetchXor => "fetch_xor",
                    _ => unreachable!("handled above"),
                };
                method(receiver, name, vec![value, ord])
            }
        };
        let result = match op {
            uast_semantic::AtomicOp::Store => result,
            _ => self.wrap(result, value_type)?,
        };
        Ok(unsafe_block(result))
    }

    /// The capacity `Option` of a channel value's type.
    fn channel_capacity(&self, channel: &Expression) -> Result<Option<u64>> {
        let ty = self.type_of(channel)?;
        match ty {
            ValueType::Aggregate(id) | ValueType::Reference(id) => match self.definition(id)? {
                TypeDefinition::Channel { capacity, .. } => Ok(*capacity),
                _ => bail!("{ty:?} is not a Channel"),
            },
            _ => bail!("{ty:?} is not a Channel"),
        }
    }

    /// `std::sync::mpsc::channel::<T>()` (or `sync_channel(n)` with an
    /// occupancy counter as the tuple's third field).
    fn lower_channel_new(&self, value_type: ValueType) -> Result<S> {
        let (element, capacity) = match value_type {
            ValueType::Aggregate(id) | ValueType::Reference(id) => match self.definition(id)? {
                TypeDefinition::Channel { element, capacity } => (*element, *capacity),
                _ => bail!("{value_type:?} is not a Channel"),
            },
            _ => bail!("{value_type:?} is not a Channel"),
        };
        let (path, args) = match capacity {
            Some(capacity) => (
                scoped(&["std", "sync", "mpsc", "sync_channel"]),
                vec![integer(&capacity.to_string(), "usize")],
            ),
            None => (scoped(&["std", "sync", "mpsc", "channel"]), vec![]),
        };
        let function = S::node(
            "generic_function",
            vec![
                path.at("function"),
                tok("::"),
                S::node(
                    "type_arguments",
                    vec![tok("<"), self.ty(element)?, tok(">")],
                )
                .at("type_arguments"),
            ],
        );
        let create = S::node(
            "call_expression",
            vec![function.at("function"), arguments(args)],
        );
        if capacity.is_none() {
            return Ok(create);
        }
        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let sender_name = format!("__uast_channel_sender_{id}");
        let receiver_name = format!("__uast_channel_receiver_{id}");
        let pattern = S::node(
            "tuple_pattern",
            vec![
                tok("("),
                S::leaf("identifier", sender_name.clone()),
                tok(","),
                S::leaf("identifier", receiver_name.clone()),
                tok(")"),
            ],
        );
        let binding = S::node(
            "let_declaration",
            vec![
                tok("let"),
                pattern.at("pattern"),
                tok("="),
                create.at("value"),
                tok(";"),
            ],
        );
        let counter = call(
            scoped(&["std", "sync", "Arc", "new"]),
            vec![call(
                scoped(&["std", "sync", "atomic", "AtomicUsize", "new"]),
                vec![integer("0", "usize")],
            )],
        );
        let tuple = S::node(
            "tuple_expression",
            vec![
                tok("("),
                ident(&sender_name),
                tok(","),
                ident(&receiver_name),
                tok(","),
                counter,
                tok(")"),
            ],
        );
        Ok(block(vec![binding, tuple]))
    }

    /// `channel.0.send(value).unwrap_or(())`, tracking a bounded channel's
    /// occupancy after a successful send.
    fn lower_send(&self, channel: &Expression, value: &Expression) -> Result<S> {
        let capacity = self.channel_capacity(channel)?;
        let channel_expr = self.expression(channel)?;
        let value_expr = self.expression(value)?;
        if capacity.is_none() {
            return Ok(method(
                method(tuple_field(channel_expr, 0), "send", vec![value_expr]),
                "unwrap_or",
                vec![unit_expr()],
            ));
        }
        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let channel_name = format!("__uast_send_channel_{id}");
        let channel_ident = ident(&channel_name);
        let sent = method(
            tuple_field(channel_ident.clone(), 0),
            "send",
            vec![value_expr],
        );
        let recorded = block(vec![statement(method(
            tuple_field(channel_ident, 2),
            "fetch_add",
            vec![
                integer("1", "usize"),
                ordering_node(uast_semantic::MemoryOrdering::SeqCst),
            ],
        ))]);
        let track = statement(if_expr(method(sent, "is_ok", vec![]), recorded, None));
        Ok(block(vec![
            let_decl_typed(&channel_name, None, shared_ref(channel_expr)),
            track,
        ]))
    }

    /// `channel.1.recv().unwrap()` or `.ok()` for an optional result.
    fn lower_receive(&self, channel: &Expression, result_type: ValueType) -> Result<S> {
        let capacity = self.channel_capacity(channel)?;
        let channel_expr = self.expression(channel)?;
        let optional = matches!(
            result_type,
            ValueType::Aggregate(id) | ValueType::Reference(id)
                if matches!(self.definition(id)?, TypeDefinition::Optional { .. })
        );
        if capacity.is_none() {
            let receive = method(tuple_field(channel_expr, 1), "recv", vec![]);
            return Ok(if optional {
                method(receive, "ok", vec![])
            } else {
                method(receive, "unwrap", vec![])
            });
        }
        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let channel_name = format!("__uast_receive_channel_{id}");
        let raw_name = format!("__uast_receive_raw_{id}");
        let channel_ident = ident(&channel_name);
        let raw_ident = ident(&raw_name);
        let receive = method(tuple_field(channel_ident.clone(), 1), "recv", vec![]);
        let recorded = block(vec![statement(method(
            tuple_field(channel_ident, 2),
            "fetch_sub",
            vec![
                integer("1", "usize"),
                ordering_node(uast_semantic::MemoryOrdering::SeqCst),
            ],
        ))]);
        let track = statement(if_expr(
            method(raw_ident.clone(), "is_ok", vec![]),
            recorded,
            None,
        ));
        let value = if optional {
            method(raw_ident, "ok", vec![])
        } else {
            method(raw_ident, "unwrap", vec![])
        };
        Ok(block(vec![
            let_decl_typed(&channel_name, None, shared_ref(channel_expr)),
            let_decl_typed(&raw_name, None, receive),
            track,
            value,
        ]))
    }

    /// Spawns `callee(arguments)` on an OS thread, copying managed/shared
    /// handles into the new thread.
    fn lower_spawn(&self, callee: &Expression, arguments: &[Expression]) -> Result<S> {
        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let mut statements = vec![];
        let callee_name = format!("__uast_spawn_callee_{id}");
        let callee_expr = self.expression(callee)?;
        statements.push(let_decl_typed(&callee_name, None, callee_expr));
        let mut args = vec![];
        for (index, argument) in arguments.iter().enumerate() {
            let ty = self.type_of(argument)?;
            let mut expr = self.expression(argument)?;
            if matches!(ty, ValueType::Reference(_)) {
                let shared = match self.access(ty)? {
                    Some((_, uast_semantic::Hold::Managed, _))
                    | Some((_, uast_semantic::Hold::Shared { .. }, _))
                    | Some((_, uast_semantic::Hold::Weak { .. }, _)) => true,
                    Some(_) => false,
                    None => true,
                };
                if shared {
                    expr = method(expr, "clone", vec![]);
                }
            }
            let name = format!("__uast_spawn_arg_{id}_{index}");
            statements.push(let_decl_typed(&name, None, expr));
            args.push(ident(&name));
        }
        let body = call(ident(&callee_name), args);
        let closure = S::node(
            "closure_expression",
            vec![
                tok("move"),
                S::node("closure_parameters", vec![tok("|"), tok("|")]).at("parameters"),
                body.at("body"),
            ],
        );
        statements.push(call(scoped(&["std", "thread", "spawn"]), vec![closure]));
        Ok(block(statements))
    }

    fn interface_any_receiver(&self, value: &Expression) -> Result<S> {
        let ty = self.type_of(value)?;
        let ValueType::Reference(id) = ty else {
            bail!("runtime type checks require an interface reference, got {ty:?}");
        };
        let TypeDefinition::Access {
            target: ValueType::Aggregate(interface),
            ..
        } = self.definition(id)?
        else {
            bail!("runtime type checks require an interface reference, got {ty:?}");
        };
        if self
            .program
            .interface(ValueType::Aggregate(*interface))
            .is_none()
        {
            bail!("runtime type checks require an interface reference, got {ty:?}");
        }
        Ok(method(self.expression(value)?, "__uast_any", vec![]))
    }

    fn downcast_target_type(&self, target: ValueType) -> Result<S> {
        match target {
            ValueType::Aggregate(id) => match self.definition(id)? {
                TypeDefinition::Record { .. }
                | TypeDefinition::Enum { .. }
                | TypeDefinition::Object { .. } => self.ty(target),
                _ => bail!("downcast target {target:?} is not a concrete type"),
            },
            ValueType::Reference(id) => match self.definition(id)? {
                TypeDefinition::Access { target: inner, .. } => self.downcast_target_type(*inner),
                _ => bail!("downcast target {target:?} is not a concrete type"),
            },
            _ => bail!("downcast target {target:?} is not a concrete type"),
        }
    }

    fn lower_is_instance(&self, value: &Expression, target: ValueType) -> Result<S> {
        let any = self.interface_any_receiver(value)?;
        let target = self.downcast_target_type(target)?;
        Ok(generic_method_call(any, "is", target))
    }

    fn lower_downcast(
        &self,
        value: &Expression,
        target: ValueType,
        result_type: ValueType,
    ) -> Result<S> {
        let any = self.interface_any_receiver(value)?;
        let target_ty = self.downcast_target_type(target)?;
        let downcast = generic_method_call(any, "downcast_ref", target_ty);
        let optional = matches!(
            result_type,
            ValueType::Aggregate(id) | ValueType::Reference(id)
                if matches!(self.definition(id)?, TypeDefinition::Optional { .. })
        );
        let nullable_reference = matches!(
            self.access(result_type)?,
            Some((_, uast_semantic::Hold::Borrowed { .. }, true))
        );
        if !optional && !nullable_reference {
            bail!("downcast result {result_type:?} is not an optional or nullable reference");
        }
        Ok(downcast)
    }

    /// The `type_parameters` node for a function or type, named `T0`, `T1`, ...
    pub(crate) fn type_parameters_node(
        &self,
        parameters: &[uast_semantic::TypeParameter],
    ) -> Result<Option<S>> {
        if parameters.is_empty() {
            return Ok(None);
        }
        let mut children = vec![tok("<")];
        for (index, parameter) in parameters.iter().enumerate() {
            if index > 0 {
                children.push(tok(","));
            }
            let mut item = vec![S::leaf("type_identifier", format!("T{index}")).at("name")];
            if !parameter.bounds.is_empty() {
                let mut bounds = vec![tok(":")];
                for (at, bound) in parameter.bounds.iter().enumerate() {
                    if at > 0 {
                        bounds.push(tok("+"));
                    }
                    bounds.push(self.ty(ValueType::Aggregate(*bound))?);
                }
                item.push(S::node("trait_bounds", bounds).at("bounds"));
            }
            children.push(S::node("type_parameter", item));
        }
        children.push(tok(">"));
        Ok(Some(
            S::node("type_parameters", children).at("type_parameters"),
        ))
    }

    pub(crate) fn type_parameters_of(&self, tid: TypeId) -> Result<Option<S>> {
        let Some(meta) = self.program.type_meta.get(&tid) else {
            return Ok(None);
        };
        self.type_parameters_node(&meta.type_parameters)
    }

    fn render_pattern(&mut self, pattern: &uast_semantic::Pattern, ty: ValueType) -> Result<S> {
        use uast_semantic::Pattern as P;
        Ok(match pattern {
            P::Wildcard => tok("_"),
            P::Binding(name) => {
                self.scopes
                    .last_mut()
                    .context("scope")?
                    .insert(name.clone(), ty);
                self.names.ident(name)?
            }
            P::Literal(lit) => self.expression(&Expression::new(
                K::Literal(lit.clone()),
                uast_core::Span::EMPTY,
            ))?,
            P::Range {
                start,
                end,
                inclusive,
            } => {
                let s = self.expression(&Expression::new(
                    K::Literal(start.clone()),
                    uast_core::Span::EMPTY,
                ))?;
                let e = self.expression(&Expression::new(
                    K::Literal(end.clone()),
                    uast_core::Span::EMPTY,
                ))?;
                let op = if *inclusive { "..=" } else { ".." };
                S::node("range_pattern", vec![s, tok(op), e])
            }
            P::Variant { variant, bindings } => {
                let ValueType::Aggregate(id) = ty else {
                    bail!("variant pattern requires an Enum type");
                };
                let enum_name = self.names.types[id.0 as usize]
                    .clone()
                    .context("enum name")?;
                let vname = self.names.identifier(variant)?;
                let path = self.type_member_path(id, &enum_name, &vname);
                let vfields = match self.definition(id)? {
                    TypeDefinition::Enum { variants, .. } => variants
                        .iter()
                        .find(|v| v.name == *variant)
                        .map(|v| v.fields.clone())
                        .unwrap_or_default(),
                    _ => vec![],
                };
                if bindings.is_empty() && vfields.is_empty() {
                    path
                } else {
                    let path = self.type_member_type_path(id, &enum_name, &vname);
                    let mut parts = vec![path.at("type"), tok("{")];
                    for (i, (fname, subpat)) in bindings.iter().enumerate() {
                        if i > 0 {
                            parts.push(tok(","));
                        }
                        let fty = vfields
                            .iter()
                            .find(|f| f.name == *fname)
                            .map(|f| f.value_type)
                            .unwrap_or(ValueType::Unit);
                        let sub = self.render_pattern(subpat, fty)?;
                        parts.push(S::node(
                            "field_pattern",
                            vec![
                                S::leaf("field_identifier", self.names.identifier(fname)?)
                                    .at("name"),
                                tok(":"),
                                sub.at("pattern"),
                            ],
                        ));
                    }
                    if bindings.len() < vfields.len() {
                        if !bindings.is_empty() {
                            parts.push(tok(","));
                        }
                        parts.push(S::node("remaining_field_pattern", vec![tok("..")]));
                    }
                    parts.push(tok("}"));
                    S::node("struct_pattern", parts)
                }
            }
            P::Some(inner) => {
                let inner_ty = match ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Optional { value } => *value,
                            _ => ValueType::Unit,
                        }
                    }
                    _ => ValueType::Unit,
                };
                S::node(
                    "tuple_struct_pattern",
                    vec![
                        S::leaf("identifier", "Some").at("type"),
                        tok("("),
                        self.render_pattern(inner, inner_ty)?,
                        tok(")"),
                    ],
                )
            }
            P::None => S::leaf("identifier", "None"),
            P::Tuple(pats) => {
                let elems = match ty {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.definition(id)? {
                            TypeDefinition::Tuple { elements } => elements.clone(),
                            _ => vec![],
                        }
                    }
                    _ => vec![],
                };
                let mut children = vec![tok("(")];
                for (i, p) in pats.iter().enumerate() {
                    if i > 0 {
                        children.push(tok(","));
                    }
                    let ety = elems.get(i).copied().unwrap_or(ValueType::Unit);
                    children.push(self.render_pattern(p, ety)?);
                }
                if pats.len() == 1 {
                    children.push(tok(","));
                }
                children.push(tok(")"));
                S::node("tuple_pattern", children)
            }
            P::Or(pats) => {
                let mut children = vec![];
                for (i, p) in pats.iter().enumerate() {
                    if i > 0 {
                        children.push(tok("|"));
                    }
                    children.push(self.render_pattern(p, ty)?);
                }
                S::node("or_pattern", children)
            }
        })
    }
    /// Lowers a [`Statement::Defer`] to a RAII drop guard (`__UastDefer`) so it
    /// runs in LIFO order on normal block exit, early return/break/continue, and
    /// unwind. Declines when the deferred body jumps out of an enclosing loop or
    /// captures a local variable whose borrow would conflict with later uses in
    /// the same block.
    #[inline(never)]
    fn lower_defer(&mut self, defer_body: &[Statement], rest: &[Statement]) -> Result<S> {
        if self.generator_mode {
            bail!(
                "a defer inside a generator cannot be lowered as a block guard: its guard cannot be stored across yields on the state machine"
            );
        }
        if has_unenclosed_control_flow(defer_body, true) {
            bail!("defer body with return or non-local break/continue has no sound Rust lowering");
        }
        if self.may_raise(defer_body) {
            bail!(
                "defer body that may raise an exception cannot be soundly lowered through \
                 Rust Drop during unwinding"
            );
        }
        let mut defer_reads = HashSet::new();
        let mut defer_writes = HashSet::new();
        let mut defer_locals = HashSet::new();
        collect_block_rw(
            self.program,
            defer_body,
            &mut defer_locals,
            &mut defer_reads,
            &mut defer_writes,
        );
        let mut rest_reads = HashSet::new();
        let mut rest_writes = HashSet::new();
        let mut rest_locals = HashSet::new();
        collect_block_rw(
            self.program,
            rest,
            &mut rest_locals,
            &mut rest_reads,
            &mut rest_writes,
        );
        let is_local = |v: &str| self.scopes.iter().any(|s| s.contains_key(v));
        for v in &defer_writes {
            if is_local(v) && (rest_reads.contains(v) || rest_writes.contains(v)) {
                bail!(
                    "defer mutates `{v}`, which is also used later in the same block; \
                     use a Cell/RefCell/Mutex for shared deferred mutation"
                );
            }
        }
        for v in &defer_reads {
            if is_local(v) && rest_writes.contains(v) {
                bail!(
                    "defer reads `{v}`, which is mutated later in the same block; \
                     use a Cell/RefCell/Mutex for shared deferred state"
                );
            }
        }
        self.uses_defer.set(true);
        let id = self.defer_counter.get();
        self.defer_counter.set(id + 1);
        let guard_name = format!("__uast_defer_{id}");
        let prev_in_try = self.in_try_closure;
        self.in_try_closure = false;
        let lowered = self.statements(defer_body);
        self.in_try_closure = prev_in_try;
        let lowered = lowered?;
        let closure = S::node(
            "closure_expression",
            vec![
                S::node("closure_parameters", vec![tok("|"), tok("|")]).at("parameters"),
                block(lowered).at("body"),
            ],
        );
        let guard = S::node(
            "struct_expression",
            vec![
                S::leaf("type_identifier", "__UastDefer").at("name"),
                S::node(
                    "field_initializer_list",
                    vec![
                        tok("{"),
                        S::node(
                            "field_initializer",
                            vec![
                                S::leaf("field_identifier", "run").at("field"),
                                tok(":"),
                                call(S::leaf("identifier", "Some"), vec![closure]).at("value"),
                            ],
                        ),
                        tok("}"),
                    ],
                )
                .at("body"),
            ],
        );
        Ok(S::node(
            "let_declaration",
            vec![
                tok("let"),
                S::leaf("identifier", guard_name).at("pattern"),
                tok("="),
                guard.at("value"),
                tok(";"),
            ],
        ))
    }

    /// The `__UastException` variant name for `ty`, adding the variant when new.
    fn exception_variant(&self, ty: ValueType) -> String {
        let mut types = self.exception_types.borrow_mut();
        if !types.contains(&ty) {
            types.push(ty);
        }
        exception_variant_name(ty)
    }

    /// `return Err(...)` for a typed raise in the current function.
    fn raise_statement(&mut self, value: &Expression) -> Result<S> {
        let ty = self.type_of(value)?;
        let value = self.expression(value)?;
        let error = if let Some(declared) = self.current_declared_throws {
            if ty != declared {
                bail!(
                    "raised exception type {ty:?} does not match the function's declared throws type {declared:?}"
                );
            }
            value
        } else {
            let variant = self.exception_variant(ty);
            exception_variant_expr(&variant, value)
        };
        Ok(statement(S::node(
            "return_expression",
            vec![
                tok("return"),
                call(S::leaf("identifier", "Err"), vec![error]),
            ],
        )))
    }

    /// Propagates the `Result` returned by a call, mapping it into the current
    /// function's error type (`?` when both agree, a `match` when the callee has
    /// a declared error type or an implicit error from another crate).
    fn propagate_result(
        &self,
        callee_call: S,
        callee_declared: Option<ValueType>,
        callee_crate: Option<&str>,
    ) -> Result<S> {
        let subject = if matches!(callee_call.kind.as_str(), "block" | "unsafe_block") {
            paren(callee_call)
        } else {
            callee_call
        };
        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let ok = self.names.fresh_local(&format!("__uast_ok_{id}"));
        let err = self.names.fresh_local(&format!("__uast_err_{id}"));
        let ok_arm = match_arm(
            tuple_struct_pattern("Ok", bind_pattern(&ok)),
            block(vec![S::leaf("identifier", ok)]),
        );
        if !self.current_returns_result {
            let abort = call(scoped(&["std", "process", "abort"]), vec![]);
            let err_arm = match_arm(tuple_struct_pattern("Err", tok("_")), block(vec![abort]));
            return Ok(match_expression(subject, vec![ok_arm, err_arm]));
        }
        let map_error = |mapped: S| {
            let err_arm = match_arm(
                tuple_struct_pattern("Err", bind_pattern(&err)),
                block(vec![statement(S::node(
                    "return_expression",
                    vec![
                        tok("return"),
                        call(S::leaf("identifier", "Err"), vec![mapped]),
                    ],
                ))]),
            );
            match_expression(subject.clone(), vec![ok_arm.clone(), err_arm])
        };
        match (self.current_declared_throws, callee_declared) {
            (None, None) => match callee_crate {
                Some(alias) => {
                    self.foreign_exceptions
                        .borrow_mut()
                        .insert(alias.to_string());
                    let variant = foreign_exception_variant(alias);
                    Ok(map_error(exception_variant_expr(&variant, ident(&err))))
                }
                None => Ok(try_expression(subject)),
            },
            (Some(a), Some(b)) if a == b => Ok(try_expression(subject)),
            (None, Some(declared)) => {
                let variant = self.exception_variant(declared);
                Ok(map_error(exception_variant_expr(&variant, ident(&err))))
            }
            (Some(a), Some(b)) => {
                bail!("cannot propagate exception type {b:?} into a function throwing {a:?}")
            }
            (Some(a), None) => {
                bail!("cannot propagate a crate exception into a function throwing {a:?}")
            }
        }
    }

    /// Lowers [`Statement::TypedTry`] with `Result<T, E>` propagation:
    /// 1. The body runs in an immediately-invoked closure returning
    ///    `Result<Option<Ret>, Err>`, so `Return` and `TypedRaise` unwind to it.
    /// 2. Handlers dispatch on the error value in order; `finally_body` follows.
    /// 3. The pending return or unmatched error is resumed after `finally`.
    #[inline(never)]
    fn lower_typed_try(
        &mut self,
        body: &[Statement],
        handlers: &[uast_semantic::TypedHandler],
        finally_body: &[Statement],
    ) -> Result<S> {
        if handlers.is_empty() && finally_body.is_empty() {
            return Ok(statement(block(self.statements(body)?)));
        }
        if has_unenclosed_control_flow(body, false)
            || handlers
                .iter()
                .any(|h| has_unenclosed_control_flow(&h.body, false))
        {
            bail!("break or continue crossing a try/catch boundary has no sound Rust lowering");
        }
        for h in handlers {
            if h.exception_type.is_none() && h.name.is_some() {
                bail!("named catch-all exception handler has no static Rust type");
            }
        }
        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let body_name = self.names.fresh_local(&format!("__uast_try_body_{id}"));
        let resume_name = self.names.fresh_local(&format!("__uast_try_resume_{id}"));
        let ret_ty = if self.current_return_type == ValueType::Unit {
            unit_type()
        } else {
            self.ty(self.current_return_type)?
        };
        let opt_ret = option_type(ret_ty);
        let err_ty = self.current_error_type()?;
        let try_result_ty = result_type(opt_ret, err_ty);
        let outer_in_try = self.in_try_closure;

        self.in_try_closure = true;
        let lowered_body = self.statements(body);
        self.in_try_closure = outer_in_try;
        let mut body_stmts = lowered_body?;
        body_stmts.push(ok_none());
        let body_closure = closure_returning(try_result_ty.clone(), body_stmts);
        let body_call = called_closure(body_closure);
        let mut statements = vec![let_decl_typed(
            &body_name,
            Some(try_result_ty.clone()),
            body_call,
        )];

        let outcome_name = if handlers.is_empty() {
            body_name
        } else {
            let dispatch_call =
                self.handler_dispatch(&body_name, handlers, &try_result_ty, outer_in_try)?;
            statements.push(let_decl_typed(
                &resume_name,
                Some(try_result_ty),
                dispatch_call,
            ));
            resume_name
        };

        // Finally always runs, and may override the pending outcome with a return.
        self.in_try_closure = outer_in_try;
        if !finally_body.is_empty() {
            statements.extend(self.statements(finally_body)?);
        }

        // Resume the pending return or unmatched error.
        let ret_bind = self.names.fresh_local(&format!("__uast_ret_{id}"));
        let err_bind = self.names.fresh_local(&format!("__uast_err_{id}"));
        let returned = if outer_in_try {
            call(
                S::leaf("identifier", "Ok"),
                vec![call(
                    S::leaf("identifier", "Some"),
                    vec![S::leaf("identifier", ret_bind.clone())],
                )],
            )
        } else {
            call(
                S::leaf("identifier", "Ok"),
                vec![S::leaf("identifier", ret_bind.clone())],
            )
        };
        let resume = match_expression(
            S::leaf("identifier", outcome_name),
            vec![
                match_arm(
                    tuple_struct_pattern(
                        "Ok",
                        tuple_struct_pattern("Some", bind_pattern(&ret_bind)),
                    ),
                    block(vec![statement(S::node(
                        "return_expression",
                        vec![tok("return"), returned],
                    ))]),
                ),
                match_arm(
                    tuple_struct_pattern("Ok", S::leaf("identifier", "None")),
                    block(vec![]),
                ),
                match_arm(
                    tuple_struct_pattern("Err", bind_pattern(&err_bind)),
                    block(vec![statement(S::node(
                        "return_expression",
                        vec![
                            tok("return"),
                            call(
                                S::leaf("identifier", "Err"),
                                vec![S::leaf("identifier", err_bind)],
                            ),
                        ],
                    ))]),
                ),
            ],
        );
        statements.push(statement(resume));
        Ok(statement(block(statements)))
    }

    /// The handler-dispatch closure of a `TypedTry`, taking the body's outcome
    /// and returning the outcome after the first matching handler ran.
    fn handler_dispatch(
        &mut self,
        body_name: &str,
        handlers: &[uast_semantic::TypedHandler],
        result_ty: &S,
        outer_in_try: bool,
    ) -> Result<S> {
        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let ok = self.names.fresh_local(&format!("__uast_hok_{id}"));
        let err = self.names.fresh_local(&format!("__uast_herr_{id}"));
        let ok_arm = match_arm(
            tuple_struct_pattern("Ok", bind_pattern(&ok)),
            block(vec![ok_ident(ident(&ok))]),
        );
        let mut dispatch_helpers: Vec<S> = Vec::new();
        let err_value = match self.current_declared_throws {
            Some(declared) => {
                let matching = handlers
                    .iter()
                    .find(|h| h.exception_type.is_none() || h.exception_type == Some(declared));
                let Some(handler) = matching else {
                    // No handler catches the declared error type: pass it through.
                    return Ok(called_closure(closure_returning(
                        result_ty.clone(),
                        vec![statement(match_expression(
                            ident(body_name),
                            vec![
                                ok_arm,
                                match_arm(
                                    tuple_struct_pattern("Err", bind_pattern(&err)),
                                    block(vec![err_ident(ident(&err))]),
                                ),
                            ],
                        ))],
                    )));
                };
                let mut handler_stmts = vec![];
                if let Some(name) = &handler.name {
                    let rust = self.names.identifier(name)?;
                    handler_stmts.push(let_decl_typed(
                        &rust,
                        Some(self.ty(declared)?),
                        ident(&err),
                    ));
                }
                self.push_scope();
                if let (Some(name), Some(ex_ty)) = (&handler.name, handler.exception_type) {
                    self.scopes
                        .last_mut()
                        .context("scope")?
                        .insert(name.clone(), ex_ty);
                }
                self.in_try_closure = true;
                let lowered = self.statements(&handler.body);
                self.in_try_closure = outer_in_try;
                self.pop_scope();
                handler_stmts.extend(lowered?);
                handler_stmts.push(ok_none());
                match_arm(
                    tuple_struct_pattern("Err", bind_pattern(&err)),
                    block(handler_stmts),
                )
            }
            None => {
                let mut handlers_info: Vec<(ValueType, Option<String>, Vec<S>)> = vec![];
                let mut seen = HashSet::new();
                let mut catch_all: Option<Vec<S>> = None;
                for handler in handlers {
                    let mut handler_stmts = vec![];
                    self.push_scope();
                    if let (Some(name), Some(ex_ty)) = (&handler.name, handler.exception_type) {
                        self.scopes
                            .last_mut()
                            .context("scope")?
                            .insert(name.clone(), ex_ty);
                    }
                    self.in_try_closure = true;
                    let lowered = self.statements(&handler.body);
                    self.in_try_closure = outer_in_try;
                    self.pop_scope();
                    handler_stmts.extend(lowered?);
                    handler_stmts.push(ok_none());
                    if let Some(ex_ty) = handler.exception_type {
                        if !seen.insert(ex_ty) {
                            continue;
                        }
                        let binding = match &handler.name {
                            Some(name) => Some(self.names.identifier(name)?),
                            None => None,
                        };
                        handlers_info.push((ex_ty, binding, handler_stmts));
                    } else {
                        catch_all = Some(handler_stmts);
                        break;
                    }
                }
                for (ex_ty, _, _) in &handlers_info {
                    self.exception_variant(*ex_ty);
                }
                if handlers_info.is_empty() {
                    match_arm(
                        tuple_struct_pattern("Err", bind_pattern(&err)),
                        match catch_all {
                            Some(catch_all) => block(vec![statement(match_expression(
                                ident(&err),
                                vec![match_arm(tok("_"), block(catch_all))],
                            ))]),
                            None => block(vec![err_ident(ident(&err))]),
                        },
                    )
                } else if self
                    .externals
                    .is_some_and(|externals| externals.crate_name.is_some())
                    && !self.foreign_exceptions.borrow().is_empty()
                {
                    let current_alias = self
                        .externals
                        .and_then(|externals| externals.crate_name.clone())
                        .context("crate alias")?;
                    let (helpers, dispatch) = self.foreign_exception_dispatch(
                        &current_alias,
                        &err,
                        &handlers_info,
                        catch_all,
                        id,
                    )?;
                    dispatch_helpers.extend(helpers);
                    match_arm(
                        tuple_struct_pattern("Err", bind_pattern(&err)),
                        block(vec![statement(dispatch)]),
                    )
                } else {
                    let mut arms = vec![];
                    for (ex_ty, binding, handler_stmts) in &handlers_info {
                        let variant = exception_variant_name(*ex_ty);
                        let payload = match binding {
                            Some(name) => bind_pattern(name),
                            None => tok("_"),
                        };
                        let pattern = exception_variant_pattern(&variant, payload);
                        arms.push(match_arm(pattern, block(handler_stmts.clone())));
                    }
                    if let Some(catch_all) = catch_all {
                        arms.push(match_arm(tok("_"), block(catch_all)));
                    } else {
                        let other = self.names.fresh_local(&format!("__uast_other_{id}"));
                        arms.push(match_arm(
                            bind_pattern(&other),
                            block(vec![err_ident(ident(&other))]),
                        ));
                    }
                    let dispatch = statement(match_expression(ident(&err), arms));
                    match_arm(
                        tuple_struct_pattern("Err", bind_pattern(&err)),
                        block(vec![dispatch]),
                    )
                }
            }
        };
        let body = statement(match_expression(ident(body_name), vec![ok_arm, err_value]));
        let mut closure_body = dispatch_helpers;
        closure_body.push(body);
        Ok(called_closure(closure_returning(
            result_ty.clone(),
            closure_body,
        )))
    }

    /// Finds, in a foreign crate's nested exception graph, the first typed
    /// handler's payload and dispatches it. One shared extractor function per
    /// foreign crate and handler keeps the generated code linear in crates and
    /// handlers instead of expanding every path through a diamond graph.
    fn foreign_exception_dispatch(
        &self,
        current_alias: &str,
        err: &str,
        handlers: &[(ValueType, Option<String>, Vec<S>)],
        catch_all: Option<Vec<S>>,
        id: usize,
    ) -> Result<(Vec<S>, S)> {
        let externals = self.externals.context("foreign exception dispatch")?;
        let mut crates: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        crates.insert(current_alias.to_string());
        let mut pending = vec![current_alias.to_string()];
        while let Some(name) = pending.pop() {
            if let Some(children) = externals.exception_children.get(&name) {
                for child in children {
                    if crates.insert(child.clone()) {
                        pending.push(child.clone());
                    }
                }
            }
        }
        let crate_list: Vec<String> = crates.into_iter().collect();
        let crate_index: HashMap<&str, usize> = crate_list
            .iter()
            .enumerate()
            .map(|(index, name)| (name.as_str(), index))
            .collect();
        let helper_name = |crate_name: &str, handler_index: usize| -> String {
            let index = crate_index.get(crate_name).copied().unwrap_or(0);
            format!("__uast_find_{id}_{index}_{handler_index}")
        };
        let value_name = self.names.fresh_local("value");
        let found_name = self.names.fresh_local("found");
        let hop_name = self.names.fresh_local("hop");
        let other_name = self.names.fresh_local("other");
        let hit_name = |index: usize| self.names.fresh_local(&format!("__uast_hit_{id}_{index}"));
        let rest_name = |index: usize| self.names.fresh_local(&format!("__uast_rest_{id}_{index}"));
        let mut helpers = Vec::new();
        for crate_name in &crate_list {
            let alias = (crate_name != current_alias).then_some(crate_name.as_str());
            let error_type = match alias {
                Some(alias) => scoped_type(&[alias, "__UastException"]),
                None => S::leaf("type_identifier", "__UastException"),
            };
            let direct_types = externals.exception_types.get(crate_name);
            let children: Vec<String> = externals
                .exception_children
                .get(crate_name)
                .map(|children| {
                    children
                        .iter()
                        .filter(|child| *child != crate_name)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            for (handler_index, (ex_ty, _, _)) in handlers.iter().enumerate() {
                let payload_type = self.ty(*ex_ty)?;
                let return_type = result_type(payload_type, error_type.clone());
                let mut arms = Vec::new();
                let direct =
                    alias.is_none() || direct_types.is_some_and(|types| types.contains(ex_ty));
                if direct {
                    let variant = exception_variant_name(*ex_ty);
                    let pattern =
                        exception_variant_pattern_in(alias, &variant, bind_pattern(&found_name));
                    arms.push(match_arm(
                        pattern,
                        block(vec![ok_ident(ident(&found_name))]),
                    ));
                }
                for child in &children {
                    let child_helper = helper_name(child, handler_index);
                    let child_call = call(ident(&child_helper), vec![ident(&hop_name)]);
                    let wrapped = exception_variant_expr_in(
                        alias,
                        &foreign_exception_variant(child),
                        ident(&hop_name),
                    );
                    let nested_arms = vec![
                        match_arm(
                            tuple_struct_pattern("Ok", bind_pattern(&found_name)),
                            block(vec![ok_ident(ident(&found_name))]),
                        ),
                        match_arm(
                            tuple_struct_pattern("Err", bind_pattern(&hop_name)),
                            block(vec![err_ident(wrapped)]),
                        ),
                    ];
                    let body = block(vec![statement(match_expression(child_call, nested_arms))]);
                    let pattern = exception_variant_pattern_in(
                        alias,
                        &foreign_exception_variant(child),
                        bind_pattern(&hop_name),
                    );
                    arms.push(match_arm(pattern, body));
                }
                arms.push(match_arm(
                    bind_pattern(&other_name),
                    block(vec![err_ident(ident(&other_name))]),
                ));
                let body = block(vec![statement(match_expression(ident(&value_name), arms))]);
                let parameters = S::node(
                    "parameters",
                    vec![
                        tok("("),
                        S::node(
                            "parameter",
                            vec![
                                ident(&value_name).at("pattern"),
                                tok(":"),
                                error_type.clone().at("type"),
                            ],
                        ),
                        tok(")"),
                    ],
                );
                helpers.push(S::node(
                    "function_item",
                    vec![
                        tok("fn"),
                        S::leaf("identifier", helper_name(crate_name, handler_index)).at("name"),
                        parameters.at("parameters"),
                        tok("->"),
                        return_type.at("return_type"),
                        body.at("body"),
                    ],
                ));
            }
        }
        let mut built: Option<S> = None;
        for index in (0..handlers.len()).rev() {
            let (ex_ty, binding, handler_stmts) = &handlers[index];
            let input = if index == 0 {
                ident(err)
            } else {
                ident(&rest_name(index - 1))
            };
            let helper = helper_name(current_alias, index);
            let call = call(ident(&helper), vec![input]);
            let hit = hit_name(index);
            let rest = rest_name(index);
            let mut ok_stmts = vec![];
            let ok_pattern = match binding {
                Some(binding) => {
                    ok_stmts.push(let_decl_typed(binding, Some(self.ty(*ex_ty)?), ident(&hit)));
                    ok_stmts.extend(handler_stmts.iter().cloned());
                    tuple_struct_pattern("Ok", bind_pattern(&hit))
                }
                None => {
                    ok_stmts.extend(handler_stmts.iter().cloned());
                    tuple_struct_pattern("Ok", tok("_"))
                }
            };
            let ok_arm = match_arm(ok_pattern, block(ok_stmts));
            let err_arm = if let Some(next) = built.take() {
                match_arm(
                    tuple_struct_pattern("Err", bind_pattern(&rest)),
                    block(vec![statement(next)]),
                )
            } else if let Some(catch_all) = catch_all.as_ref() {
                match_arm(
                    tuple_struct_pattern("Err", bind_pattern(&rest)),
                    block(catch_all.clone()),
                )
            } else {
                match_arm(
                    tuple_struct_pattern("Err", bind_pattern(&rest)),
                    block(vec![err_ident(ident(&rest))]),
                )
            };
            built = Some(match_expression(call, vec![ok_arm, err_arm]));
        }
        let dispatch = built.context("exception dispatch handlers")?;
        Ok((helpers, dispatch))
    }

    /// Lowers [`Statement::Select`] over channel arms: each arm's channel is
    /// evaluated and bound once, in arm order, only when no earlier arm was
    /// ready; the first ready arm runs and stops the select. A send arm checks
    /// a bounded channel's vacancy before evaluating its payload, so a payload
    /// side effect runs only when the arm is chosen; with no ready arm the
    /// default runs, and with no default the select does nothing, as uast-eval
    /// does.
    fn lower_select(
        &mut self,
        arms: &[uast_semantic::SelectArm],
        default_body: Option<&[Statement]>,
    ) -> Result<S> {
        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let done_name = format!("__uast_select_done_{id}");
        let mut checks = vec![];
        for (index, arm) in arms.iter().enumerate() {
            let cty = self.type_of(&arm.channel)?;
            let (element, capacity) = match cty {
                ValueType::Aggregate(tid) | ValueType::Reference(tid) => {
                    match self.definition(tid)? {
                        TypeDefinition::Channel { element, capacity } => (*element, *capacity),
                        _ => bail!("{cty:?} is not a Channel"),
                    }
                }
                _ => bail!("{cty:?} is not a Channel"),
            };
            let channel_name = format!("__uast_select_channel_{id}_{index}");
            let channel_decl = let_decl_typed(
                &channel_name,
                None,
                shared_ref(self.expression(&arm.channel)?),
            );
            let channel = ident(&channel_name);
            let recv_name = format!("__uast_select_recv_{id}_{index}");
            self.push_scope();
            let binding_decl = if arm.send_value.is_none() {
                if let Some(binding) = &arm.binding {
                    self.scopes
                        .last_mut()
                        .context("scope")?
                        .insert(binding.clone(), element);
                    let rust = self.names.identifier(binding)?;
                    Some(let_decl_typed(
                        &rust,
                        Some(self.ty(element)?),
                        method(ident(&recv_name), "unwrap", vec![]),
                    ))
                } else {
                    None
                }
            } else {
                None
            };
            let lowered = self.statements(&arm.body)?;
            self.pop_scope();
            let done = statement(S::node(
                "assignment_expression",
                vec![
                    ident(&done_name).at("left"),
                    tok("="),
                    S::node("boolean_literal", vec![tok("true")]).at("right"),
                ],
            ));
            let not_done = S::node(
                "unary_expression",
                vec![tok("!"), operand(ident(&done_name))],
            );
            let arm_block = if let Some(send_value) = &arm.send_value {
                match capacity {
                    None => {
                        let send = method(
                            tuple_field(channel, 0),
                            "send",
                            vec![self.expression(send_value)?],
                        );
                        let mut block_stmts =
                            vec![statement(method(send, "unwrap_or", vec![unit_expr()]))];
                        block_stmts.extend(lowered);
                        block_stmts.push(done);
                        block_stmts
                    }
                    Some(capacity) => {
                        let room = if capacity == 0 {
                            S::node("boolean_literal", vec![tok("true")])
                        } else {
                            binary_node(
                                method(
                                    tuple_field(channel.clone(), 2),
                                    "load",
                                    vec![ordering_node(uast_semantic::MemoryOrdering::SeqCst)],
                                ),
                                "<",
                                integer(&capacity.to_string(), "usize"),
                            )
                        };
                        let sent_name = format!("__uast_select_send_{id}_{index}");
                        let sent = ident(&sent_name);
                        let send = method(
                            tuple_field(channel.clone(), 0),
                            "try_send",
                            vec![self.expression(send_value)?],
                        );
                        let mut sent_body = vec![statement(method(
                            tuple_field(channel, 2),
                            "fetch_add",
                            vec![
                                integer("1", "usize"),
                                ordering_node(uast_semantic::MemoryOrdering::SeqCst),
                            ],
                        ))];
                        sent_body.extend(lowered);
                        sent_body.push(done);
                        vec![statement(if_expr(
                            room,
                            block(vec![
                                let_decl_typed(&sent_name, None, send),
                                statement(if_expr(
                                    method(sent, "is_ok", vec![]),
                                    block(sent_body),
                                    None,
                                )),
                            ]),
                            None,
                        ))]
                    }
                }
            } else {
                let received = method(tuple_field(channel.clone(), 1), "try_recv", vec![]);
                let mut got = Vec::new();
                if capacity.is_some() {
                    got.push(statement(method(
                        tuple_field(channel, 2),
                        "fetch_sub",
                        vec![
                            integer("1", "usize"),
                            ordering_node(uast_semantic::MemoryOrdering::SeqCst),
                        ],
                    )));
                }
                got.extend(binding_decl);
                got.extend(lowered);
                got.push(done);
                vec![
                    let_decl_typed(&recv_name, None, received),
                    statement(if_expr(
                        method(ident(&recv_name), "is_ok", vec![]),
                        block(got),
                        None,
                    )),
                ]
            };
            let mut guarded = vec![channel_decl];
            guarded.extend(arm_block);
            checks.push(statement(if_expr(not_done, block(guarded), None)));
        }
        let mut statements = vec![let_decl_typed(
            &done_name,
            None,
            S::node("boolean_literal", vec![tok("false")]),
        )];
        statements.extend(checks);
        if let Some(default) = default_body {
            let body = self.statements(default)?;
            let not_done = S::node(
                "unary_expression",
                vec![tok("!"), operand(ident(&done_name))],
            );
            statements.push(statement(if_expr(not_done, block(body), None)));
        }
        Ok(statement(block(statements)))
    }

    /// Lowers a volatile store preserving explicit [`ByteOrder`] on multi-byte
    /// scalars without splitting a single hardware-width volatile write.
    fn lower_volatile_store(
        &self,
        address: S,
        value: S,
        ty: ValueType,
        order: Option<ByteOrder>,
    ) -> Result<S> {
        let Some(ord) = order else {
            let target = super::aggregates::cast_pointer(address, self.ty(ty)?);
            return Ok(statement(unsafe_block(call(
                scoped(&["std", "ptr", "write_volatile"]),
                vec![target, value],
            ))));
        };
        let to_ord = match ord {
            ByteOrder::Little => "to_le",
            ByteOrder::Big => "to_be",
        };
        match ty {
            ValueType::Fixed { .. } => {
                let target = super::aggregates::cast_pointer(address, self.ty(ty)?);
                let ordered = method(value, to_ord, vec![]);
                Ok(statement(unsafe_block(call(
                    scoped(&["std", "ptr", "write_volatile"]),
                    vec![target, ordered],
                ))))
            }
            ValueType::Pointer => {
                let target =
                    super::aggregates::cast_pointer(address, S::leaf("primitive_type", "usize"));
                let as_usize = cast(value, S::leaf("primitive_type", "usize"));
                let ordered = method(as_usize, to_ord, vec![]);
                Ok(statement(unsafe_block(call(
                    scoped(&["std", "ptr", "write_volatile"]),
                    vec![target, ordered],
                ))))
            }
            ValueType::Float32 => {
                let target =
                    super::aggregates::cast_pointer(address, S::leaf("primitive_type", "u32"));
                let bits = method(method(value, "to_bits", vec![]), to_ord, vec![]);
                Ok(statement(unsafe_block(call(
                    scoped(&["std", "ptr", "write_volatile"]),
                    vec![target, bits],
                ))))
            }
            ValueType::Float => {
                let target =
                    super::aggregates::cast_pointer(address, S::leaf("primitive_type", "u64"));
                let bits = method(method(value, "to_bits", vec![]), to_ord, vec![]);
                Ok(statement(unsafe_block(call(
                    scoped(&["std", "ptr", "write_volatile"]),
                    vec![target, bits],
                ))))
            }
            _ => {
                if matches!(ord, ByteOrder::Big) {
                    match ty {
                        ValueType::Vector { .. } => {
                            bail!("a vector stored in big-endian order has no Rust form here")
                        }
                        ValueType::Aggregate(_) => {
                            bail!(
                                "a record or array stored in big-endian order has no Rust form here"
                            )
                        }
                        _ => {}
                    }
                }
                let target = super::aggregates::cast_pointer(address, self.ty(ty)?);
                Ok(statement(unsafe_block(call(
                    scoped(&["std", "ptr", "write_volatile"]),
                    vec![target, value],
                ))))
            }
        }
    }

    /// Lowers a volatile load preserving explicit [`ByteOrder`] on multi-byte
    /// scalars without splitting a single hardware-width volatile read.
    fn lower_volatile_load(
        &self,
        address: S,
        ty: ValueType,
        order: Option<ByteOrder>,
    ) -> Result<S> {
        let Some(ord) = order else {
            let target = super::aggregates::cast_pointer(address, self.ty(ty)?);
            return Ok(unsafe_block(call(
                scoped(&["std", "ptr", "read_volatile"]),
                vec![target],
            )));
        };
        let from_ord = match ord {
            ByteOrder::Little => "from_le",
            ByteOrder::Big => "from_be",
        };
        match ty {
            ValueType::Fixed { bits, signedness } => {
                let prim = primitive(bits, signedness)?;
                let target =
                    super::aggregates::cast_pointer(address, S::leaf("primitive_type", &prim));
                let raw =
                    unsafe_block(call(scoped(&["std", "ptr", "read_volatile"]), vec![target]));
                Ok(call(scoped(&[prim.as_str(), from_ord]), vec![raw]))
            }
            ValueType::Pointer => {
                let target =
                    super::aggregates::cast_pointer(address, S::leaf("primitive_type", "usize"));
                let raw =
                    unsafe_block(call(scoped(&["std", "ptr", "read_volatile"]), vec![target]));
                let ordered = call(scoped(&["usize", from_ord]), vec![raw]);
                Ok(cast(ordered, self.ty(ValueType::Pointer)?))
            }
            ValueType::Float32 => {
                let target =
                    super::aggregates::cast_pointer(address, S::leaf("primitive_type", "u32"));
                let raw =
                    unsafe_block(call(scoped(&["std", "ptr", "read_volatile"]), vec![target]));
                let ordered = call(scoped(&["u32", from_ord]), vec![raw]);
                Ok(call(scoped(&["f32", "from_bits"]), vec![ordered]))
            }
            ValueType::Float => {
                let target =
                    super::aggregates::cast_pointer(address, S::leaf("primitive_type", "u64"));
                let raw =
                    unsafe_block(call(scoped(&["std", "ptr", "read_volatile"]), vec![target]));
                let ordered = call(scoped(&["u64", from_ord]), vec![raw]);
                Ok(call(scoped(&["f64", "from_bits"]), vec![ordered]))
            }
            _ => {
                if matches!(ord, ByteOrder::Big) {
                    match ty {
                        ValueType::Vector { .. } => {
                            bail!("a vector loaded in big-endian order has no Rust form here")
                        }
                        ValueType::Aggregate(_) => {
                            bail!(
                                "a record or array loaded in big-endian order has no Rust form here"
                            )
                        }
                        _ => {}
                    }
                }
                let target = super::aggregates::cast_pointer(address, self.ty(ty)?);
                Ok(unsafe_block(call(
                    scoped(&["std", "ptr", "read_volatile"]),
                    vec![target],
                )))
            }
        }
    }

    /// Whether executing `stmts` may raise an exception (`TypedRaise`, `Raise`,
    /// an indirect call, or a transitive call to a function that may raise).
    pub(crate) fn may_raise(&self, stmts: &[Statement]) -> bool {
        fn expr_may_raise(e: &Expression, raising_fns: &HashSet<&str>) -> bool {
            match &e.kind {
                K::Call {
                    function,
                    arguments,
                } => {
                    raising_fns.contains(function.as_str())
                        || arguments.iter().any(|a| expr_may_raise(a, raising_fns))
                }
                K::CallValue { .. } | K::CallAddress { .. } | K::Invoke { .. } => true,
                K::Binary { left, right, .. } | K::CheckedBinary { left, right, .. } => {
                    expr_may_raise(left, raising_fns) || expr_may_raise(right, raising_fns)
                }
                K::Unary { operand, .. } | K::CheckedUnary { operand, .. } => {
                    expr_may_raise(operand, raising_fns)
                }
                K::Convert { value, .. }
                | K::Field { value, .. }
                | K::Length { value, .. }
                | K::Own { value, .. }
                | K::Some { value, .. }
                | K::Share { value, .. }
                | K::CellNew { value, .. }
                | K::IsInstance { value, .. }
                | K::Downcast { value, .. }
                | K::Yield { value } => expr_may_raise(value, raising_fns),
                K::Target { reference }
                | K::CloneRef { reference }
                | K::Downgrade { reference, .. }
                | K::Upgrade { reference, .. } => expr_may_raise(reference, raising_fns),
                K::Load { address, .. } | K::VolatileLoad { address, .. } => {
                    expr_may_raise(address, raising_fns)
                }
                K::Index { value, index } => {
                    expr_may_raise(value, raising_fns) || expr_may_raise(index, raising_fns)
                }
                K::Record { fields, .. } | K::New { fields, .. } | K::Variant { fields, .. } => {
                    fields.iter().any(|(_, v)| expr_may_raise(v, raising_fns))
                }
                K::Array { elements, .. } => {
                    elements.iter().any(|(_, v)| expr_may_raise(v, raising_fns))
                }
                K::Sequence { elements, .. }
                | K::Tuple { elements }
                | K::TypedTuple { elements, .. }
                | K::SetLiteral { elements, .. } => {
                    elements.iter().any(|v| expr_may_raise(v, raising_fns))
                }
                K::TypedMap { entries, .. } | K::Map { entries } => entries
                    .iter()
                    .any(|(k, v)| expr_may_raise(k, raising_fns) || expr_may_raise(v, raising_fns)),
                K::CellGet { cell } => expr_may_raise(cell, raising_fns),
                K::CellSet { cell, value } => {
                    expr_may_raise(cell, raising_fns) || expr_may_raise(value, raising_fns)
                }
                K::MapGet { map, key, .. } => {
                    expr_may_raise(map, raising_fns) || expr_may_raise(key, raising_fns)
                }
                K::MapContains { container, key } => {
                    expr_may_raise(container, raising_fns) || expr_may_raise(key, raising_fns)
                }
                K::ContainerLen { container, .. } => expr_may_raise(container, raising_fns),
                K::Send { channel, value } => {
                    expr_may_raise(channel, raising_fns) || expr_may_raise(value, raising_fns)
                }
                K::Receive { channel, .. } => expr_may_raise(channel, raising_fns),
                K::Await { future } => expr_may_raise(future, raising_fns),
                K::Join { handle } => expr_may_raise(handle, raising_fns),
                K::Spawn {
                    callee, arguments, ..
                } => {
                    expr_may_raise(callee, raising_fns)
                        || arguments.iter().any(|a| expr_may_raise(a, raising_fns))
                }
                K::Repeat { value, count, .. } | K::Resize { value, count, .. } => {
                    expr_may_raise(value, raising_fns) || expr_may_raise(count, raising_fns)
                }
                K::Conditional {
                    condition,
                    then_value,
                    else_value,
                } => {
                    expr_may_raise(condition, raising_fns)
                        || expr_may_raise(then_value, raising_fns)
                        || expr_may_raise(else_value, raising_fns)
                }
                _ => false,
            }
        }
        fn stmts_may_raise(stmts: &[Statement], raising_fns: &HashSet<&str>) -> bool {
            for s in stmts {
                let raises = match s {
                    Statement::TypedRaise { .. } | Statement::Raise { .. } => true,
                    Statement::Let { value, .. }
                    | Statement::Assign { value, .. }
                    | Statement::Evaluate { value }
                    | Statement::Return { value } => expr_may_raise(value, raising_fns),
                    Statement::Set { value, .. }
                    | Statement::Store { value, .. }
                    | Statement::VolatileStore { value, .. } => expr_may_raise(value, raising_fns),
                    Statement::Push { list, value } | Statement::SetInsert { set: list, value } => {
                        expr_may_raise(list, raising_fns) || expr_may_raise(value, raising_fns)
                    }
                    Statement::MapInsert { map, key, value } => {
                        expr_may_raise(map, raising_fns)
                            || expr_may_raise(key, raising_fns)
                            || expr_may_raise(value, raising_fns)
                    }
                    Statement::ContainerRemove { container, key }
                    | Statement::Remove { container, key } => {
                        expr_may_raise(container, raising_fns) || expr_may_raise(key, raising_fns)
                    }
                    Statement::If {
                        condition,
                        then_body,
                        else_body,
                    } => {
                        expr_may_raise(condition, raising_fns)
                            || stmts_may_raise(then_body, raising_fns)
                            || stmts_may_raise(else_body, raising_fns)
                    }
                    Statement::While {
                        condition, body, ..
                    } => {
                        expr_may_raise(condition, raising_fns) || stmts_may_raise(body, raising_fns)
                    }
                    Statement::ForEach { iterable, body, .. } => {
                        expr_may_raise(iterable, raising_fns) || stmts_may_raise(body, raising_fns)
                    }
                    Statement::Match { scrutinee, arms } => {
                        expr_may_raise(scrutinee, raising_fns)
                            || arms.iter().any(|a| {
                                a.guard
                                    .as_ref()
                                    .is_some_and(|g| expr_may_raise(g, raising_fns))
                                    || stmts_may_raise(&a.body, raising_fns)
                            })
                    }
                    Statement::Defer { body } => stmts_may_raise(body, raising_fns),
                    Statement::TypedTry {
                        body,
                        handlers,
                        finally_body,
                    } => {
                        let has_catch_all = handlers.iter().any(|h| h.exception_type.is_none());
                        (!has_catch_all && stmts_may_raise(body, raising_fns))
                            || handlers
                                .iter()
                                .any(|h| stmts_may_raise(&h.body, raising_fns))
                            || stmts_may_raise(finally_body, raising_fns)
                    }
                    Statement::Try {
                        body,
                        handlers,
                        else_body,
                        finally_body,
                    } => {
                        stmts_may_raise(body, raising_fns)
                            || handlers
                                .iter()
                                .any(|h| stmts_may_raise(&h.body, raising_fns))
                            || stmts_may_raise(else_body, raising_fns)
                            || stmts_may_raise(finally_body, raising_fns)
                    }
                    Statement::Select { arms, default_body } => {
                        arms.iter().any(|a| stmts_may_raise(&a.body, raising_fns))
                            || default_body
                                .as_deref()
                                .is_some_and(|d| stmts_may_raise(d, raising_fns))
                    }
                    _ => false,
                };
                if raises {
                    return true;
                }
            }
            false
        }
        // Compute fixed point of functions in `self.program` that may raise.
        let mut raising: HashSet<&str> = HashSet::new();
        loop {
            let mut changed = false;
            for f in &self.program.functions {
                if !raising.contains(f.name.as_str()) && stmts_may_raise(&f.body, &raising) {
                    raising.insert(f.name.as_str());
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        stmts_may_raise(stmts, &raising)
    }
}

/// Whether `stmts` contains a `Break` or `Continue` targeting a loop outside
/// `stmts` (or a `Return` when `forbid_return` is true).
pub(crate) fn has_unenclosed_control_flow(stmts: &[Statement], forbid_return: bool) -> bool {
    fn walk(
        stmts: &[Statement],
        loop_labels: &mut Vec<Option<String>>,
        forbid_return: bool,
    ) -> bool {
        for s in stmts {
            let found = match s {
                Statement::Return { .. } => forbid_return,
                Statement::Break { label } | Statement::Continue { label } => {
                    let in_local_loop = match label {
                        None => !loop_labels.is_empty(),
                        Some(l) => loop_labels.iter().any(|k| k.as_deref() == Some(l.as_str())),
                    };
                    !in_local_loop
                }
                Statement::While { body, label, .. } | Statement::ForEach { body, label, .. } => {
                    loop_labels.push(label.clone());
                    let found = walk(body, loop_labels, forbid_return);
                    loop_labels.pop();
                    found
                }
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    walk(then_body, loop_labels, forbid_return)
                        || walk(else_body, loop_labels, forbid_return)
                }
                Statement::Match { arms, .. } => arms
                    .iter()
                    .any(|a| walk(&a.body, loop_labels, forbid_return)),
                Statement::Defer { body } => walk(body, loop_labels, true),
                Statement::TypedTry {
                    body,
                    handlers,
                    finally_body,
                } => {
                    walk(body, loop_labels, forbid_return)
                        || handlers
                            .iter()
                            .any(|h| walk(&h.body, loop_labels, forbid_return))
                        || walk(finally_body, loop_labels, forbid_return)
                }
                Statement::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    walk(body, loop_labels, forbid_return)
                        || handlers
                            .iter()
                            .any(|h| walk(&h.body, loop_labels, forbid_return))
                        || walk(else_body, loop_labels, forbid_return)
                        || walk(finally_body, loop_labels, forbid_return)
                }
                Statement::Select { arms, default_body } => {
                    arms.iter()
                        .any(|a| walk(&a.body, loop_labels, forbid_return))
                        || default_body
                            .as_deref()
                            .is_some_and(|d| walk(d, loop_labels, forbid_return))
                }
                _ => false,
            };
            if found {
                return true;
            }
        }
        false
    }
    walk(stmts, &mut Vec::new(), forbid_return)
}

/// Collects outer variable names read and mutated by `stmts` (excluding bindings
/// introduced inside `stmts` itself).
pub(crate) fn collect_block_rw(
    program: &Program,
    stmts: &[Statement],
    locals: &mut HashSet<String>,
    reads: &mut HashSet<String>,
    writes: &mut HashSet<String>,
) {
    fn visit_expr(
        program: &Program,
        e: &Expression,
        locals: &HashSet<String>,
        reads: &mut HashSet<String>,
        writes: &mut HashSet<String>,
    ) {
        match &e.kind {
            K::Name(n) => {
                if !locals.contains(n) {
                    reads.insert(n.clone());
                }
            }
            K::Literal(_) | K::Zero(_) | K::Text { .. } | K::FunctionAddress { .. } => {}
            K::None { .. } | K::ChannelNew { .. } | K::Import { .. } => {}
            K::Binary { left, right, .. } | K::CheckedBinary { left, right, .. } => {
                visit_expr(program, left, locals, reads, writes);
                visit_expr(program, right, locals, reads, writes);
            }
            K::Unary { operand, .. } | K::CheckedUnary { operand, .. } => {
                visit_expr(program, operand, locals, reads, writes);
            }
            K::Call { arguments, .. } => {
                for a in arguments {
                    visit_expr(program, a, locals, reads, writes);
                }
            }
            K::CallAddress {
                address, arguments, ..
            } => {
                visit_expr(program, address, locals, reads, writes);
                for a in arguments {
                    visit_expr(program, a, locals, reads, writes);
                }
            }
            K::Convert { value, .. }
            | K::Field { value, .. }
            | K::Length { value, .. }
            | K::Own { value, .. }
            | K::Some { value, .. }
            | K::Share { value, .. }
            | K::CellNew { value, .. }
            | K::IsInstance { value, .. }
            | K::Downcast { value, .. }
            | K::Yield { value } => visit_expr(program, value, locals, reads, writes),
            K::Target { reference }
            | K::CloneRef { reference }
            | K::Downgrade { reference, .. }
            | K::Upgrade { reference, .. } => visit_expr(program, reference, locals, reads, writes),
            K::Load { address, .. } | K::VolatileLoad { address, .. } => {
                visit_expr(program, address, locals, reads, writes);
            }
            K::Index { value, index } => {
                visit_expr(program, value, locals, reads, writes);
                visit_expr(program, index, locals, reads, writes);
            }
            K::New { fields, .. } | K::Record { fields, .. } | K::Variant { fields, .. } => {
                for (_, v) in fields {
                    visit_expr(program, v, locals, reads, writes);
                }
            }
            K::Sequence { elements, .. }
            | K::Tuple { elements }
            | K::TypedTuple { elements, .. }
            | K::SetLiteral { elements, .. } => {
                for v in elements {
                    visit_expr(program, v, locals, reads, writes);
                }
            }
            K::Array { elements, .. } => {
                for (_, v) in elements {
                    visit_expr(program, v, locals, reads, writes);
                }
            }
            K::Repeat { value, count, .. } => {
                visit_expr(program, value, locals, reads, writes);
                visit_expr(program, count, locals, reads, writes);
            }
            K::Resize {
                place,
                value,
                count,
            } => {
                if !locals.contains(&place.root) {
                    writes.insert(place.root.clone());
                }
                visit_place_indices(program, place, locals, reads, writes);
                visit_expr(program, value, locals, reads, writes);
                visit_expr(program, count, locals, reads, writes);
            }
            K::Borrow { place, value_type } => {
                let mutable = matches!(
                    value_type,
                    ValueType::Reference(id)
                        if matches!(
                            program.types.get(id.0 as usize),
                            Some(TypeDefinition::Access { hold, .. }) if hold.writes()
                        )
                );
                if !locals.contains(&place.root) {
                    if mutable {
                        writes.insert(place.root.clone());
                    } else {
                        reads.insert(place.root.clone());
                    }
                }
                visit_place_indices(program, place, locals, reads, writes);
            }
            K::Move { place } | K::Address(place) => {
                if !locals.contains(&place.root) {
                    writes.insert(place.root.clone());
                }
                visit_place_indices(program, place, locals, reads, writes);
            }
            K::Measure { place, .. } | K::Count { place, .. } | K::Duplicate { place, .. } => {
                if !locals.contains(&place.root) {
                    reads.insert(place.root.clone());
                }
                visit_place_indices(program, place, locals, reads, writes);
            }
            K::Closure { captures, .. } => {
                for c in captures {
                    if !locals.contains(&c.name) {
                        if matches!(c.mode, uast_semantic::CaptureMode::ByMutBorrow) {
                            writes.insert(c.name.clone());
                        } else {
                            reads.insert(c.name.clone());
                        }
                    }
                }
            }
            K::CallValue { callee, arguments }
            | K::Spawn {
                callee, arguments, ..
            } => {
                visit_expr(program, callee, locals, reads, writes);
                for a in arguments {
                    visit_expr(program, a, locals, reads, writes);
                }
            }
            K::CellGet { cell } => visit_expr(program, cell, locals, reads, writes),
            K::CellSet { cell, value } => {
                visit_expr(program, cell, locals, reads, writes);
                visit_expr(program, value, locals, reads, writes);
            }
            K::Await { future } => visit_expr(program, future, locals, reads, writes),
            K::Atomic {
                address,
                value,
                expected,
                ..
            } => {
                visit_expr(program, address, locals, reads, writes);
                if let Some(v) = value {
                    visit_expr(program, v, locals, reads, writes);
                }
                if let Some(v) = expected {
                    visit_expr(program, v, locals, reads, writes);
                }
            }
            K::Join { handle } => visit_expr(program, handle, locals, reads, writes),
            K::Send { channel, value } => {
                visit_expr(program, channel, locals, reads, writes);
                visit_expr(program, value, locals, reads, writes);
            }
            K::Receive { channel, .. } => visit_expr(program, channel, locals, reads, writes),
            K::Map { entries } | K::TypedMap { entries, .. } => {
                for (k, v) in entries {
                    visit_expr(program, k, locals, reads, writes);
                    visit_expr(program, v, locals, reads, writes);
                }
            }
            K::MapGet { map, key, .. } => {
                visit_expr(program, map, locals, reads, writes);
                visit_expr(program, key, locals, reads, writes);
            }
            K::MapContains { container, key } => {
                visit_expr(program, container, locals, reads, writes);
                visit_expr(program, key, locals, reads, writes);
            }
            K::ContainerLen { container, .. } => {
                visit_expr(program, container, locals, reads, writes)
            }
            K::Conditional {
                condition,
                then_value,
                else_value,
            } => {
                visit_expr(program, condition, locals, reads, writes);
                visit_expr(program, then_value, locals, reads, writes);
                visit_expr(program, else_value, locals, reads, writes);
            }
            K::Slice {
                value,
                start,
                stop,
                step,
            } => {
                visit_expr(program, value, locals, reads, writes);
                if let Some(s) = start {
                    visit_expr(program, s, locals, reads, writes);
                }
                if let Some(s) = stop {
                    visit_expr(program, s, locals, reads, writes);
                }
                if let Some(s) = step {
                    visit_expr(program, s, locals, reads, writes);
                }
            }
            K::Assign { name, value } => {
                if !locals.contains(name) {
                    writes.insert(name.clone());
                }
                visit_expr(program, value, locals, reads, writes);
            }
            K::Bound { name } => {
                if !locals.contains(name) {
                    reads.insert(name.clone());
                }
            }
            K::Invoke {
                callee, arguments, ..
            } => {
                visit_expr(program, callee, locals, reads, writes);
                for a in arguments {
                    match a {
                        uast_semantic::Argument::Positional(e)
                        | uast_semantic::Argument::Keyword(_, e)
                        | uast_semantic::Argument::Spread(e)
                        | uast_semantic::Argument::SpreadKeywords(e) => {
                            visit_expr(program, e, locals, reads, writes);
                        }
                    }
                }
            }
            K::Function { .. } | K::Namespace { .. } => {}
            K::Class { bases, .. } => {
                for b in bases {
                    visit_expr(program, b, locals, reads, writes);
                }
            }
        }
    }

    fn visit_place_indices(
        program: &Program,
        place: &uast_semantic::Place,
        locals: &HashSet<String>,
        reads: &mut HashSet<String>,
        writes: &mut HashSet<String>,
    ) {
        for step in &place.path {
            if let uast_semantic::Projection::Index(idx) = step {
                visit_expr(program, idx, locals, reads, writes);
            }
        }
    }

    fn visit_pattern(pat: &uast_semantic::Pattern, locals: &mut HashSet<String>) {
        match pat {
            uast_semantic::Pattern::Binding(n) => {
                locals.insert(n.clone());
            }
            uast_semantic::Pattern::Variant { bindings, .. } => {
                for (_, p) in bindings {
                    visit_pattern(p, locals);
                }
            }
            uast_semantic::Pattern::Some(p) => visit_pattern(p, locals),
            uast_semantic::Pattern::Tuple(ps) | uast_semantic::Pattern::Or(ps) => {
                for p in ps {
                    visit_pattern(p, locals);
                }
            }
            uast_semantic::Pattern::Wildcard
            | uast_semantic::Pattern::Literal(_)
            | uast_semantic::Pattern::Range { .. }
            | uast_semantic::Pattern::None => {}
        }
    }

    let mut inner_locals = locals.clone();
    for s in stmts {
        match s {
            Statement::Let { name, value, .. } => {
                visit_expr(program, value, &inner_locals, reads, writes);
                inner_locals.insert(name.clone());
            }
            Statement::Assign { name, value, .. } => {
                if !inner_locals.contains(name) {
                    writes.insert(name.clone());
                }
                visit_expr(program, value, &inner_locals, reads, writes);
            }
            Statement::Set { place, value, .. } => {
                if !inner_locals.contains(&place.root) {
                    writes.insert(place.root.clone());
                }
                visit_place_indices(program, place, &inner_locals, reads, writes);
                visit_expr(program, value, &inner_locals, reads, writes);
            }
            Statement::Push { list, value } => {
                if let K::Name(n) = &list.kind
                    && !inner_locals.contains(n)
                {
                    writes.insert(n.clone());
                }
                visit_expr(program, list, &inner_locals, reads, writes);
                visit_expr(program, value, &inner_locals, reads, writes);
            }
            Statement::MapInsert { map, key, value } => {
                if let K::Name(n) = &map.kind
                    && !inner_locals.contains(n)
                {
                    writes.insert(n.clone());
                }
                visit_expr(program, map, &inner_locals, reads, writes);
                visit_expr(program, key, &inner_locals, reads, writes);
                visit_expr(program, value, &inner_locals, reads, writes);
            }
            Statement::SetInsert { set, value } => {
                if let K::Name(n) = &set.kind
                    && !inner_locals.contains(n)
                {
                    writes.insert(n.clone());
                }
                visit_expr(program, set, &inner_locals, reads, writes);
                visit_expr(program, value, &inner_locals, reads, writes);
            }
            Statement::ContainerRemove { container, key }
            | Statement::Remove { container, key } => {
                if let K::Name(n) = &container.kind
                    && !inner_locals.contains(n)
                {
                    writes.insert(n.clone());
                }
                visit_expr(program, container, &inner_locals, reads, writes);
                visit_expr(program, key, &inner_locals, reads, writes);
            }
            Statement::Evaluate { value }
            | Statement::Return { value }
            | Statement::TypedRaise { value } => {
                visit_expr(program, value, &inner_locals, reads, writes);
            }
            Statement::Store { address, value, .. }
            | Statement::VolatileStore { address, value, .. } => {
                visit_expr(program, address, &inner_locals, reads, writes);
                visit_expr(program, value, &inner_locals, reads, writes);
            }
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                visit_expr(program, condition, &inner_locals, reads, writes);
                collect_block_rw(program, then_body, &mut inner_locals.clone(), reads, writes);
                collect_block_rw(program, else_body, &mut inner_locals.clone(), reads, writes);
            }
            Statement::While {
                condition, body, ..
            } => {
                visit_expr(program, condition, &inner_locals, reads, writes);
                collect_block_rw(program, body, &mut inner_locals.clone(), reads, writes);
            }
            Statement::ForEach {
                name,
                iterable,
                body,
                ..
            } => {
                visit_expr(program, iterable, &inner_locals, reads, writes);
                let mut loop_locals = inner_locals.clone();
                loop_locals.insert(name.clone());
                collect_block_rw(program, body, &mut loop_locals, reads, writes);
            }
            Statement::Match { scrutinee, arms } => {
                visit_expr(program, scrutinee, &inner_locals, reads, writes);
                for arm in arms {
                    let mut arm_locals = inner_locals.clone();
                    visit_pattern(&arm.pattern, &mut arm_locals);
                    if let Some(g) = &arm.guard {
                        visit_expr(program, g, &arm_locals, reads, writes);
                    }
                    collect_block_rw(program, &arm.body, &mut arm_locals, reads, writes);
                }
            }
            Statement::Defer { body } => {
                collect_block_rw(program, body, &mut inner_locals.clone(), reads, writes);
            }
            Statement::TypedTry {
                body,
                handlers,
                finally_body,
            } => {
                collect_block_rw(program, body, &mut inner_locals.clone(), reads, writes);
                for h in handlers {
                    let mut h_locals = inner_locals.clone();
                    if let Some(n) = &h.name {
                        h_locals.insert(n.clone());
                    }
                    collect_block_rw(program, &h.body, &mut h_locals, reads, writes);
                }
                collect_block_rw(
                    program,
                    finally_body,
                    &mut inner_locals.clone(),
                    reads,
                    writes,
                );
            }
            Statement::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => {
                collect_block_rw(program, body, &mut inner_locals.clone(), reads, writes);
                for h in handlers {
                    let mut h_locals = inner_locals.clone();
                    if let Some(n) = &h.name {
                        h_locals.insert(n.clone());
                    }
                    collect_block_rw(program, &h.body, &mut h_locals, reads, writes);
                }
                collect_block_rw(program, else_body, &mut inner_locals.clone(), reads, writes);
                collect_block_rw(
                    program,
                    finally_body,
                    &mut inner_locals.clone(),
                    reads,
                    writes,
                );
            }
            Statement::Select { arms, default_body } => {
                for arm in arms {
                    visit_expr(program, &arm.channel, &inner_locals, reads, writes);
                    if let Some(sv) = &arm.send_value {
                        visit_expr(program, sv, &inner_locals, reads, writes);
                    }
                    let mut arm_locals = inner_locals.clone();
                    if let Some(b) = &arm.binding {
                        arm_locals.insert(b.clone());
                    }
                    collect_block_rw(program, &arm.body, &mut arm_locals, reads, writes);
                }
                if let Some(d) = default_body {
                    collect_block_rw(program, d, &mut inner_locals.clone(), reads, writes);
                }
            }
            Statement::Print { values } => {
                for v in values {
                    visit_expr(program, v, &inner_locals, reads, writes);
                }
            }
            Statement::Assert { condition } => {
                visit_expr(program, condition, &inner_locals, reads, writes);
            }
            Statement::Raise { value } => {
                if let Some(v) = value {
                    visit_expr(program, v, &inner_locals, reads, writes);
                }
            }
            Statement::Spread { from, .. } => {
                visit_expr(program, from, &inner_locals, reads, writes);
            }
            Statement::Unbind { name } => {
                if !inner_locals.contains(name) {
                    writes.insert(name.clone());
                }
            }
            Statement::Break { .. }
            | Statement::Continue { .. }
            | Statement::Label { .. }
            | Statement::Goto { .. }
            | Statement::Fence { .. } => {}
        }
    }
}

fn ordering_node(ordering: uast_semantic::MemoryOrdering) -> S {
    let name = match ordering {
        uast_semantic::MemoryOrdering::Relaxed => "Relaxed",
        uast_semantic::MemoryOrdering::Acquire => "Acquire",
        uast_semantic::MemoryOrdering::Release => "Release",
        uast_semantic::MemoryOrdering::AcqRel => "AcqRel",
        uast_semantic::MemoryOrdering::SeqCst => "SeqCst",
    };
    scoped(&["std", "sync", "atomic", "Ordering", name])
}

/// `extern "C"`.
pub(crate) fn extern_c() -> S {
    S::node(
        "extern_modifier",
        vec![
            tok("extern"),
            S::node(
                "string_literal",
                vec![tok("\""), S::leaf("string_content", "C"), tok("\"")],
            ),
        ],
    )
}

/// Gives the first reference in the type `ty` the lifetime of the whole
/// program. Whether it found one.
fn outliving(ty: &mut S) -> bool {
    if ty.kind == "reference_type" {
        let lifetime = S::node("lifetime", vec![tok("'"), S::leaf("identifier", "static")]);
        ty.children.insert(1, lifetime);
        return true;
    }
    ty.children.iter_mut().any(outliving)
}

pub(crate) fn unit_type() -> S {
    S::node("unit_type", vec![tok("("), tok(")")])
}

pub(crate) fn unit_expr() -> S {
    S::node("unit_expression", vec![tok("("), tok(")")])
}

pub(crate) fn option_type(inner: S) -> S {
    S::node(
        "generic_type",
        vec![
            S::leaf("type_identifier", "Option").at("type"),
            S::node("type_arguments", vec![tok("<"), inner, tok(">")]).at("type_arguments"),
        ],
    )
}

pub(crate) fn result_type(returned: S, error: S) -> S {
    S::node(
        "generic_type",
        vec![
            S::leaf("type_identifier", "Result").at("type"),
            S::node(
                "type_arguments",
                vec![tok("<"), returned, tok(","), error, tok(">")],
            )
            .at("type_arguments"),
        ],
    )
}

pub(crate) fn ident(name: &str) -> S {
    S::leaf("identifier", name.to_string())
}

pub(crate) fn ok_none() -> S {
    call(ident("Ok"), vec![ident("None")])
}

pub(crate) fn ok_ident(value: S) -> S {
    call(ident("Ok"), vec![value])
}

pub(crate) fn err_ident(value: S) -> S {
    call(ident("Err"), vec![value])
}

pub(crate) fn bind_pattern(name: &str) -> S {
    S::leaf("identifier", name.to_string())
}

pub(crate) fn tuple_struct_pattern(name: &str, inner: S) -> S {
    S::node(
        "tuple_struct_pattern",
        vec![
            S::leaf("identifier", name).at("type"),
            tok("("),
            inner,
            tok(")"),
        ],
    )
}

pub(crate) fn match_arm(pattern: S, value: S) -> S {
    S::node(
        "match_arm",
        vec![
            S::node("match_pattern", vec![pattern]).at("pattern"),
            tok("=>"),
            value.at("value"),
        ],
    )
}

pub(crate) fn match_expression(value: S, arms: Vec<S>) -> S {
    let mut body = vec![tok("{")];
    body.extend(arms);
    body.push(tok("}"));
    S::node(
        "match_expression",
        vec![
            tok("match"),
            value.at("value"),
            S::node("match_block", body).at("body"),
        ],
    )
}

pub(crate) fn let_decl_typed(name: &str, ty: Option<S>, value: S) -> S {
    let mut children = vec![
        tok("let"),
        S::leaf("mutable_specifier", "mut"),
        S::leaf("identifier", name.to_string()).at("pattern"),
    ];
    if let Some(ty) = ty {
        children.push(tok(":"));
        children.push(ty.at("type"));
    }
    children.push(tok("="));
    children.push(value.at("value"));
    children.push(tok(";"));
    S::node("let_declaration", children)
}

pub(crate) fn closure_returning(returned: S, body: Vec<S>) -> S {
    S::node(
        "closure_expression",
        vec![
            S::node("closure_parameters", vec![tok("|"), tok("|")]).at("parameters"),
            tok("->"),
            returned.at("return_type"),
            block(body).at("body"),
        ],
    )
}

pub(crate) fn called_closure(closure: S) -> S {
    call(paren(closure), vec![])
}

pub(crate) fn try_expression(value: S) -> S {
    S::node("try_expression", vec![value, tok("?")])
}

fn shared_ref(value: S) -> S {
    S::node(
        "reference_expression",
        vec![tok("&"), operand(value).at("value")],
    )
}

pub(crate) fn tuple_field(receiver: S, index: usize) -> S {
    S::node(
        "field_expression",
        vec![
            operand(receiver).at("value"),
            tok("."),
            S::leaf("integer_literal", index.to_string()).at("field"),
        ],
    )
}

pub(crate) fn generic_method_call(receiver: S, method_name: &str, ty_arg: S) -> S {
    S::node(
        "call_expression",
        vec![
            S::node(
                "generic_function",
                vec![
                    S::node(
                        "field_expression",
                        vec![
                            operand(receiver).at("value"),
                            tok("."),
                            S::leaf("field_identifier", method_name).at("field"),
                        ],
                    )
                    .at("function"),
                    tok("::"),
                    S::node("type_arguments", vec![tok("<"), ty_arg, tok(">")])
                        .at("type_arguments"),
                ],
            )
            .at("function"),
            arguments(vec![]),
        ],
    )
}

pub(crate) fn if_expr(condition: S, then_block: S, else_block: Option<S>) -> S {
    let mut children = vec![
        tok("if"),
        condition.at("condition"),
        then_block.at("consequence"),
    ];
    if let Some(else_block) = else_block {
        children.push(S::node("else_clause", vec![tok("else"), else_block]).at("alternative"));
    }
    S::node("if_expression", children)
}

pub(crate) fn is_copy_type(ty: ValueType) -> bool {
    matches!(
        ty,
        ValueType::Fixed { .. }
            | ValueType::Boolean
            | ValueType::Float
            | ValueType::Float32
            | ValueType::Char
            | ValueType::Pointer
            | ValueType::Unit
            | ValueType::Never
    )
}

pub(crate) fn contains_typed(body: &[Statement]) -> bool {
    fn walk(stmts: &[Statement]) -> bool {
        for statement in stmts {
            let found = match statement {
                Statement::TypedTry { .. } | Statement::TypedRaise { .. } => true,
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => walk(then_body) || walk(else_body),
                Statement::While { body, .. }
                | Statement::ForEach { body, .. }
                | Statement::Defer { body } => walk(body),
                Statement::Match { arms, .. } => arms.iter().any(|a| walk(&a.body)),
                Statement::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    walk(body)
                        || handlers.iter().any(|h| walk(&h.body))
                        || walk(else_body)
                        || walk(finally_body)
                }
                Statement::Select { arms, default_body } => {
                    arms.iter().any(|a| walk(&a.body)) || default_body.as_deref().is_some_and(walk)
                }
                _ => false,
            };
            if found {
                return true;
            }
        }
        false
    }
    walk(body)
}

fn promoted_locals(
    program: &Program,
    f: &Function,
    thread_managed: &HashSet<TypeId>,
) -> HashSet<String> {
    fn candidates(
        program: &Program,
        stmts: &[Statement],
        thread_managed: &HashSet<TypeId>,
        out: &mut HashSet<String>,
    ) {
        for statement in stmts {
            match statement {
                Statement::Let {
                    name,
                    value_type: Some(ty),
                    value,
                    ..
                } => {
                    if let ValueType::Reference(id) = ty
                        && matches!(
                            program.definition(*id),
                            Some(TypeDefinition::Access {
                                hold: uast_semantic::Hold::Managed,
                                ..
                            })
                        )
                        && !thread_managed.contains(id)
                        && matches!(value.kind, K::Share { .. })
                    {
                        out.insert(name.clone());
                    }
                }
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    candidates(program, then_body, thread_managed, out);
                    candidates(program, else_body, thread_managed, out);
                }
                Statement::While { body, .. }
                | Statement::ForEach { body, .. }
                | Statement::Defer { body } => candidates(program, body, thread_managed, out),
                Statement::Match { arms, .. } => {
                    for arm in arms {
                        candidates(program, &arm.body, thread_managed, out);
                    }
                }
                Statement::TypedTry {
                    body,
                    handlers,
                    finally_body,
                } => {
                    candidates(program, body, thread_managed, out);
                    for handler in handlers {
                        candidates(program, &handler.body, thread_managed, out);
                    }
                    candidates(program, finally_body, thread_managed, out);
                }
                Statement::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    candidates(program, body, thread_managed, out);
                    for handler in handlers {
                        candidates(program, &handler.body, thread_managed, out);
                    }
                    candidates(program, else_body, thread_managed, out);
                    candidates(program, finally_body, thread_managed, out);
                }
                Statement::Select { arms, default_body } => {
                    for arm in arms {
                        candidates(program, &arm.body, thread_managed, out);
                    }
                    if let Some(default) = default_body {
                        candidates(program, default, thread_managed, out);
                    }
                }
                _ => {}
            }
        }
    }
    fn statement_escapes(
        stmts: &[Statement],
        candidates: &HashSet<String>,
        escaped: &mut HashSet<String>,
    ) {
        for statement in stmts {
            match statement {
                Statement::Assign { name, .. } => {
                    if candidates.contains(name) {
                        escaped.insert(name.clone());
                    }
                }
                Statement::Set { place, .. } => {
                    if candidates.contains(&place.root)
                        && !matches!(place.path.first(), Some(uast_semantic::Projection::Target))
                    {
                        escaped.insert(place.root.clone());
                    }
                }
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    statement_escapes(then_body, candidates, escaped);
                    statement_escapes(else_body, candidates, escaped);
                }
                Statement::While { body, .. }
                | Statement::ForEach { body, .. }
                | Statement::Defer { body } => statement_escapes(body, candidates, escaped),
                Statement::Match { arms, .. } => {
                    for arm in arms {
                        statement_escapes(&arm.body, candidates, escaped);
                    }
                }
                Statement::TypedTry {
                    body,
                    handlers,
                    finally_body,
                } => {
                    statement_escapes(body, candidates, escaped);
                    for handler in handlers {
                        statement_escapes(&handler.body, candidates, escaped);
                    }
                    statement_escapes(finally_body, candidates, escaped);
                }
                Statement::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    statement_escapes(body, candidates, escaped);
                    for handler in handlers {
                        statement_escapes(&handler.body, candidates, escaped);
                    }
                    statement_escapes(else_body, candidates, escaped);
                    statement_escapes(finally_body, candidates, escaped);
                }
                Statement::Select { arms, default_body } => {
                    for arm in arms {
                        statement_escapes(&arm.body, candidates, escaped);
                    }
                    if let Some(default) = default_body {
                        statement_escapes(default, candidates, escaped);
                    }
                }
                _ => {}
            }
        }
    }
    let mut candidates_set = HashSet::new();
    candidates(program, &f.body, thread_managed, &mut candidates_set);
    if candidates_set.is_empty() {
        return candidates_set;
    }
    let mut allowed = HashSet::new();
    let mut escaped = HashSet::new();
    super::addressed::each_expression(&f.body, &mut |e| {
        if let K::Target { reference } = &e.kind
            && let K::Name(n) = &reference.kind
            && candidates_set.contains(n)
        {
            allowed.insert(reference.as_ref() as *const Expression as usize);
        }
        if let K::Closure { captures, .. } = &e.kind {
            for capture in captures {
                if candidates_set.contains(&capture.name) {
                    escaped.insert(capture.name.clone());
                }
            }
        }
        match &e.kind {
            K::Address(place)
            | K::Borrow { place, .. }
            | K::Move { place }
            | K::Measure { place, .. }
            | K::Count { place, .. }
            | K::Duplicate { place, .. }
            | K::Resize { place, .. }
                if candidates_set.contains(&place.root) =>
            {
                escaped.insert(place.root.clone());
            }
            _ => {}
        }
        if let K::Name(n) = &e.kind
            && candidates_set.contains(n)
            && !allowed.contains(&(e as *const Expression as usize))
        {
            escaped.insert(n.clone());
        }
    });
    statement_escapes(&f.body, &candidates_set, &mut escaped);
    candidates_set.difference(&escaped).cloned().collect()
}

fn for_each_program_expression(program: &Program, visit: &mut dyn FnMut(&Expression)) {
    super::addressed::each_expression(&program.body, visit);
    for f in &program.functions {
        for p in &f.parameters {
            if let Some(default) = &p.default {
                super::addressed::each_inside(default, visit);
            }
        }
        super::addressed::each_expression(&f.body, visit);
    }
    for g in &program.globals {
        super::addressed::each_inside(&g.value, visit);
    }
}

pub(crate) fn uses_runtime_type(program: &Program) -> bool {
    let mut used = false;
    for_each_program_expression(program, &mut |e| {
        if matches!(e.kind, K::IsInstance { .. } | K::Downcast { .. }) {
            used = true;
        }
    });
    used
}

pub(crate) fn global_written(program: &Program, names: &HashSet<String>) -> HashSet<String> {
    fn statements(stmts: &[Statement], names: &HashSet<String>, out: &mut HashSet<String>) {
        for statement in stmts {
            match statement {
                Statement::Assign { name, .. } => {
                    if names.contains(name) {
                        out.insert(name.clone());
                    }
                }
                Statement::Set { place, .. } => {
                    if names.contains(&place.root) {
                        out.insert(place.root.clone());
                    }
                }
                Statement::Push { list, .. }
                | Statement::Remove {
                    container: list, ..
                } => {
                    if let K::Name(name) = &list.kind
                        && names.contains(name)
                    {
                        out.insert(name.clone());
                    }
                }
                Statement::MapInsert { map, .. } | Statement::SetInsert { set: map, .. } => {
                    if let K::Name(name) = &map.kind
                        && names.contains(name)
                    {
                        out.insert(name.clone());
                    }
                }
                Statement::ContainerRemove { container, .. } => {
                    if let K::Name(name) = &container.kind
                        && names.contains(name)
                    {
                        out.insert(name.clone());
                    }
                }
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    statements(then_body, names, out);
                    statements(else_body, names, out);
                }
                Statement::While { body, .. }
                | Statement::ForEach { body, .. }
                | Statement::Defer { body } => statements(body, names, out),
                Statement::Match { arms, .. } => {
                    for arm in arms {
                        statements(&arm.body, names, out);
                    }
                }
                Statement::TypedTry {
                    body,
                    handlers,
                    finally_body,
                } => {
                    statements(body, names, out);
                    for handler in handlers {
                        statements(&handler.body, names, out);
                    }
                    statements(finally_body, names, out);
                }
                Statement::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    statements(body, names, out);
                    for handler in handlers {
                        statements(&handler.body, names, out);
                    }
                    statements(else_body, names, out);
                    statements(finally_body, names, out);
                }
                Statement::Select { arms, default_body } => {
                    for arm in arms {
                        statements(&arm.body, names, out);
                    }
                    if let Some(default) = default_body {
                        statements(default, names, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut written = HashSet::new();
    for_each_program_expression(program, &mut |e| match &e.kind {
        K::Address(place)
        | K::Borrow { place, .. }
        | K::Move { place }
        | K::Resize { place, .. }
            if names.contains(&place.root) =>
        {
            written.insert(place.root.clone());
        }
        _ => {}
    });
    statements(&program.body, names, &mut written);
    for f in &program.functions {
        statements(&f.body, names, &mut written);
    }
    written
}

fn value_types_in_expression(e: &Expression) -> Vec<ValueType> {
    let mut out = vec![];
    match &e.kind {
        K::Convert { to, .. } => out.push(*to),
        K::Load { value_type, .. }
        | K::VolatileLoad { value_type, .. }
        | K::Variant { value_type, .. }
        | K::Some { value_type, .. }
        | K::None { value_type }
        | K::Closure { value_type, .. }
        | K::Share { value_type, .. }
        | K::Downgrade { value_type, .. }
        | K::Upgrade { value_type, .. }
        | K::CellNew { value_type, .. }
        | K::Atomic { value_type, .. }
        | K::ChannelNew { value_type }
        | K::TypedTuple { value_type, .. }
        | K::TypedMap { value_type, .. }
        | K::SetLiteral { value_type, .. }
        | K::ContainerLen { value_type, .. }
        | K::Length { value_type, .. }
        | K::Record { value_type, .. }
        | K::Array { value_type, .. }
        | K::Text { value_type, .. }
        | K::Measure { value_type, .. }
        | K::Count { value_type, .. }
        | K::Duplicate { value_type, .. }
        | K::Borrow { value_type, .. }
        | K::Own { value_type, .. }
        | K::Repeat { value_type, .. }
        | K::Zero(value_type) => out.push(*value_type),
        K::Downcast { result_type, .. }
        | K::Spawn { result_type, .. }
        | K::Receive { result_type, .. }
        | K::MapGet { result_type, .. } => out.push(*result_type),
        K::CheckedBinary { result_type, .. } | K::CheckedUnary { result_type, .. } => {
            if let Some(ty) = result_type {
                out.push(*ty);
            }
        }
        _ => {}
    }
    out
}

fn collect_managed_in_type(
    program: &Program,
    ty: ValueType,
    out: &mut HashSet<TypeId>,
    visited: &mut HashSet<TypeId>,
) {
    let id = match ty {
        ValueType::Aggregate(id) | ValueType::Reference(id) => id,
        _ => return,
    };
    if !visited.insert(id) {
        return;
    }
    let Some(definition) = program.definition(id) else {
        return;
    };
    match definition {
        TypeDefinition::Access { target, hold, .. } => {
            if matches!(hold, uast_semantic::Hold::Managed) {
                out.insert(id);
            }
            collect_managed_in_type(program, *target, out, visited);
        }
        TypeDefinition::Record { fields, .. } | TypeDefinition::Object { fields, .. } => {
            for field in fields {
                collect_managed_in_type(program, field.value_type, out, visited);
            }
        }
        TypeDefinition::Enum { variants, .. } => {
            for variant in variants {
                for field in &variant.fields {
                    collect_managed_in_type(program, field.value_type, out, visited);
                }
            }
        }
        TypeDefinition::Array { element, .. }
        | TypeDefinition::List { element }
        | TypeDefinition::Run { element, .. }
        | TypeDefinition::Optional { value: element }
        | TypeDefinition::Set { element, .. }
        | TypeDefinition::Cell { inner: element, .. }
        | TypeDefinition::Future { output: element }
        | TypeDefinition::Channel { element, .. } => {
            collect_managed_in_type(program, *element, out, visited);
        }
        TypeDefinition::Mapping { key, value, .. } => {
            collect_managed_in_type(program, *key, out, visited);
            collect_managed_in_type(program, *value, out, visited);
        }
        TypeDefinition::Tuple { elements } => {
            for element in elements {
                collect_managed_in_type(program, *element, out, visited);
            }
        }
        TypeDefinition::Function {
            parameters,
            return_type,
            ..
        } => {
            for parameter in parameters {
                collect_managed_in_type(program, *parameter, out, visited);
            }
            collect_managed_in_type(program, *return_type, out, visited);
        }
        TypeDefinition::Generator { yielded, returned } => {
            collect_managed_in_type(program, *yielded, out, visited);
            collect_managed_in_type(program, *returned, out, visited);
        }
        TypeDefinition::ThreadHandle { result } => {
            collect_managed_in_type(program, *result, out, visited);
        }
        TypeDefinition::GenericInstance { arguments, .. } => {
            for argument in arguments {
                collect_managed_in_type(program, *argument, out, visited);
            }
        }
        TypeDefinition::Interface { methods, .. } => {
            for method in methods {
                for parameter in &method.parameters {
                    collect_managed_in_type(program, parameter.value_type, out, visited);
                }
                collect_managed_in_type(program, method.return_type, out, visited);
            }
        }
    }
}

pub(crate) fn thread_managed_types(program: &Program) -> HashSet<TypeId> {
    let mut types = vec![];
    for_each_program_expression(program, &mut |e| match &e.kind {
        K::Spawn {
            callee,
            arguments,
            result_type,
        } => {
            types.push(*result_type);
            super::addressed::each_inside(callee, &mut |inner| {
                types.extend(value_types_in_expression(inner));
            });
            if let K::Closure {
                function,
                value_type,
                ..
            } = &callee.kind
            {
                types.push(*value_type);
                if let Some(f) = program.functions.iter().find(|f| &f.name == function) {
                    for parameter in &f.parameters {
                        types.push(parameter.value_type);
                    }
                    types.push(f.return_type);
                    super::addressed::each_expression(&f.body, &mut |inner| {
                        types.extend(value_types_in_expression(inner));
                    });
                }
            }
            for argument in arguments {
                super::addressed::each_inside(argument, &mut |inner| {
                    types.extend(value_types_in_expression(inner));
                });
            }
        }
        K::ChannelNew { value_type } => {
            types.push(*value_type);
        }
        _ => {}
    });
    let mut out = HashSet::new();
    let mut visited = HashSet::new();
    for ty in types {
        collect_managed_in_type(program, ty, &mut out, &mut visited);
    }
    out
}

/// The `__UastException` variant name derived from the payload type, so every
/// crate of a workspace names the same payload alike.
pub(crate) fn exception_variant_name(ty: ValueType) -> String {
    let mut name = String::from("E_");
    for character in format!("{ty:?}").chars() {
        if character.is_ascii_alphanumeric() {
            name.push(character);
        } else {
            name.push('_');
        }
    }
    name
}

/// The `__UastException` variant nesting a foreign crate's exception.
pub(crate) fn foreign_exception_variant(crate_name: &str) -> String {
    let mut name = String::from("Foreign_");
    for character in crate_name.chars() {
        if character.is_ascii_alphanumeric() {
            name.push(character);
        } else {
            name.push('_');
        }
    }
    name
}

fn exception_variant_expr(variant: &str, value: S) -> S {
    exception_variant_expr_in(None, variant, value)
}

fn exception_variant_expr_in(alias: Option<&str>, variant: &str, value: S) -> S {
    let path: Vec<&str> = match alias {
        Some(alias) => vec![alias, "__UastException", variant],
        None => vec!["__UastException", variant],
    };
    S::node(
        "struct_expression",
        vec![
            scoped_type(&path).at("name"),
            S::node(
                "field_initializer_list",
                vec![
                    tok("{"),
                    S::node(
                        "field_initializer",
                        vec![
                            S::leaf("field_identifier", "value").at("field"),
                            tok(":"),
                            value.at("value"),
                        ],
                    ),
                    tok("}"),
                ],
            )
            .at("body"),
        ],
    )
}

fn exception_variant_pattern(variant: &str, binding: S) -> S {
    exception_variant_pattern_in(None, variant, binding)
}

fn exception_variant_pattern_in(alias: Option<&str>, variant: &str, binding: S) -> S {
    let path: Vec<&str> = match alias {
        Some(alias) => vec![alias, "__UastException", variant],
        None => vec!["__UastException", variant],
    };
    let children = vec![
        scoped_type(&path).at("type"),
        tok("{"),
        S::node(
            "field_pattern",
            vec![
                S::leaf("field_identifier", "value").at("name"),
                tok(":"),
                binding.at("pattern"),
            ],
        ),
        tok("}"),
    ];
    S::node("struct_pattern", children)
}

pub(crate) fn calls_any(body: &[Statement], names: &HashSet<String>) -> bool {
    let mut found = false;
    super::addressed::each_expression(body, &mut |e| {
        if let K::Call { function, .. } = &e.kind
            && names.contains(function)
        {
            found = true;
        }
    });
    found
}

impl Lowerer<'_> {
    /// An index as a `usize`, converting the IR's unbounded integer with a
    /// checked conversion when it is not already a fixed integer.
    pub(crate) fn usize_index(&self, index: &Expression) -> Result<S> {
        let value = self.expression(index)?;
        if self.type_of(index)? == ValueType::Integer {
            self.uses_integer.set(true);
            let converted = call(scoped(&["usize", "try_from"]), vec![value]);
            return Ok(method(
                converted,
                "expect",
                vec![super::string_literal("integer index does not fit usize")],
            ));
        }
        Ok(cast(value, S::leaf("primitive_type", "usize")))
    }

    /// A standalone Rust `println!` statement holding the Python `print`
    /// values, each as Python spells it.
    fn print_statement(&self, values: &[Expression]) -> Result<S> {
        let mut printed = Vec::with_capacity(values.len());
        for value in values {
            printed.push(self.printed_string(value)?);
        }
        let mut flat = vec![tok("(")];
        if !printed.is_empty() {
            let format = match printed.len() {
                1 => "{}".to_string(),
                count => vec!["{}"; count].join(" "),
            };
            flat.push(super::string_literal(&format));
            for value in &printed {
                flat.push(tok(","));
                super::aggregates::flatten_token_tree(value, &mut flat);
            }
        }
        flat.push(tok(")"));
        let mut at = 0;
        let inner = super::aggregates::group_token_trees(&flat, &mut at, None);
        let tree = inner
            .into_iter()
            .next()
            .context("a print macro needs a token tree")?;
        Ok(statement(S::node(
            "macro_invocation",
            vec![S::leaf("identifier", "println").at("macro"), tok("!"), tree],
        )))
    }

    /// The `String` Python prints for `value`.
    fn printed_string(&self, value: &Expression) -> Result<S> {
        let ty = self.type_of(value)?;
        let value = self.expression(value)?;
        Ok(match ty {
            ValueType::Integer | ValueType::Char => method(value, "to_string", vec![]),
            ValueType::Float => {
                self.uses_python_float.set(true);
                call(
                    scoped(&["crate", self.python_float_module.as_str(), "show_float"]),
                    vec![value],
                )
            }
            ValueType::Float32 => {
                self.uses_python_float.set(true);
                call(
                    scoped(&["crate", self.python_float_module.as_str(), "show_float"]),
                    vec![call(scoped(&["f64", "from"]), vec![value])],
                )
            }
            ValueType::String => method(value, "clone", vec![]),
            ValueType::Boolean => if_expr(
                value,
                block(vec![method(
                    super::string_literal("True"),
                    "to_string",
                    vec![],
                )]),
                Some(block(vec![method(
                    super::string_literal("False"),
                    "to_string",
                    vec![],
                )])),
            ),
            ValueType::Unit => method(super::string_literal("None"), "to_string", vec![]),
            other => bail!("printing a {other:?} value has no Rust form in this lowering"),
        })
    }

    fn integer_floor_helper_item(&self, name: &str, modulo: bool) -> Result<S> {
        let bigint = rust_type(ValueType::Integer)?;
        let parameter = |parameter: &str| {
            S::node(
                "parameter",
                vec![
                    ident(parameter).at("pattern"),
                    tok(":"),
                    bigint.clone().at("type"),
                ],
            )
        };
        let parameters = S::node(
            "parameters",
            vec![
                tok("("),
                parameter("left"),
                tok(","),
                parameter("right"),
                tok(")"),
            ],
        )
        .at("parameters");
        let from_zero = call(
            scoped(&["num_bigint", "BigInt", "from"]),
            vec![S::leaf("integer_literal", "0i32")],
        );
        let zero = let_decl_typed("zero", Some(bigint.clone()), from_zero);
        let quotient = let_decl_typed(
            "quotient",
            Some(bigint.clone()),
            binary_node(shared_ref(ident("left")), "/", shared_ref(ident("right"))),
        );
        let remainder = let_decl_typed(
            "remainder",
            Some(bigint.clone()),
            binary_node(shared_ref(ident("left")), "%", shared_ref(ident("right"))),
        );
        let differs = binary_node(ident("remainder"), "!=", ident("zero"));
        let sign_differs = binary_node(
            paren(binary_node(ident("remainder"), "<", ident("zero"))),
            "!=",
            paren(binary_node(ident("right"), "<", ident("zero"))),
        );
        let condition = binary_node(differs, "&&", paren(sign_differs));
        let (then_value, else_value) = if modulo {
            (
                binary_node(ident("remainder"), "+", shared_ref(ident("right"))),
                ident("remainder"),
            )
        } else {
            let one = call(
                scoped(&["num_bigint", "BigInt", "from"]),
                vec![S::leaf("integer_literal", "1i64")],
            );
            (binary_node(ident("quotient"), "-", one), ident("quotient"))
        };
        let result = if_expr(
            condition,
            block(vec![then_value]),
            Some(block(vec![else_value])),
        );
        let returned = statement(S::node("return_expression", vec![tok("return"), result]));
        let body = block(vec![zero, quotient, remainder, returned]);
        Ok(S::node(
            "function_item",
            vec![
                tok("fn"),
                ident(name).at("name"),
                parameters,
                tok("->"),
                bigint.at("return_type"),
                body.at("body"),
            ],
        ))
    }

    /// `fn __uast_floor_div(left: BigInt, right: BigInt) -> BigInt`.
    pub(crate) fn integer_floor_div_item(&self, name: &str) -> Result<S> {
        self.integer_floor_helper_item(name, false)
    }

    /// `fn __uast_floor_mod(left: BigInt, right: BigInt) -> BigInt`.
    pub(crate) fn integer_floor_mod_item(&self, name: &str) -> Result<S> {
        self.integer_floor_helper_item(name, true)
    }

    /// The module holding `show_float`, Python's float spelling.
    pub(crate) fn python_float_item(&self, name: &str) -> Result<S> {
        let source = crate::rust_crate::rust_syntax(crate::runtime::SHOW_FLOAT)?;
        let function = source
            .children
            .into_iter()
            .next()
            .context("show_float source has a function")?;
        Ok(S::node(
            "mod_item",
            vec![
                tok("mod"),
                S::leaf("identifier", name).at("name"),
                S::node("declaration_list", vec![tok("{"), function, tok("}")]).at("body"),
            ],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::exception_variant_name;
    use crate::SimdBackend;
    use crate::crate_lowering::{ExternalCrates, Shape, lower_report};
    use std::collections::{BTreeSet, HashMap, HashSet};
    use std::process::Command;
    use uast_core::Span;
    use uast_semantic::{
        Expression, ExpressionKind, Function, Global, Literal, Signedness, Statement, TypedHandler,
        ValueType,
    };

    const I32: ValueType = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };

    fn literal(value: i32) -> Expression {
        Expression::new(
            ExpressionKind::Literal(Literal::Fixed {
                value: value.to_string(),
                bits: 32,
                signedness: Signedness::Signed,
            }),
            Span::EMPTY,
        )
    }

    fn name(value: &str) -> Expression {
        Expression::new(ExpressionKind::Name(value.into()), Span::EMPTY)
    }

    fn call(function: &str) -> Expression {
        Expression::new(
            ExpressionKind::Call {
                function: function.into(),
                arguments: vec![],
            },
            Span::EMPTY,
        )
    }

    /// A typed catch of a foreign exception in a crate that has statics named
    /// like the lowercase names the extractor helpers used to bind must still
    /// generate Rust that compiles: a parameter or pattern binding cannot
    /// shadow a `static`.
    #[test]
    fn foreign_exception_dispatch_compiles_with_statics_named_like_helpers() {
        let globals = ["value", "found", "hop", "other"]
            .into_iter()
            .map(|global| Global {
                name: global.into(),
                value_type: I32,
                value: literal(0),
                span: Span::EMPTY,
                constant: false,
            })
            .collect();
        let provider_raise = Function {
            name: "provider_raise".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![Statement::TypedRaise { value: literal(7) }],
            span: Span::EMPTY,
        };
        let consumer_run = Function {
            name: "consumer_run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                Statement::TypedTry {
                    body: vec![Statement::Return {
                        value: call("provider_raise"),
                    }],
                    handlers: vec![TypedHandler {
                        exception_type: Some(I32),
                        name: Some("caught".into()),
                        body: vec![Statement::Return {
                            value: name("caught"),
                        }],
                    }],
                    finally_body: vec![],
                },
                Statement::Return { value: literal(0) },
            ],
            span: Span::EMPTY,
        };
        let program = uast_semantic::Program {
            globals,
            functions: vec![provider_raise, consumer_run],
            ..uast_semantic::Program::default()
        };
        let exported: HashSet<String> = HashSet::from(["consumer_run".to_string()]);
        let externals = ExternalCrates {
            functions: HashMap::from([("provider_raise".to_string(), "provider".to_string())]),
            dependencies: HashSet::from(["provider".to_string()]),
            crate_name: Some("consumer".to_string()),
            exception_types: HashMap::from([("provider".to_string(), vec![I32])]),
            exception_children: HashMap::from([(
                "consumer".to_string(),
                BTreeSet::from(["provider".to_string()]),
            )]),
            ..ExternalCrates::default()
        };
        let (krate, _) = lower_report(
            &program,
            &Shape {
                exported: &exported,
                entry: None,
                simd: SimdBackend::default(),
                positions: None,
                externals: Some(&externals),
            },
            "consumer",
        )
        .expect("lowering succeeds");
        let tree = krate.tree().expect("crate tree");
        let files = crate::render_crate(&tree).expect("render_crate round-trips");
        let lib = files
            .iter()
            .find(|(path, _)| path == "src/lib.rs")
            .map(|(_, contents)| contents.clone())
            .expect("src/lib.rs emitted");
        assert!(lib.contains("static mut value"), "{lib}");
        assert!(
            lib.contains("( value_ : __UastException )"),
            "the extractor parameter is renamed away from the `value` static:\n{lib}"
        );

        let dir =
            std::env::temp_dir().join(format!("uast-rustgen-foreign-catch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("consumer/src")).unwrap();
        std::fs::create_dir_all(dir.join("provider/src")).unwrap();
        for (path, contents) in &files {
            let target = dir.join("consumer").join(path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            let contents = if path == "Cargo.toml" {
                format!("{contents}provider = {{ path = \"../provider\" }}\n[workspace]\n")
            } else {
                contents.clone()
            };
            std::fs::write(target, contents).unwrap();
        }
        let variant = exception_variant_name(I32);
        std::fs::write(
            dir.join("provider/Cargo.toml"),
            "[package]\nname = \"provider\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("provider/src/lib.rs"),
            format!(
                "pub enum __UastException {{\n    {variant} {{ value: i32 }},\n}}\n\n\
                 pub fn provider_raise() -> Result<i32, __UastException> {{\n    \
                 Err(__UastException::{variant} {{ value: 7 }})\n}}\n"
            ),
        )
        .unwrap();
        let output = Command::new(env!("CARGO"))
            .args(["check", "--quiet", "--offline", "--manifest-path"])
            .arg(dir.join("consumer/Cargo.toml"))
            .env("CARGO_TARGET_DIR", dir.join("target"))
            .output()
            .expect("run cargo check");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            output.status.success(),
            "generated crate failed to compile:\n{}\n--- src/lib.rs ---\n{lib}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn container_mutations_use_the_mutable_receiver() {
        use uast_semantic::{BinaryOp, ExpressionKind, TypeDefinition, TypeId};
        let map_ty = ValueType::Aggregate(TypeId(0));
        let set_ty = ValueType::Aggregate(TypeId(1));
        let e = |kind| Expression::new(kind, Span::EMPTY);
        let program = uast_semantic::Program {
            types: vec![
                TypeDefinition::Mapping {
                    key: I32,
                    value: I32,
                    ordered: false,
                },
                TypeDefinition::Set {
                    element: I32,
                    ordered: false,
                },
            ],
            functions: vec![Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    Statement::Let {
                        name: "m".into(),
                        value_type: Some(map_ty),
                        value: e(ExpressionKind::TypedMap {
                            value_type: map_ty,
                            entries: vec![(literal(1), literal(10))],
                        }),
                        span: Span::EMPTY,
                    },
                    Statement::MapInsert {
                        map: name("m"),
                        key: literal(2),
                        value: literal(20),
                    },
                    Statement::Let {
                        name: "s".into(),
                        value_type: Some(set_ty),
                        value: e(ExpressionKind::SetLiteral {
                            value_type: set_ty,
                            elements: vec![literal(1)],
                        }),
                        span: Span::EMPTY,
                    },
                    Statement::SetInsert {
                        set: name("s"),
                        value: literal(2),
                    },
                    Statement::ContainerRemove {
                        container: name("s"),
                        key: literal(1),
                    },
                    Statement::Return {
                        value: e(ExpressionKind::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(e(ExpressionKind::ContainerLen {
                                container: Box::new(name("m")),
                                value_type: I32,
                            })),
                            right: Box::new(e(ExpressionKind::ContainerLen {
                                container: Box::new(name("s")),
                                value_type: I32,
                            })),
                        }),
                    },
                ],
                span: Span::EMPTY,
            }],
            ..uast_semantic::Program::default()
        };
        let exported = HashSet::new();
        let (krate, _) = lower_report(
            &program,
            &Shape {
                exported: &exported,
                entry: Some("run"),
                simd: SimdBackend::default(),
                positions: None,
                externals: None,
            },
            "container_mutation",
        )
        .expect("lowering succeeds");
        let tree = krate.tree().expect("crate tree");
        let files = crate::render_crate(&tree).expect("render_crate round-trips");
        let main = files
            .iter()
            .find(|(path, _)| path == "src/main.rs")
            .map(|(_, contents)| contents.clone())
            .expect("src/main.rs emitted");
        assert!(main.contains("m . insert"), "{main}");
        assert!(main.contains("s . insert"), "{main}");
        assert!(main.contains("s . remove"), "{main}");
        assert!(!main.contains("clone ( ) . insert"), "{main}");
        assert!(!main.contains("clone ( ) . remove"), "{main}");
    }
}
