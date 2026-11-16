//! Semantic programs over vectors, compiled to a Rust crate, built and run: each
//! lane-wise operator, a comparison's lane masks, and the conversions between
//! vectors and integers of the same width.
use std::collections::HashSet;
use std::{fs, path::Path, process::Command};
use uast_core::{ByteOrder, Span};
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Function, Global, Literal, Parameter, Program,
    Signedness, Statement, UnaryOp, ValueType,
};

const U32X4: ValueType = ValueType::Vector {
    lanes: 4,
    bits: 32,
    signedness: Signedness::Unsigned,
};
const I16X8: ValueType = ValueType::Vector {
    lanes: 8,
    bits: 16,
    signedness: Signedness::Signed,
};
const U8X16: ValueType = ValueType::Vector {
    lanes: 16,
    bits: 8,
    signedness: Signedness::Unsigned,
};
const U64X4: ValueType = ValueType::Vector {
    lanes: 4,
    bits: 64,
    signedness: Signedness::Unsigned,
};
const U128X1: ValueType = ValueType::Vector {
    lanes: 1,
    bits: 128,
    signedness: Signedness::Unsigned,
};
const U64: ValueType = ValueType::Fixed {
    bits: 64,
    signedness: Signedness::Unsigned,
};
const U128: ValueType = ValueType::Fixed {
    bits: 128,
    signedness: Signedness::Unsigned,
};
const U32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Unsigned,
};

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn name(n: &str) -> Expression {
    e(K::Name(n.into()))
}

fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    e(K::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn convert(to: ValueType, value: Expression) -> Expression {
    e(K::Convert {
        to,
        value: Box::new(value),
    })
}

fn slot_address() -> Expression {
    place("slot")
}

fn place(root: &str) -> Expression {
    e(K::Address(uast_semantic::Place {
        root: root.into(),
        path: vec![],
    }))
}

fn fixed(value: u128, bits: u16) -> Expression {
    e(K::Literal(Literal::Fixed {
        value: value.to_string(),
        bits,
        signedness: Signedness::Unsigned,
    }))
}

/// `fn name(a: u128, b: u128) -> u128 { return convert(body(a as vector, b as vector)) }`
fn function(
    function_name: &str,
    vector: ValueType,
    body: impl Fn(Expression, Expression) -> Expression,
) -> Function {
    let a = convert(vector, name("a"));
    let b = convert(vector, name("b"));
    let result = body(a, b);
    Function {
        name: function_name.into(),
        parameters: vec![
            Parameter::new("a", U128, Span::EMPTY),
            Parameter::new("b", U128, Span::EMPTY),
        ],
        return_type: U128,
        body: vec![Statement::Return {
            value: convert(U128, result),
        }],
        span: Span::EMPTY,
    }
}

#[test]
fn vectors_run_lane_by_lane() {
    run_with(uast_rustgen::SimdBackend::Wide);
}

#[test]
fn vectors_run_lane_by_lane_through_fearless_simd() {
    run_with(uast_rustgen::SimdBackend::FearlessSimd);
}

/// Builds and runs the crate with its vectors going through `simd`.
fn run_with(simd: uast_rustgen::SimdBackend) {
    let lanes = |op| move |a, b| binary(op, a, b);
    let mut functions = vec![
        function("add32", U32X4, lanes(BinaryOp::Add)),
        function("sub16", I16X8, lanes(BinaryOp::Subtract)),
        function("mul16", I16X8, lanes(BinaryOp::Multiply)),
        function("xor8", U8X16, lanes(BinaryOp::BitXor)),
        // Forty conversions deep, back and forth: each operand is lowered once,
        // not once per conversion around it.
        function("deep", U32X4, |a, _| {
            (0..20).fold(a, |x, _| convert(U32X4, convert(U128, x)))
        }),
        function("eq32", U32X4, lanes(BinaryOp::Equal)),
        function("gt16", I16X8, lanes(BinaryOp::Greater)),
        function("shl_each32", U32X4, |a, b| {
            let amounts = binary(
                BinaryOp::BitAnd,
                b,
                convert(U32X4, fixed(0x1f_0000001f_0000001f_0000001f, 128)),
            );
            binary(BinaryOp::ShiftLeft, a, amounts)
        }),
        function("sar_all16", I16X8, |a, _| {
            binary(BinaryOp::ShiftRight, a, fixed(3, 32))
        }),
        function("not_neg32", U32X4, |a, _| {
            let negated = e(K::Unary {
                op: UnaryOp::Negate,
                operand: Box::new(a),
            });
            e(K::Unary {
                op: UnaryOp::BitNot,
                operand: Box::new(negated),
            })
        }),
    ];
    // A lane read out, and a vector built from lanes.
    functions.push(Function {
        name: "lane2".into(),
        parameters: vec![Parameter::new("a", U128, Span::EMPTY)],
        return_type: U32,
        body: vec![Statement::Return {
            value: e(K::Index {
                value: Box::new(convert(U32X4, name("a"))),
                index: Box::new(fixed(2, 32)),
            }),
        }],
        span: Span::EMPTY,
    });
    functions.push(Function {
        name: "build".into(),
        parameters: vec![Parameter::new("x", U32, Span::EMPTY)],
        return_type: U128,
        body: vec![Statement::Return {
            value: convert(
                U128,
                e(K::Array {
                    value_type: U32X4,
                    elements: vec![(1, name("x")), (3, fixed(7, 32))],
                }),
            ),
        }],
        span: Span::EMPTY,
    });
    // A vector through memory.
    functions.push(Function {
        name: "round_trip".into(),
        parameters: vec![Parameter::new("a", U128, Span::EMPTY)],
        return_type: U128,
        body: vec![
            Statement::Let {
                name: "slot".into(),
                value_type: None,
                value: convert(U32X4, name("a")),
                span: Span::EMPTY,
            },
            Statement::Return {
                value: convert(
                    U128,
                    e(K::Load {
                        value_type: U32X4,
                        address: Box::new(e(K::Address(uast_semantic::Place {
                            root: "slot".into(),
                            path: vec![],
                        }))),
                        order: Some(ByteOrder::Little),
                    }),
                ),
            },
        ],
        span: Span::EMPTY,
    });
    // A vector stored through memory.
    functions.push(Function {
        name: "store_twice".into(),
        parameters: vec![Parameter::new("a", U128, Span::EMPTY)],
        return_type: U128,
        body: vec![
            Statement::Let {
                name: "slot".into(),
                value_type: None,
                value: convert(U32X4, fixed(0, 128)),
                span: Span::EMPTY,
            },
            Statement::Store {
                address: slot_address(),
                value: binary(
                    BinaryOp::Add,
                    convert(U32X4, name("a")),
                    convert(U32X4, name("a")),
                ),
                order: Some(ByteOrder::Little),
            },
            Statement::Return {
                value: convert(
                    U128,
                    e(K::Load {
                        value_type: U32X4,
                        address: Box::new(slot_address()),
                        order: Some(ByteOrder::Little),
                    }),
                ),
            },
        ],
        span: Span::EMPTY,
    });
    // A store whose address names the lowering's own temporaries.
    functions.push(Function {
        name: "shadowed".into(),
        parameters: vec![Parameter::new("a", U128, Span::EMPTY)],
        return_type: U128,
        body: vec![
            Statement::Let {
                name: "vector_bytes".into(),
                value_type: None,
                value: convert(U32X4, fixed(0, 128)),
                span: Span::EMPTY,
            },
            Statement::Store {
                address: place("vector_bytes"),
                value: convert(U32X4, name("a")),
                order: Some(ByteOrder::Little),
            },
            Statement::Return {
                value: convert(
                    U128,
                    e(K::Load {
                        value_type: U32X4,
                        address: Box::new(place("vector_bytes")),
                        order: Some(ByteOrder::Little),
                    }),
                ),
            },
        ],
        span: Span::EMPTY,
    });
    // A global spelled like the lowering's temporaries, renamed in Rust because
    // a parameter elsewhere takes its name, read as the right operand.
    functions.push(Function {
        name: "uses_the_name".into(),
        parameters: vec![Parameter::new("vector_a", U128, Span::EMPTY)],
        return_type: U128,
        body: vec![Statement::Return {
            value: name("vector_a"),
        }],
        span: Span::EMPTY,
    });
    functions.push(Function {
        name: "renamed_global".into(),
        parameters: vec![Parameter::new("a", U128, Span::EMPTY)],
        return_type: U128,
        body: vec![Statement::Return {
            value: convert(
                U128,
                binary(BinaryOp::Add, convert(U32X4, name("a")), name("vector_a")),
            ),
        }],
        span: Span::EMPTY,
    });
    // A vector of one 128-bit lane through memory.
    functions.push(Function {
        name: "wide_lane_memory".into(),
        parameters: vec![Parameter::new("a", U128, Span::EMPTY)],
        return_type: U128,
        body: vec![
            Statement::Let {
                name: "slot".into(),
                value_type: None,
                value: convert(U128X1, name("a")),
                span: Span::EMPTY,
            },
            Statement::Return {
                value: convert(
                    U128,
                    e(K::Load {
                        value_type: U128X1,
                        address: Box::new(e(K::Address(uast_semantic::Place {
                            root: "slot".into(),
                            path: vec![],
                        }))),
                        order: Some(ByteOrder::Little),
                    }),
                ),
            },
        ],
        span: Span::EMPTY,
    });
    functions.push(Function {
        name: "wide_lane3".into(),
        parameters: vec![],
        return_type: U64,
        body: vec![Statement::Return {
            value: e(K::Index {
                value: Box::new(name("WIDE")),
                index: Box::new(fixed(3, 32)),
            }),
        }],
        span: Span::EMPTY,
    });
    // Vector globals start from constants a `static` can hold.
    for (function, global) in [
        ("counting", "COUNTING"),
        ("signed", "SIGNED"),
        ("none", "NONE"),
        ("minus_two", "MINUS_TWO"),
        ("one_lane", "ONE_LANE"),
        ("lane_array", "LANE_ARRAY"),
    ] {
        functions.push(Function {
            name: function.into(),
            parameters: vec![],
            return_type: U128,
            body: vec![Statement::Return {
                value: convert(U128, name(global)),
            }],
            span: Span::EMPTY,
        });
    }
    let globals = vec![
        Global {
            name: "COUNTING".into(),
            value_type: U32X4,
            value: convert(U32X4, fixed(0x4_00000003_00000002_00000001, 128)),
            span: Span::EMPTY,
            constant: false,
        },
        Global {
            name: "SIGNED".into(),
            value_type: I16X8,
            value: e(K::Array {
                value_type: I16X8,
                elements: vec![
                    (
                        0,
                        e(K::Literal(Literal::Fixed {
                            value: "-2".into(),
                            bits: 16,
                            signedness: Signedness::Signed,
                        })),
                    ),
                    (
                        7,
                        e(K::Literal(Literal::Fixed {
                            value: "5".into(),
                            bits: 16,
                            signedness: Signedness::Signed,
                        })),
                    ),
                ],
            }),
            span: Span::EMPTY,
            constant: false,
        },
        // 2^200 + 3, at 256 bits.
        Global {
            name: "WIDE".into(),
            value_type: U64X4,
            value: convert(
                U64X4,
                e(K::Literal(Literal::Fixed {
                    value: "1606938044258990275541962092341162602522202993782792835301379".into(),
                    bits: 256,
                    signedness: Signedness::Unsigned,
                })),
            ),
            span: Span::EMPTY,
            constant: false,
        },
        Global {
            name: "MINUS_TWO".into(),
            value_type: I16X8,
            value: convert(
                I16X8,
                e(K::Literal(Literal::Fixed {
                    value: "-2".into(),
                    bits: 128,
                    signedness: Signedness::Signed,
                })),
            ),
            span: Span::EMPTY,
            constant: false,
        },
        // Lanes wider than 64 bits keep their high half: 2^64 + 7, from an
        // integer and from an array of lanes.
        Global {
            name: "ONE_LANE".into(),
            value_type: U128X1,
            value: convert(U128X1, fixed((1 << 64) + 7, 128)),
            span: Span::EMPTY,
            constant: false,
        },
        Global {
            name: "LANE_ARRAY".into(),
            value_type: U128X1,
            value: e(K::Array {
                value_type: U128X1,
                elements: vec![(0, fixed((1 << 64) + 7, 128))],
            }),
            span: Span::EMPTY,
            constant: false,
        },
        Global {
            name: "vector_a".into(),
            value_type: U32X4,
            value: convert(U32X4, fixed(0x4_00000003_00000002_00000001, 128)),
            span: Span::EMPTY,
            constant: false,
        },
        Global {
            name: "NONE".into(),
            value_type: U8X16,
            value: e(K::Zero(U8X16)),
            span: Span::EMPTY,
            constant: false,
        },
    ];
    let program = Program {
        functions,
        body: vec![],
        declarations: vec![],
        types: vec![],
        globals,
        ..Program::default()
    };
    if let Err(errors) = program.check() {
        panic!("{errors:?}");
    }
    let exported: HashSet<String> = program.functions.iter().map(|f| f.name.clone()).collect();
    let tree =
        uast_rustgen::compile_program_with(&program, &exported, None, "vectors", simd).unwrap();
    let files = uast_rustgen::render_crate(&tree).unwrap();
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}-{simd:?}", "uast-rustgen-vectors"));
    let _ = fs::remove_dir_all(&dir);
    for (path, contents) in &files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        fs::write(target, contents).unwrap();
    }
    let lib = &files.iter().find(|(p, _)| p == "src/lib.rs").unwrap().1;
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/run.rs"),
        r#"
