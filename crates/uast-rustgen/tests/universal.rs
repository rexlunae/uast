//! End-to-end Rust code generation, `rustc` compilation, and execution tests
//! for Specification 0007 (Universal Programming Semantics).

use std::collections::{BTreeMap, HashSet};
use std::process::Command;
use uast_core::Span;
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

/// Compiles `program` with entry `run` to Rust, compiles it with `rustc`, runs it,
/// and returns both the rendered `src/main.rs` source and the exit status code.
fn compile_and_run(program: &Program, name: &str) -> (String, i32) {
    let exported = HashSet::new();
    let tree = uast_rustgen::compile_program(program, &exported, Some("run"), name)
        .expect("compile_program succeeds");
    let files = uast_rustgen::render_crate(&tree).expect("render_crate succeeds");
    let main_rs = files
        .iter()
        .find(|(path, _)| path == "src/main.rs")
        .map(|(_, content)| content.clone())
        .expect("src/main.rs emitted");

    let dir = std::env::temp_dir().join(format!("uast_universal_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let src_path = dir.join("main.rs");
    let bin_path = dir.join("prog");
    std::fs::write(&src_path, &main_rs).expect("write main.rs");

    let output = Command::new("rustc")
        .arg("--edition=2024")
        .arg(&src_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("invoke rustc");
    assert!(
        output.status.success(),
        "rustc failed:\n{}\n--- generated Rust ---\n{}",
        String::from_utf8_lossy(&output.stderr),
        main_rs
    );

    let run = Command::new(&bin_path)
        .status()
        .expect("run compiled binary");
    let _ = std::fs::remove_dir_all(&dir);
    (main_rs, run.code().unwrap_or(-1))
}

#[test]
fn rustgen_enum_match_optional_tuple_and_checked_arithmetic() {
    let shape_ty = ValueType::Aggregate(TypeId(0));
    let opt_i32 = ValueType::Aggregate(TypeId(1));
    let pair_ty = ValueType::Aggregate(TypeId(2));

    let program = Program {
        types: vec![
            TypeDefinition::Enum {
                name: "Shape".into(),
                variants: vec![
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
                        discriminant: None,
                    },
                    Variant {
                        name: "Empty".into(),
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
        ],
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind(
                    "p",
                    pair_ty,
                    e(ExpressionKind::TypedTuple {
                        value_type: pair_ty,
                        elements: vec![i32_lit(4), i32_lit(9)],
                    }),
                ),
                bind("first", I32, i32_lit(0)),
                bind("second", I32, i32_lit(0)),
                Statement::Match {
                    scrutinee: name("p"),
                    arms: vec![MatchArm {
                        pattern: Pattern::Tuple(vec![
                            Pattern::Binding("a".into()),
                            Pattern::Binding("b".into()),
                        ]),
                        guard: None,
                        body: vec![
                            Statement::Assign {
                                name: "first".into(),
                                value: name("a"),
                                span: Span::EMPTY,
                            },
                            Statement::Assign {
                                name: "second".into(),
                                value: name("b"),
                                span: Span::EMPTY,
                            },
                        ],
                    }],
                },
                bind(
                    "shape",
                    shape_ty,
                    e(ExpressionKind::Variant {
                        value_type: shape_ty,
                        variant: "Rect".into(),
                        fields: vec![("w".into(), name("first")), ("h".into(), name("second"))],
                    }),
                ),
                bind("area", I32, i32_lit(0)),
                Statement::Match {
                    scrutinee: name("shape"),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::Variant {
                                variant: "Rect".into(),
                                bindings: vec![
                                    ("w".into(), Pattern::Binding("w".into())),
                                    ("h".into(), Pattern::Binding("h".into())),
                                ],
                            },
                            guard: None,
                            body: vec![Statement::Assign {
                                name: "area".into(),
                                value: e(ExpressionKind::CheckedBinary {
                                    op: BinaryOp::Multiply,
                                    left: Box::new(name("w")),
                                    right: Box::new(name("h")),
                                    mode: ArithmeticMode::Saturating,
                                    result_type: None,
                                }),
                                span: Span::EMPTY,
                            }],
                        },
                        MatchArm {
                            pattern: Pattern::Wildcard,
                            guard: None,
                            body: vec![],
                        },
                    ],
                },
                bind(
                    "sum",
                    opt_i32,
                    e(ExpressionKind::CheckedBinary {
                        op: BinaryOp::Add,
                        left: Box::new(name("area")),
                        right: Box::new(i32_lit(6)),
                        mode: ArithmeticMode::Checked,
                        result_type: Some(opt_i32),
                    }),
                ),
                Statement::Match {
                    scrutinee: name("sum"),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::Some(Box::new(Pattern::Binding("v".into()))),
                            guard: None,
                            body: vec![ret(name("v"))],
                        },
                        MatchArm {
                            pattern: Pattern::None,
                            guard: None,
                            body: vec![ret(i32_lit(1))],
                        },
                    ],
                },
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };

    let (src, code) = compile_and_run(&program, "enum_match");
    assert!(src.contains("pub enum Shape"));
    assert!(src.contains("saturating_mul"));
    assert!(src.contains("checked_add"));
    assert_eq!(code, 42);
}

#[test]
fn rustgen_shared_cell_typed_map_set_foreach_and_packed_record() {
    let cell_ty = ValueType::Aggregate(TypeId(0));
    let shared_cell = ValueType::Reference(TypeId(1));
    let map_ty = ValueType::Aggregate(TypeId(2));
    let set_ty = ValueType::Aggregate(TypeId(3));
    let opt_i32 = ValueType::Aggregate(TypeId(4));
    let packed_ty = ValueType::Aggregate(TypeId(5));

    let mut type_meta = BTreeMap::new();
    type_meta.insert(
        TypeId(5),
        TypeMeta {
            record_layout: RecordLayout::Packed(1),
            ..TypeMeta::default()
        },
    );

    let program = Program {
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
            TypeDefinition::Mapping {
                key: I32,
                value: I32,
                ordered: true,
            },
            TypeDefinition::Set {
                element: I32,
                ordered: true,
            },
            TypeDefinition::Optional { value: I32 },
            TypeDefinition::Record {
                name: "PackedHeader".into(),
                fields: vec![
                    Field {
                        name: "tag".into(),
                        value_type: ValueType::Fixed {
                            bits: 8,
                            signedness: Signedness::Unsigned,
                        },
                    },
                    Field {
                        name: "val".into(),
                        value_type: I32,
                    },
                ],
                overlapping: false,
                span: Span::EMPTY,
            },
        ],
        type_meta,
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind("_hdr", packed_ty, e(ExpressionKind::Zero(packed_ty))),
                bind(
                    "c1",
                    shared_cell,
                    e(ExpressionKind::Share {
                        value: Box::new(e(ExpressionKind::CellNew {
                            value: Box::new(i32_lit(5)),
                            value_type: cell_ty,
                        })),
                        value_type: shared_cell,
                    }),
                ),
                bind(
                    "c2",
                    shared_cell,
                    e(ExpressionKind::CloneRef {
                        reference: Box::new(name("c1")),
                    }),
                ),
                Statement::Evaluate {
                    value: e(ExpressionKind::CellSet {
                        cell: Box::new(name("c2")),
                        value: Box::new(i32_lit(30)),
                    }),
                },
                bind(
                    "m",
                    map_ty,
                    e(ExpressionKind::TypedMap {
                        value_type: map_ty,
                        entries: vec![(
                            i32_lit(1),
                            e(ExpressionKind::CellGet {
                                cell: Box::new(name("c1")),
                            }),
                        )],
                    }),
                ),
                Statement::MapInsert {
                    map: name("m"),
                    key: i32_lit(2),
                    value: i32_lit(10),
                },
                bind(
                    "s",
                    set_ty,
                    e(ExpressionKind::SetLiteral {
                        value_type: set_ty,
                        elements: vec![i32_lit(3), i32_lit(4)],
                    }),
                ),
                Statement::SetInsert {
                    set: name("s"),
                    value: i32_lit(5),
                },
                bind("acc", I32, i32_lit(0)),
                Statement::ForEach {
                    name: "v".into(),
                    iterable: name("s"),
                    body: vec![Statement::Assign {
                        name: "acc".into(),
                        value: e(ExpressionKind::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(name("acc")),
                            right: Box::new(name("v")),
                        }),
                        span: Span::EMPTY,
                    }],
                    label: None,
                },
                Statement::Fence {
                    ordering: MemoryOrdering::SeqCst,
                },
                bind(
                    "got",
                    opt_i32,
                    e(ExpressionKind::MapGet {
                        map: Box::new(name("m")),
                        key: Box::new(i32_lit(1)),
                        result_type: opt_i32,
                    }),
                ),
                Statement::Match {
                    scrutinee: name("got"),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::Some(Box::new(Pattern::Binding("v".into()))),
                            guard: None,
                            body: vec![ret(e(ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(name("v")),
                                right: Box::new(name("acc")),
                            }))],
                        },
                        MatchArm {
                            pattern: Pattern::None,
                            guard: None,
                            body: vec![ret(i32_lit(0))],
                        },
                    ],
                },
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };

    let (src, code) = compile_and_run(&program, "shared_collections");
    assert!(src.contains("packed ( 1 )"));
    assert!(src.contains("BTreeMap"));
    assert!(src.contains("BTreeSet"));
    assert!(src.contains("RefCell"));
    assert!(src.contains("std :: sync :: atomic :: fence"));
    // 30 (from shared RefCell via BTreeMap) + (3 + 4 + 5) (from BTreeSet ForEach) = 42
    assert_eq!(code, 42);
}

