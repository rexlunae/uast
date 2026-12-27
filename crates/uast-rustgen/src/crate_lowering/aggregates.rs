//! Records, arrays, globals and addresses in the Rust crate: a record is a
//! `#[repr(C)]` struct (a union when it overlaps), an array is `[T; N]`, a
//! global is a `static mut`, and an address is a raw borrow.
#[allow(unused_imports)]
use super::*;
use uast_semantic::{Hold, Place, Projection, TypeDefinition, TypeId, Visibility};

/// Rust primitive type names a record may not take.
const PRIMITIVES: &[&str] = &[
    "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64",
    "i128", "isize", "f32", "f64", "std", "core",
];

/// The names Rust's prelude (that of the 2024 edition the crate is
/// written in) gives every module, which a record or an interface named
/// so would hide from the Rust written out (`Option<&T>`, `Some`, `None`,
/// `Box<dyn I>`, `Vec`, the traits a value has).
const PRELUDE: &[&str] = &[
    "Copy",
    "Send",
    "Sized",
    "Sync",
    "Unpin",
    "Drop",
    "Fn",
    "FnMut",
    "FnOnce",
    "Box",
    "ToOwned",
    "Clone",
    "PartialEq",
    "PartialOrd",
    "Eq",
    "Ord",
    "AsRef",
    "AsMut",
    "Into",
    "From",
    "Default",
    "Iterator",
    "Extend",
    "IntoIterator",
    "DoubleEndedIterator",
    "ExactSizeIterator",
    "Option",
    "Some",
    "None",
    "Result",
    "Ok",
    "Err",
    "String",
    "ToString",
    "Vec",
    "TryFrom",
    "TryInto",
    "FromIterator",
    "Future",
    "IntoFuture",
];

/// The Rust names of what a program defines at the top: its records and globals.
#[derive(Clone)]
pub(crate) struct Names {
    /// By type index; `None` for an array, which has no name.
    pub(crate) types: Vec<Option<String>>,
    /// Each global's Rust name and type.
    pub(crate) globals: HashMap<String, (String, ValueType)>,
    /// The globals that are named constants ([`uast_semantic::Global::constant`]):
    /// a Rust `const`, read with no `unsafe`.
    pub(crate) constants: HashSet<String>,
    /// The name of the function that reads one byte of text, which
    /// nothing in the program is named.
    pub(crate) text_element: String,
    /// How each name Rust keeps ([`KEPT`]) is spelled: with `_` after it,
    /// as many as make it no name of the program, so that it is spelled
    /// apart from every function, variable, field and global.
    pub(crate) kept: HashMap<String, String>,
}

impl Names {
    /// Rust names for `program`'s records and globals. A record's or an
    /// interface's name is kept unless it is spelled as a primitive type or
    /// a name of the prelude ([`PRELUDE`]), or another's, in which case `_`
    /// is appended until it is neither. A global's name is kept
    /// unless a function, a parameter of a function or of a method of an
    /// interface, or a local binding uses it (Rust does not let a local binding
    /// hide a static), in which case `_` is appended until it is unique; one
    /// spelled as a name the lowering binds for itself (`vector_a`, `lane`,
    /// `lent`, `argument`, with any `_` after) gets `_global` first.
    pub(crate) fn of(program: &Program) -> Result<Self> {
        let named = names(program);
        let mut kept: HashMap<String, String> = HashMap::new();
        for name in KEPT {
            let mut rust = format!("{name}_");
            while named.contains(rust.as_str()) || kept.values().any(|other| *other == rust) {
                rust.push('_');
            }
            kept.insert(name.to_string(), rust);
        }
        let identifier = |name: &str| spelled(name, &kept);
        let mut types = vec![];
        let mut taken_types = HashSet::new();
        for definition in &program.types {
            types.push(match definition {
                TypeDefinition::Record { name, .. }
                | TypeDefinition::Object { name, .. }
                | TypeDefinition::Interface { name, .. }
                | TypeDefinition::Enum { name, .. } => {
                    let mut rust = identifier(name)?;
                    while PRIMITIVES.contains(&rust.as_str())
                        || PRELUDE.contains(&rust.as_str())
                        || !taken_types.insert(rust.clone())
                    {
                        rust.push('_');
                    }
                    Some(rust)
                }
                TypeDefinition::Array { .. }
                | TypeDefinition::List { .. }
                | TypeDefinition::Access { .. }
                | TypeDefinition::Run { .. }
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
                | TypeDefinition::GenericInstance { .. } => None,
            });
        }
        let mut used: HashSet<String> = HashSet::new();
        for f in &program.functions {
            used.insert(identifier(&f.name)?);
            for p in &f.parameters {
                used.insert(identifier(&p.name)?);
            }
            bound(&f.body, &kept, &mut used)?;
        }
        bound(&program.body, &kept, &mut used)?;
        // A method's parameters are those of its `trait` item and of
        // each `impl` of it.
        for definition in &program.types {
            if let TypeDefinition::Interface { methods, .. } = definition {
                for p in methods.iter().flat_map(|m| &m.parameters) {
                    used.insert(identifier(&p.name)?);
                }
            }
        }
        let mut globals = HashMap::new();
        let mut constants = HashSet::new();
        let mut taken: HashSet<String> = HashSet::new();
        for g in &program.globals {
            let mut rust = identifier(&g.name)?;
            // The lowering binds names of its own, with `_` added until they are
            // unused; a global is never spelled as one of them.
            if super::vectors::is_temporary(&rust)
                || rust.trim_end_matches('_') == super::interfaces::LENT
                || rust.trim_end_matches('_') == super::members::ARGUMENT
            {
                rust.push_str("_global");
            }
            while used.contains(&rust) || taken.contains(&rust) {
                rust.push('_');
            }
            taken.insert(rust.clone());
            globals.insert(g.name.clone(), (rust, g.value_type));
            if g.constant {
                constants.insert(g.name.clone());
            }
        }
        let mut text_element = "text_element".to_string();
        while used.contains(&text_element) || taken.contains(&text_element) {
            text_element.push('_');
        }
        Ok(Self {
            types,
            globals,
            constants,
            text_element,
            kept,
        })
    }

    /// The Rust identifier for a source name: raw for a keyword, and for
    /// a name Rust keeps, its spelling apart from every name of the
    /// program ([`Names::kept`]).
    pub(crate) fn identifier(&self, name: &str) -> Result<String> {
        spelled(name, &self.kept)
    }

    /// [`Names::identifier`], as an identifier of the tree.
    pub(crate) fn ident(&self, name: &str) -> Result<S> {
        Ok(S::leaf("identifier", self.identifier(name)?))
    }

    /// `base` with `_` appended until it is not the Rust name of any global,
    /// for a parameter or pattern binding the lowering writes for itself
    /// (Rust does not let a local binding shadow a `static` or `const`).
    pub(crate) fn fresh_local(&self, base: &str) -> String {
        let mut name = base.to_string();
        while self.globals.values().any(|(rust, _)| *rust == name) {
            name.push('_');
        }
        name
    }
}

/// Every name `program` gives anything: its types, fields, interfaces and
/// their methods and parameters, functions, parameters, variables,
/// globals, the functions it declares and their parameters, and the
/// members of its records.
fn names(program: &Program) -> HashSet<&str> {
    fn bound<'a>(body: &'a [Statement], out: &mut HashSet<&'a str>) {
        for s in body {
            match s {
                Statement::Let { name, .. }
                | Statement::Assign { name, .. }
                | Statement::Unbind { name } => {
                    out.insert(name);
                }
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    bound(then_body, out);
                    bound(else_body, out);
                }
                Statement::While { body, .. } => bound(body, out),
                Statement::ForEach { name, body, .. } => {
                    out.insert(name);
                    bound(body, out);
                }
                Statement::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    bound(body, out);
                    for handler in handlers {
                        out.extend(handler.name.as_deref());
                        bound(&handler.body, out);
                    }
                    bound(else_body, out);
                    bound(finally_body, out);
                }
                _ => {}
            }
        }
    }
    let mut out = HashSet::new();
    for definition in &program.types {
        match definition {
            TypeDefinition::Record { name, fields, .. }
            | TypeDefinition::Object { name, fields, .. } => {
                out.insert(name.as_str());
                out.extend(fields.iter().map(|f| f.name.as_str()));
            }
            TypeDefinition::Interface { name, methods, .. } => {
                out.insert(name);
                for method in methods {
                    out.insert(&method.name);
                    out.insert(&method.function);
                    out.extend(method.parameters.iter().map(|p| p.name.as_str()));
                }
            }
            _ => {}
        }
    }
    for f in &program.functions {
        out.insert(&f.name);
        out.extend(f.parameters.iter().map(|p| p.name.as_str()));
        bound(&f.body, &mut out);
    }
    bound(&program.body, &mut out);
    out.extend(program.globals.iter().map(|g| g.name.as_str()));
    for d in &program.declarations {
        out.insert(&d.name);
        out.extend(d.parameters.iter().map(|p| p.name.as_str()));
    }
    for m in &program.members {
        out.insert(&m.name);
    }
    out
}

/// Adds the Rust names of the variables `body` binds, each name Rust
/// keeps spelled as `kept` spells it.
fn bound(
    body: &[Statement],
    kept: &HashMap<String, String>,
    out: &mut HashSet<String>,
) -> Result<()> {
    for s in body {
        match s {
            Statement::Let { name, .. } => {
                out.insert(spelled(name, kept)?);
            }
            Statement::If {
                then_body,
                else_body,
                ..
            } => {
                bound(then_body, kept, out)?;
                bound(else_body, kept, out)?;
            }
            Statement::While { body, .. } => bound(body, kept, out)?,
            _ => {}
        }
    }
    Ok(())
}

/// `receiver.cast::<T>()`.
pub(crate) fn cast_pointer(receiver: S, to: S) -> S {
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
                            S::leaf("field_identifier", "cast").at("field"),
                        ],
                    )
                    .at("function"),
                    tok("::"),
                    S::node("type_arguments", vec![tok("<"), to, tok(">")]).at("type_arguments"),
                ],
            )
            .at("function"),
            arguments(vec![]),
        ],
    )
}

/// `path::<T>()` for a scoped function path.
fn generic_call(path: &[&str], ty: S) -> S {
    S::node(
        "call_expression",
        vec![
            S::node(
                "generic_function",
                vec![
                    scoped(path).at("function"),
                    tok("::"),
                    S::node("type_arguments", vec![tok("<"), ty, tok(">")]).at("type_arguments"),
                ],
            )
            .at("function"),
            arguments(vec![]),
        ],
    )
}

pub(crate) fn attribute_item(name: &str, arguments: &[&str]) -> S {
    let mut tree = vec![tok("(")];
    for (i, a) in arguments.iter().enumerate() {
        if i > 0 {
            tree.push(tok(","));
        }
        let kind = if matches!(
            *a,
            "i8" | "u8"
                | "i16"
                | "u16"
                | "i32"
                | "u32"
                | "i64"
                | "u64"
                | "i128"
                | "u128"
                | "isize"
                | "usize"
        ) {
            "primitive_type"
        } else {
            "identifier"
        };
        tree.push(S::leaf(kind, *a));
    }
    tree.push(tok(")"));
    S::node(
        "attribute_item",
        vec![
            tok("#"),
            tok("["),
            S::node(
                "attribute",
                vec![
                    S::leaf("identifier", name),
                    S::node("token_tree", tree).at("arguments"),
                ],
            ),
            tok("]"),
        ],
    )
}

fn repr_with_arg(kind: &str, value: u64) -> S {
    let arg_tree = S::node(
        "token_tree",
        vec![
            tok("("),
            S::leaf("integer_literal", value.to_string()),
            tok(")"),
        ],
    );
    let tree = vec![
        tok("("),
        S::leaf("identifier", "C"),
        tok(","),
        S::leaf("identifier", kind),
        arg_tree,
        tok(")"),
    ];
    S::node(
        "attribute_item",
        vec![
            tok("#"),
            tok("["),
            S::node(
                "attribute",
                vec![
                    S::leaf("identifier", "repr"),
                    S::node("token_tree", tree).at("arguments"),
                ],
            ),
            tok("]"),
        ],
    )
}