use vectors::*;

fn u32s(x: u128) -> [u32; 4] {
    std::array::from_fn(|i| (x >> (32 * i)) as u32)
}
fn from_u32s(v: [u32; 4]) -> u128 {
    v.iter().enumerate().map(|(i, &l)| u128::from(l) << (32 * i)).sum()
}
fn i16s(x: u128) -> [i16; 8] {
    std::array::from_fn(|i| (x >> (16 * i)) as u16 as i16)
}
fn from_i16s(v: [i16; 8]) -> u128 {
    v.iter().enumerate().map(|(i, &l)| u128::from(l as u16) << (16 * i)).sum()
}

#[test]
fn runs() {
    let inputs: [u128; 4] = [
        0,
        u128::MAX,
        0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
        0x8000_0001_7fff_ffff_0000_ffff_ffff_0000,
    ];
    for &a in &inputs {
        for &b in &inputs {
            let (x, y) = (u32s(a), u32s(b));
            let (p, q) = (i16s(a), i16s(b));
            unsafe {
                assert_eq!(add32(a, b), from_u32s(std::array::from_fn(|i| x[i].wrapping_add(y[i]))));
                assert_eq!(sub16(a, b), from_i16s(std::array::from_fn(|i| p[i].wrapping_sub(q[i]))));
                assert_eq!(mul16(a, b), from_i16s(std::array::from_fn(|i| p[i].wrapping_mul(q[i]))));
                assert_eq!(xor8(a, b), a ^ b);
                assert_eq!(deep(a, b), a);
                assert_eq!(eq32(a, b), from_u32s(std::array::from_fn(|i| if x[i] == y[i] { !0 } else { 0 })));
                assert_eq!(gt16(a, b), from_i16s(std::array::from_fn(|i| if p[i] > q[i] { -1 } else { 0 })));
                assert_eq!(shl_each32(a, b), from_u32s(std::array::from_fn(|i| x[i] << (y[i] & 31))));
                assert_eq!(sar_all16(a, b), from_i16s(std::array::from_fn(|i| p[i] >> 3)));
                assert_eq!(not_neg32(a, b), from_u32s(std::array::from_fn(|i| !x[i].wrapping_neg())));
                assert_eq!(lane2(a), x[2]);
                assert_eq!(round_trip(a), a);
                assert_eq!(shadowed(a), a);
                assert_eq!(uses_the_name(a), a);
                assert_eq!(renamed_global(a), from_u32s(std::array::from_fn(|i| x[i].wrapping_add(i as u32 + 1))));
                assert_eq!(wide_lane_memory(a), a);
                assert_eq!(store_twice(a), from_u32s(std::array::from_fn(|i| x[i].wrapping_add(x[i]))));
            }
        }
    }
    unsafe {
        assert_eq!(build(5), from_u32s([0, 5, 0, 7]));
        assert_eq!(counting(), from_u32s([1, 2, 3, 4]));
        assert_eq!(signed(), from_i16s([-2, 0, 0, 0, 0, 0, 0, 5]));
        assert_eq!(none(), 0);
        assert_eq!(wide_lane3(), 1 << 8);
        assert_eq!(minus_two(), u128::MAX - 1);
        assert_eq!(one_lane(), (1 << 64) + 7);
        assert_eq!(lane_array(), (1 << 64) + 7);
    }
}
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO"))
        .args(["test", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}\n{lib}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
