//! Comprehensive tests for Specification 0007 (Universal Programming Semantics):
//! sum types, pattern matching, generics, closures, typed collections, shared/weak/managed
//! ownership, interior mutability, target/record layouts, effects, defer, typed exceptions,
//! async/generators, atomics/fences, channels/threads, and modules/visibility/linkage.

use std::collections::BTreeMap;
use uast_core::{ByteOrder, Span};
use uast_semantic::*;

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const U32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Unsigned,
};
const I64: ValueType = ValueType::Fixed {
    bits: 64,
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

#[test]
fn enums_optionals_tuples_and_match_check_and_roundtrip_serde() {
    // Type 0: Enum Shape { Circle { r: i32 }, Rect { w: i32, h: i32 }, Empty }
    // Type 1: Optional<i32>
    // Type 2: Tuple<(i32, char)>
    let shape_ty = ValueType::Aggregate(TypeId(0));
    let opt_i32 = ValueType::Aggregate(TypeId(1));
    let pair_ty = ValueType::Aggregate(TypeId(2));

    let f = Function {
        name: "area_like".into(),
        parameters: vec![Parameter::new("s", shape_ty, Span::EMPTY)],
        return_type: I32,
        body: vec![
            bind(
                "maybe",
                opt_i32,
                e(ExpressionKind::Some {
                    value_type: opt_i32,
                    value: Box::new(i32_lit(10)),
                }),
            ),
            bind(
                "pair",
                pair_ty,
                e(ExpressionKind::TypedTuple {
                    value_type: pair_ty,
                    elements: vec![i32_lit(7), e(ExpressionKind::Literal(Literal::Char('x')))],
                }),
            ),
            Statement::Set {
                place: Place {
                    root: "pair".into(),
                    path: vec![Projection::TupleIndex(0)],
                },
                value: i32_lit(9),
                span: Span::EMPTY,
            },
            Statement::Match {
                scrutinee: name("s"),
                arms: vec![
                    MatchArm {
                        pattern: Pattern::Variant {
                            variant: "Circle".into(),
                            bindings: vec![("r".into(), Pattern::Binding("r".into()))],
                        },
                        guard: Some(e(ExpressionKind::Binary {
                            op: BinaryOp::Greater,
                            left: Box::new(name("r")),
                            right: Box::new(i32_lit(0)),
                        })),
                        body: vec![ret(name("r"))],
                    },
                    MatchArm {
                        pattern: Pattern::Variant {
                            variant: "Rect".into(),
                            bindings: vec![
                                ("w".into(), Pattern::Binding("w".into())),
                                ("h".into(), Pattern::Binding("h".into())),
                            ],
                        },
                        guard: None,
                        body: vec![ret(e(ExpressionKind::Binary {
                            op: BinaryOp::Multiply,
                            left: Box::new(name("w")),
                            right: Box::new(name("h")),
                        }))],
                    },
                    MatchArm {
                        pattern: Pattern::Wildcard,
                        guard: None,
                        body: vec![Statement::Match {
                            scrutinee: name("maybe"),
                            arms: vec![
                                MatchArm {
                                    pattern: Pattern::Some(Box::new(Pattern::Binding("v".into()))),
                                    guard: None,
                                    body: vec![ret(name("v"))],
                                },
                                MatchArm {
                                    pattern: Pattern::None,
                                    guard: None,
                                    body: vec![ret(i32_lit(0))],
                                },
                            ],
                        }],
                    },
                ],
            },
        ],
        span: Span::EMPTY,
    };

    let program = Program {
        types: vec![
            TypeDefinition::Enum {
                name: "Shape".into(),
                variants: vec![
                    Variant {
                        name: "Circle".into(),
                        fields: vec![Field {
                            name: "r".into(),
                            value_type: I32,
                        }],
                        discriminant: Some(0),
                    },
                    Variant {
                        name: "Rect".into(),
                        fields: vec![
                            Field {
                                name: "w".into(),
                                value_type: I32,
                            },
                            Field {
                                name: "h".into(),
                                value_type: I32,
                            },
                        ],
                        discriminant: Some(1),
                    },
                    Variant {
                        name: "Empty".into(),
                        fields: vec![],
                        discriminant: Some(2),
                    },
                ],
                discriminant: Some(U32),
                span: Span::EMPTY,
            },
            TypeDefinition::Optional { value: I32 },
            TypeDefinition::Tuple {
                elements: vec![I32, ValueType::Char],
            },
        ],
        functions: vec![f],
        ..Program::default()
    };

    program.check().expect("enum/optional/tuple/match checks");
    // Layout of Enum Shape: u32 disc (4) + max payload (8 for Rect) = 12, align 4
    assert_eq!(
        program.layout(shape_ty),
        Some(Layout { size: 12, align: 4 })
    );
    assert_eq!(program.layout(opt_i32), Some(Layout { size: 8, align: 4 }));
    assert_eq!(program.layout(pair_ty), Some(Layout { size: 8, align: 4 }));

    // JSON round-trip preserves all Spec 0007 types and fields.
    let json = serde_json::to_string(&program).expect("serialize");
    let round: Program = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(program, round);
}

#[test]
fn typed_collections_closures_checked_arithmetic_and_static_foreach_check() {
    // Type 0: Optional<i32>
    // Type 1: Mapping<String, i32> (ordered)
    // Type 2: Set<i32> (unordered)
    // Type 3: Function(i32) -> i32 (Immutable closure)
    let opt_i32 = ValueType::Aggregate(TypeId(0));
    let map_ty = ValueType::Aggregate(TypeId(1));
    let set_ty = ValueType::Aggregate(TypeId(2));
    let fn_ty = ValueType::Aggregate(TypeId(3));

    let inc = Function {
        name: "inc".into(),
        parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
        return_type: I32,
        body: vec![ret(e(ExpressionKind::CheckedBinary {
            op: BinaryOp::Add,
            left: Box::new(name("x")),
            right: Box::new(i32_lit(1)),
            mode: ArithmeticMode::Saturating,
            result_type: None,
        }))],
        span: Span::EMPTY,
    };

    let run = Function {
        name: "run".into(),
        parameters: vec![],
        return_type: I32,
        body: vec![
            bind("base", I32, i32_lit(5)),
            bind(
                "f",
                fn_ty,
                e(ExpressionKind::Closure {
                    function: "inc".into(),
                    value_type: fn_ty,
                    captures: vec![Capture {
                        name: "base".into(),
                        mode: CaptureMode::ByValue,
                    }],
                }),
            ),
            bind(
                "m",
                map_ty,
                e(ExpressionKind::TypedMap {
                    value_type: map_ty,
                    entries: vec![(
                        e(ExpressionKind::Literal(Literal::String("a".into()))),
                        e(ExpressionKind::CallValue {
                            callee: Box::new(name("f")),
                            arguments: vec![i32_lit(41)],
                        }),
                    )],
                }),
            ),
            Statement::MapInsert {
                map: name("m"),
                key: e(ExpressionKind::Literal(Literal::String("b".into()))),
                value: i32_lit(2),
            },
            bind(
                "found",
                opt_i32,
                e(ExpressionKind::MapGet {
                    map: Box::new(name("m")),
                    key: Box::new(e(ExpressionKind::Literal(Literal::String("a".into())))),
                    result_type: opt_i32,
                }),
            ),
            bind(
                "has_a",
                ValueType::Boolean,
                e(ExpressionKind::MapContains {
                    container: Box::new(name("m")),
                    key: Box::new(e(ExpressionKind::Literal(Literal::String("a".into())))),
                }),
            ),
            bind(
                "s",
                set_ty,
                e(ExpressionKind::SetLiteral {
                    value_type: set_ty,
                    elements: vec![i32_lit(1), i32_lit(2)],
                }),
            ),
            Statement::SetInsert {
                set: name("s"),
                value: i32_lit(3),
            },
            Statement::ContainerRemove {
                container: name("s"),
                key: i32_lit(1),
            },
            bind("total", I32, i32_lit(0)),
            Statement::ForEach {
                name: "item".into(),
                iterable: name("s"),
                body: vec![Statement::Assign {
                    name: "total".into(),
                    value: e(ExpressionKind::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(name("total")),
                        right: Box::new(name("item")),
                    }),
                    span: Span::EMPTY,
                }],
                label: None,
            },
            bind(
                "checked_sum",
                opt_i32,
                e(ExpressionKind::CheckedBinary {
                    op: BinaryOp::Add,
                    left: Box::new(name("total")),
                    right: Box::new(i32_lit(1)),
                    mode: ArithmeticMode::Checked,
                    result_type: Some(opt_i32),
                }),
            ),
            ret(e(ExpressionKind::Conditional {
                condition: Box::new(name("has_a")),
                then_value: Box::new(e(ExpressionKind::ContainerLen {
                    container: Box::new(name("m")),
                    value_type: I32,
                })),
                else_value: Box::new(i32_lit(0)),
            })),
        ],
        span: Span::EMPTY,
    };

    let program = Program {
        types: vec![
            TypeDefinition::Optional { value: I32 },
            TypeDefinition::Mapping {
                key: ValueType::String,
                value: I32,
                ordered: true,
            },
            TypeDefinition::Set {
                element: I32,
                ordered: false,
            },
            TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
        ],
        functions: vec![inc, run],
        ..Program::default()
    };

    program
        .check()
        .expect("collections, closures, checked arithmetic, foreach, conditional check");
}