impl Lowerer<'_> {
    /// The Rust type of a value type.
    pub(crate) fn ty(&self, t: ValueType) -> Result<S> {
        if t == ValueType::Integer {
            self.uses_integer.set(true);
        }
        if let ValueType::Reference(id) = t {
            return self.reference_type(id);
        }
        let ValueType::Aggregate(id) = t else {
            return rust_type(t);
        };
        Ok(match self.definition(id)? {
            TypeDefinition::Record { .. } => {
                let name = self.names.types[id.0 as usize]
                    .clone()
                    .context("a record without a name")?;
                self.type_reference(id, &name)
            }
            TypeDefinition::Array { element, length } => S::node(
                "array_type",
                vec![
                    tok("["),
                    self.ty(*element)?.at("element"),
                    tok(";"),
                    S::leaf("integer_literal", length.to_string()).at("length"),
                    tok("]"),
                ],
            ),
            // Text that is UTF-8: `str`.
            TypeDefinition::Run { utf8: true, .. } => S::leaf("primitive_type", "str"),
            // What ends at its first zero: `CStr`, of 8-bit elements.
            TypeDefinition::Run {
                element,
                terminated: true,
                ..
            } => {
                if !matches!(element, ValueType::Fixed { bits: 8, .. }) {
                    bail!("a run of {element:?} that ends at a zero has no Rust type here");
                }
                scoped_type(&["core", "ffi", "CStr"])
            }
            // `[T]`, which only a reference reaches.
            TypeDefinition::Run { element, .. } => S::node(
                "array_type",
                vec![tok("["), self.ty(*element)?.at("element"), tok("]")],
            ),
            TypeDefinition::Interface { .. } => self.interface_type(id)?,
            TypeDefinition::Enum { .. } => {
                let name = self.names.types[id.0 as usize]
                    .clone()
                    .context("an enum without a name")?;
                self.type_reference(id, &name)
            }
            TypeDefinition::Optional { value } => S::node(
                "generic_type",
                vec![
                    S::leaf("type_identifier", "Option").at("type"),
                    S::node("type_arguments", vec![tok("<"), self.ty(*value)?, tok(">")])
                        .at("type_arguments"),
                ],
            ),
            TypeDefinition::Tuple { elements } => {
                let mut children = vec![tok("(")];
                for (i, el) in elements.iter().enumerate() {
                    if i > 0 {
                        children.push(tok(","));
                    }
                    children.push(self.ty(*el)?);
                }
                if elements.len() == 1 {
                    children.push(tok(","));
                }
                children.push(tok(")"));
                S::node("tuple_type", children)
            }
            TypeDefinition::Mapping {
                key,
                value,
                ordered,
            } => {
                let path = if *ordered {
                    scoped_type(&["std", "collections", "BTreeMap"])
                } else {
                    scoped_type(&["std", "collections", "HashMap"])
                };
                S::node(
                    "generic_type",
                    vec![
                        path.at("type"),
                        S::node(
                            "type_arguments",
                            vec![
                                tok("<"),
                                self.ty(*key)?,
                                tok(","),
                                self.ty(*value)?,
                                tok(">"),
                            ],
                        )
                        .at("type_arguments"),
                    ],
                )
            }
            TypeDefinition::Set { element, ordered } => {
                let path = if *ordered {
                    scoped_type(&["std", "collections", "BTreeSet"])
                } else {
                    scoped_type(&["std", "collections", "HashSet"])
                };
                S::node(
                    "generic_type",
                    vec![
                        path.at("type"),
                        S::node(
                            "type_arguments",
                            vec![tok("<"), self.ty(*element)?, tok(">")],
                        )
                        .at("type_arguments"),
                    ],
                )
            }
            TypeDefinition::Function {
                parameters,
                return_type,
                capture,
                ..
            } => {
                let mut params = vec![tok("(")];
                for (i, p) in parameters.iter().enumerate() {
                    if i > 0 {
                        params.push(tok(","));
                    }
                    params.push(self.ty(*p)?);
                }
                params.push(tok(")"));
                let param_list = S::node("parameters", params).at("parameters");
                match capture {
                    uast_semantic::CaptureKind::None => {
                        let mut children = vec![tok("fn"), param_list];
                        if *return_type != ValueType::Unit {
                            children.push(tok("->"));
                            children.push(self.ty(*return_type)?.at("return_type"));
                        }
                        S::node("function_type", children)
                    }
                    _ => {
                        let trait_name = match capture {
                            uast_semantic::CaptureKind::Mutable => "FnMut",
                            uast_semantic::CaptureKind::Once => "FnOnce",
                            _ => "Fn",
                        };
                        let mut trait_children = vec![
                            S::leaf("type_identifier", trait_name).at("trait"),
                            param_list,
                        ];
                        if *return_type != ValueType::Unit {
                            trait_children.push(tok("->"));
                            trait_children.push(self.ty(*return_type)?.at("return_type"));
                        }
                        let dyn_fn = S::node(
                            "dynamic_type",
                            vec![
                                tok("dyn"),
                                S::node("function_type", trait_children).at("trait"),
                            ],
                        );
                        S::node(
                            "generic_type",
                            vec![
                                S::leaf("type_identifier", "Box").at("type"),
                                S::node("type_arguments", vec![tok("<"), dyn_fn, tok(">")])
                                    .at("type_arguments"),
                            ],
                        )
                    }
                }
            }
            TypeDefinition::Cell { inner, kind } => {
                let path = match kind {
                    uast_semantic::CellKind::Copy => scoped_type(&["std", "cell", "Cell"]),
                    uast_semantic::CellKind::RuntimeChecked => {
                        scoped_type(&["std", "cell", "RefCell"])
                    }
                    uast_semantic::CellKind::Mutex => scoped_type(&["std", "sync", "Mutex"]),
                    uast_semantic::CellKind::RwLock => scoped_type(&["std", "sync", "RwLock"]),
                    uast_semantic::CellKind::Atomic => scoped_type(&["std", "sync", "Mutex"]),
                };
                S::node(
                    "generic_type",
                    vec![
                        path.at("type"),
                        S::node("type_arguments", vec![tok("<"), self.ty(*inner)?, tok(">")])
                            .at("type_arguments"),
                    ],
                )
            }
            TypeDefinition::Future { output } => {
                let fut = S::node(
                    "generic_type",
                    vec![
                        scoped_type(&["std", "future", "Future"]).at("type"),
                        S::node(
                            "type_arguments",
                            vec![
                                tok("<"),
                                S::node(
                                    "type_binding",
                                    vec![
                                        S::leaf("type_identifier", "Output").at("name"),
                                        tok("="),
                                        self.ty(*output)?.at("type"),
                                    ],
                                ),
                                tok(">"),
                            ],
                        )
                        .at("type_arguments"),
                    ],
                );
                let boxed = S::node(
                    "generic_type",
                    vec![
                        S::leaf("type_identifier", "Box").at("type"),
                        S::node(
                            "type_arguments",
                            vec![
                                tok("<"),
                                S::node("dynamic_type", vec![tok("dyn"), fut.at("trait")]),
                                tok(">"),
                            ],
                        )
                        .at("type_arguments"),
                    ],
                );
                S::node(
                    "generic_type",
                    vec![
                        scoped_type(&["std", "pin", "Pin"]).at("type"),
                        S::node("type_arguments", vec![tok("<"), boxed, tok(">")])
                            .at("type_arguments"),
                    ],
                )
            }
            TypeDefinition::Generator { yielded, .. } => {
                // A lazy iterator state machine is returned boxed as a trait object.
                let mut item_args = vec![tok("<")];
                item_args.push(S::node(
                    "type_binding",
                    vec![
                        S::leaf("type_identifier", "Item").at("name"),
                        tok("="),
                        self.ty(*yielded)?.at("type"),
                    ],
                ));
                item_args.push(tok(">"));
                let iterator = S::node(
                    "generic_type",
                    vec![
                        S::leaf("type_identifier", "Iterator").at("type"),
                        S::node("type_arguments", item_args).at("type_arguments"),
                    ],
                );
                let dyn_iterator = S::node("dynamic_type", vec![tok("dyn"), iterator.at("trait")]);
                S::node(
                    "generic_type",
                    vec![
                        S::leaf("type_identifier", "Box").at("type"),
                        S::node("type_arguments", vec![tok("<"), dyn_iterator, tok(">")])
                            .at("type_arguments"),
                    ],
                )
            }
            TypeDefinition::Channel {
                element, capacity, ..
            } => {
                let sender = if capacity.is_some() {
                    scoped_type(&["std", "sync", "mpsc", "SyncSender"])
                } else {
                    scoped_type(&["std", "sync", "mpsc", "Sender"])
                };
                let sender = S::node(
                    "generic_type",
                    vec![
                        sender.at("type"),
                        S::node(
                            "type_arguments",
                            vec![tok("<"), self.ty(*element)?, tok(">")],
                        )
                        .at("type_arguments"),
                    ],
                );
                let receiver = S::node(
                    "generic_type",
                    vec![
                        scoped_type(&["std", "sync", "mpsc", "Receiver"]).at("type"),
                        S::node(
                            "type_arguments",
                            vec![tok("<"), self.ty(*element)?, tok(">")],
                        )
                        .at("type_arguments"),
                    ],
                );
                let mut fields = vec![tok("("), sender, tok(","), receiver];
                if capacity.is_some() {
                    let counter = S::node(
                        "generic_type",
                        vec![
                            scoped_type(&["std", "sync", "Arc"]).at("type"),
                            S::node(
                                "type_arguments",
                                vec![
                                    tok("<"),
                                    scoped_type(&["std", "sync", "atomic", "AtomicUsize"]),
                                    tok(">"),
                                ],
                            )
                            .at("type_arguments"),
                        ],
                    );
                    fields.push(tok(","));
                    fields.push(counter);
                }
                fields.push(tok(")"));
                S::node("tuple_type", fields)
            }
            TypeDefinition::ThreadHandle { result } => S::node(
                "generic_type",
                vec![
                    scoped_type(&["std", "thread", "JoinHandle"]).at("type"),
                    S::node(
                        "type_arguments",
                        vec![tok("<"), self.ty(*result)?, tok(">")],
                    )
                    .at("type_arguments"),
                ],
            ),
            TypeDefinition::GenericInstance { base, arguments } => {
                let base_ty = self.ty(ValueType::Aggregate(*base))?;
                let mut args = vec![tok("<")];
                for (i, a) in arguments.iter().enumerate() {
                    if i > 0 {
                        args.push(tok(","));
                    }
                    args.push(self.ty(*a)?);
                }
                args.push(tok(">"));
                S::node(
                    "generic_type",
                    vec![
                        base_ty.at("type"),
                        S::node("type_arguments", args).at("type_arguments"),
                    ],
                )
            }
            TypeDefinition::Object { .. }
            | TypeDefinition::List { .. }
            | TypeDefinition::Access { .. } => {
                bail!("type {} is reached only through a reference", id.0)
            }
        })
    }

    pub(crate) fn definition(&self, id: TypeId) -> Result<&TypeDefinition> {
        self.program
            .definition(id)
            .with_context(|| format!("type {} is not defined", id.0))
    }

    /// Whether the Rust type written for `ty` names the aggregate type `id`.
    fn type_mentions(&self, ty: ValueType, id: TypeId, seen: &mut HashSet<TypeId>) -> bool {
        match ty {
            ValueType::Aggregate(other) => {
                if other == id {
                    return true;
                }
                if !seen.insert(other) {
                    return false;
                }
                let mentioned = match self.program.types.get(other.0 as usize) {
                    Some(TypeDefinition::Array { element, .. })
                    | Some(TypeDefinition::Run { element, .. }) => {
                        self.type_mentions(*element, id, seen)
                    }
                    Some(TypeDefinition::List { element }) => {
                        self.type_mentions(*element, id, seen)
                    }
                    Some(TypeDefinition::Optional { value }) => {
                        self.type_mentions(*value, id, seen)
                    }
                    Some(TypeDefinition::Tuple { elements }) => {
                        elements.iter().any(|e| self.type_mentions(*e, id, seen))
                    }
                    Some(TypeDefinition::Mapping { key, value, .. }) => {
                        self.type_mentions(*key, id, seen) || self.type_mentions(*value, id, seen)
                    }
                    Some(TypeDefinition::Set { element, .. }) => {
                        self.type_mentions(*element, id, seen)
                    }
                    Some(TypeDefinition::Function {
                        parameters,
                        return_type,
                        ..
                    }) => {
                        parameters.iter().any(|p| self.type_mentions(*p, id, seen))
                            || self.type_mentions(*return_type, id, seen)
                    }
                    Some(TypeDefinition::Future { output }) => {
                        self.type_mentions(*output, id, seen)
                    }
                    Some(TypeDefinition::Generator { yielded, returned }) => {
                        self.type_mentions(*yielded, id, seen)
                            || self.type_mentions(*returned, id, seen)
                    }
                    Some(TypeDefinition::Channel { element, .. }) => {
                        self.type_mentions(*element, id, seen)
                    }
                    Some(TypeDefinition::ThreadHandle { result }) => {
                        self.type_mentions(*result, id, seen)
                    }
                    Some(TypeDefinition::Cell { inner, .. }) => {
                        self.type_mentions(*inner, id, seen)
                    }
                    Some(TypeDefinition::GenericInstance { base, arguments }) => {
                        self.type_mentions(ValueType::Aggregate(*base), id, seen)
                            || arguments.iter().any(|a| self.type_mentions(*a, id, seen))
                    }
                    _ => false,
                };
                seen.remove(&other);
                mentioned
            }
            ValueType::Reference(other) => {
                if !seen.insert(other) {
                    return false;
                }
                let mentioned = match self.program.types.get(other.0 as usize) {
                    Some(TypeDefinition::Access { target, .. }) => {
                        self.type_mentions(*target, id, seen)
                    }
                    Some(TypeDefinition::List { element }) => {
                        self.type_mentions(*element, id, seen)
                    }
                    _ => false,
                };
                seen.remove(&other);
                mentioned
            }
            _ => false,
        }
    }

    /// Whether a `__UastException` variant holds the aggregate type `id`.
    pub(crate) fn exception_payload_type(&self, id: TypeId) -> bool {
        let types = self.exception_types.borrow();
        let mut seen = HashSet::new();
        types
            .iter()
            .any(|ty| self.type_mentions(*ty, id, &mut seen))
    }

    /// The visibility of a type item. A payload of the crate-level
    /// `__UastException` lives in a variant at the crate root, so a
    /// module-scoped payload not already visible across the crate is
    /// widened to `pub(crate)`.
    fn type_item_visibility(&self, id: TypeId) -> Result<Option<S>> {
        let narrow = self.program.type_meta.get(&id).is_some_and(|meta| {
            matches!(meta.visibility, Visibility::Private | Visibility::Module)
        });
        if narrow && self.type_module(id).is_some() && self.exception_payload_type(id) {
            return Ok(Some(crate_visibility()));
        }
        self.type_visibility(id)
    }

    /// The items for the records: `#[repr(C)] #[derive(Clone, Copy)] struct`s,
    /// or `union`s for overlapping ones.
    pub(crate) fn type_items(
        &self,
        members: &mut HashMap<usize, Vec<S>>,
    ) -> Result<Vec<(Option<usize>, S)>> {
        let mut items = vec![];
        for (index, definition) in self.program.types.iter().enumerate() {
            if self
                .externals
                .is_some_and(|externals| externals.types.contains_key(&TypeId(index as u32)))
            {
                continue;
            }
            let module = self.type_module(TypeId(index as u32));
            if let Some(item) = self.object_item(index)? {
                items.push((module, item));
                continue;
            }
            if let TypeDefinition::Enum {
                variants,
                discriminant,
                ..
            } = definition
            {
                let name = self.names.types[index].clone().context("enum name")?;
                let has_data = variants.iter().any(|v| !v.fields.is_empty());
                let has_explicit_disc = variants.iter().any(|v| v.discriminant.is_some());
                let repr_name: Option<String> = match discriminant {
                    Some(ValueType::Fixed { bits, signedness }) => {
                        Some(primitive(*bits, *signedness)?)
                    }
                    Some(ValueType::Pointer) => Some("usize".into()),
                    Some(_) => Some("C".into()),
                    None if has_data && has_explicit_disc => Some("u32".into()),
                    None => None,
                };
                let mut body = vec![tok("{")];
                for (vi, variant) in variants.iter().enumerate() {
                    if vi > 0 {
                        body.push(tok(","));
                    }
                    let mut vchildren = vec![
                        S::leaf("identifier", self.names.identifier(&variant.name)?).at("name"),
                    ];
                    if !variant.fields.is_empty() {
                        let mut fbody = vec![tok("{")];
                        for (fi, field) in variant.fields.iter().enumerate() {
                            if fi > 0 {
                                fbody.push(tok(","));
                            }
                            fbody.push(S::node(
                                "field_declaration",
                                vec![
                                    S::leaf(
                                        "field_identifier",
                                        self.names.identifier(&field.name)?,
                                    )
                                    .at("name"),
                                    tok(":"),
                                    self.ty(field.value_type)?.at("type"),
                                ],
                            ));
                        }
                        fbody.push(tok("}"));
                        vchildren.push(S::node("field_declaration_list", fbody).at("body"));
                    }
                    if let Some(disc_val) = variant.discriminant {
                        let disc_expr = if disc_val < 0 {
                            S::node(
                                "unary_expression",
                                vec![
                                    tok("-"),
                                    S::leaf("integer_literal", disc_val.unsigned_abs().to_string()),
                                ],
                            )
                        } else {
                            S::leaf("integer_literal", disc_val.to_string())
                        };
                        vchildren.push(tok("="));
                        vchildren.push(disc_expr.at("value"));
                    }
                    body.push(S::node("enum_variant", vchildren));
                }
                body.push(tok("}"));
                if let Some(repr) = repr_name {
                    items.push((module, attribute_item("repr", &[repr.as_str()])));
                }
                items.push((
                    module,
                    attribute_item("derive", &["Clone", "Debug", "PartialEq"]),
                ));
                let mut enum_children = vec![];
                if let Some(visibility) = self.type_item_visibility(TypeId(index as u32))? {
                    enum_children.push(visibility);
                }
                enum_children.push(tok("enum"));
                enum_children.push(S::leaf("type_identifier", name).at("name"));
                if let Some(params) = self.type_parameters_of(TypeId(index as u32))? {
                    enum_children.push(params);
                }
                enum_children.push(S::node("enum_variant_list", body).at("body"));
                items.push((module, S::node("enum_item", enum_children)));
                if let Some(members) = members.remove(&index) {
                    items.push((module, self.impl_item(index, members)?));
                }
                continue;
            }
            let TypeDefinition::Record {
                fields,
                overlapping,
                ..
            } = definition
            else {
                continue;
            };
            let name = self.names.types[index].clone().context("record name")?;
            let mut body = vec![tok("{")];
            for (i, field) in fields.iter().enumerate() {
                if i > 0 {
                    body.push(tok(","));
                }
                body.push(S::node(
                    "field_declaration",
                    vec![
                        S::node("visibility_modifier", vec![tok("pub")]),
                        S::leaf("field_identifier", self.names.identifier(&field.name)?).at("name"),
                        tok(":"),
                        self.ty(field.value_type)?.at("type"),
                    ],
                ));
            }
            body.push(tok("}"));
            let tid = TypeId(index as u32);
            match self
                .program
                .type_meta
                .get(&tid)
                .map(|m| m.record_layout)
                .unwrap_or_default()
            {
                uast_semantic::RecordLayout::C => {
                    items.push((module, attribute_item("repr", &["C"])));
                }
                uast_semantic::RecordLayout::Packed(n) => {
                    items.push((module, repr_with_arg("packed", n.max(1))));
                }
                uast_semantic::RecordLayout::Aligned(n) => {
                    items.push((module, repr_with_arg("align", n.max(1))));
                }
                uast_semantic::RecordLayout::Transparent => {
                    items.push((module, attribute_item("repr", &["transparent"])));
                }
            }
            // A record that holds an owner has one holder, as the owner
            // has: it is moved, not copied.
            if !self
                .owners
                .holds_owner(ValueType::Aggregate(TypeId(index as u32)))
            {
                items.push((module, attribute_item("derive", &["Clone", "Copy"])));
            }
            let keyword = if *overlapping { "union" } else { "struct" };
            let mut record_children = vec![];
            if let Some(visibility) = self.type_item_visibility(tid)? {
                record_children.push(visibility);
            }
            record_children.push(tok(keyword));
            record_children.push(S::leaf("type_identifier", name).at("name"));
            if let Some(params) = self.type_parameters_of(tid)? {
                record_children.push(params);
            }
            record_children.push(S::node("field_declaration_list", body).at("body"));
            items.push((module, S::node(&format!("{keyword}_item"), record_children)));
            if let Some(members) = members.remove(&index) {
                items.push((module, self.impl_item(index, members)?));
            }
            if let Some(finalizer) = self.owners.finalizer(TypeId(index as u32)) {
                items.push((module, self.drop_item(index, finalizer)?));
            }
        }
        Ok(items)
    }

    /// The items for the globals, each with the module it belongs to: a
    /// `static mut` or `const`, a lazy `LazyLock` for runtime-initialized
    /// globals, or a `thread_local!` declaration for thread-local storage.
    pub(crate) fn global_items(&self) -> Result<Vec<(Option<usize>, S)>> {
        let mut items = vec![];
        for g in &self.program.globals {
            if self
                .externals
                .is_some_and(|externals| externals.globals.contains_key(&g.name))
            {
                continue;
            }
            let (rust, _) = &self.names.globals[&g.name];
            let module = self.global_module(&g.name);
            let visibility = self.global_visibility(&g.name)?;
            let value = match g.value_type {
                ValueType::Vector { .. } => self.vector_constant(&g.value, g.value_type)?,
                _ => self.expression(&g.value)?,
            };
            let item = if self.tls_globals.contains(&g.name) {
                self.thread_local_item(rust, g.value_type, value, visibility)?
            } else if self.runtime_globals.contains(&g.name) {
                self.runtime_global_item(&g.name, rust, g.value_type, value, visibility)?
            } else {
                let mut children = vec![];
                if let Some(visibility) = visibility {
                    children.push(visibility);
                }
                if g.constant {
                    children.push(tok("const"));
                } else {
                    children.push(tok("static"));
                    children.push(S::leaf("mutable_specifier", "mut"));
                }
                children.extend([
                    S::leaf("identifier", rust.clone()).at("name"),
                    tok(":"),
                    self.ty(g.value_type)?.at("type"),
                    tok("="),
                    value.at("value"),
                    tok(";"),
                ]);
                let kind = if g.constant {
                    "const_item"
                } else {
                    "static_item"
                };
                S::node(kind, children)
            };
            items.push((module, item));
        }
        Ok(items)
    }

    /// Whether `name` is a global here, not hidden by a local binding.
    pub(crate) fn global(&self, name: &str) -> Option<&(String, ValueType)> {
        if self.scopes.iter().any(|s| s.contains_key(name)) {
            return None;
        }
        self.names.globals.get(name)
    }

    /// `static NAME: LazyLock<T> = LazyLock::new(|| value);` (or a
    /// `LazyLock<Mutex<T>>` when the global is written).
    fn runtime_global_item(
        &self,
        name: &str,
        rust: &str,
        ty: ValueType,
        value: S,
        visibility: Option<S>,
    ) -> Result<S> {
        let inner = self.ty(ty)?;
        let mutable = self.mutable_runtime_globals.contains(name);
        let (lock_ty, init) = if mutable {
            let mutex = S::node(
                "generic_type",
                vec![
                    scoped_type(&["std", "sync", "Mutex"]).at("type"),
                    S::node("type_arguments", vec![tok("<"), inner, tok(">")]).at("type_arguments"),
                ],
            );
            let init = call(scoped(&["std", "sync", "Mutex", "new"]), vec![value]);
            (mutex, init)
        } else {
            (inner, value)
        };
        let lazy = S::node(
            "generic_type",
            vec![
                scoped_type(&["std", "sync", "LazyLock"]).at("type"),
                S::node("type_arguments", vec![tok("<"), lock_ty, tok(">")]).at("type_arguments"),
            ],
        );
        let closure = S::node(
            "closure_expression",
            vec![
                S::node("closure_parameters", vec![tok("|"), tok("|")]).at("parameters"),
                init.at("body"),
            ],
        );
        let initializer = call(scoped(&["std", "sync", "LazyLock", "new"]), vec![closure]);
        let mut children = vec![];
        if let Some(visibility) = visibility {
            children.push(visibility);
        }
        children.extend([
            tok("static"),
            S::leaf("identifier", rust.to_string()).at("name"),
            tok(":"),
            lazy.at("type"),
            tok("="),
            initializer.at("value"),
            tok(";"),
        ]);
        Ok(S::node("static_item", children))
    }

    /// `thread_local! { static NAME: RefCell<T> = RefCell::new(value); }`.
    fn thread_local_item(
        &self,
        rust: &str,
        ty: ValueType,
        value: S,
        visibility: Option<S>,
    ) -> Result<S> {
        let cell_ty = S::node(
            "generic_type",
            vec![
                scoped_type(&["std", "cell", "RefCell"]).at("type"),
                S::node("type_arguments", vec![tok("<"), self.ty(ty)?, tok(">")])
                    .at("type_arguments"),
            ],
        );
        let initializer = call(scoped(&["std", "cell", "RefCell", "new"]), vec![value]);
        let mut flat = vec![];
        if let Some(visibility) = visibility {
            flatten_token_tree(&visibility, &mut flat);
        }
        flat.extend([tok("static"), S::leaf("identifier", rust), tok(":")]);
        flatten_token_tree(&cell_ty, &mut flat);
        flat.push(tok("="));
        flatten_token_tree(&initializer, &mut flat);
        flat.push(tok(";"));
        let mut at = 0;
        let inner = group_token_trees(&flat, &mut at, None);
        let mut children = vec![tok("{")];
        children.extend(inner);
        children.push(tok("}"));
        let token_tree = S::node("token_tree", children);
        Ok(S::node(
            "macro_invocation",
            vec![
                S::leaf("identifier", "thread_local").at("macro"),
                tok("!"),
                token_tree,
            ],
        ))
    }

    /// `{ let __uast_guard = guard; read }`: a lock or borrow guard kept in
    /// its own block so it is dropped before another guard is taken in the
    /// same expression.
    fn guard_block(&self, guard: S, read: impl FnOnce(S) -> S) -> S {
        let id = self.try_counter.get();
        self.try_counter.set(id + 1);
        let name = format!("__uast_guard_{id}");
        let binding = super::lowerer::let_decl_typed(&name, None, guard);
        let value = read(super::lowerer::ident(&name));
        block(vec![binding, value])
    }

    /// The handle of the atomically managed reference that `value` reads
    /// through, unwrapped when it may be null, and whether its lock is
    /// atomic, when `value` is a read through such a reference.
    fn managed_base_handle(&self, value: &Expression) -> Result<Option<(S, bool)>> {
        let K::Target { reference } = &value.kind else {
            return Ok(None);
        };
        if let K::Name(name) = &reference.kind
            && self.global(name).is_none()
            && self.promoted.contains(name)
        {
            return Ok(None);
        }
        let ty = self.type_of(reference)?;
        let Some((_, Hold::Managed, nullable)) = self.access(ty)? else {
            return Ok(None);
        };
        let reference = self.expression(reference)?;
        let reference = if !nullable {
            reference
        } else {
            let place = (!value.span.is_empty())
                .then(|| self.positions?.at(value.span.start))
                .flatten();
            let message = match place {
                Some(place) => format!("{place}: a null pointer is used to reach a value"),
                None => "a null pointer is used to reach a value".to_string(),
            };
            method(reference, "expect", vec![string_literal(&message)])
        };
        let atomic = matches!(
            ty,
            ValueType::Reference(id) if self.thread_managed.contains(&id)
        );
        Ok(Some((reference, atomic)))
    }

    /// The guard locking or borrowing an atomically managed `reference`.
    fn managed_guard(&self, reference: S, atomic: bool) -> S {
        if atomic {
            method(method(reference, "lock", vec![]), "unwrap", vec![])
        } else {
            method(reference, "borrow", vec![])
        }
    }

    /// The guard locking or borrowing an atomically managed reference, when
    /// `value` is a read through such a reference.
    fn managed_base_guard(&self, value: &Expression) -> Result<Option<S>> {
        Ok(self
            .managed_base_handle(value)?
            .map(|(reference, atomic)| self.managed_guard(reference, atomic)))
    }

    /// Reads the global `name`, as `rust` names it.
    pub(crate) fn global_read(&self, name: &str, rust: String) -> Result<S> {
        if self.tls_globals.contains(name) {
            let value = S::leaf("identifier", "v");
            let read = method(
                S::node(
                    "unary_expression",
                    vec![tok("*"), method(value, "borrow", vec![])],
                ),
                "clone",
                vec![],
            );
            let closure = S::node(
                "closure_expression",
                vec![
                    S::node(
                        "closure_parameters",
                        vec![tok("|"), S::leaf("identifier", "v"), tok("|")],
                    )
                    .at("parameters"),
                    read.at("body"),
                ],
            );
            return Ok(method(
                self.global_reference(name, &rust),
                "with",
                vec![closure],
            ));
        }
        if self.runtime_globals.contains(name) {
            let path = self.global_reference(name, &rust);
            if self.mutable_runtime_globals.contains(name) {
                let guard = method(method(path, "lock", vec![]), "unwrap", vec![]);
                return Ok(self.guard_block(guard, |guard| {
                    method(
                        S::node("unary_expression", vec![tok("*"), operand(guard)]),
                        "clone",
                        vec![],
                    )
                }));
            }
            return Ok(method(
                S::node("unary_expression", vec![tok("*"), operand(path)]),
                "clone",
                vec![],
            ));
        }
        let path = self.global_reference(name, &rust);
        if self.names.constants.contains(name) {
            Ok(path)
        } else {
            Ok(unsafe_block(path))
        }
    }

    /// Writes `value` to the thread-local or runtime-initialized global `name`.
    pub(crate) fn global_write(&self, name: &str, rust: &str, value: S) -> Result<S> {
        if self.tls_globals.contains(name) {
            let cell = S::leaf("identifier", "v");
            let assignment = S::node(
                "assignment_expression",
                vec![
                    S::node(
                        "unary_expression",
                        vec![tok("*"), method(cell, "borrow_mut", vec![])],
                    )
                    .at("left"),
                    tok("="),
                    value.at("right"),
                ],
            );
            let closure = S::node(
                "closure_expression",
                vec![
                    S::node(
                        "closure_parameters",
                        vec![tok("|"), S::leaf("identifier", "v"), tok("|")],
                    )
                    .at("parameters"),
                    assignment.at("body"),
                ],
            );
            return Ok(statement(method(
                self.global_reference(name, rust),
                "with",
                vec![closure],
            )));
        }
        if self.runtime_globals.contains(name) {
            if !self.mutable_runtime_globals.contains(name) {
                bail!(
                    "runtime-initialized global `{name}` has no writes but is assigned here; its lazy value is immutable"
                );
            }
            let path = self.global_reference(name, rust);
            let guard = method(method(path, "lock", vec![]), "unwrap", vec![]);
            let id = self.try_counter.get();
            self.try_counter.set(id + 1);
            let value_name = format!("__uast_value_{id}");
            let guard_name = format!("__uast_guard_{id}");
            let assignment = S::node(
                "assignment_expression",
                vec![
                    S::node(
                        "unary_expression",
                        vec![tok("*"), operand(super::lowerer::ident(&guard_name))],
                    )
                    .at("left"),
                    tok("="),
                    super::lowerer::ident(&value_name).at("right"),
                ],
            );
            return Ok(statement(block(vec![
                super::lowerer::let_decl_typed(&value_name, None, value),
                super::lowerer::let_decl_typed(&guard_name, None, guard),
                statement(assignment),
            ])));
        }
        let path = self.global_reference(name, rust);
        let assignment = S::node(
            "assignment_expression",
            vec![path.at("left"), tok("="), value.at("right")],
        );
        Ok(statement(unsafe_block(assignment)))
    }

    /// The type of a record's field.
    pub(crate) fn field_type(&self, ty: ValueType, field: &str) -> Result<(ValueType, bool)> {
        if let ValueType::Aggregate(id) = ty
            && let TypeDefinition::Record {
                fields,
                overlapping,
                ..
            } = self.definition(id)?
            && let Some(f) = fields.iter().find(|f| f.name == field)
        {
            return Ok((f.value_type, *overlapping));
        }
        if let ValueType::Reference(id) = ty
            && let TypeDefinition::Object { fields, .. } = self.definition(id)?
            && let Some(f) = fields.iter().find(|f| f.name == field)
        {
            return Ok((f.value_type, false));
        }
        bail!("{ty:?} has no field {field:?}")
    }

    pub(crate) fn element_type(&self, ty: ValueType) -> Result<(ValueType, u64)> {
        if let ValueType::Vector {
            lanes,
            bits,
            signedness,
        } = ty
        {
            return Ok((ValueType::Fixed { bits, signedness }, u64::from(lanes)));
        }
        if let ValueType::Aggregate(id) = ty {
            match self.definition(id)? {
                TypeDefinition::Array { element, length } => return Ok((*element, *length)),
                // As many as the run has.
                TypeDefinition::Run { element, .. } => return Ok((*element, u64::MAX)),
                _ => {}
            }
        }
        bail!("{ty:?} is not an array")
    }

    /// `index as usize`, for indexing an array.
    fn index(&self, index: &Expression) -> Result<S> {
        self.usize_index(index)
    }

    /// The Rust place expression for a place, whether it is rooted at a global,
    /// and whether it reads through a union field. `span` is where the
    /// source names the place.
    pub(crate) fn place(
        &self,
        place: &Place,
        span: uast_core::Span,
    ) -> Result<(S, bool, ValueType)> {
        let (mut node, global, mut ty) = match self.global(&place.root) {
            Some((rust, ty)) => (self.global_reference(&place.root, rust), true, *ty),
            None => (
                self.local(&place.root)?,
                false,
                self.type_of(&Expression::new(
                    K::Name(place.root.clone()),
                    uast_core::Span::EMPTY,
                ))?,
            ),
        };
        let promoted_root = !global && self.promoted.contains(&place.root);
        let mut union = false;
        for (at, step) in place.path.iter().enumerate() {
            if let Projection::Target = step {
                let Some((target, _, nullable)) = self.access(ty)? else {
                    bail!("{ty:?} is not a reference to an access");
                };
                if promoted_root && at == 0 {
                    ty = target;
                    continue;
                }
                let part = matches!(
                    place.path.get(at + 1),
                    Some(Projection::Field(_) | Projection::Index(_))
                );
                // What ends at a zero only reads, and its elements are
                // those of its bytes, the zero among them.
                let terminated = self.terminated(target);
                node = self.reached(node, ty, nullable, !terminated, part, span);
                if terminated
                    && !self.utf8(target)
                    && matches!(place.path.get(at + 1), Some(Projection::Index(_)))
                {
                    node = method(node, "to_bytes_with_nul", vec![]);
                }
                ty = target;
                continue;
            }
            if let ValueType::Reference(_) = ty {
                bail!("a place inside a shared object or list has no address");
            }
            match step {
                Projection::Field(field) => {
                    let (field_type, overlapping) = self.field_type(ty, field)?;
                    union |= overlapping;
                    node = S::node(
                        "field_expression",
                        vec![
                            operand(node).at("value"),
                            tok("."),
                            S::leaf("field_identifier", self.names.identifier(field)?).at("field"),
                        ],
                    );
                    ty = field_type;
                }
                Projection::Index(index) => {
                    let terminated = self.terminated(ty);
                    let utf8 = self.utf8(ty);
                    ty = self.element_type(ty)?.0;
                    node = if utf8 {
                        self.text_element(node, self.index(index)?)
                    } else {
                        S::node(
                            "index_expression",
                            vec![operand(node), tok("["), self.index(index)?, tok("]")],
                        )
                    };
                    if terminated {
                        node = self.as_element(node, ty)?;
                    }
                }
                Projection::Target => unreachable!("handled above"),
                Projection::TupleIndex(idx) => {
                    let ValueType::Aggregate(tid) = ty else {
                        bail!("tuple index on non-tuple {ty:?}");
                    };
                    let TypeDefinition::Tuple { elements } = self.definition(tid)? else {
                        bail!("tuple index on non-tuple {ty:?}");
                    };
                    ty = *elements.get(*idx).context("tuple index out of range")?;
                    node = S::node(
                        "field_expression",
                        vec![
                            operand(node).at("value"),
                            tok("."),
                            S::leaf("integer_literal", idx.to_string()).at("field"),
                        ],
                    );
                }
            }
        }
        Ok((node, global || union, ty))
    }

    /// Whether writing `place` reaches a `Hold::Managed` value through a
    /// `RefCell` or `Mutex` borrow.
    fn place_writes_managed(&self, place: &Place) -> Result<bool> {
        if place.path.is_empty() {
            return Ok(false);
        }
        let mut ty = match self.global(&place.root) {
            Some((_, ty)) => *ty,
            None => self.type_of(&Expression::new(
                K::Name(place.root.clone()),
                uast_core::Span::EMPTY,
            ))?,
        };
        for step in &place.path {
            if let Projection::Target = step {
                let Some((target, hold, _)) = self.access(ty)? else {
                    return Ok(false);
                };
                if matches!(hold, Hold::Managed) {
                    return Ok(true);
                }
                ty = target;
                continue;
            }
            if let ValueType::Reference(_) = ty {
                return Ok(false);
            }
            ty = match step {
                Projection::Field(field) => self.field_type(ty, field)?.0,
                Projection::Index(_) => self.element_type(ty)?.0,
                Projection::Target => unreachable!("handled above"),
                Projection::TupleIndex(idx) => {
                    let ValueType::Aggregate(tid) = ty else {
                        return Ok(false);
                    };
                    let TypeDefinition::Tuple { elements } = self.definition(tid)? else {
                        return Ok(false);
                    };
                    *elements.get(*idx).context("tuple index out of range")?
                }
            };
        }
        Ok(false)
    }

    /// Whether a place's path goes through a reference.
    fn through_reference(&self, place: &Place) -> Result<bool> {
        if place.path.is_empty() || self.global(&place.root).is_some() {
            return Ok(false);
        }
        let mut ty = self.type_of(&Expression::new(
            K::Name(place.root.clone()),
            uast_core::Span::EMPTY,
        ))?;
        for step in &place.path {
            if let Projection::Target = step {
                match self.access(ty)? {
                    Some((target, _, _)) => ty = target,
                    None => bail!("{ty:?} is not a reference to an access"),
                }
                continue;
            }
            if let ValueType::Reference(_) = ty {
                return Ok(true);
            }
            ty = match step {
                Projection::Field(field) => self.field_type(ty, field)?.0,
                Projection::Index(_) => self.element_type(ty)?.0,
                Projection::Target => unreachable!("handled above"),
                Projection::TupleIndex(idx) => {
                    let ValueType::Aggregate(tid) = ty else {
                        bail!("tuple index on non-tuple {ty:?}");
                    };
                    let TypeDefinition::Tuple { elements } = self.definition(tid)? else {
                        bail!("tuple index on non-tuple {ty:?}");
                    };
                    *elements.get(*idx).context("tuple index out of range")?
                }
            };
        }
        Ok(false)
    }

    /// `place = value;`, for the statement at `span`.
    pub(crate) fn set(
        &self,
        place: &Place,
        value: &Expression,
        span: uast_core::Span,
    ) -> Result<S> {
        if place.path.is_empty()
            && (self.tls_globals.contains(&place.root)
                || (self.runtime_globals.contains(&place.root)
                    && self.mutable_runtime_globals.contains(&place.root)))
            && let Some((rust, _)) = self.global(&place.root)
        {
            let value = self.expression(value)?;
            return self.global_write(&place.root, rust, value);
        }
        if place.path.is_empty() && self.generator_field_optional(&place.root) {
            let value = self.expression(value)?;
            let target = self.local(&place.root)?;
            let wrapped = call(S::leaf("identifier", "Some"), vec![value]);
            let assignment = S::node(
                "assignment_expression",
                vec![target.at("left"), tok("="), wrapped.at("right")],
            );
            return Ok(statement(assignment));
        }
        if self.through_reference(place)? {
            return self.shared_set(place, value);
        }
        let promoted_root =
            self.global(&place.root).is_none() && self.promoted.contains(&place.root);
        if !promoted_root && self.place_writes_managed(place)? {
            let value = self.expression(value)?;
            let id = self.try_counter.get();
            self.try_counter.set(id + 1);
            let name = format!("__uast_set_value_{id}");
            let hold = S::node(
                "let_declaration",
                vec![
                    tok("let"),
                    S::leaf("mutable_specifier", "mut"),
                    S::leaf("identifier", name.clone()).at("pattern"),
                    tok("="),
                    value.at("value"),
                    tok(";"),
                ],
            );
            let (target, needs_unsafe, _) = self.place(place, span)?;
            let assignment = S::node(
                "assignment_expression",
                vec![
                    target.at("left"),
                    tok("="),
                    S::leaf("identifier", name).at("right"),
                ],
            );
            let assignment = if needs_unsafe {
                statement(unsafe_block(assignment))
            } else {
                statement(assignment)
            };
            return Ok(statement(block(vec![hold, assignment])));
        }
        let (target, needs_unsafe, _) = self.place(place, span)?;
        let assignment = S::node(
            "assignment_expression",
            vec![
                target.at("left"),
                tok("="),
                self.expression(value)?.at("right"),
            ],
        );
        Ok(statement(if needs_unsafe {
            unsafe_block(assignment)
        } else {
            assignment
        }))
    }

    /// The target of `ty`, how it is held and whether it may be null, when
    /// `ty` is a reference to an access.
    pub(crate) fn access(&self, ty: ValueType) -> Result<Option<(ValueType, Hold, bool)>> {
        if let ValueType::Reference(id) = ty
            && let TypeDefinition::Access {
                target,
                hold,
                nullable,
            } = self.definition(id)?
        {
            return Ok(Some((*target, *hold, *nullable)));
        }
        Ok(None)
    }

    /// The element type of the run `ty` reaches, when it is a reference to
    /// an access whose target is a run.
    pub(crate) fn run_of(&self, ty: ValueType) -> Result<Option<ValueType>> {
        if let Some((ValueType::Aggregate(id), _, _)) = self.access(ty)?
            && let TypeDefinition::Run { element, .. } = self.definition(id)?
        {
            return Ok(Some(*element));
        }
        Ok(None)
    }

    /// `*reference`, the value a reference to an access reaches, to read or
    /// (`write`) to write. One that may be null is unwrapped first: null
    /// stops the program with a message naming the place in the source
    /// (`span`) that reads or writes through it, where the source leaves
    /// the behavior undefined. When a
    /// field or element of the value is taken next (`part`), the reference
    /// stands for the value, as Rust reads `reference.field`.
    fn reached(
        &self,
        reference: S,
        ty: ValueType,
        nullable: bool,
        write: bool,
        part: bool,
        span: uast_core::Span,
    ) -> S {
        let mutable = matches!(
            self.access(ty),
            Ok(Some((_, Hold::Borrowed { mutable: true } | Hold::Owned, _)))
        );
        let reference = if !nullable {
            reference
        } else {
            let held = match (mutable, write) {
                // An `Option<&T>` is copied out; an `Option<&mut T>` is
                // borrowed again, so that it can be used after.
                (false, _) => reference,
                (true, false) => method(reference, "as_deref", vec![]),
                (true, true) => method(reference, "as_deref_mut", vec![]),
            };
            let place = (!span.is_empty())
                .then(|| self.positions?.at(span.start))
                .flatten();
            let message = match place {
                Some(place) => format!("{place}: a null pointer is used to reach a value"),
                None => "a null pointer is used to reach a value".to_string(),
            };
            method(held, "expect", vec![string_literal(&message)])
        };
        if matches!(self.access(ty), Ok(Some((_, Hold::Managed, _)))) {
            let atomic = matches!(
                ty,
                ValueType::Reference(id) if self.thread_managed.contains(&id)
            );
            let guard = if atomic {
                method(method(reference, "lock", vec![]), "unwrap", vec![])
            } else if write {
                method(reference, "borrow_mut", vec![])
            } else {
                method(reference, "borrow", vec![])
            };
            if part {
                return guard;
            }
            if write {
                return S::node("unary_expression", vec![tok("*"), operand(guard)]);
            }
            return self.guard_block(guard, |guard| {
                method(
                    S::node("unary_expression", vec![tok("*"), operand(guard)]),
                    "clone",
                    vec![],
                )
            });
        }
        if part {
            return reference;
        }
        S::node("unary_expression", vec![tok("*"), operand(reference)])
    }

    /// The value a field or element is taken from: the reference itself
    /// where the value is what a reference reaches.
    fn whole(&self, value: &Expression) -> Result<S> {
        let K::Target { reference } = &value.kind else {
            return self.expression(value);
        };
        if let K::Name(n) = &reference.kind
            && self.global(n).is_none()
            && self.promoted.contains(n)
        {
            return self.local(n);
        }
        let ty = self.type_of(reference)?;
        let Some((target, _, nullable)) = self.access(ty)? else {
            bail!("{ty:?} is not a reference to an access");
        };
        let reached = self.reached(
            self.expression(reference)?,
            ty,
            nullable,
            false,
            true,
            reference.span,
        );
        Ok(if self.terminated(target) && !self.utf8(target) {
            method(reached, "to_bytes_with_nul", vec![])
        } else {
            reached
        })
    }

    /// A reference to constant bytes and the zero after them: `c"..."`
    /// where they end at their first zero, and the elements written out
    /// where they are a plain run.
    fn text(&self, bytes: &[u8], value_type: ValueType) -> Result<S> {
        let Some((target, _, _)) = self.access(value_type)? else {
            bail!("{value_type:?} is not a reference to an access");
        };
        if self.terminated(target) {
            // The grammar names the opening quote alone, and keeps what
            // is written as it is apart from each escape.
            let text = match self.utf8(target) {
                true => Some(
                    std::str::from_utf8(bytes)
                        .ok()
                        .context("text that is not UTF-8 is given as it")?,
                ),
                false => None,
            };
            let mut children = vec![match text {
                Some(_) => tok("\""),
                None => S {
                    named: false,
                    ..S::leaf("\"", "c\"")
                },
            }];
            // Each character of text, and each byte of what is not.
            let units: Vec<u32> = match text {
                Some(text) => text.chars().map(u32::from).collect(),
                None => bytes.iter().map(|byte| u32::from(*byte)).collect(),
            };
            let mut plain = String::new();
            for unit in units {
                let escape = match char::from_u32(unit) {
                    Some(c @ ('"' | '\\')) => format!("\\{c}"),
                    Some(c @ ' '..='~') => {
                        plain.push(c);
                        continue;
                    }
                    _ if text.is_some() && unit > 0x7f => format!("\\u{{{unit:x}}}"),
                    _ => format!("\\x{unit:02x}"),
                };
                if !plain.is_empty() {
                    children.push(S::leaf("string_content", std::mem::take(&mut plain)));
                }
                children.push(S::leaf("escape_sequence", escape));
            }
            if !plain.is_empty() {
                children.push(S::leaf("string_content", plain));
            }
            children.push(tok("\""));
            return Ok(S::node("string_literal", children));
        }
        let (element, _) = self.element_type(target)?;
        let ValueType::Fixed {
            bits: 8,
            signedness,
        } = element
        else {
            bail!("text is of 8-bit elements, not {element:?}");
        };
        let suffix = primitive(8, signedness)?;
        let mut children = vec![tok("[")];
        for (i, byte) in bytes.iter().chain([&0]).enumerate() {
            if i > 0 {
                children.push(tok(","));
            }
            children.push(match signedness {
                uast_semantic::Signedness::Signed if *byte > 127 => S::node(
                    "unary_expression",
                    vec![
                        tok("-"),
                        integer(&(256 - i32::from(*byte)).to_string(), &suffix),
                    ],
                ),
                _ => integer(&byte.to_string(), &suffix),
            });
        }
        children.push(tok("]"));
        Ok(S::node(
            "reference_expression",
            vec![tok("&"), S::node("array_expression", children).at("value")],
        ))
    }

    /// How many elements of a run or an array come before its first
    /// zero.
    fn measure(&self, place: &Place, value_type: ValueType, span: uast_core::Span) -> Result<S> {
        let (measured, of) = match place.path.split_last() {
            Some((Projection::Target, before)) => {
                let (reference, _, ty) = self.place(
                    &Place {
                        root: place.root.clone(),
                        path: before.to_vec(),
                    },
                    span,
                )?;
                let Some((target, _, nullable)) = self.access(ty)? else {
                    bail!("{ty:?} is not a reference to an access");
                };
                (
                    self.reached(reference, ty, nullable, false, true, span),
                    target,
                )
            }
            _ => {
                let (array, global, ty) = self.place(place, span)?;
                if global {
                    bail!("`{}`, a global, is not measured in place", place.root);
                }
                (array, ty)
            }
        };
        let count = if self.utf8(of) {
            method(measured, "len", vec![])
        } else if self.terminated(of) {
            method(method(measured, "to_bytes", vec![]), "len", vec![])
        } else {
            let (element, _) = self.element_type(of)?;
            let found = S::node(
                "closure_expression",
                vec![
                    S::node(
                        "closure_parameters",
                        vec![tok("|"), S::leaf("identifier", "each"), tok("|")],
                    )
                    .at("parameters"),
                    binary_node(
                        S::node(
                            "unary_expression",
                            vec![tok("*"), S::leaf("identifier", "each")],
                        ),
                        "==",
                        self.zero(element)?,
                    )
                    .at("body"),
                ],
            );
            let at = (!span.is_empty())
                .then(|| self.positions?.at(span.start))
                .flatten();
            let message = match at {
                Some(at) => format!("{at}: no zero ends what is measured"),
                None => "no zero ends what is measured".to_string(),
            };
            method(
                method(method(measured, "iter", vec![]), "position", vec![found]),
                "expect",
                vec![string_literal(&message)],
            )
        };
        Ok(cast(count, self.ty(value_type)?))
    }

    /// Whether `ty` is a run that ends at its first zero.
    pub(crate) fn terminated(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Aggregate(id) if matches!(
            self.definition(id),
            Ok(TypeDefinition::Run { terminated: true, .. })
        ))
    }

    /// Whether `ty` is a run of text that is UTF-8.
    pub(crate) fn utf8(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Aggregate(id) if matches!(
            self.definition(id),
            Ok(TypeDefinition::Run { utf8: true, .. })
        ))
    }

    /// The byte of `text`, a `&str`, at `index`: the zero that ends it
    /// in the source where `index` is its length.
    fn text_element(&self, text: S, index: S) -> S {
        self.uses_text_element.set(true);
        call(
            S::leaf("identifier", self.names.text_element.clone()),
            vec![text, index],
        )
    }

    /// The RAII guard struct and `Drop` impl used to lower [`Statement::Defer`]
    /// in LIFO order on normal exit, early return/break/continue, and unwind.
    pub(crate) fn defer_items(&self) -> Vec<S> {
        let fn_once_bound = S::node(
            "function_type",
            vec![
                S::leaf("type_identifier", "FnOnce").at("trait"),
                S::node("parameters", vec![tok("("), tok(")")]).at("parameters"),
            ],
        );
        let type_params = S::node(
            "type_parameters",
            vec![
                tok("<"),
                S::node(
                    "type_parameter",
                    vec![
                        S::leaf("type_identifier", "F").at("name"),
                        S::node("trait_bounds", vec![tok(":"), fn_once_bound]).at("bounds"),
                    ],
                ),
                tok(">"),
            ],
        )
        .at("type_parameters");
        let option_f = S::node(
            "generic_type",
            vec![
                S::leaf("type_identifier", "Option").at("type"),
                S::node(
                    "type_arguments",
                    vec![tok("<"), S::leaf("type_identifier", "F"), tok(">")],
                )
                .at("type_arguments"),
            ],
        );
        let struct_item = S::node(
            "struct_item",
            vec![
                tok("struct"),
                S::leaf("type_identifier", "__UastDefer").at("name"),
                type_params.clone(),
                S::node(
                    "field_declaration_list",
                    vec![
                        tok("{"),
                        S::node(
                            "field_declaration",
                            vec![
                                S::leaf("field_identifier", "run").at("name"),
                                tok(":"),
                                option_f.at("type"),
                            ],
                        ),
                        tok("}"),
                    ],
                )
                .at("body"),
            ],
        );
        let self_run_take = method(
            S::node(
                "field_expression",
                vec![
                    S::leaf("self", "self").at("value"),
                    tok("."),
                    S::leaf("field_identifier", "run").at("field"),
                ],
            ),
            "take",
            vec![],
        );
        let match_take = S::node(
            "match_expression",
            vec![
                tok("match"),
                self_run_take.at("value"),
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
                                            S::leaf("identifier", "Some").at("type"),
                                            tok("("),
                                            S::leaf("identifier", "f"),
                                            tok(")"),
                                        ],
                                    )],
                                )
                                .at("pattern"),
                                tok("=>"),
                                block(vec![statement(call(S::leaf("identifier", "f"), vec![]))])
                                    .at("value"),
                            ],
                        ),
                        S::node(
                            "match_arm",
                            vec![
                                S::node("match_pattern", vec![S::leaf("identifier", "None")])
                                    .at("pattern"),
                                tok("=>"),
                                block(vec![]).at("value"),
                            ],
                        ),
                        tok("}"),
                    ],
                )
                .at("body"),
            ],
        );
        let drop_fn = S::node(
            "function_item",
            vec![
                tok("fn"),
                S::leaf("identifier", "drop").at("name"),
                S::node(
                    "parameters",
                    vec![
                        tok("("),
                        S::node(
                            "self_parameter",
                            vec![
                                tok("&"),
                                S::leaf("mutable_specifier", "mut"),
                                S::leaf("self", "self"),
                            ],
                        ),
                        tok(")"),
                    ],
                )
                .at("parameters"),
                block(vec![statement(match_take)]).at("body"),
            ],
        );
        let defer_f = S::node(
            "generic_type",
            vec![
                S::leaf("type_identifier", "__UastDefer").at("type"),
                S::node(
                    "type_arguments",
                    vec![tok("<"), S::leaf("type_identifier", "F"), tok(">")],
                )
                .at("type_arguments"),
            ],
        );
        let impl_item = S::node(
            "impl_item",
            vec![
                tok("impl"),
                type_params,
                S::leaf("type_identifier", "Drop").at("trait"),
                tok("for"),
                defer_f.at("type"),
                S::node("declaration_list", vec![tok("{"), drop_fn, tok("}")]).at("body"),
            ],
        );
        vec![struct_item, impl_item]
    }

    /// The function [`text_element`](Self::text_element) calls.
    pub(crate) fn text_element_item(&self) -> S {
        let name = |name: &str| S::leaf("identifier", name);
        let parameter = |pattern: &str, ty: S| {
            S::node(
                "parameter",
                vec![name(pattern).at("pattern"), tok(":"), ty.at("type")],
            )
        };
        let ends = binary_node(name("index"), "==", method(name("text"), "len", vec![]));
        let byte = S::node(
            "index_expression",
            vec![
                method(name("text"), "as_bytes", vec![]),
                tok("["),
                name("index"),
                tok("]"),
            ],
        );
        let body = block(vec![statement(S::node(
            "if_expression",
            vec![
                tok("if"),
                ends.at("condition"),
                block(vec![S::leaf("integer_literal", "0")]).at("consequence"),
                S::node("else_clause", vec![tok("else"), block(vec![byte])]).at("alternative"),
            ],
        ))]);
        S::node(
            "function_item",
            vec![
                tok("fn"),
                name(&self.names.text_element).at("name"),
                S::node(
                    "parameters",
                    vec![
                        tok("("),
                        parameter(
                            "text",
                            S::node(
                                "reference_type",
                                vec![tok("&"), S::leaf("primitive_type", "str").at("type")],
                            ),
                        ),
                        tok(","),
                        parameter("index", S::leaf("primitive_type", "usize")),
                        tok(")"),
                    ],
                )
                .at("parameters"),
                tok("->"),
                S::leaf("primitive_type", "u8").at("return_type"),
                body.at("body"),
            ],
        )
    }

    /// `byte`, a `u8`, as the 8-bit `element` it is read as.
    fn as_element(&self, byte: S, element: ValueType) -> Result<S> {
        Ok(match element {
            ValueType::Fixed {
                bits: 8,
                signedness: uast_semantic::Signedness::Unsigned,
            } => byte,
            _ => cast(byte, self.ty(element)?),
        })
    }

    /// The value of `ty` whose parts are all zero: each field, element
    /// and lane, and so each byte of a type with no bytes between its
    /// fields. Rust guarantees those bytes in neither form, since they are
    /// no part of a value, which a move or a copy of it at its type does
    /// not keep (the standard library says so of `MaybeUninit::zeroed`),
    /// and a record written out leaves them unset in practice too; the
    /// semantic `Zero` does not say whether the source zero-initialized
    /// them (spec 0005, §2.4d).
    pub(crate) fn zero(&self, ty: ValueType) -> Result<S> {
        if matches!(self.access(ty)?, Some((_, _, true))) {
            return Ok(S::leaf("identifier", "None"));
        }
        // An owner of a run that is never null: the empty `Vec`.
        if matches!(self.access(ty)?, Some((_, Hold::Owned, false))) && self.run_of(ty)?.is_some() {
            return Ok(call(scoped(&["std", "vec", "Vec", "new"]), vec![]));
        }
        Ok(match ty {
            ValueType::Fixed { bits, signedness } => integer("0", &primitive(bits, signedness)?),
            ValueType::Boolean => S::node("boolean_literal", vec![tok("false")]),
            ValueType::Pointer => generic_call(
                &["core", "ptr", "null_mut"],
                S::leaf("primitive_type", "u8"),
            ),
            ValueType::Float => S::leaf("float_literal", "0.0f64"),
            ValueType::Float32 => S::leaf("float_literal", "0.0f32"),
            ValueType::Vector { .. } => self.vector_zero(ty)?,
            // What holds an owner is written out, each owner holding
            // nothing, and so is a record with methods, which is made as
            // its fields say: each found before anything is written, so
            // that a zero of anything else is not written out only to be
            // dropped.
            ValueType::Aggregate(id)
                if matches!(self.definition(id)?, TypeDefinition::Function { .. }) =>
            {
                bail!("a callable value has no zero value here; initialize it before use")
            }
            ValueType::Aggregate(_) if self.owners.holds_owner(ty) || self.has_members(ty) => {
                match self.plain_zero(ty)? {
                    Some(zero) => zero,
                    None => unsafe_block(generic_call(&["core", "mem", "zeroed"], self.ty(ty)?)),
                }
            }
            ValueType::Aggregate(_) => {
                unsafe_block(generic_call(&["core", "mem", "zeroed"], self.ty(ty)?))
            }
            other => bail!("{other:?} has no zero value"),
        })
    }

    /// The value of `ty` whose parts are all zero, written field by field
    /// and element by element, when Rust can write it so: not for a record
    /// whose fields overlap, which has no one field to give, nor for a
    /// vector.
    pub(crate) fn plain_zero(&self, ty: ValueType) -> Result<Option<S>> {
        let ValueType::Aggregate(id) = ty else {
            return Ok(match ty {
                ValueType::Fixed { .. }
                | ValueType::Boolean
                | ValueType::Float
                | ValueType::Float32
                | ValueType::Pointer => Some(self.zero(ty)?),
                ValueType::Reference(_) if matches!(self.access(ty)?, Some((_, _, true))) => {
                    Some(self.zero(ty)?)
                }
                // The empty run an owner of one that is never null holds.
                ValueType::Reference(_)
                    if matches!(self.access(ty)?, Some((_, Hold::Owned, false)))
                        && self.run_of(ty)?.is_some() =>
                {
                    Some(self.zero(ty)?)
                }
                _ => None,
            });
        };
        Ok(match self.definition(id)? {
            TypeDefinition::Record {
                fields,
                overlapping: false,
                ..
            } => {
                let mut body = vec![tok("{")];
                for (i, field) in fields.iter().enumerate() {
                    let Some(zero) = self.plain_zero(field.value_type)? else {
                        return Ok(None);
                    };
                    if i > 0 {
                        body.push(tok(","));
                    }
                    body.push(S::node(
                        "field_initializer",
                        vec![
                            S::leaf("field_identifier", self.names.identifier(&field.name)?)
                                .at("field"),
                            tok(":"),
                            zero.at("value"),
                        ],
                    ));
                }
                body.push(tok("}"));
                Some(S::node(
                    "struct_expression",
                    vec![
                        self.ty(ty)?.at("name"),
                        S::node("field_initializer_list", body).at("body"),
                    ],
                ))
            }
            // An element that holds an owner is made anew for each place.
            TypeDefinition::Array { element, .. } if self.owners.holds_owner(*element) => {
                self.plain_zero(*element)?.map(|zero| {
                    call(
                        scoped(&["core", "array", "from_fn"]),
                        vec![S::node(
                            "closure_expression",
                            vec![
                                S::node("closure_parameters", vec![tok("|"), tok("_"), tok("|")])
                                    .at("parameters"),
                                zero.at("body"),
                            ],
                        )],
                    )
                })
            }
            TypeDefinition::Array { element, length } => self.plain_zero(*element)?.map(|zero| {
                S::node(
                    "array_expression",
                    vec![
                        tok("["),
                        zero,
                        tok(";"),
                        S::leaf("integer_literal", length.to_string()).at("length"),
                        tok("]"),
                    ],
                )
            }),
            _ => None,
        })
    }

    /// The new kinds of expression: fields, elements, records, arrays, zero and
    /// addresses.
    pub(crate) fn compound(&self, e: &Expression) -> Result<S> {
        Ok(match &e.kind {
            K::Field { value, field }
                if matches!(self.type_of(value)?, ValueType::Reference(_))
                    && self.access(self.type_of(value)?)?.is_none() =>
            {
                self.object_field(value, field)?
            }
            K::Index { value, index } if self.list_element(self.type_of(value)?)?.is_some() => {
                self.list_element_read(value, index)?
            }
            K::Index { value, index }
                if matches!(
                    self.type_of(value)?,
                    ValueType::Aggregate(id)
                        if matches!(self.definition(id)?, TypeDefinition::Tuple { .. })
                ) =>
            {
                let ValueType::Aggregate(id) = self.type_of(value)? else {
                    unreachable!("checked above");
                };
                let TypeDefinition::Tuple { elements } = self.definition(id)? else {
                    unreachable!("checked above");
                };
                let at = match &index.kind {
                    K::Literal(Literal::Integer(text))
                    | K::Literal(Literal::Fixed { value: text, .. }) => text.parse::<usize>().ok(),
                    _ => None,
                }
                .context("a tuple index must be a non-negative integer literal")?;
                if at >= elements.len() {
                    bail!("tuple index {at} is out of range");
                }
                super::lowerer::tuple_field(self.expression(value)?, at)
            }
            K::Field { value, field } => {
                let ty = self.type_of(value)?;
                let (_, overlapping) = self.field_type(ty, field)?;
                let field_name = self.names.identifier(field)?;
                if let Some(guard) = self.managed_base_guard(value)? {
                    return Ok(self.guard_block(guard, |base| {
                        let access = S::node(
                            "field_expression",
                            vec![
                                operand(base).at("value"),
                                tok("."),
                                S::leaf("field_identifier", field_name).at("field"),
                            ],
                        );
                        if overlapping {
                            unsafe_block(access)
                        } else {
                            access
                        }
                    }));
                }
                let access = S::node(
                    "field_expression",
                    vec![
                        operand(self.whole(value)?).at("value"),
                        tok("."),
                        S::leaf("field_identifier", field_name).at("field"),
                    ],
                );
                if overlapping {
                    unsafe_block(access)
                } else {
                    access
                }
            }
            K::Index { value, index } => {
                let of = self.type_of(value)?;
                if let Some((handle, atomic)) = self.managed_base_handle(value)? {
                    let id = self.try_counter.get();
                    self.try_counter.set(id + 1);
                    let base_name = format!("__uast_base_{id}");
                    let index_name = format!("__uast_index_{id}");
                    let guard_name = format!("__uast_guard_{id}");
                    // Bind the base handle before the index is evaluated, so a
                    // side effect of the index cannot change which value is
                    // indexed. The borrow is taken after, so the side effect is
                    // not blocked and its update is read from the live value.
                    let base_binding = super::lowerer::let_decl_typed(
                        &base_name,
                        None,
                        method(handle, "clone", vec![]),
                    );
                    let index_binding =
                        super::lowerer::let_decl_typed(&index_name, None, self.index(index)?);
                    let base_ident = super::lowerer::ident(&base_name);
                    let index_ident = super::lowerer::ident(&index_name);
                    let guard_binding = super::lowerer::let_decl_typed(
                        &guard_name,
                        None,
                        self.managed_guard(base_ident, atomic),
                    );
                    let guard_ident = super::lowerer::ident(&guard_name);
                    let read = if self.utf8(of) {
                        self.text_element(guard_ident, index_ident)
                    } else {
                        S::node(
                            "index_expression",
                            vec![operand(guard_ident), tok("["), index_ident, tok("]")],
                        )
                    };
                    let read = if self.terminated(of) {
                        self.as_element(read, self.element_type(of)?.0)?
                    } else {
                        read
                    };
                    return Ok(block(vec![
                        base_binding,
                        index_binding,
                        guard_binding,
                        read,
                    ]));
                }
                let read = if self.utf8(of) {
                    self.text_element(self.whole(value)?, self.index(index)?)
                } else {
                    S::node(
                        "index_expression",
                        vec![
                            operand(self.whole(value)?),
                            tok("["),
                            self.index(index)?,
                            tok("]"),
                        ],
                    )
                };
                if self.terminated(of) {
                    self.as_element(read, self.element_type(of)?.0)?
                } else {
                    read
                }
            }
            K::Record { value_type, fields } => {
                let ValueType::Aggregate(id) = value_type else {
                    bail!("{value_type:?} is not a record");
                };
                let TypeDefinition::Record {
                    fields: declared,
                    overlapping,
                    ..
                } = self.definition(*id)?
                else {
                    bail!("{value_type:?} is not a record");
                };
                if fields.is_empty() {
                    return self.zero(*value_type);
                }
                let mut body = vec![tok("{")];
                for (i, (name, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        body.push(tok(","));
                    }
                    body.push(S::node(
                        "field_initializer",
                        vec![
                            S::leaf("field_identifier", self.names.identifier(name)?).at("field"),
                            tok(":"),
                            self.expression(value)?.at("value"),
                        ],
                    ));
                }
                if !overlapping && fields.len() < declared.len() {
                    // A record that ends with a finalizer, or holds an
                    // owner, is one value with its other fields zero:
                    // `..` would make a second, which Rust would end,
                    // and move an owner out of it.
                    let whole =
                        self.owners.finalized(*value_type) || self.owners.holds_owner(*value_type);
                    if whole {
                        // The fields given, found by name in a set made
                        // once, not by a scan of them for each declared.
                        let given: std::collections::HashSet<&str> =
                            fields.iter().map(|(given, _)| given.as_str()).collect();
                        for field in declared {
                            if given.contains(field.name.as_str()) {
                                continue;
                            }
                            body.push(tok(","));
                            body.push(S::node(
                                "field_initializer",
                                vec![
                                    S::leaf(
                                        "field_identifier",
                                        self.names.identifier(&field.name)?,
                                    )
                                    .at("field"),
                                    tok(":"),
                                    self.zero(field.value_type)?.at("value"),
                                ],
                            ));
                        }
                    } else {
                        body.push(tok(","));
                        body.push(S::node(
                            "base_field_initializer",
                            vec![tok(".."), self.zero(*value_type)?],
                        ));
                    }
                }
                body.push(tok("}"));
                S::node(
                    "struct_expression",
                    vec![
                        self.ty(*value_type)?.at("name"),
                        S::node("field_initializer_list", body).at("body"),
                    ],
                )
            }
            K::Array {
                value_type,
                elements,
            } => {
                let (_, length) = self.element_type(*value_type)?;
                if elements.is_empty() {
                    return self.zero(*value_type);
                }
                let dense = elements.len() as u64 == length
                    && elements
                        .iter()
                        .enumerate()
                        .all(|(i, (at, _))| *at == i as u64);
                if dense {
                    let mut children = vec![tok("[")];
                    for (i, (_, value)) in elements.iter().enumerate() {
                        if i > 0 {
                            children.push(tok(","));
                        }
                        children.push(self.expression(value)?);
                    }
                    children.push(tok("]"));
                    S::node("array_expression", children)
                } else {
                    // Zero, then each given element, in a block: a value both
                    // functions and static initializers can compute.
                    let mut name = "array".to_string();
                    while elements.iter().any(|(_, v)| mentions(v, &name)) {
                        name.push('_');
                    }
                    let mut statements = vec![S::node(
                        "let_declaration",
                        vec![
                            tok("let"),
                            S::leaf("mutable_specifier", "mut"),
                            S::leaf("identifier", name.clone()).at("pattern"),
                            tok(":"),
                            self.ty(*value_type)?.at("type"),
                            tok("="),
                            self.zero(*value_type)?.at("value"),
                            tok(";"),
                        ],
                    )];
                    for (at, value) in elements {
                        statements.push(statement(S::node(
                            "assignment_expression",
                            vec![
                                S::node(
                                    "index_expression",
                                    vec![
                                        S::leaf("identifier", name.clone()),
                                        tok("["),
                                        integer(&at.to_string(), "usize"),
                                        tok("]"),
                                    ],
                                )
                                .at("left"),
                                tok("="),
                                self.expression(value)?.at("right"),
                            ],
                        )));
                    }
                    statements.push(S::leaf("identifier", name));
                    block(statements)
                }
            }
            K::Zero(ty) => self.zero(*ty)?,
            K::Text { bytes, value_type } => self.text(bytes, *value_type)?,
            K::Measure { place, value_type } => self.measure(place, *value_type, e.span)?,
            // `v.len() as T`, of a `Vec` or a slice.
            K::Count { place, value_type } => {
                let (counted, _, _) = self.place(place, e.span)?;
                self.wrap(
                    cast(method(counted, "len", vec![]), self.ty(*value_type)?),
                    *value_type,
                )?
            }
            // `v.clone()`.
            K::Duplicate { place, .. } => {
                let (copied, _, _) = self.place(place, e.span)?;
                method(copied, "clone", vec![])
            }
            K::Repeat { .. } => bail!("a run is made only where an owner takes it"),
            // `v.resize(count as usize, value)`.
            K::Resize {
                place,
                count,
                value,
            } => {
                let (owner, _, ty) = self.place(place, e.span)?;
                let Some(element) = self.run_of(ty)? else {
                    bail!("{ty:?} is not an owner of a run");
                };
                let each = match &value.kind {
                    K::Zero(ty) => match self.plain_zero(*ty)? {
                        Some(zero) => zero,
                        None => self.expression(value)?,
                    },
                    _ => self.expression(value)?,
                };
                if self.owners.holds_owner(element) {
                    // An element that holds an owner is made anew for
                    // each place.
                    let count = self.index(count)?;
                    method(
                        owner,
                        "resize_with",
                        vec![
                            count,
                            S::node(
                                "closure_expression",
                                vec![
                                    S::node("closure_parameters", vec![tok("|"), tok("|")])
                                        .at("parameters"),
                                    each.at("body"),
                                ],
                            ),
                        ],
                    )
                } else {
                    let count = self.index(count)?;
                    method(owner, "resize", vec![count, each])
                }
            }
            K::Target { reference } => {
                if let K::Name(n) = &reference.kind
                    && self.global(n).is_none()
                    && self.promoted.contains(n)
                {
                    return Ok(method(self.local(n)?, "clone", vec![]));
                }
                let ty = self.type_of(reference)?;
                let Some((_, _, nullable)) = self.access(ty)? else {
                    bail!("{ty:?} is not a reference to an access");
                };
                self.reached(
                    self.expression(reference)?,
                    ty,
                    nullable,
                    false,
                    false,
                    reference.span,
                )
            }
            K::Own { value, value_type } => {
                let Some((_, Hold::Owned, nullable)) = self.access(*value_type)? else {
                    bail!("{value_type:?} is not an owned access");
                };
                // A new value that is all zero is written out where Rust
                // can write it without `unsafe`: nothing reaches an owner's
                // value but through its parts, so the bytes between them
                // are never read.
                let made = match &value.kind {
                    K::Zero(ty) => match self.plain_zero(*ty)? {
                        Some(zero) => zero,
                        None => self.expression(value)?,
                    },
                    // Made below, element by element.
                    K::Repeat { .. } => S::leaf("identifier", "_"),
                    _ => self.expression(value)?,
                };
                let owner = match &value.kind {
                    // A run of so many of one value: a `Vec` of them.
                    K::Repeat {
                        value: each, count, ..
                    } => {
                        let each = match &each.kind {
                            K::Zero(ty) => match self.plain_zero(*ty)? {
                                Some(zero) => zero,
                                None => self.expression(each)?,
                            },
                            _ => self.expression(each)?,
                        };
                        let element = self.type_of(value).and_then(|run| self.element_type(run));
                        let made = match element {
                            // An element that holds an owner is made
                            // anew for each place.
                            Ok((element, _)) if self.owners.holds_owner(element) => method(
                                call(
                                    scoped(&["core", "iter", "repeat_with"]),
                                    vec![S::node(
                                        "closure_expression",
                                        vec![
                                            S::node("closure_parameters", vec![tok("|"), tok("|")])
                                                .at("parameters"),
                                            each.at("body"),
                                        ],
                                    )],
                                ),
                                "take",
                                vec![self.index(count)?],
                            ),
                            _ => call(
                                scoped(&["core", "iter", "repeat_n"]),
                                vec![each, self.index(count)?],
                            ),
                        };
                        call(scoped(&["Vec", "from_iter"]), vec![made])
                    }
                    _ => call(scoped(&["Box", "new"]), vec![made]),
                };
                if nullable {
                    call(S::leaf("identifier", "Some"), vec![owner])
                } else {
                    owner
                }
            }
            // The owner itself, by name: Rust moves it.
            K::Move { place } if place.path.is_empty() => self.place(place, e.span)?.0,
            // Out of a part of a value, which holds nothing after.
            K::Move { place } => method(self.place(place, e.span)?.0, "take", vec![]),
            K::Borrow { place, value_type } => {
                let Some((reaches, Hold::Borrowed { mutable }, nullable)) =
                    self.access(*value_type)?
                else {
                    bail!("{value_type:?} is not a borrowed access");
                };
                // The target of a reference that may be null, lent as one
                // that may be null: null where the reference is.
                if nullable
                    && let Some((Projection::Target, before)) = place.path.split_last()
                    && self.global(&place.root).is_none()
                    && let holder = (Place {
                        root: place.root.clone(),
                        path: before.to_vec(),
                    })
                    && let (from, false, held_as) = self.place(&holder, e.span)?
                    && let Some((held_reaches, held, true)) = self.access(held_as)?
                {
                    let lent = match (held, mutable) {
                        (Hold::Borrowed { mutable: false }, _) => from,
                        (_, false) => method(from, "as_deref", vec![]),
                        (_, true) => method(from, "as_deref_mut", vec![]),
                    };
                    // As an interface: a record's reference is made
                    // one to the interface, and one that writes is
                    // lent for the use that is made of it.
                    if let ValueType::Aggregate(interface) = reaches
                        && self.program.interface(reaches).is_some()
                        && (mutable || held_reaches != reaches)
                    {
                        return self.lent_as(lent, interface, mutable);
                    }
                    return Ok(lent);
                }
                let (target, unchecked, lent) = self.place(place, e.span)?;
                if unchecked {
                    bail!(
                        "a reference to `{}`, a global or a part of a union, which Rust does \
                         not lend out safely",
                        place.root
                    );
                }
                let reference = |of: S| {
                    let mut children = vec![tok("&")];
                    if mutable {
                        children.push(S::leaf("mutable_specifier", "mut"));
                    }
                    children.push(of.at("value"));
                    S::node("reference_expression", children)
                };
                let borrow = match self.run_of(*value_type)? {
                    // The elements of an array, as a run: `&a[..]`.
                    Some(_) if matches!(self.element_type(lent), Ok((_, length)) if length != u64::MAX) => {
                        reference(S::node(
                            "index_expression",
                            vec![
                                operand(target),
                                tok("["),
                                S::node("range_expression", vec![tok("..")]),
                                tok("]"),
                            ],
                        ))
                    }
                    // One value, as a run of one.
                    Some(element) if lent == element => call(
                        scoped(&[
                            "core",
                            "slice",
                            if mutable { "from_mut" } else { "from_ref" },
                        ]),
                        vec![reference(target)],
                    ),
                    _ => reference(target),
                };
                if nullable {
                    call(S::leaf("identifier", "Some"), vec![borrow])
                } else {
                    borrow
                }
            }
            K::Address(place) => {
                let (target, global, _) = self.place(place, e.span)?;
                let borrow = paren(S::node(
                    "reference_expression",
                    vec![
                        tok("&"),
                        tok("raw"),
                        S::leaf("mutable_specifier", "mut"),
                        target.at("value"),
                    ],
                ));
                let pointer = cast_pointer(borrow, S::leaf("primitive_type", "u8"));
                if global {
                    unsafe_block(pointer)
                } else {
                    pointer
                }
            }
            _ => bail!("not a compound expression"),
        })
    }
}

