//! End-to-end matrix for Specification 0007 in `uast-rustgen`: every
//! construct lowers to a crate whose `render_crate` round-trips and whose
//! generated crate compiles and runs under `cargo test`.

use std::collections::{BTreeMap, HashSet};
use std::process::Command;
use uast_core::{ByteOrder, Span};
use uast_semantic::*;

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn i32_lit(v: i32) -> Expression {
    e(ExpressionKind::Literal(Literal::Fixed {
        value: v.to_string(),
        bits: 32,
        signedness: Signedness::Signed,
    }))
}

fn name(n: &str) -> Expression {
    e(ExpressionKind::Name(n.into()))
}

fn bind(n: &str, ty: ValueType, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(ty),
        value,
        span: Span::EMPTY,
    }
}

fn ret(value: Expression) -> Statement {
    Statement::Return { value }
}

fn assign(n: &str, value: Expression) -> Statement {
    Statement::Assign {
        name: n.into(),
        value,
        span: Span::EMPTY,
    }
}

fn add(a: Expression, b: Expression) -> Expression {
    e(ExpressionKind::Binary {
        op: BinaryOp::Add,
        left: Box::new(a),
        right: Box::new(b),
    })
}

fn mul(a: Expression, b: Expression) -> Expression {
    e(ExpressionKind::Binary {
        op: BinaryOp::Multiply,
        left: Box::new(a),
        right: Box::new(b),
    })
}

fn equal(a: Expression, b: Expression) -> Expression {
    e(ExpressionKind::Binary {
        op: BinaryOp::Equal,
        left: Box::new(a),
        right: Box::new(b),
    })
}

fn boolean(value: bool) -> Expression {
    e(ExpressionKind::Literal(Literal::Boolean(value)))
}

fn call(function: &str, arguments: Vec<Expression>) -> Expression {
    e(ExpressionKind::Call {
        function: function.into(),
        arguments,
    })
}

fn field_of(value: Expression, field: &str) -> Expression {
    e(ExpressionKind::Field {
        value: Box::new(value),
        field: field.into(),
    })
}

fn reached_field(root: &str, field: &str) -> Expression {
    field_of(
        e(ExpressionKind::Target {
            reference: Box::new(name(root)),
        }),
        field,
    )
}