#[test]
fn rustgen_checked_list_index_terminates_and_runs() {
    let list_ty = ValueType::Reference(TypeId(0));
    let program = Program {
        types: vec![TypeDefinition::List { element: I32 }],
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind(
                    "xs",
                    list_ty,
                    e(ExpressionKind::Sequence {
                        value_type: list_ty,
                        elements: vec![i32_lit(10), i32_lit(20), i32_lit(42)],
                    }),
                ),
                // Indexing with a CheckedBinary expression directly (exercising `mentions` + `fresh`)
                ret(e(ExpressionKind::Index {
                    value: Box::new(name("xs")),
                    index: Box::new(e(ExpressionKind::CheckedBinary {
                        op: BinaryOp::Add,
                        left: Box::new(i32_lit(1)),
                        right: Box::new(i32_lit(1)),
                        mode: ArithmeticMode::Wrapping,
                        result_type: None,
                    })),
                })),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };

    let (_src, code) = compile_and_run(&program, "checked_list_index");
    assert_eq!(code, 42);
}

#[test]
fn rustgen_defer_lifo_and_borrow_conflict_declined() {
    let cell_ty = ValueType::Aggregate(TypeId(0));
    let cell_get = || {
        e(ExpressionKind::CellGet {
            cell: Box::new(name("trace")),
        })
    };
    let append_digit = |d: i32| Statement::Evaluate {
        value: e(ExpressionKind::CellSet {
            cell: Box::new(name("trace")),
            value: Box::new(e(ExpressionKind::Binary {
                op: BinaryOp::Add,
                left: Box::new(e(ExpressionKind::Binary {
                    op: BinaryOp::Multiply,
                    left: Box::new(cell_get()),
                    right: Box::new(i32_lit(10)),
                })),
                right: Box::new(i32_lit(d)),
            })),
        }),
    };

    // Two defers appending 1 then 2, followed by body appending 3 -> must record 321 (not 123)!
    // Checked inside a helper block (if true { ... }) so defers run before returning `trace - 279` == 42!
    let program = Program {
        types: vec![TypeDefinition::Cell {
            inner: I32,
            kind: CellKind::Copy,
        }],
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind(
                    "trace",
                    cell_ty,
                    e(ExpressionKind::CellNew {
                        value_type: cell_ty,
                        value: Box::new(i32_lit(0)),
                    }),
                ),
                Statement::If {
                    condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
                    then_body: vec![
                        Statement::Defer {
                            body: vec![append_digit(1)],
                        },
                        Statement::Defer {
                            body: vec![append_digit(2)],
                        },
                        append_digit(3),
                    ],
                    else_body: vec![],
                },
                // 321 - 279 = 42
                ret(e(ExpressionKind::Binary {
                    op: BinaryOp::Subtract,
                    left: Box::new(cell_get()),
                    right: Box::new(i32_lit(279)),
                })),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };

    let (src, code) = compile_and_run(&program, "defer_lifo");
    assert!(src.contains("__UastDefer"));
    assert_eq!(code, 42);

    // A defer mutating a plain local variable that is also used later in the block
    // must be declined cleanly rather than emitting broken Rust.
    let conflicting = Program {
        functions: vec![Function {
            name: "run".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind("x", I32, i32_lit(0)),
                Statement::Defer {
                    body: vec![Statement::Assign {
                        name: "x".into(),
                        value: i32_lit(1),
                        span: Span::EMPTY,
                    }],
                },
                ret(name("x")),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    conflicting.check().expect("checks semantically");
    let err =
        uast_rustgen::compile_program(&conflicting, &HashSet::new(), Some("run"), "defer_conflict")
            .expect_err("defer mutating plain local also read later must be declined");
    assert!(err.to_string().contains("defer mutates `x`"));
}

#[test]
fn rustgen_typed_try_matching_returns_and_finally() {
    let cell_ty = ValueType::Aggregate(TypeId(0));
    let shared_cell_ty = ValueType::Reference(TypeId(1));
    let bump = |n: i32| Statement::Evaluate {
        value: e(ExpressionKind::CellSet {
            cell: Box::new(name("fin")),
            value: Box::new(e(ExpressionKind::Binary {
                op: BinaryOp::Add,
                left: Box::new(e(ExpressionKind::CellGet {
                    cell: Box::new(name("fin")),
                })),
                right: Box::new(i32_lit(n)),
            })),
        }),
    };

    // Exercises all three TypedTry invariants in one compiled & executed binary:
    // 1. `early_return`: return 7 inside TypedTry with catch-all + finally updating shared cell (+3).
    //    Must run finally AND return 7 (not fall through to return 2!).
    // 2. `typed_dispatch`: inner try raises i32(20) with only Boolean handler + finally (+4);
    //    unmatched i32(20) propagates to outer try with Boolean handler first, i32 handler second.
    //    Must run inner finally (+4), skip both Boolean handlers, and bind 20 in outer i32 handler!
    // 3. `handler_raises`: try raises bool(true); bool handler raises i32(8); finally still runs (+5);
    //    outer try catches i32(8).
    // 4. `finally_overrides`: try returns 99, finally returns 10 -> must return 10!
    let program = Program {
        types: vec![
            TypeDefinition::Cell {
                inner: I32,
                kind: CellKind::Copy,
            },
            TypeDefinition::Access {
                target: cell_ty,
                hold: Hold::Shared { atomic: false },
                nullable: false,
            },
        ],
        functions: vec![
            Function {
                name: "early_return".into(),
                parameters: vec![Parameter::new("fin", shared_cell_ty, Span::EMPTY)],
                return_type: I32,
                body: vec![
                    Statement::TypedTry {
                        body: vec![ret(i32_lit(7))],
                        handlers: vec![TypedHandler {
                            exception_type: None,
                            name: None,
                            body: vec![ret(i32_lit(99))],
                        }],
                        finally_body: vec![bump(3)],
                    },
                    ret(i32_lit(2)),
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "finally_overrides".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    Statement::TypedTry {
                        body: vec![ret(i32_lit(99))],
                        handlers: vec![],
                        finally_body: vec![ret(i32_lit(10))],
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
                        "fin",
                        shared_cell_ty,
                        e(ExpressionKind::Share {
                            value_type: shared_cell_ty,
                            value: Box::new(e(ExpressionKind::CellNew {
                                value_type: cell_ty,
                                value: Box::new(i32_lit(0)),
                            })),
                        }),
                    ),
                    bind(
                        "a",
                        I32,
                        e(ExpressionKind::Call {
                            function: "early_return".into(),
                            arguments: vec![e(ExpressionKind::CloneRef {
                                reference: Box::new(name("fin")),
                            })],
                        }),
                    ),
                    // Inner try raises i32(20); Boolean handler doesn't match; finally bumps +4;
                    // outer try skips Boolean handler and catches i32(20).
                    bind("b", I32, i32_lit(0)),
                    Statement::TypedTry {
                        body: vec![Statement::TypedTry {
                            body: vec![Statement::TypedRaise { value: i32_lit(20) }],
                            handlers: vec![TypedHandler {
                                exception_type: Some(ValueType::Boolean),
                                name: Some("flag".into()),
                                body: vec![Statement::Assign {
                                    name: "b".into(),
                                    value: i32_lit(999),
                                    span: Span::EMPTY,
                                }],
                            }],
                            finally_body: vec![bump(4)],
                        }],
                        handlers: vec![
                            TypedHandler {
                                exception_type: Some(ValueType::Boolean),
                                name: None,
                                body: vec![Statement::Assign {
                                    name: "b".into(),
                                    value: i32_lit(888),
                                    span: Span::EMPTY,
                                }],
                            },
                            TypedHandler {
                                exception_type: Some(I32),
                                name: Some("v".into()),
                                body: vec![Statement::Assign {
                                    name: "b".into(),
                                    value: name("v"),
                                    span: Span::EMPTY,
                                }],
                            },
                        ],
                        finally_body: vec![],
                    },
                    // Handler itself raises i32(8); finally still bumps +5; outer catches i32(8).
                    bind("c", I32, i32_lit(0)),
                    Statement::TypedTry {
                        body: vec![Statement::TypedTry {
                            body: vec![Statement::TypedRaise {
                                value: e(ExpressionKind::Literal(Literal::Boolean(true))),
                            }],
                            handlers: vec![TypedHandler {
                                exception_type: Some(ValueType::Boolean),
                                name: None,
                                body: vec![Statement::TypedRaise { value: i32_lit(8) }],
                            }],
                            finally_body: vec![bump(5)],
                        }],
                        handlers: vec![TypedHandler {
                            exception_type: Some(I32),
                            name: Some("v".into()),
                            body: vec![Statement::Assign {
                                name: "c".into(),
                                value: name("v"),
                                span: Span::EMPTY,
                            }],
                        }],
                        finally_body: vec![],
                    },
                    bind(
                        "d",
                        I32,
                        e(ExpressionKind::Call {
                            function: "finally_overrides".into(),
                            arguments: vec![],
                        }),
                    ),
                    // a(7) + b(20) + c(8) + d(10) + fin(3 + 4 + 5) - 15 = 42
                    ret(e(ExpressionKind::Binary {
                        op: BinaryOp::Subtract,
                        left: Box::new(e(ExpressionKind::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(e(ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(name("a")),
                                    right: Box::new(name("b")),
                                })),
                                right: Box::new(e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(name("c")),
                                    right: Box::new(name("d")),
                                })),
                            })),
                            right: Box::new(e(ExpressionKind::CellGet {
                                cell: Box::new(name("fin")),
                            })),
                        })),
                        right: Box::new(i32_lit(15)),
                    })),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };

    let (_src, code) = compile_and_run(&program, "typed_try_full");
    assert_eq!(code, 42);
}
