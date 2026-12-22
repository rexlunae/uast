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