fn normalized(source: &str) -> String {
    source.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Compiles `program` as a library exposing `run`, verifies `render_crate`
/// round-trips, and runs `cargo test` on a scratch crate whose test body
/// calls `run`. Returns the rendered `src/lib.rs`.
fn cargo_test(program: &Program, package: &str, exported: &HashSet<String>, body: &str) -> String {
    program.check().expect("program checks semantically");
    let tree = uast_rustgen::compile_program(program, exported, None, package)
        .expect("compile_program succeeds");
    let files = uast_rustgen::render_crate(&tree).expect("render_crate round-trips");
    let lib = files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .map(|(_, contents)| contents.clone())
        .expect("src/lib.rs emitted");
    let manifest = files
        .iter()
        .find(|(path, _)| path == "Cargo.toml")
        .map(|(_, contents)| contents.clone())
        .expect("Cargo.toml emitted");

    let dir = std::env::temp_dir().join(format!("uast_spec0007_{package}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).expect("create src");
    std::fs::create_dir_all(dir.join("tests")).expect("create tests");
    std::fs::write(dir.join("Cargo.toml"), format!("{manifest}\n[workspace]\n"))
        .expect("write manifest");
    std::fs::write(dir.join("src/lib.rs"), &lib).expect("write lib.rs");
    let crate_name = package.replace('-', "_");
    let test_source = format!("use {crate_name}::run;\n\n#[test]\nfn spec_0007() {{\n{body}\n}}\n");
    std::fs::write(dir.join("tests/run.rs"), test_source).expect("write test");
    let output = Command::new(env!("CARGO"))
        .args(["test", "--quiet", "--offline"])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .expect("run cargo test");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "cargo test failed:\nstdout:\n{stdout}\nstderr:\n{stderr}\n--- src/lib.rs ---\n{lib}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    lib
}

#[test]
fn typed_try_raise_uses_result_propagation_with_non_send_error() {
    let managed_ref = ValueType::Reference(TypeId(0));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "catch_managed".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                throws: Some(managed_ref),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![TypeDefinition::Access {
            target: I32,
            hold: Hold::Managed,
            nullable: false,
        }],
        globals: vec![Global {
            name: "fin".into(),
            value_type: I32,
            value: i32_lit(0),
            span: Span::EMPTY,
            constant: false,
        }],
        function_meta,
        functions: vec![
            Function {
                name: "catch_managed".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    Statement::TypedTry {
                        body: vec![Statement::TypedRaise {
                            value: e(ExpressionKind::Share {
                                value: Box::new(i32_lit(7)),
                                value_type: managed_ref,
                            }),
                        }],
                        handlers: vec![TypedHandler {
                            exception_type: Some(managed_ref),
                            name: Some("e".into()),
                            body: vec![ret(e(ExpressionKind::Target {
                                reference: Box::new(name("e")),
                            }))],
                        }],
                        finally_body: vec![assign("fin", i32_lit(35))],
                    },
                    ret(i32_lit(0)),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("value", I32, call("catch_managed", vec![])),
                    ret(add(name("value"), name("fin"))),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_typed_try",
        &exported,
        "assert_eq!(run().unwrap_or(1), 42);",
    );
    let text = normalized(&lib);
    assert!(text.contains("fn catch_managed"), "{text}");
    assert!(text.contains("Result < i32"), "{text}");
    assert!(!text.contains("panic_any"), "{text}");
    assert!(!text.contains("catch_unwind"), "{text}");
    assert!(!text.contains("resume_unwind"), "{text}");
    assert!(
        text.contains("Rc < std :: cell :: RefCell < i32 > >"),
        "{text}"
    );
}

#[test]
fn hold_managed_promotes_non_escaping_and_uses_rc_or_arc() {
    let promoted_box = ValueType::Aggregate(TypeId(0));
    let promote_ref = ValueType::Reference(TypeId(1));
    let shared_ref = ValueType::Reference(TypeId(2));
    let thread_ref = ValueType::Reference(TypeId(3));
    let spawn_fn = ValueType::Aggregate(TypeId(4));
    let handle_ty = ValueType::Aggregate(TypeId(5));
    let target = || uast_core::Span::EMPTY;
    let program = Program {
        types: vec![
            TypeDefinition::Record {
                name: "PromotedBox".into(),
                fields: vec![Field {
                    name: "value".into(),
                    value_type: I32,
                }],
                overlapping: false,
                span: target(),
            },
            TypeDefinition::Access {
                target: promoted_box,
                hold: Hold::Managed,
                nullable: false,
            },
            TypeDefinition::Access {
                target: I32,
                hold: Hold::Managed,
                nullable: false,
            },
            TypeDefinition::Access {
                target: I32,
                hold: Hold::Managed,
                nullable: false,
            },
            TypeDefinition::Function {
                parameters: vec![thread_ref],
                return_type: I32,
                capture: CaptureKind::None,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
            TypeDefinition::ThreadHandle { result: I32 },
        ],
        functions: vec![
            Function {
                name: "worker".into(),
                parameters: vec![Parameter::new("shared", thread_ref, target())],
                return_type: I32,
                body: vec![
                    Statement::Set {
                        place: Place {
                            root: "shared".into(),
                            path: vec![Projection::Target],
                        },
                        value: add(
                            e(ExpressionKind::Target {
                                reference: Box::new(name("shared")),
                            }),
                            i32_lit(1),
                        ),
                        span: target(),
                    },
                    ret(e(ExpressionKind::Target {
                        reference: Box::new(name("shared")),
                    })),
                ],
                span: target(),
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind(
                        "unique",
                        promote_ref,
                        e(ExpressionKind::Share {
                            value: Box::new(e(ExpressionKind::Record {
                                value_type: promoted_box,
                                fields: vec![("value".into(), i32_lit(10))],
                            })),
                            value_type: promote_ref,
                        }),
                    ),
                    bind(
                        "before",
                        I32,
                        e(ExpressionKind::Field {
                            value: Box::new(e(ExpressionKind::Target {
                                reference: Box::new(name("unique")),
                            })),
                            field: "value".into(),
                        }),
                    ),
                    Statement::Set {
                        place: Place {
                            root: "unique".into(),
                            path: vec![Projection::Target, Projection::Field("value".into())],
                        },
                        value: i32_lit(12),
                        span: target(),
                    },
                    bind(
                        "after",
                        I32,
                        e(ExpressionKind::Field {
                            value: Box::new(e(ExpressionKind::Target {
                                reference: Box::new(name("unique")),
                            })),
                            field: "value".into(),
                        }),
                    ),
                    bind(
                        "a",
                        shared_ref,
                        e(ExpressionKind::Share {
                            value: Box::new(i32_lit(0)),
                            value_type: shared_ref,
                        }),
                    ),
                    bind(
                        "b",
                        shared_ref,
                        e(ExpressionKind::CloneRef {
                            reference: Box::new(name("a")),
                        }),
                    ),
                    Statement::Set {
                        place: Place {
                            root: "b".into(),
                            path: vec![Projection::Target],
                        },
                        value: i32_lit(30),
                        span: target(),
                    },
                    bind(
                        "shared_val",
                        I32,
                        e(ExpressionKind::Target {
                            reference: Box::new(name("a")),
                        }),
                    ),
                    bind(
                        "thread_shared",
                        thread_ref,
                        e(ExpressionKind::Share {
                            value: Box::new(i32_lit(0)),
                            value_type: thread_ref,
                        }),
                    ),
                    bind(
                        "handle",
                        handle_ty,
                        e(ExpressionKind::Spawn {
                            callee: Box::new(e(ExpressionKind::Closure {
                                function: "worker".into(),
                                value_type: spawn_fn,
                                captures: vec![],
                            })),
                            arguments: vec![name("thread_shared")],
                            result_type: handle_ty,
                        }),
                    ),
                    bind(
                        "joined",
                        I32,
                        e(ExpressionKind::Join {
                            handle: Box::new(name("handle")),
                        }),
                    ),
                    ret(add(
                        add(add(name("before"), name("after")), name("shared_val")),
                        name("joined"),
                    )),
                ],
                span: target(),
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_managed",
        &exported,
        "assert_eq!(run(), 53);",
    );
    let text = normalized(&lib);
    assert!(text.contains("let mut unique : PromotedBox"), "{text}");
    assert!(!text.contains("RefCell < PromotedBox >"), "{text}");
    assert!(
        text.contains("Rc < std :: cell :: RefCell < i32 > >"),
        "{text}"
    );
    assert!(
        text.contains("std :: sync :: Arc < std :: sync :: Mutex < i32 > >"),
        "{text}"
    );
}

#[test]
fn generator_lowers_to_lazy_iterator_state_machine() {
    let generator_ty = ValueType::Aggregate(TypeId(0));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen_count".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![TypeDefinition::Generator {
            yielded: I32,
            returned: ValueType::Unit,
        }],
        globals: vec![Global {
            name: "COUNT".into(),
            value_type: I32,
            value: i32_lit(0),
            span: Span::EMPTY,
            constant: false,
        }],
        function_meta,
        functions: vec![
            Function {
                name: "gen_count".into(),
                parameters: vec![Parameter::new("start", I32, Span::EMPTY)],
                return_type: generator_ty,
                body: vec![
                    bind("n", I32, name("start")),
                    Statement::While {
                        condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
                        body: vec![
                            assign("COUNT", add(name("COUNT"), i32_lit(1))),
                            Statement::Evaluate {
                                value: e(ExpressionKind::Yield {
                                    value: Box::new(name("n")),
                                }),
                            },
                            assign("n", add(name("n"), i32_lit(1))),
                        ],
                        label: None,
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("taken", I32, i32_lit(0)),
                    Statement::ForEach {
                        name: "x".into(),
                        iterable: call("gen_count", vec![i32_lit(0)]),
                        body: vec![
                            assign("taken", add(name("taken"), i32_lit(1))),
                            Statement::If {
                                condition: e(ExpressionKind::Binary {
                                    op: BinaryOp::Equal,
                                    left: Box::new(name("taken")),
                                    right: Box::new(i32_lit(3)),
                                }),
                                then_body: vec![Statement::Break { label: None }],
                                else_body: vec![],
                            },
                        ],
                        label: None,
                    },
                    ret(name("COUNT")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_generator",
        &exported,
        "assert_eq!(run(), 3);",
    );
    let text = normalized(&lib);
    assert!(text.contains("struct gen_countIter"), "{text}");
    assert!(text.contains("impl Iterator for gen_countIter"), "{text}");
    assert!(text.contains("type Item = i32"), "{text}");
    assert!(!text.contains("Vec < i32 >"), "{text}");
}

#[test]
fn modules_visibility_runtime_globals_and_tls_compile_and_run() {
    let plain = |name: &str, value: i32| Function {
        name: name.into(),
        parameters: vec![],
        return_type: I32,
        body: vec![ret(i32_lit(value))],
        span: Span::EMPTY,
    };
    let mut function_meta = BTreeMap::new();
    let mut meta = |name: &str, module: Option<ModuleId>, visibility: Visibility| {
        function_meta.insert(
            name.to_string(),
            FunctionMeta {
                module,
                visibility,
                ..FunctionMeta::default()
            },
        );
    };
    meta("helper", Some(ModuleId(0)), Visibility::Module);
    meta("hidden_val", Some(ModuleId(0)), Visibility::Private);
    meta("inner_val", Some(ModuleId(1)), Visibility::Package);
    meta("hidden_mod_val", Some(ModuleId(2)), Visibility::Public);
    meta("open", Some(ModuleId(0)), Visibility::Public);
    meta("shared", Some(ModuleId(0)), Visibility::Package);
    meta("run", None, Visibility::Public);

    let mut global_meta = BTreeMap::new();
    global_meta.insert(
        "answer".to_string(),
        GlobalMeta {
            init_order: GlobalInit::Runtime { priority: 1 },
            ..GlobalMeta::default()
        },
    );
    global_meta.insert(
        "tl".to_string(),
        GlobalMeta {
            storage: StorageClass::ThreadLocal,
            ..GlobalMeta::default()
        },
    );
    let program = Program {
        modules: vec![
            Module {
                name: "m".into(),
                parent: None,
                visibility: Visibility::Public,
                imports: vec![],
            },
            Module {
                name: "inner".into(),
                parent: Some(ModuleId(0)),
                visibility: Visibility::Module,
                imports: vec![],
            },
            Module {
                name: "hidden".into(),
                parent: Some(ModuleId(0)),
                visibility: Visibility::Private,
                imports: vec![],
            },
        ],
        globals: vec![
            Global {
                name: "answer".into(),
                value_type: I32,
                value: call("compute", vec![]),
                span: Span::EMPTY,
                constant: false,
            },
            Global {
                name: "tl".into(),
                value_type: I32,
                value: i32_lit(9),
                span: Span::EMPTY,
                constant: false,
            },
        ],
        function_meta,
        global_meta,
        functions: vec![
            plain("compute", 25),
            plain("helper", 1),
            plain("hidden_val", 2),
            plain("inner_val", 3),
            plain("hidden_mod_val", 4),
            plain("shared", 5),
            Function {
                name: "open".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![ret(add(
                    add(call("helper", vec![]), call("hidden_val", vec![])),
                    add(call("inner_val", vec![]), call("hidden_mod_val", vec![])),
                ))],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    Statement::Set {
                        place: Place {
                            root: "tl".into(),
                            path: vec![],
                        },
                        value: i32_lit(2),
                        span: Span::EMPTY,
                    },
                    ret(add(
                        add(call("open", vec![]), call("shared", vec![])),
                        add(name("answer"), name("tl")),
                    )),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_modules",
        &exported,
        "assert_eq!(run(), 42);",
    );
    let text = normalized(&lib);
    assert!(text.contains("pub mod m"), "{text}");
    assert!(text.contains("pub ( super ) mod inner"), "{text}");
    assert!(text.contains("mod hidden"), "{text}");
    assert!(text.contains("pub fn open"), "{text}");
    assert!(text.contains("pub ( crate ) fn shared"), "{text}");
    assert!(text.contains("pub ( super ) fn helper"), "{text}");
    assert!(text.contains("fn hidden_val"), "{text}");
    assert!(text.contains("pub ( crate ) fn inner_val"), "{text}");
    assert!(text.contains("pub fn hidden_mod_val"), "{text}");
    assert!(text.contains("std :: sync :: LazyLock < i32 >"), "{text}");
    assert!(
        text.contains("LazyLock :: new ( | | compute ( ) )"),
        "{text}"
    );
    assert!(text.contains("thread_local !"), "{text}");
    assert!(text.contains("RefCell < i32 >"), "{text}");
}

#[test]
fn spec_0007_collections_closures_generics_atomics_channels_defer_round_trip() {
    let tid = |i: u32| ValueType::Aggregate(TypeId(i));
    let choice_ty = tid(0);
    let opt_i32 = tid(1);
    let pair_ty = tid(2);
    let map_ty = tid(3);
    let set_ty = tid(4);
    let fn_closure = tid(5);
    let boxed_i32 = tid(7);
    let cell_ty = tid(8);
    let shared_cell_ref = ValueType::Reference(TypeId(9));
    let channel_ty = tid(10);
    let handle_ty = tid(11);
    let weak_cell_ref = ValueType::Reference(TypeId(12));
    let opt_shared = tid(13);
    let widget_ty = tid(14);
    let widget_ref = ValueType::Reference(TypeId(15));
    let opt_widget_ref = tid(16);
    let iface_ref = ValueType::Reference(TypeId(18));
    let plain_fn = tid(19);
    let future_ty = tid(20);
    let gen_ty = tid(21);

    let mut type_meta = BTreeMap::new();
    type_meta.insert(
        TypeId(6),
        TypeMeta {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                bounds: vec![],
                variance: Variance::Invariant,
            }],
            ..TypeMeta::default()
        },
    );
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "id_generic".to_string(),
        FunctionMeta {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                bounds: vec![],
                variance: Variance::Invariant,
            }],
            ..FunctionMeta::default()
        },
    );
    function_meta.insert(
        "await_value".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_async: true,
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    function_meta.insert(
        "yield_one".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );

    let types = vec![
        TypeDefinition::Enum {
            name: "Choice".into(),
            variants: vec![
                Variant {
                    name: "Add".into(),
                    fields: vec![Field {
                        name: "value".into(),
                        value_type: I32,
                    }],
                    discriminant: None,
                },
                Variant {
                    name: "Zero".into(),
                    fields: vec![],
                    discriminant: None,
                },
            ],
            discriminant: None,
            span: Span::EMPTY,
        },
        TypeDefinition::Optional { value: I32 },
        TypeDefinition::Tuple {
            elements: vec![I32, I32],
        },
        TypeDefinition::Mapping {
            key: I32,
            value: I32,
            ordered: true,
        },
        TypeDefinition::Set {
            element: I32,
            ordered: true,
        },
        TypeDefinition::Function {
            parameters: vec![I32],
            return_type: I32,
            capture: CaptureKind::Immutable,
            calling_convention: CallingConvention::Default,
            variadic: false,
        },
        TypeDefinition::Record {
            name: "Boxed".into(),
            fields: vec![Field {
                name: "value".into(),
                value_type: ValueType::TypeParam(0),
            }],
            overlapping: false,
            span: Span::EMPTY,
        },
        TypeDefinition::GenericInstance {
            base: TypeId(6),
            arguments: vec![I32],
        },
        TypeDefinition::Cell {
            inner: I32,
            kind: CellKind::Copy,
        },
        TypeDefinition::Access {
            target: cell_ty,
            hold: Hold::Shared { atomic: false },
            nullable: false,
        },
        TypeDefinition::Channel {
            element: I32,
            capacity: None,
        },
        TypeDefinition::ThreadHandle { result: I32 },
        TypeDefinition::Access {
            target: cell_ty,
            hold: Hold::Weak { atomic: false },
            nullable: false,
        },
        TypeDefinition::Optional {
            value: shared_cell_ref,
        },
        TypeDefinition::Record {
            name: "Widget".into(),
            fields: vec![Field {
                name: "n".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        },
        TypeDefinition::Access {
            target: widget_ty,
            hold: Hold::Borrowed { mutable: false },
            nullable: false,
        },
        TypeDefinition::Optional { value: widget_ref },
        TypeDefinition::Interface {
            name: "Thing".into(),
            methods: vec![InterfaceMethod {
                name: "value".into(),
                function: "thing_value_call".into(),
                parameters: vec![Parameter::new("receiver", iface_ref, Span::EMPTY)],
                return_type: I32,
            }],
            span: Span::EMPTY,
        },
        TypeDefinition::Access {
            target: tid(17),
            hold: Hold::Borrowed { mutable: false },
            nullable: false,
        },
        TypeDefinition::Function {
            parameters: vec![I32],
            return_type: I32,
            capture: CaptureKind::None,
            calling_convention: CallingConvention::Default,
            variadic: false,
        },
        TypeDefinition::Future { output: I32 },
        TypeDefinition::Generator {
            yielded: I32,
            returned: ValueType::Unit,
        },
    ];

    let mut run_body: Vec<Statement> = vec![bind("acc", I32, i32_lit(0))];
    // Enum / Match
    run_body.push(bind(
        "choice",
        choice_ty,
        e(ExpressionKind::Variant {
            value_type: choice_ty,
            variant: "Add".into(),
            fields: vec![("value".into(), i32_lit(5))],
        }),
    ));
    run_body.push(Statement::Match {
        scrutinee: name("choice"),
        arms: vec![
            MatchArm {
                pattern: Pattern::Variant {
                    variant: "Add".into(),
                    bindings: vec![("value".into(), Pattern::Binding("v".into()))],
                },
                guard: None,
                body: vec![assign("acc", add(name("acc"), name("v")))],
            },
            MatchArm {
                pattern: Pattern::Wildcard,
                guard: None,
                body: vec![],
            },
        ],
    });
    // Optional
    run_body.push(bind(
        "opt",
        opt_i32,
        e(ExpressionKind::Some {
            value_type: opt_i32,
            value: Box::new(i32_lit(2)),
        }),
    ));
    run_body.push(Statement::Match {
        scrutinee: name("opt"),
        arms: vec![
            MatchArm {
                pattern: Pattern::Some(Box::new(Pattern::Binding("n".into()))),
                guard: None,
                body: vec![assign("acc", add(name("acc"), name("n")))],
            },
            MatchArm {
                pattern: Pattern::None,
                guard: None,
                body: vec![],
            },
        ],
    });
    // Tuple
    run_body.push(bind(
        "pair",
        pair_ty,
        e(ExpressionKind::TypedTuple {
            value_type: pair_ty,
            elements: vec![i32_lit(3), i32_lit(4)],
        }),
    ));
    run_body.push(Statement::Match {
        scrutinee: name("pair"),
        arms: vec![MatchArm {
            pattern: Pattern::Tuple(vec![
                Pattern::Binding("x".into()),
                Pattern::Binding("y".into()),
            ]),
            guard: None,
            body: vec![assign("acc", add(name("acc"), add(name("x"), name("y"))))],
        }],
    });
    // Mapping
    run_body.push(bind(
        "map",
        map_ty,
        e(ExpressionKind::TypedMap {
            value_type: map_ty,
            entries: vec![(i32_lit(1), i32_lit(5))],
        }),
    ));
    run_body.push(bind(
        "look",
        opt_i32,
        e(ExpressionKind::MapGet {
            map: Box::new(name("map")),
            key: Box::new(i32_lit(1)),
            result_type: opt_i32,
        }),
    ));
    run_body.push(Statement::Match {
        scrutinee: name("look"),
        arms: vec![
            MatchArm {
                pattern: Pattern::Some(Box::new(Pattern::Binding("d".into()))),
                guard: None,
                body: vec![assign("acc", add(name("acc"), name("d")))],
            },
            MatchArm {
                pattern: Pattern::None,
                guard: None,
                body: vec![],
            },
        ],
    });
    // Set
    run_body.push(bind(
        "set",
        set_ty,
        e(ExpressionKind::SetLiteral {
            value_type: set_ty,
            elements: vec![i32_lit(2), i32_lit(3), i32_lit(4)],
        }),
    ));
    run_body.push(Statement::ForEach {
        name: "item".into(),
        iterable: name("set"),
        body: vec![assign("acc", add(name("acc"), name("item")))],
        label: None,
    });
    // Closure / CallValue
    run_body.push(bind(
        "clos",
        fn_closure,
        e(ExpressionKind::Closure {
            function: "add_one".into(),
            value_type: fn_closure,
            captures: vec![],
        }),
    ));
    run_body.push(assign(
        "acc",
        add(
            name("acc"),
            e(ExpressionKind::CallValue {
                callee: Box::new(name("clos")),
                arguments: vec![i32_lit(5)],
            }),
        ),
    ));
    // TypeParam / GenericInstance are exercised by id_generic and boxed_pass.
    // Defer LIFO on early return
    run_body.push(bind("de", I32, call("defer_early", vec![])));
    run_body.push(assign("acc", add(name("acc"), name("log"))));
    run_body.push(assign("log", i32_lit(0)));
    // Defer on raise
    run_body.push(Statement::Evaluate {
        value: call("defer_raise", vec![]),
    });
    run_body.push(assign("acc", add(name("acc"), name("log"))));
    run_body.push(assign("log", i32_lit(0)));
    // Atomic operations with memory orderings
    run_body.push(bind("slot", I32, i32_lit(0)));
    let slot_place = || Place {
        root: "slot".into(),
        path: vec![],
    };
    run_body.push(Statement::Evaluate {
        value: e(ExpressionKind::Atomic {
            op: AtomicOp::Store,
            address: Box::new(e(ExpressionKind::Address(slot_place()))),
            value: Some(Box::new(i32_lit(10))),
            expected: None,
            ordering: MemoryOrdering::SeqCst,
            failure_ordering: None,
            value_type: I32,
        }),
    });
    run_body.push(bind(
        "old",
        I32,
        e(ExpressionKind::Atomic {
            op: AtomicOp::FetchAdd,
            address: Box::new(e(ExpressionKind::Address(slot_place()))),
            value: Some(Box::new(i32_lit(5))),
            expected: None,
            ordering: MemoryOrdering::SeqCst,
            failure_ordering: None,
            value_type: I32,
        }),
    ));
    run_body.push(bind(
        "prev",
        I32,
        e(ExpressionKind::Atomic {
            op: AtomicOp::CompareExchange,
            address: Box::new(e(ExpressionKind::Address(slot_place()))),
            value: Some(Box::new(i32_lit(20))),
            expected: Some(Box::new(i32_lit(15))),
            ordering: MemoryOrdering::SeqCst,
            failure_ordering: Some(MemoryOrdering::Acquire),
            value_type: I32,
        }),
    ));
    run_body.push(bind(
        "atomic_final",
        I32,
        e(ExpressionKind::Atomic {
            op: AtomicOp::Load,
            address: Box::new(e(ExpressionKind::Address(slot_place()))),
            value: None,
            expected: None,
            ordering: MemoryOrdering::SeqCst,
            failure_ordering: None,
            value_type: I32,
        }),
    ));
    run_body.push(Statement::Fence {
        ordering: MemoryOrdering::SeqCst,
    });
    run_body.push(assign("acc", add(name("acc"), name("atomic_final"))));
    // Volatile store/load with byte order
    run_body.push(bind("vslot", I32, i32_lit(0)));
    let vslot_place = || Place {
        root: "vslot".into(),
        path: vec![],
    };
    run_body.push(Statement::VolatileStore {
        address: e(ExpressionKind::Address(vslot_place())),
        value: i32_lit(7),
        order: Some(uast_core::ByteOrder::Big),
    });
    run_body.push(bind(
        "vread",
        I32,
        e(ExpressionKind::VolatileLoad {
            value_type: I32,
            address: Box::new(e(ExpressionKind::Address(vslot_place()))),
            order: Some(uast_core::ByteOrder::Big),
        }),
    ));
    run_body.push(assign("acc", add(name("acc"), name("vread"))));
    // Cell
    run_body.push(bind(
        "cell",
        cell_ty,
        e(ExpressionKind::CellNew {
            value: Box::new(i32_lit(5)),
            value_type: cell_ty,
        }),
    ));
    run_body.push(Statement::Evaluate {
        value: e(ExpressionKind::CellSet {
            cell: Box::new(name("cell")),
            value: Box::new(i32_lit(8)),
        }),
    });
    run_body.push(bind(
        "cget",
        I32,
        e(ExpressionKind::CellGet {
            cell: Box::new(name("cell")),
        }),
    ));
    run_body.push(assign("acc", add(name("acc"), name("cget"))));
    // Share / CloneRef / Downgrade / Upgrade
    run_body.push(bind(
        "s1",
        shared_cell_ref,
        e(ExpressionKind::Share {
            value: Box::new(e(ExpressionKind::CellNew {
                value: Box::new(i32_lit(10)),
                value_type: cell_ty,
            })),
            value_type: shared_cell_ref,
        }),
    ));
    run_body.push(bind(
        "s2",
        shared_cell_ref,
        e(ExpressionKind::CloneRef {
            reference: Box::new(name("s1")),
        }),
    ));
    run_body.push(bind(
        "weak",
        weak_cell_ref,
        e(ExpressionKind::Downgrade {
            reference: Box::new(name("s2")),
            value_type: weak_cell_ref,
        }),
    ));
    run_body.push(bind(
        "up",
        opt_shared,
        e(ExpressionKind::Upgrade {
            reference: Box::new(name("weak")),
            value_type: opt_shared,
        }),
    ));
    run_body.push(Statement::Match {
        scrutinee: name("up"),
        arms: vec![
            MatchArm {
                pattern: Pattern::Some(Box::new(Pattern::Binding("r".into()))),
                guard: None,
                body: vec![assign(
                    "acc",
                    add(
                        name("acc"),
                        e(ExpressionKind::CellGet {
                            cell: Box::new(name("r")),
                        }),
                    ),
                )],
            },
            MatchArm {
                pattern: Pattern::None,
                guard: None,
                body: vec![],
            },
        ],
    });
    // IsInstance / Downcast through an interface
    run_body.push(bind(
        "widget",
        widget_ty,
        e(ExpressionKind::Zero(widget_ty)),
    ));
    run_body.push(bind(
        "iface",
        iface_ref,
        e(ExpressionKind::Borrow {
            place: Place {
                root: "widget".into(),
                path: vec![],
            },
            value_type: iface_ref,
        }),
    ));
    run_body.push(bind(
        "is_widget",
        ValueType::Boolean,
        e(ExpressionKind::IsInstance {
            value: Box::new(name("iface")),
            target: widget_ty,
        }),
    ));
    run_body.push(bind(
        "down",
        opt_widget_ref,
        e(ExpressionKind::Downcast {
            value: Box::new(name("iface")),
            target: widget_ty,
            result_type: opt_widget_ref,
        }),
    ));
    run_body.push(Statement::If {
        condition: name("is_widget"),
        then_body: vec![assign("acc", add(name("acc"), i32_lit(1)))],
        else_body: vec![],
    });
    run_body.push(Statement::Match {
        scrutinee: name("down"),
        arms: vec![
            MatchArm {
                pattern: Pattern::Some(Box::new(Pattern::Wildcard)),
                guard: None,
                body: vec![assign("acc", add(name("acc"), i32_lit(1)))],
            },
            MatchArm {
                pattern: Pattern::None,
                guard: None,
                body: vec![],
            },
        ],
    });
    // Channel / Send / Select / Receive
    run_body.push(bind(
        "ch",
        channel_ty,
        e(ExpressionKind::ChannelNew {
            value_type: channel_ty,
        }),
    ));
    run_body.push(Statement::Evaluate {
        value: e(ExpressionKind::Send {
            channel: Box::new(name("ch")),
            value: Box::new(i32_lit(11)),
        }),
    });
    run_body.push(bind("got", I32, i32_lit(0)));
    run_body.push(Statement::Select {
        arms: vec![SelectArm {
            channel: name("ch"),
            binding: Some("msg".into()),
            send_value: None,
            body: vec![assign("got", name("msg"))],
        }],
        default_body: None,
    });
    run_body.push(bind(
        "ch2",
        channel_ty,
        e(ExpressionKind::ChannelNew {
            value_type: channel_ty,
        }),
    ));
    run_body.push(Statement::Evaluate {
        value: e(ExpressionKind::Send {
            channel: Box::new(name("ch2")),
            value: Box::new(i32_lit(12)),
        }),
    });
    run_body.push(bind(
        "recv",
        I32,
        e(ExpressionKind::Receive {
            channel: Box::new(name("ch2")),
            result_type: I32,
        }),
    ));
    run_body.push(assign(
        "acc",
        add(name("acc"), add(name("got"), name("recv"))),
    ));
    // Spawn / Join
    run_body.push(bind(
        "sp",
        handle_ty,
        e(ExpressionKind::Spawn {
            callee: Box::new(e(ExpressionKind::Closure {
                function: "worker".into(),
                value_type: plain_fn,
                captures: vec![],
            })),
            arguments: vec![i32_lit(20)],
            result_type: handle_ty,
        }),
    ));
    run_body.push(bind(
        "joined",
        I32,
        e(ExpressionKind::Join {
            handle: Box::new(name("sp")),
        }),
    ));
    run_body.push(assign("acc", add(name("acc"), name("joined"))));
    run_body.push(ret(name("acc")));
    let functions = vec![
        Function {
            name: "add_one".into(),
            parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
            return_type: I32,
            body: vec![ret(add(name("x"), i32_lit(1)))],
            span: Span::EMPTY,
        },
        Function {
            name: "worker".into(),
            parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
            return_type: I32,
            body: vec![ret(name("x"))],
            span: Span::EMPTY,
        },
        Function {
            name: "boxed_pass".into(),
            parameters: vec![Parameter::new("x", boxed_i32, Span::EMPTY)],
            return_type: boxed_i32,
            body: vec![ret(name("x"))],
            span: Span::EMPTY,
        },
        Function {
            name: "id_generic".into(),
            parameters: vec![Parameter::new("x", ValueType::TypeParam(0), Span::EMPTY)],
            return_type: ValueType::TypeParam(0),
            body: vec![ret(name("x"))],
            span: Span::EMPTY,
        },
        Function {
            name: "await_value".into(),
            parameters: vec![Parameter::new("future", future_ty, Span::EMPTY)],
            return_type: I32,
            body: vec![ret(e(ExpressionKind::Await {
                future: Box::new(name("future")),
            }))],
            span: Span::EMPTY,
        },
        Function {
            name: "yield_one".into(),
            parameters: vec![],
            return_type: gen_ty,
            body: vec![Statement::Evaluate {
                value: e(ExpressionKind::Yield {
                    value: Box::new(i32_lit(1)),
                }),
            }],
            span: Span::EMPTY,
        },
        Function {
            name: "widget_value".into(),
            parameters: vec![Parameter::new("w", widget_ref, Span::EMPTY)],
            return_type: I32,
            body: vec![ret(i32_lit(7))],
            span: Span::EMPTY,
        },
        Function {
            name: "defer_early".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                Statement::Defer {
                    body: vec![assign(
                        "log",
                        add(
                            e(ExpressionKind::Binary {
                                op: BinaryOp::Multiply,
                                left: Box::new(name("log")),
                                right: Box::new(i32_lit(10)),
                            }),
                            i32_lit(1),
                        ),
                    )],
                },
                Statement::Defer {
                    body: vec![assign(
                        "log",
                        add(
                            e(ExpressionKind::Binary {
                                op: BinaryOp::Multiply,
                                left: Box::new(name("log")),
                                right: Box::new(i32_lit(10)),
                            }),
                            i32_lit(2),
                        ),
                    )],
                },
                ret(i32_lit(0)),
            ],
            span: Span::EMPTY,
        },
        Function {
            name: "defer_raise".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                Statement::Defer {
                    body: vec![assign("log", i32_lit(3))],
                },
                Statement::TypedTry {
                    body: vec![Statement::TypedRaise { value: i32_lit(0) }],
                    handlers: vec![TypedHandler {
                        exception_type: Some(I32),
                        name: None,
                        body: vec![],
                    }],
                    finally_body: vec![],
                },
                ret(i32_lit(0)),
            ],
            span: Span::EMPTY,
        },
        Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: run_body,
            span: Span::EMPTY,
        },
    ];
    let program = Program {
        types,
        type_meta,
        function_meta,
        globals: vec![Global {
            name: "log".into(),
            value_type: I32,
            value: i32_lit(0),
            span: Span::EMPTY,
            constant: false,
        }],
        implementations: vec![Implementation {
            interface: TypeId(17),
            of: TypeId(14),
            functions: vec!["widget_value".into()],
        }],
        functions,
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_roundtrip",
        &exported,
        "let value = unsafe { run().unwrap_or(1) };\nassert_eq!(value, 148);",
    );
    let text = normalized(&lib);
    assert!(text.contains("AtomicI32"), "{text}");
    assert!(text.contains("std :: thread :: spawn"), "{text}");
    assert!(text.contains("std :: sync :: mpsc :: channel"), "{text}");
    assert!(text.contains("dyn Thing"), "{text}");
    assert!(text.contains("impl Thing for Widget"), "{text}");
    assert!(text.contains("impl Iterator for yield_oneIter"), "{text}");
    assert!(text.contains("async fn await_value"), "{text}");
    assert!(text.contains("fn id_generic < T0 >"), "{text}");
    assert!(text.contains("struct Boxed < T0 >"), "{text}");
    assert!(
        text.contains("fn boxed_pass ( mut x : Boxed < i32 > )"),
        "{text}"
    );
}

#[test]
fn module_thread_local_global_is_qualified_and_public() {
    let mut global_meta = BTreeMap::new();
    global_meta.insert(
        "tl".to_string(),
        GlobalMeta {
            module: Some(ModuleId(0)),
            visibility: Visibility::Public,
            storage: StorageClass::ThreadLocal,
            ..GlobalMeta::default()
        },
    );
    let program = Program {
        modules: vec![Module {
            name: "m".into(),
            parent: None,
            visibility: Visibility::Public,
            imports: vec![],
        }],
        globals: vec![Global {
            name: "tl".into(),
            value_type: I32,
            value: i32_lit(9),
            span: Span::EMPTY,
            constant: false,
        }],
        global_meta,
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                Statement::Set {
                    place: Place {
                        root: "tl".into(),
                        path: vec![],
                    },
                    value: i32_lit(2),
                    span: Span::EMPTY,
                },
                ret(add(name("tl"), i32_lit(40))),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_module_tls",
        &exported,
        "assert_eq!(run(), 42);",
    );
    let text = normalized(&lib);
    assert!(text.contains("pub mod m"), "{text}");
    assert!(text.contains("pub static tl"), "{text}");
    assert!(text.contains("crate :: m :: tl . with"), "{text}");
    assert!(!text.contains("return tl . with"), "{text}");
}

#[test]
fn declared_throws_handler_named_err_uses_spelled_identifier() {
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "catch_err".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                throws: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        function_meta,
        functions: vec![
            Function {
                name: "catch_err".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    Statement::TypedTry {
                        body: vec![Statement::TypedRaise { value: i32_lit(7) }],
                        handlers: vec![TypedHandler {
                            exception_type: Some(I32),
                            name: Some("Err".into()),
                            body: vec![ret(name("Err"))],
                        }],
                        finally_body: vec![],
                    },
                    ret(i32_lit(0)),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("value", I32, call("catch_err", vec![])),
                    ret(name("value")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_handler_err",
        &exported,
        "assert_eq!(run().unwrap_or(1), 7);",
    );
    let text = normalized(&lib);
    assert!(text.contains("let mut Err_ : i32"), "{text}");
    assert!(text.contains("Some ( Err_ )"), "{text}");
    assert!(!text.contains("let mut Err :"), "{text}");
}

#[test]
fn generator_match_binding_is_not_rewritten_to_a_field() {
    let generator_ty = ValueType::Aggregate(TypeId(0));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen_first".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![TypeDefinition::Generator {
            yielded: I32,
            returned: ValueType::Unit,
        }],
        function_meta,
        functions: vec![
            Function {
                name: "gen_first".into(),
                parameters: vec![Parameter::new("start", I32, Span::EMPTY)],
                return_type: generator_ty,
                body: vec![
                    bind("out", I32, i32_lit(0)),
                    Statement::Match {
                        scrutinee: name("start"),
                        arms: vec![MatchArm {
                            pattern: Pattern::Binding("v".into()),
                            guard: None,
                            body: vec![assign("out", name("v"))],
                        }],
                    },
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(name("out")),
                        }),
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("got", I32, i32_lit(0)),
                    Statement::ForEach {
                        name: "x".into(),
                        iterable: call("gen_first", vec![i32_lit(5)]),
                        body: vec![assign("got", name("x")), Statement::Break { label: None }],
                        label: None,
                    },
                    ret(name("got")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_generator_match",
        &exported,
        "assert_eq!(run(), 5);",
    );
    let text = normalized(&lib);
    assert!(text.contains("self . out = v"), "{text}");
    assert!(!text.contains("self . v"), "{text}");
}

#[test]
fn volatile_big_endian_record_bails_for_store_and_load() {
    let record_ty = ValueType::Aggregate(TypeId(0));
    let record = || TypeDefinition::Record {
        name: "Thing".into(),
        fields: vec![Field {
            name: "value".into(),
            value_type: I32,
        }],
        overlapping: false,
        span: Span::EMPTY,
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let store = Program {
        types: vec![record()],
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind(
                    "t",
                    record_ty,
                    e(ExpressionKind::Record {
                        value_type: record_ty,
                        fields: vec![("value".into(), i32_lit(7))],
                    }),
                ),
                Statement::VolatileStore {
                    address: e(ExpressionKind::Address(Place {
                        root: "t".into(),
                        path: vec![],
                    })),
                    value: name("t"),
                    order: Some(ByteOrder::Big),
                },
                ret(i32_lit(0)),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    store.check().expect("volatile store program checks");
    let err = uast_rustgen::compile_program(&store, &exported, None, "spec_0007_volatile_store")
        .expect_err("big-endian volatile record store must bail");
    assert!(
        format!("{err}").to_lowercase().contains("big-endian"),
        "{err}"
    );

    let load = Program {
        types: vec![record()],
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind(
                    "t",
                    record_ty,
                    e(ExpressionKind::Record {
                        value_type: record_ty,
                        fields: vec![],
                    }),
                ),
                bind(
                    "u",
                    record_ty,
                    e(ExpressionKind::VolatileLoad {
                        value_type: record_ty,
                        address: Box::new(e(ExpressionKind::Address(Place {
                            root: "t".into(),
                            path: vec![],
                        }))),
                        order: Some(ByteOrder::Big),
                    }),
                ),
                Statement::Evaluate {
                    value: e(ExpressionKind::Field {
                        value: Box::new(name("u")),
                        field: "value".into(),
                    }),
                },
                ret(i32_lit(0)),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    load.check().expect("volatile load program checks");
    let err = uast_rustgen::compile_program(&load, &exported, None, "spec_0007_volatile_load")
        .expect_err("big-endian volatile record load must bail");
    assert!(
        format!("{err}").to_lowercase().contains("big-endian"),
        "{err}"
    );
}

#[test]
fn type_meta_module_and_visibility_are_honored() {
    let record_ty = ValueType::Aggregate(TypeId(0));
    let mut type_meta = BTreeMap::new();
    type_meta.insert(
        TypeId(0),
        TypeMeta {
            module: Some(ModuleId(0)),
            visibility: Visibility::Package,
            ..TypeMeta::default()
        },
    );
    type_meta.insert(
        TypeId(1),
        TypeMeta {
            module: Some(ModuleId(0)),
            visibility: Visibility::Public,
            ..TypeMeta::default()
        },
    );
    let program = Program {
        modules: vec![Module {
            name: "m".into(),
            parent: None,
            visibility: Visibility::Public,
            imports: vec![],
        }],
        types: vec![
            TypeDefinition::Record {
                name: "Thing".into(),
                fields: vec![Field {
                    name: "value".into(),
                    value_type: I32,
                }],
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Interface {
                name: "Marker".into(),
                methods: vec![],
                span: Span::EMPTY,
            },
        ],
        type_meta,
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind(
                    "t",
                    record_ty,
                    e(ExpressionKind::Record {
                        value_type: record_ty,
                        fields: vec![("value".into(), i32_lit(7))],
                    }),
                ),
                ret(e(ExpressionKind::Field {
                    value: Box::new(name("t")),
                    field: "value".into(),
                })),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_type_module",
        &exported,
        "assert_eq!(run(), 7);",
    );
    let text = normalized(&lib);
    let module = text.find("pub mod m").expect("module m emitted");
    let record = text
        .find("pub ( crate ) struct Thing")
        .expect("record visibility emitted");
    let interface = text
        .find("pub trait Marker")
        .expect("interface visibility emitted");
    assert!(record > module, "{text}");
    assert!(interface > module, "{text}");
    assert!(!text.contains("pub struct Thing"), "{text}");
    assert!(text.contains("crate :: m :: Thing"), "{text}");
}

#[test]
fn runtime_globals_startup_runs_in_priority_order_and_initializes_unread() {
    let mut global_meta = BTreeMap::new();
    for (name, priority) in [("A", 2), ("B", 1), ("C", 3)] {
        let module = (name == "C").then_some(ModuleId(0));
        global_meta.insert(
            name.to_string(),
            GlobalMeta {
                module,
                init_order: GlobalInit::Runtime { priority },
                ..GlobalMeta::default()
            },
        );
    }
    let program = Program {
        modules: vec![Module {
            name: "m".into(),
            parent: None,
            visibility: Visibility::Public,
            imports: vec![],
        }],
        globals: vec![
            Global {
                name: "log".into(),
                value_type: I32,
                value: i32_lit(0),
                span: Span::EMPTY,
                constant: false,
            },
            Global {
                name: "seen".into(),
                value_type: I32,
                value: i32_lit(0),
                span: Span::EMPTY,
                constant: false,
            },
            Global {
                name: "A".into(),
                value_type: I32,
                value: call("record", vec![i32_lit(2)]),
                span: Span::EMPTY,
                constant: false,
            },
            Global {
                name: "B".into(),
                value_type: I32,
                value: call("record", vec![i32_lit(1)]),
                span: Span::EMPTY,
                constant: false,
            },
            Global {
                name: "C".into(),
                value_type: I32,
                value: call("mark", vec![]),
                span: Span::EMPTY,
                constant: false,
            },
        ],
        global_meta,
        functions: vec![
            Function {
                name: "record".into(),
                parameters: vec![Parameter::new("digit", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![
                    assign("log", add(mul(name("log"), i32_lit(10)), name("digit"))),
                    ret(name("log")),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "mark".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![assign("seen", i32_lit(1)), ret(i32_lit(0))],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("a", I32, name("A")),
                    bind("b", I32, name("B")),
                    bind("v", I32, call("record", vec![i32_lit(3)])),
                    Statement::If {
                        condition: equal(name("seen"), i32_lit(0)),
                        then_body: vec![ret(i32_lit(0))],
                        else_body: vec![],
                    },
                    ret(name("v")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_runtime_order",
        &exported,
        "assert_eq!(run(), 123);",
    );
    let text = normalized(&lib);
    assert!(text.contains("LazyLock :: force"), "{text}");
    assert!(
        text.find("& B").unwrap() < text.find("& A").unwrap(),
        "{text}"
    );
    assert!(
        text.contains("crate :: m :: __uast_force_global_2 ( )"),
        "{text}"
    );
    assert!(text.contains("LazyLock :: force ( & C )"), "{text}");
}

#[test]
fn repeated_managed_arc_mutex_read_does_not_double_lock() {
    let managed_ref = ValueType::Reference(TypeId(0));
    let channel_ty = ValueType::Aggregate(TypeId(1));
    let program = Program {
        types: vec![
            TypeDefinition::Access {
                target: I32,
                hold: Hold::Managed,
                nullable: false,
            },
            TypeDefinition::Channel {
                element: managed_ref,
                capacity: None,
            },
        ],
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind(
                    "unused",
                    channel_ty,
                    e(ExpressionKind::ChannelNew {
                        value_type: channel_ty,
                    }),
                ),
                bind(
                    "m",
                    managed_ref,
                    e(ExpressionKind::Share {
                        value: Box::new(i32_lit(20)),
                        value_type: managed_ref,
                    }),
                ),
                ret(add(
                    e(ExpressionKind::Target {
                        reference: Box::new(name("m")),
                    }),
                    e(ExpressionKind::Target {
                        reference: Box::new(name("m")),
                    }),
                )),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_managed_double_read",
        &exported,
        "assert_eq!(run(), 40);",
    );
    let text = normalized(&lib);
    assert!(
        text.contains("Arc < std :: sync :: Mutex < i32 > >"),
        "{text}"
    );
    assert!(text.contains(". lock ( ) . unwrap ( )"), "{text}");
}

#[test]
fn repeated_mutable_runtime_global_read_does_not_double_lock() {
    let mut global_meta = BTreeMap::new();
    global_meta.insert(
        "G".to_string(),
        GlobalMeta {
            init_order: GlobalInit::Runtime { priority: 0 },
            ..GlobalMeta::default()
        },
    );
    let program = Program {
        globals: vec![Global {
            name: "G".into(),
            value_type: I32,
            value: i32_lit(21),
            span: Span::EMPTY,
            constant: false,
        }],
        global_meta,
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                Statement::Set {
                    place: Place {
                        root: "G".into(),
                        path: vec![],
                    },
                    value: i32_lit(21),
                    span: Span::EMPTY,
                },
                ret(add(name("G"), name("G"))),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_runtime_global_double_read",
        &exported,
        "assert_eq!(run(), 42);",
    );
    let text = normalized(&lib);
    assert!(text.contains("Mutex < i32 >"), "{text}");
    assert!(text.contains(". lock ( ) . unwrap ( )"), "{text}");
}

#[test]
fn generator_shadowed_same_type_local_uses_distinct_field() {
    let generator_ty = ValueType::Aggregate(TypeId(0));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![TypeDefinition::Generator {
            yielded: I32,
            returned: ValueType::Unit,
        }],
        function_meta,
        functions: vec![
            Function {
                name: "gen".into(),
                parameters: vec![],
                return_type: generator_ty,
                body: vec![
                    bind("x", I32, i32_lit(1)),
                    Statement::If {
                        condition: boolean(true),
                        then_body: vec![bind("x", I32, i32_lit(2))],
                        else_body: vec![],
                    },
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(name("x")),
                        }),
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("got", I32, i32_lit(0)),
                    Statement::ForEach {
                        name: "v".into(),
                        iterable: call("gen", vec![]),
                        body: vec![assign("got", name("v")), Statement::Break { label: None }],
                        label: None,
                    },
                    ret(name("got")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_generator_shadow",
        &exported,
        "assert_eq!(run(), 1);",
    );
    let text = normalized(&lib);
    assert!(text.contains("self . x__1 = 2i32"), "{text}");
}

#[test]
fn generator_callable_local_compiles_without_zeroed_fn_pointer() {
    let generator_ty = ValueType::Aggregate(TypeId(0));
    let callable_ty = ValueType::Aggregate(TypeId(1));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen_callable".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![
            TypeDefinition::Generator {
                yielded: I32,
                returned: ValueType::Unit,
            },
            TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::None,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
        ],
        function_meta,
        functions: vec![
            Function {
                name: "inc".into(),
                parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![ret(add(name("x"), i32_lit(1)))],
                span: Span::EMPTY,
            },
            Function {
                name: "gen_callable".into(),
                parameters: vec![],
                return_type: generator_ty,
                body: vec![
                    bind(
                        "f",
                        callable_ty,
                        e(ExpressionKind::Closure {
                            function: "inc".into(),
                            value_type: callable_ty,
                            captures: vec![],
                        }),
                    ),
                    bind(
                        "v",
                        I32,
                        e(ExpressionKind::CallValue {
                            callee: Box::new(name("f")),
                            arguments: vec![i32_lit(41)],
                        }),
                    ),
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(name("v")),
                        }),
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("got", I32, i32_lit(0)),
                    Statement::ForEach {
                        name: "x".into(),
                        iterable: call("gen_callable", vec![]),
                        body: vec![assign("got", name("x")), Statement::Break { label: None }],
                        label: None,
                    },
                    ret(name("got")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_generator_callable",
        &exported,
        "assert_eq!(run(), 42);",
    );
    let text = normalized(&lib);
    assert!(!text.contains("zeroed"), "{text}");
    assert!(text.contains("Option < fn ( i32 ) -> i32 >"), "{text}");
}

#[test]
fn generator_defer_runs_when_generator_completes_not_at_yield() {
    let generator_ty = ValueType::Aggregate(TypeId(0));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen_defer".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![TypeDefinition::Generator {
            yielded: I32,
            returned: ValueType::Unit,
        }],
        globals: vec![Global {
            name: "log".into(),
            value_type: I32,
            value: i32_lit(0),
            span: Span::EMPTY,
            constant: false,
        }],
        function_meta,
        functions: vec![
            Function {
                name: "gen_defer".into(),
                parameters: vec![],
                return_type: generator_ty,
                body: vec![
                    Statement::Defer {
                        body: vec![assign("log", i32_lit(10))],
                    },
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(i32_lit(1)),
                        }),
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("seen", I32, i32_lit(-1)),
                    Statement::ForEach {
                        name: "v".into(),
                        iterable: call("gen_defer", vec![]),
                        body: vec![assign("seen", name("log"))],
                        label: None,
                    },
                    ret(add(mul(name("seen"), i32_lit(10)), name("log"))),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_generator_defer",
        &exported,
        "assert_eq!(run(), 10);",
    );
    let text = normalized(&lib);
    assert!(text.contains("Option < fn ( ) >"), "{text}");
    assert!(text.contains("impl Drop for gen_deferIter"), "{text}");
}

#[test]
fn select_send_on_full_bounded_channel_uses_try_send() {
    let channel_ty = ValueType::Aggregate(TypeId(0));
    let program = Program {
        types: vec![TypeDefinition::Channel {
            element: I32,
            capacity: Some(1),
        }],
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind(
                    "ch",
                    channel_ty,
                    e(ExpressionKind::ChannelNew {
                        value_type: channel_ty,
                    }),
                ),
                bind(
                    "other",
                    channel_ty,
                    e(ExpressionKind::ChannelNew {
                        value_type: channel_ty,
                    }),
                ),
                Statement::Evaluate {
                    value: e(ExpressionKind::Send {
                        channel: Box::new(name("ch")),
                        value: Box::new(i32_lit(10)),
                    }),
                },
                Statement::Evaluate {
                    value: e(ExpressionKind::Send {
                        channel: Box::new(name("other")),
                        value: Box::new(i32_lit(7)),
                    }),
                },
                bind("result", I32, i32_lit(0)),
                Statement::Select {
                    arms: vec![
                        SelectArm {
                            channel: name("ch"),
                            binding: None,
                            send_value: Some(i32_lit(99)),
                            body: vec![assign("result", i32_lit(1))],
                        },
                        SelectArm {
                            channel: name("other"),
                            binding: Some("msg".into()),
                            send_value: None,
                            body: vec![assign("result", name("msg"))],
                        },
                    ],
                    default_body: None,
                },
                ret(name("result")),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_select_try_send",
        &exported,
        "assert_eq!(run(), 7);",
    );
    let text = normalized(&lib);
    assert!(text.contains("sync_channel"), "{text}");
    assert!(text.contains("try_send"), "{text}");
    assert!(text.contains("try_recv"), "{text}");
}

#[test]
fn module_scoped_record_member_is_visible_to_crate_root_callers() {
    let mut type_meta = BTreeMap::new();
    type_meta.insert(
        TypeId(0),
        TypeMeta {
            module: Some(ModuleId(0)),
            visibility: Visibility::Package,
            ..TypeMeta::default()
        },
    );
    let program = Program {
        modules: vec![Module {
            name: "m".into(),
            parent: None,
            visibility: Visibility::Public,
            imports: vec![],
        }],
        types: vec![TypeDefinition::Record {
            name: "Thing".into(),
            fields: vec![Field {
                name: "value".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        }],
        type_meta,
        members: vec![Member {
            of: TypeId(0),
            function: "thing_get".into(),
            name: "get".into(),
            role: MemberRole::Associated,
        }],
        functions: vec![
            Function {
                name: "thing_get".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![ret(i32_lit(7))],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![ret(call("thing_get", vec![]))],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_module_member_visibility",
        &exported,
        "assert_eq!(run(), 7);",
    );
    let text = normalized(&lib);
    assert!(text.contains("pub mod m"), "{text}");
    assert!(text.contains("pub fn get"), "{text}");
    assert!(text.contains("crate :: m :: Thing :: get"), "{text}");
}

#[test]
fn module_private_trait_implemented_by_root_record_is_visible_to_impl_path() {
    let iface = ValueType::Aggregate(TypeId(0));
    let record_ty = ValueType::Aggregate(TypeId(1));
    let iface_ref = ValueType::Reference(TypeId(2));
    let record_ref = ValueType::Reference(TypeId(3));
    let mut type_meta = BTreeMap::new();
    type_meta.insert(
        TypeId(0),
        TypeMeta {
            module: Some(ModuleId(0)),
            visibility: Visibility::Private,
            ..TypeMeta::default()
        },
    );
    let program = Program {
        modules: vec![Module {
            name: "m".into(),
            parent: None,
            visibility: Visibility::Public,
            imports: vec![],
        }],
        types: vec![
            TypeDefinition::Interface {
                name: "Hidden".into(),
                methods: vec![InterfaceMethod {
                    name: "get".into(),
                    function: "hidden_get".into(),
                    parameters: vec![Parameter::new("r", iface_ref, Span::EMPTY)],
                    return_type: I32,
                }],
                span: Span::EMPTY,
            },
            TypeDefinition::Record {
                name: "Rooted".into(),
                fields: vec![Field {
                    name: "value".into(),
                    value_type: I32,
                }],
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: iface,
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
            TypeDefinition::Access {
                target: record_ty,
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
        ],
        type_meta,
        implementations: vec![Implementation {
            interface: TypeId(0),
            of: TypeId(1),
            functions: vec!["rooted_get".into()],
        }],
        functions: vec![
            Function {
                name: "rooted_get".into(),
                parameters: vec![Parameter::new("r", record_ref, Span::EMPTY)],
                return_type: I32,
                body: vec![ret(reached_field("r", "value"))],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![ret(i32_lit(7))],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_module_trait_impl_visibility",
        &exported,
        "assert_eq!(run(), 7);",
    );
    let text = normalized(&lib);
    assert!(text.contains("pub mod m"), "{text}");
    assert!(text.contains("pub ( crate ) trait Hidden"), "{text}");
    assert!(
        text.contains("impl crate :: m :: Hidden for Rooted"),
        "{text}"
    );
}

#[test]
fn module_private_exception_payload_is_visible_to_root_exception_enum() {
    let secret = ValueType::Aggregate(TypeId(0));
    let mut type_meta = BTreeMap::new();
    type_meta.insert(
        TypeId(0),
        TypeMeta {
            module: Some(ModuleId(0)),
            visibility: Visibility::Private,
            ..TypeMeta::default()
        },
    );
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "catch_secret".to_string(),
        FunctionMeta {
            module: Some(ModuleId(0)),
            visibility: Visibility::Package,
            ..FunctionMeta::default()
        },
    );
    function_meta.insert(
        "run".to_string(),
        FunctionMeta {
            module: None,
            visibility: Visibility::Public,
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        modules: vec![Module {
            name: "m".into(),
            parent: None,
            visibility: Visibility::Public,
            imports: vec![],
        }],
        types: vec![TypeDefinition::Record {
            name: "Secret".into(),
            fields: vec![Field {
                name: "value".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        }],
        type_meta,
        function_meta,
        functions: vec![
            Function {
                name: "catch_secret".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    Statement::TypedTry {
                        body: vec![Statement::TypedRaise {
                            value: e(ExpressionKind::Record {
                                value_type: secret,
                                fields: vec![("value".into(), i32_lit(7))],
                            }),
                        }],
                        handlers: vec![TypedHandler {
                            exception_type: Some(secret),
                            name: Some("e".into()),
                            body: vec![ret(field_of(name("e"), "value"))],
                        }],
                        finally_body: vec![],
                    },
                    ret(i32_lit(0)),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("value", I32, call("catch_secret", vec![])),
                    ret(name("value")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_exception_payload_visibility",
        &exported,
        "assert_eq!(run().unwrap_or(1), 7);",
    );
    let text = normalized(&lib);
    assert!(text.contains("pub mod m"), "{text}");
    assert!(text.contains("pub ( crate ) struct Secret"), "{text}");
    assert!(text.contains("crate :: m :: Secret"), "{text}");
}

#[test]
fn managed_index_reads_live_element_after_evaluating_index() {
    let array_ty = ValueType::Aggregate(TypeId(1));
    let managed_ref = ValueType::Reference(TypeId(0));
    let program = Program {
        types: vec![
            TypeDefinition::Access {
                target: array_ty,
                hold: Hold::Managed,
                nullable: false,
            },
            TypeDefinition::Array {
                element: I32,
                length: 2,
            },
        ],
        functions: vec![
            Function {
                name: "side".into(),
                parameters: vec![Parameter::new("m", managed_ref, Span::EMPTY)],
                return_type: I32,
                body: vec![
                    Statement::Set {
                        place: Place {
                            root: "m".into(),
                            path: vec![Projection::Target, Projection::Index(i32_lit(0))],
                        },
                        value: i32_lit(99),
                        span: Span::EMPTY,
                    },
                    ret(i32_lit(0)),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind(
                        "arr",
                        array_ty,
                        e(ExpressionKind::Array {
                            value_type: array_ty,
                            elements: vec![(0, i32_lit(10)), (1, i32_lit(20))],
                        }),
                    ),
                    bind(
                        "m",
                        managed_ref,
                        e(ExpressionKind::Share {
                            value: Box::new(name("arr")),
                            value_type: managed_ref,
                        }),
                    ),
                    bind(
                        "m2",
                        managed_ref,
                        e(ExpressionKind::CloneRef {
                            reference: Box::new(name("m")),
                        }),
                    ),
                    bind(
                        "x",
                        I32,
                        e(ExpressionKind::Index {
                            value: Box::new(e(ExpressionKind::Target {
                                reference: Box::new(name("m")),
                            })),
                            index: Box::new(call("side", vec![name("m2")])),
                        }),
                    ),
                    ret(name("x")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_managed_index_order",
        &exported,
        "assert_eq!(run(), 99);",
    );
    let text = normalized(&lib);
    let base = text.find("__uast_base_").unwrap();
    let side = text.find("side ( m2 )").unwrap();
    let borrow = text.find("borrow ( )").unwrap();
    assert!(base < side, "{text}");
    assert!(side < borrow, "{text}");
}

#[test]
fn generator_boxed_callable_parameter_is_initialized_in_constructor() {
    let gen_ty = ValueType::Aggregate(TypeId(0));
    let callable_ty = ValueType::Aggregate(TypeId(1));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![
            TypeDefinition::Generator {
                yielded: I32,
                returned: ValueType::Unit,
            },
            TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
        ],
        function_meta,
        functions: vec![
            Function {
                name: "inc".into(),
                parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![ret(name("x"))],
                span: Span::EMPTY,
            },
            Function {
                name: "gen".into(),
                parameters: vec![Parameter::new("cb", callable_ty, Span::EMPTY)],
                return_type: gen_ty,
                body: vec![Statement::Evaluate {
                    value: e(ExpressionKind::Yield {
                        value: Box::new(i32_lit(1)),
                    }),
                }],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("taken", I32, i32_lit(0)),
                    Statement::ForEach {
                        name: "x".into(),
                        iterable: call(
                            "gen",
                            vec![e(ExpressionKind::Closure {
                                function: "inc".into(),
                                value_type: callable_ty,
                                captures: vec![],
                            })],
                        ),
                        body: vec![assign("taken", add(name("taken"), i32_lit(1)))],
                        label: None,
                    },
                    ret(name("taken")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_generator_boxed_callback",
        &exported,
        "assert_eq!(run(), 1);",
    );
    let text = normalized(&lib);
    assert!(
        text.contains("cb : Option < Box < dyn Fn ( i32 ) -> i32 > >"),
        "{text}"
    );
    assert!(text.contains("cb : Some ( cb )"), "{text}");
}

#[test]
fn generator_boxed_callable_parameter_is_invoked_without_clone() {
    let gen_ty = ValueType::Aggregate(TypeId(0));
    let callable_ty = ValueType::Aggregate(TypeId(1));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![
            TypeDefinition::Generator {
                yielded: I32,
                returned: ValueType::Unit,
            },
            TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
        ],
        function_meta,
        functions: vec![
            Function {
                name: "inc".into(),
                parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![ret(add(name("x"), i32_lit(1)))],
                span: Span::EMPTY,
            },
            Function {
                name: "gen".into(),
                parameters: vec![Parameter::new("cb", callable_ty, Span::EMPTY)],
                return_type: gen_ty,
                body: vec![
                    bind(
                        "v",
                        I32,
                        e(ExpressionKind::CallValue {
                            callee: Box::new(name("cb")),
                            arguments: vec![i32_lit(41)],
                        }),
                    ),
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(name("v")),
                        }),
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("got", I32, i32_lit(0)),
                    Statement::ForEach {
                        name: "x".into(),
                        iterable: call(
                            "gen",
                            vec![e(ExpressionKind::Closure {
                                function: "inc".into(),
                                value_type: callable_ty,
                                captures: vec![],
                            })],
                        ),
                        body: vec![assign("got", name("x")), Statement::Break { label: None }],
                        label: None,
                    },
                    ret(name("got")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_generator_boxed_invoke",
        &exported,
        "assert_eq!(run(), 42);",
    );
    let text = normalized(&lib);
    let callee = text.find("__uast_call_callee_").unwrap();
    let argument = text.find("__uast_call_arg_").unwrap();
    assert!(callee < argument, "{text}");
    assert!(text.contains("cb . as_ref ( ) . unwrap ( ) ;"), "{text}");
    assert!(!text.contains("cb . unwrap ( ) . clone ( )"), "{text}");
}

#[test]
fn generator_call_evaluates_callee_before_arguments() {
    let gen_ty = ValueType::Aggregate(TypeId(0));
    let callable_ty = ValueType::Aggregate(TypeId(1));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen".to_string(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![
            TypeDefinition::Generator {
                yielded: I32,
                returned: ValueType::Unit,
            },
            TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::None,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
        ],
        globals: vec![Global {
            name: "PTR".into(),
            value_type: ValueType::Pointer,
            value: e(ExpressionKind::Zero(ValueType::Pointer)),
            span: Span::EMPTY,
            constant: false,
        }],
        function_meta,
        functions: vec![
            Function {
                name: "old".into(),
                parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![ret(add(name("x"), i32_lit(1)))],
                span: Span::EMPTY,
            },
            Function {
                name: "new".into(),
                parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![ret(add(name("x"), i32_lit(100)))],
                span: Span::EMPTY,
            },
            Function {
                name: "swap".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    Statement::Store {
                        address: name("PTR"),
                        value: e(ExpressionKind::Closure {
                            function: "new".into(),
                            value_type: callable_ty,
                            captures: vec![],
                        }),
                        order: Some(ByteOrder::Little),
                    },
                    ret(i32_lit(0)),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "gen".into(),
                parameters: vec![Parameter::new("cb", callable_ty, Span::EMPTY)],
                return_type: gen_ty,
                body: vec![
                    assign(
                        "PTR",
                        e(ExpressionKind::Address(Place {
                            root: "cb".into(),
                            path: vec![],
                        })),
                    ),
                    bind(
                        "v",
                        I32,
                        e(ExpressionKind::CallValue {
                            callee: Box::new(name("cb")),
                            arguments: vec![call("swap", vec![])],
                        }),
                    ),
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(name("v")),
                        }),
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("got", I32, i32_lit(0)),
                    Statement::ForEach {
                        name: "x".into(),
                        iterable: call(
                            "gen",
                            vec![e(ExpressionKind::Closure {
                                function: "old".into(),
                                value_type: callable_ty,
                                captures: vec![],
                            })],
                        ),
                        body: vec![assign("got", name("x")), Statement::Break { label: None }],
                        label: None,
                    },
                    ret(name("got")),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_generator_callable_order",
        &exported,
        "assert_eq!(run(), 1);",
    );
    let text = normalized(&lib);
    let callee = text.find("__uast_call_callee_").unwrap();
    let argument = text.find("__uast_call_arg_").unwrap();
    assert!(callee < argument, "{text}");
}

#[test]
fn select_send_payload_is_evaluated_only_when_arm_is_ready() {
    let full_ty = ValueType::Aggregate(TypeId(0));
    let sig_ty = ValueType::Aggregate(TypeId(1));
    let rx_ty = ValueType::Aggregate(TypeId(2));
    let program = Program {
        types: vec![
            TypeDefinition::Channel {
                element: I32,
                capacity: Some(1),
            },
            TypeDefinition::Channel {
                element: ValueType::Unit,
                capacity: Some(1),
            },
            TypeDefinition::Channel {
                element: I32,
                capacity: None,
            },
        ],
        globals: vec![Global {
            name: "CALLS".into(),
            value_type: I32,
            value: i32_lit(0),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![
            Function {
                name: "bump".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    assign("CALLS", add(name("CALLS"), i32_lit(1))),
                    ret(name("CALLS")),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind(
                        "full",
                        full_ty,
                        e(ExpressionKind::ChannelNew {
                            value_type: full_ty,
                        }),
                    ),
                    Statement::Evaluate {
                        value: e(ExpressionKind::Send {
                            channel: Box::new(name("full")),
                            value: Box::new(i32_lit(10)),
                        }),
                    },
                    bind(
                        "sig",
                        sig_ty,
                        e(ExpressionKind::ChannelNew { value_type: sig_ty }),
                    ),
                    Statement::Evaluate {
                        value: e(ExpressionKind::Send {
                            channel: Box::new(name("sig")),
                            value: Box::new(e(ExpressionKind::Literal(Literal::Unit))),
                        }),
                    },
                    bind(
                        "rx",
                        rx_ty,
                        e(ExpressionKind::ChannelNew { value_type: rx_ty }),
                    ),
                    bind("result", I32, i32_lit(0)),
                    Statement::Select {
                        arms: vec![
                            SelectArm {
                                channel: name("full"),
                                binding: None,
                                send_value: Some(call("bump", vec![])),
                                body: vec![assign("result", i32_lit(1))],
                            },
                            SelectArm {
                                channel: name("rx"),
                                binding: Some("msg".into()),
                                send_value: None,
                                body: vec![assign("result", name("msg"))],
                            },
                            SelectArm {
                                channel: name("sig"),
                                binding: None,
                                send_value: Some(e(ExpressionKind::Send {
                                    channel: Box::new(name("rx")),
                                    value: Box::new(i32_lit(7)),
                                })),
                                body: vec![assign("result", i32_lit(3))],
                            },
                        ],
                        default_body: None,
                    },
                    ret(add(name("result"), mul(name("CALLS"), i32_lit(100)))),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_select_send_payload_once",
        &exported,
        "assert_eq!(run(), 0);",
    );
    let text = normalized(&lib);
    let channels = text.find("__uast_select_channel_").unwrap();
    let load = text.find("load (").unwrap();
    let bump = text.rfind("bump ( )").unwrap();
    assert!(channels < load, "{text}");
    assert!(load < bump, "{text}");
}

#[test]
fn select_send_payload_does_not_run_when_other_arm_is_chosen() {
    let full_ty = ValueType::Aggregate(TypeId(0));
    let rx_ty = ValueType::Aggregate(TypeId(1));
    let program = Program {
        types: vec![
            TypeDefinition::Channel {
                element: I32,
                capacity: Some(1),
            },
            TypeDefinition::Channel {
                element: I32,
                capacity: None,
            },
        ],
        globals: vec![Global {
            name: "CALLS".into(),
            value_type: I32,
            value: i32_lit(0),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![
            Function {
                name: "bump".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    assign("CALLS", add(name("CALLS"), i32_lit(1))),
                    ret(name("CALLS")),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind(
                        "full",
                        full_ty,
                        e(ExpressionKind::ChannelNew {
                            value_type: full_ty,
                        }),
                    ),
                    Statement::Evaluate {
                        value: e(ExpressionKind::Send {
                            channel: Box::new(name("full")),
                            value: Box::new(i32_lit(5)),
                        }),
                    },
                    bind(
                        "rx",
                        rx_ty,
                        e(ExpressionKind::ChannelNew { value_type: rx_ty }),
                    ),
                    Statement::Evaluate {
                        value: e(ExpressionKind::Send {
                            channel: Box::new(name("rx")),
                            value: Box::new(i32_lit(7)),
                        }),
                    },
                    bind("result", I32, i32_lit(0)),
                    Statement::Select {
                        arms: vec![
                            SelectArm {
                                channel: name("full"),
                                binding: None,
                                send_value: Some(call("bump", vec![])),
                                body: vec![assign("result", i32_lit(1))],
                            },
                            SelectArm {
                                channel: name("rx"),
                                binding: Some("msg".into()),
                                send_value: None,
                                body: vec![assign("result", name("msg"))],
                            },
                        ],
                        default_body: None,
                    },
                    ret(add(name("result"), mul(name("CALLS"), i32_lit(100)))),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_select_payload_not_chosen",
        &exported,
        "assert_eq!(run(), 7);",
    );
    let text = normalized(&lib);
    let load = text.find("load (").unwrap();
    let bump = text.rfind("bump ( )").unwrap();
    assert!(load < bump, "{text}");
}

#[test]
fn select_ready_arm_stops_before_later_channel_and_payload_side_effects() {
    let ready_ty = ValueType::Aggregate(TypeId(0));
    let other_ty = ValueType::Aggregate(TypeId(1));
    let program = Program {
        types: vec![
            TypeDefinition::Channel {
                element: I32,
                capacity: None,
            },
            TypeDefinition::Channel {
                element: I32,
                capacity: None,
            },
        ],
        globals: vec![Global {
            name: "CALLS".into(),
            value_type: I32,
            value: i32_lit(0),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![
            Function {
                name: "bump".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    assign("CALLS", add(name("CALLS"), i32_lit(1))),
                    ret(name("CALLS")),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "bump_channel".into(),
                parameters: vec![Parameter::new("c", other_ty, Span::EMPTY)],
                return_type: other_ty,
                body: vec![
                    assign("CALLS", add(name("CALLS"), i32_lit(1))),
                    ret(name("c")),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind(
                        "ready",
                        ready_ty,
                        e(ExpressionKind::ChannelNew {
                            value_type: ready_ty,
                        }),
                    ),
                    bind(
                        "other",
                        other_ty,
                        e(ExpressionKind::ChannelNew {
                            value_type: other_ty,
                        }),
                    ),
                    bind(
                        "spare",
                        other_ty,
                        e(ExpressionKind::ChannelNew {
                            value_type: other_ty,
                        }),
                    ),
                    bind("result", I32, i32_lit(0)),
                    Statement::Select {
                        arms: vec![
                            SelectArm {
                                channel: name("ready"),
                                binding: None,
                                send_value: Some(i32_lit(7)),
                                body: vec![assign("result", i32_lit(1))],
                            },
                            SelectArm {
                                channel: call("bump_channel", vec![name("other")]),
                                binding: Some("msg".into()),
                                send_value: None,
                                body: vec![assign("result", name("msg"))],
                            },
                            SelectArm {
                                channel: name("spare"),
                                binding: None,
                                send_value: Some(call("bump", vec![])),
                                body: vec![assign("result", i32_lit(3))],
                            },
                        ],
                        default_body: Some(vec![assign("result", i32_lit(9))]),
                    },
                    ret(add(name("result"), mul(name("CALLS"), i32_lit(100)))),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let exported: HashSet<String> = ["run".to_string()].into_iter().collect();
    let lib = cargo_test(
        &program,
        "spec_0007_select_ready_arm_stops",
        &exported,
        "assert_eq!(run(), 1);",
    );
    let text = normalized(&lib);
    let done = text.find("__uast_select_done_").unwrap();
    let channel = text.find("__uast_select_channel_").unwrap();
    let bump_channel = text.find("bump_channel ( other )").unwrap();
    assert!(done < channel, "{text}");
    assert!(channel < bump_channel, "{text}");
}