#[test]
fn shared_weak_cell_owned_interface_and_target_layouts_check() {
    // Type 0: Cell<i32> (RefCell)
    // Type 1: Access<Cell<i32>, Shared { atomic: false }>
    // Type 2: Access<Cell<i32>, Weak { atomic: false }>
    // Type 3: Optional<Type 1>
    // Type 4: Interface Drawable
    // Type 5: Access<Drawable, Owned>  (Box<dyn Drawable>)
    // Type 6: Record Packed { a: u8, b: i32 }
    let cell_ty = ValueType::Aggregate(TypeId(0));
    let shared_cell = ValueType::Reference(TypeId(1));
    let weak_cell = ValueType::Reference(TypeId(2));
    let opt_shared = ValueType::Aggregate(TypeId(3));
    let drawable = ValueType::Aggregate(TypeId(4));
    let packed_ty = ValueType::Aggregate(TypeId(6));

    let f = Function {
        name: "shared_cell".into(),
        parameters: vec![],
        return_type: I32,
        body: vec![
            bind(
                "c",
                shared_cell,
                e(ExpressionKind::Share {
                    value: Box::new(e(ExpressionKind::CellNew {
                        value: Box::new(i32_lit(10)),
                        value_type: cell_ty,
                    })),
                    value_type: shared_cell,
                }),
            ),
            bind(
                "c2",
                shared_cell,
                e(ExpressionKind::CloneRef {
                    reference: Box::new(name("c")),
                }),
            ),
            Statement::Evaluate {
                value: e(ExpressionKind::CellSet {
                    cell: Box::new(name("c2")),
                    value: Box::new(i32_lit(42)),
                }),
            },
            bind(
                "w",
                weak_cell,
                e(ExpressionKind::Downgrade {
                    reference: Box::new(name("c")),
                    value_type: weak_cell,
                }),
            ),
            bind(
                "up",
                opt_shared,
                e(ExpressionKind::Upgrade {
                    reference: Box::new(name("w")),
                    value_type: opt_shared,
                }),
            ),
            ret(e(ExpressionKind::CellGet {
                cell: Box::new(name("c")),
            })),
        ],
        span: Span::EMPTY,
    };

    let mut type_meta = BTreeMap::new();
    type_meta.insert(
        TypeId(6),
        TypeMeta {
            record_layout: RecordLayout::Packed(1),
            ..TypeMeta::default()
        },
    );

    let program = Program {
        target_layout: TargetLayout::ilp32(),
        types: vec![
            TypeDefinition::Cell {
                inner: I32,
                kind: CellKind::RuntimeChecked,
            },
            TypeDefinition::Access {
                target: cell_ty,
                hold: Hold::Shared { atomic: false },
                nullable: false,
            },
            TypeDefinition::Access {
                target: cell_ty,
                hold: Hold::Weak { atomic: false },
                nullable: false,
            },
            TypeDefinition::Optional { value: shared_cell },
            TypeDefinition::Interface {
                name: "Drawable".into(),
                methods: vec![],
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: drawable,
                hold: Hold::Owned,
                nullable: false,
            },
            TypeDefinition::Record {
                name: "Packed".into(),
                fields: vec![
                    Field {
                        name: "a".into(),
                        value_type: ValueType::Fixed {
                            bits: 8,
                            signedness: Signedness::Unsigned,
                        },
                    },
                    Field {
                        name: "b".into(),
                        value_type: I32,
                    },
                ],
                overlapping: false,
                span: Span::EMPTY,
            },
        ],
        type_meta,
        functions: vec![f],
        ..Program::default()
    };

    program
        .check()
        .expect("shared/weak/cell/owned-interface/packed checks");
    // ILP32 pointer layout is 4 bytes, packed(1) struct { u8, i32 } is 5 bytes align 1!
    assert_eq!(
        program.layout(ValueType::Pointer),
        Some(Layout { size: 4, align: 4 })
    );
    assert_eq!(
        program.layout(packed_ty),
        Some(Layout { size: 5, align: 1 })
    );
    // Fat pointer to owned interface on ILP32 is 8 bytes (2 * 4), align 4.
    assert_eq!(
        program.layout(ValueType::Reference(TypeId(5))),
        Some(Layout { size: 8, align: 4 })
    );
}