/// Whether `e` reads the variable `name`.
pub(crate) fn mentions(e: &Expression, name: &str) -> bool {
    match &e.kind {
        K::Name(n) => n == name,
        K::Literal(_) | K::Zero(_) | K::Text { .. } => false,
        K::Binary { left, right, .. } => mentions(left, name) || mentions(right, name),
        K::Unary { operand, .. } => mentions(operand, name),
        K::Call { arguments, .. } => arguments.iter().any(|a| mentions(a, name)),
        K::FunctionAddress { .. } => false,
        K::CallAddress {
            address, arguments, ..
        } => mentions(address, name) || arguments.iter().any(|a| mentions(a, name)),
        K::Convert { value, .. } | K::Field { value, .. } | K::Length { value, .. } => {
            mentions(value, name)
        }
        K::New { fields, .. } => fields.iter().any(|(_, v)| mentions(v, name)),
        K::Sequence { elements, .. } => elements.iter().any(|v| mentions(v, name)),
        K::Load { address, .. } => mentions(address, name),
        K::Index { value, index } => mentions(value, name) || mentions(index, name),
        K::Record { fields, .. } => fields.iter().any(|(_, v)| mentions(v, name)),
        K::Array { elements, .. } => elements.iter().any(|(_, v)| mentions(v, name)),
        K::Target { reference } => mentions(reference, name),
        K::Own { value, .. } => mentions(value, name),
        K::Repeat { value, count, .. } => mentions(value, name) || mentions(count, name),
        K::Resize {
            place,
            value,
            count,
        } => place.root == name || mentions(value, name) || mentions(count, name),
        K::Address(place)
        | K::Measure { place, .. }
        | K::Count { place, .. }
        | K::Duplicate { place, .. }
        | K::Move { place }
        | K::Borrow { place, .. } => {
            place.root == name
                || place.path.iter().any(|step| match step {
                    Projection::Index(index) => mentions(index, name),
                    Projection::Field(_) | Projection::Target | Projection::TupleIndex(_) => false,
                })
        }
        K::Map { entries } | K::TypedMap { entries, .. } => entries
            .iter()
            .any(|(k, v)| mentions(k, name) || mentions(v, name)),
        K::Tuple { elements } | K::TypedTuple { elements, .. } | K::SetLiteral { elements, .. } => {
            elements.iter().any(|v| mentions(v, name))
        }
        K::CheckedBinary { left, right, .. } => mentions(left, name) || mentions(right, name),
        K::CheckedUnary { operand, .. } => mentions(operand, name),
        K::Variant { fields, .. } => fields.iter().any(|(_, v)| mentions(v, name)),
        K::Some { value, .. }
        | K::Share { value, .. }
        | K::CellNew { value, .. }
        | K::IsInstance { value, .. }
        | K::Downcast { value, .. }
        | K::Yield { value } => mentions(value, name),
        K::None { .. } | K::ChannelNew { .. } | K::Import { .. } => false,
        K::Closure { captures, .. } => captures.iter().any(|c| c.name == name),
        K::CallValue { callee, arguments }
        | K::Spawn {
            callee, arguments, ..
        } => mentions(callee, name) || arguments.iter().any(|a| mentions(a, name)),
        K::CloneRef { reference }
        | K::Downgrade { reference, .. }
        | K::Upgrade { reference, .. } => mentions(reference, name),
        K::CellGet { cell } => mentions(cell, name),
        K::CellSet { cell, value } => mentions(cell, name) || mentions(value, name),
        K::Await { future } => mentions(future, name),
        K::Atomic {
            address,
            value,
            expected,
            ..
        } => {
            mentions(address, name)
                || value.as_deref().is_some_and(|v| mentions(v, name))
                || expected.as_deref().is_some_and(|v| mentions(v, name))
        }
        K::VolatileLoad { address, .. } => mentions(address, name),
        K::Join { handle } => mentions(handle, name),
        K::Send { channel, value } => mentions(channel, name) || mentions(value, name),
        K::Receive { channel, .. } => mentions(channel, name),
        K::MapGet { map, key, .. } => mentions(map, name) || mentions(key, name),
        K::MapContains { container, key } => mentions(container, name) || mentions(key, name),
        K::ContainerLen { container, .. } => mentions(container, name),
        K::Conditional {
            condition,
            then_value,
            else_value,
        } => mentions(condition, name) || mentions(then_value, name) || mentions(else_value, name),
        K::Slice {
            value,
            start,
            stop,
            step,
        } => {
            mentions(value, name)
                || start.as_deref().is_some_and(|e| mentions(e, name))
                || stop.as_deref().is_some_and(|e| mentions(e, name))
                || step.as_deref().is_some_and(|e| mentions(e, name))
        }
        K::Invoke {
            callee, arguments, ..
        } => {
            mentions(callee, name)
                || arguments.iter().any(|a| match a {
                    uast_semantic::Argument::Positional(e)
                    | uast_semantic::Argument::Keyword(_, e)
                    | uast_semantic::Argument::Spread(e)
                    | uast_semantic::Argument::SpreadKeywords(e) => mentions(e, name),
                })
        }
        K::Assign {
            name: target,
            value,
        } => target == name || mentions(value, name),
        K::Bound { name: target } => target == name,
        K::Function { .. } | K::Namespace { .. } => false,
        K::Class { bases, .. } => bases.iter().any(|b| mentions(b, name)),
    }
}

