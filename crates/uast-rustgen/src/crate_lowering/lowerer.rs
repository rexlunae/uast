#[allow(unused_imports)]
use super::*;
use uast_semantic::TypeDefinition;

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
    /// returning `Option<RetTy>` instead of returning directly from the function.
    pub(crate) in_try_closure: bool,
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
        if let Some(path) = self.member_path(function)? {
            return Ok(path);
        }
        Ok(if self.signatures.contains_key(function) {
            self.names.ident(function)?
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
        if self.signatures.contains_key(function) {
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
            K::Index { value, .. } => {
                let ty = self.type_of(value)?;
                match self.list_element(ty)? {
                    Some(element) => element,
                    None => self.element_type(ty)?.0,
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

    fn function_item(&mut self, f: &Function, public: bool, name: &str) -> Result<S> {
        self.scopes = vec![
            f.parameters
                .iter()
                .map(|p| (p.name.clone(), p.value_type))
                .collect(),
        ];
        let mut children = vec![];
        if public {
            children.push(S::node("visibility_modifier", vec![tok("pub")]));
        }
        let mut modifiers = vec![];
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
        if f.return_type != ValueType::Unit {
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
        if f.return_type != ValueType::Unit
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

    fn statements(&mut self, body: &[Statement]) -> Result<Vec<S>> {
        self.scopes.push(HashMap::new());
        let mut out = Vec::with_capacity(body.len());
        for (i, s) in body.iter().enumerate() {
            if let Statement::Defer { body: defer_body } = s {
                out.push(self.lower_defer(defer_body, &body[i + 1..])?);
            } else {
                out.push(self.statement(s)?);
            }
        }
        self.scopes.pop();
        Ok(out)
    }

    fn statement(&mut self, s: &Statement) -> Result<S> {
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
                let value = self.expression(value)?;
                self.scopes
                    .last_mut()
                    .context("scope")?
                    .insert(name.clone(), ty);
                S::node(
                    "let_declaration",
                    vec![
                        tok("let"),
                        S::leaf("mutable_specifier", "mut"),
                        self.names.ident(name)?.at("pattern"),
                        tok(":"),
                        self.ty(ty)?.at("type"),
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
                if self.in_try_closure {
                    let ret_val = if matches!(value.kind, K::Literal(Literal::Unit)) {
                        S::node("unit_expression", vec![tok("("), tok(")")])
                    } else {
                        self.expression(value)?
                    };
                    statement(S::node(
                        "return_expression",
                        vec![
                            tok("return"),
                            call(S::leaf("identifier", "Some"), vec![ret_val]),
                        ],
                    ))
                } else {
                    let mut children = vec![tok("return")];
                    if !matches!(value.kind, K::Literal(Literal::Unit)) {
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
            Statement::Print { .. } | Statement::Assert { .. } => {
                bail!("print and assert statements are not part of this lowering")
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
                self.scopes.push(HashMap::new());
                self.scopes
                    .last_mut()
                    .context("scope")?
                    .insert(name.clone(), elem_ty);
                let body_stmts = self.statements(body)?;
                self.scopes.pop();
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
                    self.scopes.push(HashMap::new());
                    let pat = self.render_pattern(&arm.pattern, sty)?;
                    let mut pat_children = vec![pat];
                    if let Some(guard) = &arm.guard {
                        pat_children.push(tok("if"));
                        pat_children.push(self.expression(guard)?);
                    }
                    let arm_body = self.statements(&arm.body)?;
                    self.scopes.pop();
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
            Statement::Defer { body } => self.lower_defer(body, &[])?,
            Statement::TypedTry {
                body,
                handlers,
                finally_body,
            } => self.lower_typed_try(body, handlers, finally_body)?,
            Statement::TypedRaise { value } => {
                let ty = self.type_of(value)?;
                self.check_unwind_safe_exception_type(ty)?;
                let tag = string_literal_node(&encode_value_type(ty));
                let v = self.expression(value)?;
                let tagged = S::node(
                    "tuple_expression",
                    vec![tok("("), tag, tok(","), v, tok(")")],
                );
                statement(call(scoped(&["std", "panic", "panic_any"]), vec![tagged]))
            }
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
                self.expression(map)?,
                "insert",
                vec![self.expression(key)?, self.expression(value)?],
            )),
            Statement::SetInsert { set, value } => statement(method(
                self.expression(set)?,
                "insert",
                vec![self.expression(value)?],
            )),
            Statement::ContainerRemove { container, key } => statement(method(
                self.expression(container)?,
                "remove",
                vec![S::node(
                    "reference_expression",
                    vec![tok("&"), self.expression(key)?.at("value")],
                )],
            )),
            Statement::Select { .. } => {
                bail!("concurrent select requires an async/channel runtime in Rust")
            }
            _ => unreachable!("dispatched from statement"),
        })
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

    pub(crate) fn expression(&self, e: &Expression) -> Result<S> {
        Ok(match &e.kind {
            K::Literal(l) => match l {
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
            },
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
                Some((rust, _)) if self.names.constants.contains(n) => {
                    S::leaf("identifier", rust.clone())
                }
                Some((rust, _)) => unsafe_block(S::leaf("identifier", rust.clone())),
                // Copying a reference copies the `Rc`, not what it reaches.
                None if matches!(self.type_of(e)?, ValueType::Reference(_))
                    && self.access(self.type_of(e)?)?.is_none() =>
                {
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
                let c = if self.unsafe_functions.contains(function) {
                    unsafe_block(c)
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
                    scoped(&[&enum_name, &vname])
                } else {
                    let path = scoped_type(&[&enum_name, &vname]);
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
                let fn_ident = self.names.ident(function)?;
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
                if captures.is_empty() && is_plain {
                    fn_ident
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
                            call(fn_ident, args).at("body"),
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
                            call(fn_ident, args).at("body"),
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
                        addressed: self.addressed.clone(),
                        positions: self.positions,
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
                    let mut closure_children = vec![
                        tok("move"),
                        S::node("closure_parameters", params).at("parameters"),
                    ];
                    if f.return_type != ValueType::Unit {
                        closure_children.push(tok("->"));
                        closure_children.push(self.ty(f.return_type)?.at("return_type"));
                    }
                    closure_children.push(block(body_stmts).at("body"));
                    let closure = S::node("closure_expression", closure_children);
                    call(scoped(&["Box", "new"]), vec![closure])
                } else {
                    bail!(
                        "closure function `{function}` parameter count does not match function type or captures"
                    );
                }
            }
            K::CallValue { callee, arguments } => {
                let target = operand(self.expression(callee)?);
                let args = arguments
                    .iter()
                    .map(|a| self.expression(a))
                    .collect::<Result<Vec<_>>>()?;
                call(target, args)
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
                    Some((_, uast_semantic::Hold::Managed, _)) => call(
                        scoped(&["std", "rc", "Rc", "new"]),
                        vec![call(scoped(&["std", "cell", "RefCell", "new"]), vec![v])],
                    ),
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
            } => cast(
                method(self.expression(container)?, "len", vec![]),
                self.ty(*value_type)?,
            ),
            K::IsInstance { .. }
            | K::Downcast { .. }
            | K::Yield { .. }
            | K::Atomic { .. }
            | K::Spawn { .. }
            | K::ChannelNew { .. }
            | K::Send { .. }
            | K::Receive { .. } => {
                bail!(
                    "expression {:?} requires target runtime support in crate lowering",
                    e.kind
                )
            }
            _ => unreachable!("dispatched from expression"),
        })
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
                let path = scoped(&[&enum_name, &vname]);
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
                    let path = scoped_type(&[&enum_name, &vname]);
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

    /// Ensures `ty` can be carried through `std::panic::panic_any` / `Any::downcast`
    /// (`Send + 'static`).
    fn check_unwind_safe_exception_type(&self, ty: ValueType) -> Result<()> {
        if let ValueType::Reference(id) = ty
            && let Ok(TypeDefinition::Access { hold, .. }) = self.definition(id)
        {
            match hold {
                uast_semantic::Hold::Borrowed { .. } => {
                    bail!("borrowed exception type {ty:?} is not 'static for Rust unwinding");
                }
                uast_semantic::Hold::Shared { atomic: false }
                | uast_semantic::Hold::Weak { atomic: false } => {
                    bail!("non-atomic shared exception type {ty:?} is not Send for Rust unwinding");
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Lowers [`Statement::TypedTry`] preserving:
    /// 1. Ordered typed exception matching (`Any::downcast::<T>`) and payload binding,
    /// 2. Propagation of unmatched exceptions (`resume_unwind`),
    /// 3. Non-local `Return` across `catch_unwind` closure boundaries,
    /// 4. Unconditional `finally_body` execution on normal exit, early return,
    ///    unmatched exception, and exceptions raised inside handlers, with `finally`
    ///    able to override the pending outcome.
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
            if let Some(ex_ty) = h.exception_type {
                self.check_unwind_safe_exception_type(ex_ty)?;
            } else if h.name.is_some() {
                bail!("named catch-all exception handler has no static Rust type");
            }
        }

        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let outcome_name = format!("__uast_try_outcome_{id}");
        let exc_name = format!("__uast_try_exc_{id}");
        let box_name = format!("__uast_try_box_{id}");
        let ret_name = format!("__uast_try_ret_{id}");
        let ok_name = format!("__uast_try_ok_{id}");

        let ret_ty = if self.current_return_type == ValueType::Unit {
            S::node("unit_type", vec![tok("("), tok(")")])
        } else {
            self.ty(self.current_return_type)?
        };
        let opt_ret_ty = S::node(
            "generic_type",
            vec![
                S::leaf("type_identifier", "Option").at("type"),
                S::node("type_arguments", vec![tok("<"), ret_ty, tok(">")]).at("type_arguments"),
            ],
        );
        let result_ty = S::node(
            "generic_type",
            vec![
                S::node(
                    "scoped_type_identifier",
                    vec![
                        S::node(
                            "scoped_identifier",
                            vec![
                                S::leaf("identifier", "std").at("path"),
                                tok("::"),
                                S::leaf("identifier", "thread").at("name"),
                            ],
                        )
                        .at("path"),
                        tok("::"),
                        S::leaf("type_identifier", "Result").at("name"),
                    ],
                )
                .at("type"),
                S::node(
                    "type_arguments",
                    vec![tok("<"), opt_ret_ty.clone(), tok(">")],
                )
                .at("type_arguments"),
            ],
        );

        let outer_in_try = self.in_try_closure;
        let mut stmts = vec![];

        // Step 1: Run `body` inside `catch_unwind`, encoding `Return(v)` as `Some(v)`.
        self.in_try_closure = true;
        let try_body_res = self.statements(body);
        self.in_try_closure = outer_in_try;
        let mut try_body_stmts = try_body_res?;
        try_body_stmts.push(S::leaf("identifier", "None"));
        let try_closure = S::node(
            "closure_expression",
            vec![
                S::node("closure_parameters", vec![tok("|"), tok("|")]).at("parameters"),
                tok("->"),
                opt_ret_ty.clone().at("return_type"),
                block(try_body_stmts).at("body"),
            ],
        );
        let catch_try = call(
            scoped(&["std", "panic", "catch_unwind"]),
            vec![call(
                scoped(&["std", "panic", "AssertUnwindSafe"]),
                vec![try_closure],
            )],
        );
        stmts.push(S::node(
            "let_declaration",
            vec![
                tok("let"),
                S::leaf("identifier", outcome_name.clone()).at("pattern"),
                tok(":"),
                result_ty.clone().at("type"),
                tok("="),
                catch_try.at("value"),
                tok(";"),
            ],
        ));

        // Step 2: If there are handlers and Step 1 panicked, dispatch handlers in order
        // inside `catch_unwind` so unmatched exceptions and handler-raised exceptions
        // both remain in `outcome` until `finally_body` has run.
        if !handlers.is_empty() {
            let mut dispatch = block(vec![statement(call(
                scoped(&["std", "panic", "resume_unwind"]),
                vec![S::leaf("identifier", exc_name.clone())],
            ))]);
            for h in handlers.iter().rev() {
                self.scopes.push(HashMap::new());
                if let (Some(name), Some(ex_ty)) = (&h.name, h.exception_type) {
                    self.scopes
                        .last_mut()
                        .context("scope")?
                        .insert(name.clone(), ex_ty);
                }
                self.in_try_closure = true;
                let h_stmts_res = self.statements(&h.body);
                self.in_try_closure = outer_in_try;
                self.scopes.pop();
                let mut h_stmts = h_stmts_res?;
                if let Some(ex_ty) = h.exception_type {
                    let ex_ty_node = self.ty(ex_ty)?;
                    let tag_node = string_literal_node(&encode_value_type(ex_ty));
                    let tagged_ty = S::node(
                        "tuple_type",
                        vec![
                            tok("("),
                            S::node(
                                "reference_type",
                                vec![
                                    tok("&"),
                                    S::node(
                                        "lifetime",
                                        vec![tok("'"), S::leaf("identifier", "static")],
                                    ),
                                    S::leaf("primitive_type", "str").at("type"),
                                ],
                            ),
                            tok(","),
                            ex_ty_node.clone(),
                            tok(")"),
                        ],
                    );
                    let bind_stmt = if let Some(name) = &h.name {
                        S::node(
                            "let_declaration",
                            vec![
                                tok("let"),
                                S::leaf("mutable_specifier", "mut"),
                                self.names.ident(name)?.at("pattern"),
                                tok(":"),
                                ex_ty_node.at("type"),
                                tok("="),
                                S::node(
                                    "field_expression",
                                    vec![
                                        S::leaf("identifier", box_name.clone()).at("value"),
                                        tok("."),
                                        S::leaf("integer_literal", "1").at("field"),
                                    ],
                                )
                                .at("value"),
                                tok(";"),
                            ],
                        )
                    } else {
                        S::node(
                            "let_declaration",
                            vec![
                                tok("let"),
                                tok("_").at("pattern"),
                                tok("="),
                                S::leaf("identifier", box_name.clone()).at("value"),
                                tok(";"),
                            ],
                        )
                    };
                    h_stmts.insert(0, bind_stmt);
                    h_stmts.push(S::leaf("identifier", "None"));
                    let downcast_call = S::node(
                        "call_expression",
                        vec![
                            S::node(
                                "generic_function",
                                vec![
                                    S::node(
                                        "field_expression",
                                        vec![
                                            S::leaf("identifier", exc_name.clone()).at("value"),
                                            tok("."),
                                            S::leaf("field_identifier", "downcast").at("field"),
                                        ],
                                    )
                                    .at("function"),
                                    tok("::"),
                                    S::node(
                                        "type_arguments",
                                        vec![tok("<"), tagged_ty.clone(), tok(">")],
                                    )
                                    .at("type_arguments"),
                                ],
                            )
                            .at("function"),
                            arguments(vec![]),
                        ],
                    );
                    let tag_check = binary_node(
                        S::node(
                            "field_expression",
                            vec![
                                S::leaf("identifier", box_name.clone()).at("value"),
                                tok("."),
                                S::leaf("integer_literal", "0").at("field"),
                            ],
                        ),
                        "==",
                        tag_node,
                    );
                    let check_expr = S::node(
                        "match_expression",
                        vec![
                            tok("match"),
                            downcast_call.at("value"),
                            S::node(
                                "match_block",
                                vec![
                                    tok("{"),
                                    S::node(
                                        "match_arm",
                                        vec![
                                            S::node(
                                                "match_pattern",
                                                vec![S::node(
                                                    "tuple_struct_pattern",
                                                    vec![
                                                        S::leaf("identifier", "Ok").at("type"),
                                                        tok("("),
                                                        S::leaf("identifier", box_name.clone()),
                                                        tok(")"),
                                                    ],
                                                )],
                                            )
                                            .at("pattern"),
                                            tok("=>"),
                                            S::node(
                                                "if_expression",
                                                vec![
                                                    tok("if"),
                                                    tag_check.at("condition"),
                                                    block(vec![call(
                                                        S::leaf("identifier", "Ok"),
                                                        vec![S::leaf(
                                                            "identifier",
                                                            box_name.clone(),
                                                        )],
                                                    )])
                                                    .at("consequence"),
                                                    S::node(
                                                        "else_clause",
                                                        vec![
                                                            tok("else"),
                                                            block(vec![call(
                                                                S::leaf("identifier", "Err"),
                                                                vec![S::leaf(
                                                                    "identifier",
                                                                    box_name.clone(),
                                                                )],
                                                            )]),
                                                        ],
                                                    )
                                                    .at("alternative"),
                                                ],
                                            )
                                            .at("value"),
                                        ],
                                    ),
                                    S::node(
                                        "match_arm",
                                        vec![
                                            S::node(
                                                "match_pattern",
                                                vec![S::node(
                                                    "tuple_struct_pattern",
                                                    vec![
                                                        S::leaf("identifier", "Err").at("type"),
                                                        tok("("),
                                                        S::leaf("identifier", exc_name.clone()),
                                                        tok(")"),
                                                    ],
                                                )],
                                            )
                                            .at("pattern"),
                                            tok("=>"),
                                            call(
                                                S::leaf("identifier", "Err"),
                                                vec![S::leaf("identifier", exc_name.clone())],
                                            )
                                            .at("value"),
                                            tok(","),
                                        ],
                                    ),
                                    tok("}"),
                                ],
                            )
                            .at("body"),
                        ],
                    );
                    let check_ty = S::node(
                        "generic_type",
                        vec![
                            S::node(
                                "scoped_type_identifier",
                                vec![
                                    S::node(
                                        "scoped_identifier",
                                        vec![
                                            S::leaf("identifier", "std").at("path"),
                                            tok("::"),
                                            S::leaf("identifier", "thread").at("name"),
                                        ],
                                    )
                                    .at("path"),
                                    tok("::"),
                                    S::leaf("type_identifier", "Result").at("name"),
                                ],
                            )
                            .at("type"),
                            S::node(
                                "type_arguments",
                                vec![
                                    tok("<"),
                                    S::node(
                                        "generic_type",
                                        vec![
                                            S::leaf("type_identifier", "Box").at("type"),
                                            S::node(
                                                "type_arguments",
                                                vec![tok("<"), tagged_ty, tok(">")],
                                            )
                                            .at("type_arguments"),
                                        ],
                                    ),
                                    tok(">"),
                                ],
                            )
                            .at("type_arguments"),
                        ],
                    );
                    let check_stmt = S::node(
                        "let_declaration",
                        vec![
                            tok("let"),
                            S::leaf("identifier", exc_name.clone()).at("pattern"),
                            tok(":"),
                            check_ty.at("type"),
                            tok("="),
                            check_expr.at("value"),
                            tok(";"),
                        ],
                    );
                    let dispatch_match = S::node(
                        "match_expression",
                        vec![
                            tok("match"),
                            S::leaf("identifier", exc_name.clone()).at("value"),
                            S::node(
                                "match_block",
                                vec![
                                    tok("{"),
                                    S::node(
                                        "match_arm",
                                        vec![
                                            S::node(
                                                "match_pattern",
                                                vec![S::node(
                                                    "tuple_struct_pattern",
                                                    vec![
                                                        S::leaf("identifier", "Ok").at("type"),
                                                        tok("("),
                                                        S::leaf("identifier", box_name.clone()),
                                                        tok(")"),
                                                    ],
                                                )],
                                            )
                                            .at("pattern"),
                                            tok("=>"),
                                            block(h_stmts).at("value"),
                                        ],
                                    ),
                                    S::node(
                                        "match_arm",
                                        vec![
                                            S::node(
                                                "match_pattern",
                                                vec![S::node(
                                                    "tuple_struct_pattern",
                                                    vec![
                                                        S::leaf("identifier", "Err").at("type"),
                                                        tok("("),
                                                        S::leaf("identifier", exc_name.clone()),
                                                        tok(")"),
                                                    ],
                                                )],
                                            )
                                            .at("pattern"),
                                            tok("=>"),
                                            dispatch.at("value"),
                                        ],
                                    ),
                                    tok("}"),
                                ],
                            )
                            .at("body"),
                        ],
                    );
                    dispatch = block(vec![check_stmt, statement(dispatch_match)]);
                } else {
                    // Catch-all handler (`exception_type: None`).
                    h_stmts.insert(
                        0,
                        S::node(
                            "let_declaration",
                            vec![
                                tok("let"),
                                tok("_").at("pattern"),
                                tok("="),
                                S::leaf("identifier", exc_name.clone()).at("value"),
                                tok(";"),
                            ],
                        ),
                    );
                    h_stmts.push(S::leaf("identifier", "None"));
                    dispatch = block(h_stmts);
                }
            }
            let handler_body = if dispatch.kind == "block" {
                dispatch
            } else {
                block(vec![statement(dispatch)])
            };
            let handler_closure = S::node(
                "closure_expression",
                vec![
                    S::node("closure_parameters", vec![tok("|"), tok("|")]).at("parameters"),
                    tok("->"),
                    opt_ret_ty.at("return_type"),
                    handler_body.at("body"),
                ],
            );
            let catch_handler = call(
                scoped(&["std", "panic", "catch_unwind"]),
                vec![call(
                    scoped(&["std", "panic", "AssertUnwindSafe"]),
                    vec![handler_closure],
                )],
            );
            let match_outcome = S::node(
                "match_expression",
                vec![
                    tok("match"),
                    S::leaf("identifier", outcome_name.clone()).at("value"),
                    S::node(
                        "match_block",
                        vec![
                            tok("{"),
                            S::node(
                                "match_arm",
                                vec![
                                    S::node(
                                        "match_pattern",
                                        vec![S::node(
                                            "tuple_struct_pattern",
                                            vec![
                                                S::leaf("identifier", "Ok").at("type"),
                                                tok("("),
                                                S::leaf("identifier", ok_name.clone()),
                                                tok(")"),
                                            ],
                                        )],
                                    )
                                    .at("pattern"),
                                    tok("=>"),
                                    call(
                                        S::leaf("identifier", "Ok"),
                                        vec![S::leaf("identifier", ok_name)],
                                    )
                                    .at("value"),
                                    tok(","),
                                ],
                            ),
                            S::node(
                                "match_arm",
                                vec![
                                    S::node(
                                        "match_pattern",
                                        vec![S::node(
                                            "tuple_struct_pattern",
                                            vec![
                                                S::leaf("identifier", "Err").at("type"),
                                                tok("("),
                                                S::leaf("identifier", exc_name.clone()),
                                                tok(")"),
                                            ],
                                        )],
                                    )
                                    .at("pattern"),
                                    tok("=>"),
                                    catch_handler.at("value"),
                                    tok(","),
                                ],
                            ),
                            tok("}"),
                        ],
                    )
                    .at("body"),
                ],
            );
            stmts.push(S::node(
                "let_declaration",
                vec![
                    tok("let"),
                    S::leaf("identifier", outcome_name.clone()).at("pattern"),
                    tok(":"),
                    result_ty.at("type"),
                    tok("="),
                    match_outcome.at("value"),
                    tok(";"),
                ],
            ));
        }

        // Step 3: Run `finally_body` unconditionally at the enclosing level.
        if !finally_body.is_empty() {
            stmts.extend(self.statements(finally_body)?);
        }

        // Step 4: Resume the pending return or unhandled exception.
        let resume_return = if outer_in_try {
            statement(S::node(
                "return_expression",
                vec![
                    tok("return"),
                    call(
                        S::leaf("identifier", "Some"),
                        vec![S::leaf("identifier", ret_name.clone())],
                    ),
                ],
            ))
        } else if self.current_return_type == ValueType::Unit {
            statement(S::node("return_expression", vec![tok("return")]))
        } else {
            statement(S::node(
                "return_expression",
                vec![tok("return"), S::leaf("identifier", ret_name.clone())],
            ))
        };
        let ok_some_pat = if !outer_in_try && self.current_return_type == ValueType::Unit {
            tok("_")
        } else {
            S::leaf("identifier", ret_name)
        };
        stmts.push(statement(S::node(
            "match_expression",
            vec![
                tok("match"),
                S::leaf("identifier", outcome_name).at("value"),
                S::node(
                    "match_block",
                    vec![
                        tok("{"),
                        S::node(
                            "match_arm",
                            vec![
                                S::node(
                                    "match_pattern",
                                    vec![S::node(
                                        "tuple_struct_pattern",
                                        vec![
                                            S::leaf("identifier", "Ok").at("type"),
                                            tok("("),
                                            S::node(
                                                "tuple_struct_pattern",
                                                vec![
                                                    S::leaf("identifier", "Some").at("type"),
                                                    tok("("),
                                                    ok_some_pat,
                                                    tok(")"),
                                                ],
                                            ),
                                            tok(")"),
                                        ],
                                    )],
                                )
                                .at("pattern"),
                                tok("=>"),
                                block(vec![resume_return]).at("value"),
                            ],
                        ),
                        S::node(
                            "match_arm",
                            vec![
                                S::node(
                                    "match_pattern",
                                    vec![S::node(
                                        "tuple_struct_pattern",
                                        vec![
                                            S::leaf("identifier", "Ok").at("type"),
                                            tok("("),
                                            S::leaf("identifier", "None"),
                                            tok(")"),
                                        ],
                                    )],
                                )
                                .at("pattern"),
                                tok("=>"),
                                block(vec![]).at("value"),
                            ],
                        ),
                        S::node(
                            "match_arm",
                            vec![
                                S::node(
                                    "match_pattern",
                                    vec![S::node(
                                        "tuple_struct_pattern",
                                        vec![
                                            S::leaf("identifier", "Err").at("type"),
                                            tok("("),
                                            S::leaf("identifier", exc_name.clone()),
                                            tok(")"),
                                        ],
                                    )],
                                )
                                .at("pattern"),
                                tok("=>"),
                                block(vec![statement(call(
                                    scoped(&["std", "panic", "resume_unwind"]),
                                    vec![S::leaf("identifier", exc_name)],
                                ))])
                                .at("value"),
                            ],
                        ),
                        tok("}"),
                    ],
                )
                .at("body"),
            ],
        )));

        Ok(statement(block(stmts)))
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
    fn may_raise(&self, stmts: &[Statement]) -> bool {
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

fn string_literal_node(s: &str) -> S {
    S::node(
        "string_literal",
        vec![tok("\""), S::leaf("string_content", s), tok("\"")],
    )
}

fn encode_value_type(ty: ValueType) -> String {
    match ty {
        ValueType::Integer => "int".into(),
        ValueType::Float => "f64".into(),
        ValueType::Float32 => "f32".into(),
        ValueType::Boolean => "bool".into(),
        ValueType::String => "str".into(),
        ValueType::Bytes => "bytes".into(),
        ValueType::Unit => "unit".into(),
        ValueType::Fixed { bits, signedness } => format!(
            "fixed:{}:{}",
            if signedness == Signedness::Signed {
                's'
            } else {
                'u'
            },
            bits
        ),
        ValueType::Vector {
            lanes,
            bits,
            signedness,
        } => format!(
            "vec:{lanes}:{}:{}",
            if signedness == Signedness::Signed {
                's'
            } else {
                'u'
            },
            bits
        ),
        ValueType::Pointer => "ptr".into(),
        ValueType::Aggregate(id) => format!("agg:{}", id.0),
        ValueType::Reference(id) => format!("ref:{}", id.0),
        ValueType::Dynamic => "dyn".into(),
        ValueType::Char => "char".into(),
        ValueType::Never => "never".into(),
        ValueType::Float16 => "f16".into(),
        ValueType::Float128 => "f128".into(),
        ValueType::Decimal { precision, scale } => format!("dec:{precision}:{scale}"),
        ValueType::Complex { format } => format!("cplx:{format:?}"),
        ValueType::FloatVector { lanes, format } => format!("fvec:{lanes}:{format:?}"),
        ValueType::TypeParam(idx) => format!("tparam:{idx}"),
    }
}

/// Whether `stmts` contains a `Break` or `Continue` targeting a loop outside
/// `stmts` (or a `Return` when `forbid_return` is true).
fn has_unenclosed_control_flow(stmts: &[Statement], forbid_return: bool) -> bool {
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
fn collect_block_rw(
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