#[test]
fn async_generators_atomics_channels_defer_typed_try_and_modules_check() {
    // Type 0: Future<i32>
    // Type 1: Channel<i32>
    // Type 2: Function() -> i32
    // Type 3: ThreadHandle<i32>
    let fut_ty = ValueType::Aggregate(TypeId(0));
    let chan_ty = ValueType::Aggregate(TypeId(1));
    let fn_ty = ValueType::Aggregate(TypeId(2));
    let handle_ty = ValueType::Aggregate(TypeId(3));

    let async_fn = Function {
        name: "fetch".into(),
        parameters: vec![Parameter::new("f", fut_ty, Span::EMPTY)],
        return_type: I32,
        body: vec![
            Statement::Defer {
                body: vec![Statement::Fence {
                    ordering: MemoryOrdering::SeqCst,
                }],
            },
            ret(e(ExpressionKind::Await {
                future: Box::new(name("f")),
            })),
        ],
        span: Span::EMPTY,
    };

    let gen_fn = Function {
        name: "gen".into(),
        parameters: vec![],
        return_type: ValueType::Unit,
        body: vec![Statement::Evaluate {
            value: e(ExpressionKind::Yield {
                value: Box::new(i32_lit(7)),
            }),
        }],
        span: Span::EMPTY,
    };

    let worker = Function {
        name: "worker".into(),
        parameters: vec![],
        return_type: I32,
        body: vec![ret(i32_lit(99))],
        span: Span::EMPTY,
    };

    let concurrent = Function {
        name: "concurrent".into(),
        parameters: vec![Parameter::new("p", ValueType::Pointer, Span::EMPTY)],
        return_type: I32,
        body: vec![Statement::TypedTry {
            body: vec![
                Statement::VolatileStore {
                    address: name("p"),
                    value: i32_lit(1),
                    order: Some(ByteOrder::Little),
                },
                bind(
                    "prev",
                    I32,
                    e(ExpressionKind::Atomic {
                        op: AtomicOp::FetchAdd,
                        address: Box::new(name("p")),
                        value: Some(Box::new(i32_lit(2))),
                        expected: None,
                        ordering: MemoryOrdering::AcqRel,
                        failure_ordering: None,
                        value_type: I32,
                    }),
                ),
                bind(
                    "ch",
                    chan_ty,
                    e(ExpressionKind::ChannelNew {
                        value_type: chan_ty,
                    }),
                ),
                Statement::Evaluate {
                    value: e(ExpressionKind::Send {
                        channel: Box::new(name("ch")),
                        value: Box::new(name("prev")),
                    }),
                },
                bind(
                    "h",
                    handle_ty,
                    e(ExpressionKind::Spawn {
                        callee: Box::new(e(ExpressionKind::Closure {
                            function: "worker".into(),
                            value_type: fn_ty,
                            captures: vec![],
                        })),
                        arguments: vec![],
                        result_type: handle_ty,
                    }),
                ),
                ret(e(ExpressionKind::Join {
                    handle: Box::new(name("h")),
                })),
            ],
            handlers: vec![TypedHandler {
                exception_type: Some(I32),
                name: Some("code".into()),
                body: vec![ret(name("code"))],
            }],
            finally_body: vec![],
        }],
        span: Span::EMPTY,
    };

    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "fetch".into(),
        FunctionMeta {
            module: Some(ModuleId(0)),
            visibility: Visibility::Public,
            effects: FunctionEffects {
                is_async: true,
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    function_meta.insert(
        "gen".into(),
        FunctionMeta {
            module: Some(ModuleId(1)),
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );

    let mut global_meta = BTreeMap::new();
    global_meta.insert(
        "tls_counter".into(),
        GlobalMeta {
            module: Some(ModuleId(0)),
            storage: StorageClass::ThreadLocal,
            init_order: GlobalInit::Runtime { priority: 0 },
            ..GlobalMeta::default()
        },
    );

    let program = Program {
        modules: vec![
            Module {
                name: "root".into(),
                parent: None,
                visibility: Visibility::Public,
                imports: vec![],
            },
            Module {
                name: "sub".into(),
                parent: Some(ModuleId(0)),
                visibility: Visibility::Package,
                imports: vec![ModuleImport {
                    source_module: Some(ModuleId(0)),
                    external_path: None,
                    symbol: Some("fetch".into()),
                    alias: None,
                }],
            },
        ],
        types: vec![
            TypeDefinition::Future { output: I32 },
            TypeDefinition::Channel {
                element: I32,
                capacity: Some(4),
            },
            TypeDefinition::Function {
                parameters: vec![],
                return_type: I32,
                capture: CaptureKind::None,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
            TypeDefinition::ThreadHandle { result: I32 },
        ],
        globals: vec![Global {
            name: "tls_counter".into(),
            value_type: I32,
            value: e(ExpressionKind::Call {
                function: "worker".into(),
                arguments: vec![],
            }),
            span: Span::EMPTY,
            constant: false,
        }],
        declarations: vec![Declaration {
            name: "errno".into(),
            parameters: vec![],
            return_type: I32,
            span: Span::EMPTY,
            kind: DeclarationKind::MutableGlobal,
        }],
        functions: vec![async_fn, gen_fn, worker, concurrent],
        function_meta,
        global_meta,
        ..Program::default()
    };

    program
        .check()
        .expect("async, generators, atomics, channels, threads, defer, typed try, modules check");
}

#[test]
fn constant_time_functions_are_not_rewritten_by_simplify() {
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "ct_eq".into(),
        FunctionMeta {
            effects: FunctionEffects {
                constant_time: true,
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    let body = vec![
        bind(
            "diff",
            I64,
            e(ExpressionKind::Binary {
                op: BinaryOp::BitXor,
                left: Box::new(name("a")),
                right: Box::new(name("b")),
            }),
        ),
        ret(e(ExpressionKind::Binary {
            op: BinaryOp::Equal,
            left: Box::new(name("diff")),
            right: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                value: "0".into(),
                bits: 64,
                signedness: Signedness::Signed,
            }))),
        })),
    ];
    let mut program = Program {
        functions: vec![Function {
            name: "ct_eq".into(),
            parameters: vec![
                Parameter::new("a", I64, Span::EMPTY),
                Parameter::new("b", I64, Span::EMPTY),
            ],
            return_type: ValueType::Boolean,
            body: body.clone(),
            span: Span::EMPTY,
        }],
        function_meta,
        ..Program::default()
    };
    program.check().expect("ct_eq checks");
    program.simplify();
    assert_eq!(
        program.functions[0].body, body,
        "constant_time function must not be folded or rewritten by simplify"
    );
}

#[test]
fn checker_rejects_invalid_spec_0007_constructs() {
    // 1. Await outside async function
    let bad_await = Program {
        types: vec![TypeDefinition::Future { output: I32 }],
        functions: vec![Function {
            name: "not_async".into(),
            parameters: vec![Parameter::new(
                "f",
                ValueType::Aggregate(TypeId(0)),
                Span::EMPTY,
            )],
            return_type: I32,
            body: vec![ret(e(ExpressionKind::Await {
                future: Box::new(name("f")),
            }))],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    assert!(bad_await.check().is_err());

    // 2. Return inside Defer
    let bad_defer = Program {
        functions: vec![Function {
            name: "bad_defer".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                Statement::Defer {
                    body: vec![ret(i32_lit(1))],
                },
                ret(i32_lit(0)),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    assert!(bad_defer.check().is_err());

    // 3. Invalid atomic failure ordering (Release)
    let bad_atomic = Program {
        functions: vec![Function {
            name: "bad_cas".into(),
            parameters: vec![Parameter::new("p", ValueType::Pointer, Span::EMPTY)],
            return_type: I32,
            body: vec![ret(e(ExpressionKind::Atomic {
                op: AtomicOp::CompareExchange,
                address: Box::new(name("p")),
                value: Some(Box::new(i32_lit(1))),
                expected: Some(Box::new(i32_lit(0))),
                ordering: MemoryOrdering::SeqCst,
                failure_ordering: Some(MemoryOrdering::Release),
                value_type: I32,
            }))],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    assert!(bad_atomic.check().is_err());

    // 4. Cyclic module parents
    let bad_modules = Program {
        modules: vec![
            Module {
                name: "a".into(),
                parent: Some(ModuleId(1)),
                visibility: Visibility::Public,
                imports: vec![],
            },
            Module {
                name: "b".into(),
                parent: Some(ModuleId(0)),
                visibility: Visibility::Public,
                imports: vec![],
            },
        ],
        ..Program::default()
    };
    assert!(bad_modules.check().is_err());
}

#[test]
fn or_pattern_bindings_exhaustive_enum_atomics_and_cell_layouts() {
    let i32_ty = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let res_ty = ValueType::Aggregate(TypeId(0));
    let copy_cell = ValueType::Aggregate(TypeId(1));
    let refcell = ValueType::Aggregate(TypeId(2));
    let mutex_cell = ValueType::Aggregate(TypeId(3));

    // Valid: Pattern::Or with matching shared binding `x`, exhaustive enum match with no wildcard.
    let program = Program {
        types: vec![
            TypeDefinition::Enum {
                name: "Res".into(),
                variants: vec![
                    Variant {
                        name: "Ok".into(),
                        fields: vec![Field {
                            name: "v".into(),
                            value_type: i32_ty,
                        }],
                        discriminant: Some(0),
                    },
                    Variant {
                        name: "Err".into(),
                        fields: vec![Field {
                            name: "e".into(),
                            value_type: i32_ty,
                        }],
                        discriminant: Some(1),
                    },
                ],
                discriminant: Some(ValueType::Fixed {
                    bits: 8,
                    signedness: Signedness::Unsigned,
                }),
                span: Span::EMPTY,
            },
            TypeDefinition::Cell {
                inner: i32_ty,
                kind: CellKind::Copy,
            },
            TypeDefinition::Cell {
                inner: i32_ty,
                kind: CellKind::RuntimeChecked,
            },
            TypeDefinition::Cell {
                inner: i32_ty,
                kind: CellKind::Mutex,
            },
        ],
        functions: vec![Function {
            name: "unwrap_either".into(),
            parameters: vec![Parameter::new("r", res_ty, Span::EMPTY)],
            return_type: i32_ty,
            body: vec![Statement::Match {
                scrutinee: name("r"),
                arms: vec![MatchArm {
                    pattern: Pattern::Or(vec![
                        Pattern::Variant {
                            variant: "Ok".into(),
                            bindings: vec![("v".into(), Pattern::Binding("x".into()))],
                        },
                        Pattern::Variant {
                            variant: "Err".into(),
                            bindings: vec![("e".into(), Pattern::Binding("x".into()))],
                        },
                    ]),
                    guard: None,
                    body: vec![ret(name("x"))],
                }],
            }],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    program
        .check()
        .expect("or-pattern and exhaustive enum match check");

    // Cell::Copy keeps inner's layout; RuntimeChecked and Mutex have no fixed C layout.
    assert_eq!(
        program.layout(copy_cell),
        Some(Layout { size: 4, align: 4 })
    );
    assert_eq!(program.layout(refcell), None);
    assert_eq!(program.layout(mutex_cell), None);

    // Invalid: atomic Load with Release ordering.
    let bad_load = Program {
        functions: vec![Function {
            name: "f".into(),
            parameters: vec![Parameter::new("p", ValueType::Pointer, Span::EMPTY)],
            return_type: i32_ty,
            body: vec![ret(e(ExpressionKind::Atomic {
                op: AtomicOp::Load,
                address: Box::new(name("p")),
                value: None,
                expected: None,
                ordering: MemoryOrdering::Release,
                failure_ordering: None,
                value_type: i32_ty,
            }))],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    assert!(bad_load.check().is_err());

    // Invalid: atomic CompareExchange with Relaxed success and Acquire failure.
    let bad_cas = Program {
        functions: vec![Function {
            name: "f".into(),
            parameters: vec![Parameter::new("p", ValueType::Pointer, Span::EMPTY)],
            return_type: ValueType::Boolean,
            body: vec![ret(e(ExpressionKind::Atomic {
                op: AtomicOp::CompareExchange,
                address: Box::new(name("p")),
                value: Box::new(i32_lit(1)).into(),
                expected: Box::new(i32_lit(0)).into(),
                ordering: MemoryOrdering::Relaxed,
                failure_ordering: Some(MemoryOrdering::Acquire),
                value_type: i32_ty,
            }))],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    assert!(bad_cas.check().is_err());
}