/// Flattens a Rust syntax tree into token-tree tokens: delimiters stay as
/// tokens and type names become plain identifiers, as tree-sitter's
/// `token_tree` parses macro bodies.
pub(crate) fn flatten_token_tree(node: &S, out: &mut Vec<S>) {
    if node.children.is_empty() {
        let mut leaf = node.clone();
        leaf.kind = match node.kind.as_str() {
            "type_identifier" | "field_identifier" => "identifier".into(),
            _ => node.kind.clone(),
        };
        leaf.field = None;
        out.push(leaf);
        return;
    }
    if matches!(
        node.kind.as_str(),
        "string_literal" | "char_literal" | "boolean_literal" | "float_literal" | "integer_literal"
    ) {
        let mut leaf = node.clone();
        leaf.field = None;
        out.push(leaf);
        return;
    }
    for child in &node.children {
        flatten_token_tree(child, out);
    }
}

/// Groups matching delimiter tokens into nested `token_tree` nodes.
pub(crate) fn group_token_trees(flat: &[S], at: &mut usize, stop: Option<&str>) -> Vec<S> {
    let mut out = vec![];
    while *at < flat.len() {
        if stop.is_some_and(|stop| flat[*at].kind == stop) {
            out.push(flat[*at].clone());
            *at += 1;
            break;
        }
        let close = match flat[*at].kind.as_str() {
            "(" => Some(")"),
            "[" => Some("]"),
            "{" => Some("}"),
            _ => None,
        };
        if let Some(close) = close {
            let open = flat[*at].clone();
            *at += 1;
            let mut children = vec![open];
            children.extend(group_token_trees(flat, at, Some(close)));
            out.push(S::node("token_tree", children));
        } else {
            out.push(flat[*at].clone());
            *at += 1;
        }
    }
    out
}
