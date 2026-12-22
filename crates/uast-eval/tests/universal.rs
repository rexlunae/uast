//! End-to-end execution tests in `uast-eval` for Specification 0007 constructs.

use uast_core::Span;
use uast_eval::{BareHost, Interpreter, Value};
use uast_semantic::*;

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn int(v: i64) -> Expression {
    e(ExpressionKind::Literal(Literal::Integer(v.to_string())))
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

fn run_fn(mut program: Program, fn_name: &str) -> Value {
    program.body.push(Statement::Let {
        name: "__result".into(),
        value_type: None,
        value: e(ExpressionKind::Call {
            function: fn_name.into(),
            arguments: vec![],
        }),
        span: Span::EMPTY,
    });
    let mut interp = Interpreter::new(BareHost);
    let module = interp.run(program).expect("program runs");
    interp
        .member(&module, "__result")
        .expect("__result is bound in module")
}

#[test]
fn eval_enum_optional_match_and_checked_arithmetic() {
    let shape_ty = ValueType::Aggregate(TypeId(0));
    let opt_i32 = ValueType::Aggregate(TypeId(1));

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
        ],
        functions: vec![Function {
            name: "test".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind(
                    "r",
                    shape_ty,
                    e(ExpressionKind::Variant {
                        value_type: shape_ty,
                        variant: "Rect".into(),
                        fields: vec![("w".into(), i32_lit(6)), ("h".into(), i32_lit(7))],
                    }),
                ),
                bind("area", I32, i32_lit(0)),
                Statement::Match {
                    scrutinee: name("r"),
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
                // Checked addition returns Some(45)
                bind(
                    "sum",
                    opt_i32,
                    e(ExpressionKind::CheckedBinary {
                        op: BinaryOp::Add,
                        left: Box::new(name("area")),
                        right: Box::new(i32_lit(3)),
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
                            body: vec![ret(i32_lit(-1))],
                        },
                    ],
                },
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };

    program.check().expect("checks");
    assert!(matches!(run_fn(program, "test"), Value::Int(45)));
}

#[test]
fn eval_defer_lifo_and_typed_try_raise() {
    let program = Program {
        functions: vec![Function {
            name: "test".into(),
            parameters: vec![],
            return_type: ValueType::Integer,
            body: vec![
                bind("trace", ValueType::Integer, int(0)),
                Statement::TypedTry {
                    body: vec![
                        Statement::Defer {
                            body: vec![Statement::Assign {
                                name: "trace".into(),
                                value: e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(e(ExpressionKind::Binary {
                                        op: BinaryOp::Multiply,
                                        left: Box::new(name("trace")),
                                        right: Box::new(int(10)),
                                    })),
                                    right: Box::new(int(1)),
                                }),
                                span: Span::EMPTY,
                            }],
                        },
                        Statement::Defer {
                            body: vec![Statement::Assign {
                                name: "trace".into(),
                                value: e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(e(ExpressionKind::Binary {
                                        op: BinaryOp::Multiply,
                                        left: Box::new(name("trace")),
                                        right: Box::new(int(10)),
                                    })),
                                    right: Box::new(int(2)),
                                }),
                                span: Span::EMPTY,
                            }],
                        },
                        Statement::TypedRaise { value: int(9) },
                    ],
                    handlers: vec![TypedHandler {
                        exception_type: Some(ValueType::Integer),
                        name: Some("err".into()),
                        body: vec![Statement::Assign {
                            name: "trace".into(),
                            value: e(ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(e(ExpressionKind::Binary {
                                    op: BinaryOp::Multiply,
                                    left: Box::new(name("trace")),
                                    right: Box::new(int(10)),
                                })),
                                right: Box::new(name("err")),
                            }),
                            span: Span::EMPTY,
                        }],
                    }],
                    finally_body: vec![Statement::Assign {
                        name: "trace".into(),
                        value: e(ExpressionKind::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(e(ExpressionKind::Binary {
                                op: BinaryOp::Multiply,
                                left: Box::new(name("trace")),
                                right: Box::new(int(10)),
                            })),
                            right: Box::new(int(5)),
                        }),
                        span: Span::EMPTY,
                    }],
                },
                ret(name("trace")),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };

    program.check().expect("checks");
    // Expected order: defer 2 -> defer 1 -> catch(9) -> finally(5) => 2195
    assert!(matches!(run_fn(program, "test"), Value::Int(2195)));
}

#[test]
fn eval_shared_cell_map_set_channel_and_spawn_join() {
    let cell_ty = ValueType::Aggregate(TypeId(0));
    let shared_cell = ValueType::Reference(TypeId(1));
    let map_ty = ValueType::Aggregate(TypeId(2));
    let opt_i32 = ValueType::Aggregate(TypeId(3));
    let chan_ty = ValueType::Aggregate(TypeId(4));
    let fn_ty = ValueType::Aggregate(TypeId(5));
    let handle_ty = ValueType::Aggregate(TypeId(6));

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
                key: ValueType::String,
                value: I32,
                ordered: true,
            },
            TypeDefinition::Optional { value: I32 },
            TypeDefinition::Channel {
                element: I32,
                capacity: None,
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
        functions: vec![
            Function {
                name: "compute".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![ret(i32_lit(100))],
                span: Span::EMPTY,
            },
            Function {
                name: "test".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    // Shared cell mutation visible across cloned handles
                    bind(
                        "c1",
                        shared_cell,
                        e(ExpressionKind::Share {
                            value: Box::new(e(ExpressionKind::CellNew {
                                value: Box::new(i32_lit(1)),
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
                            value: Box::new(i32_lit(20)),
                        }),
                    },
                    // Typed map insert + get
                    bind(
                        "m",
                        map_ty,
                        e(ExpressionKind::TypedMap {
                            value_type: map_ty,
                            entries: vec![],
                        }),
                    ),
                    Statement::MapInsert {
                        map: name("m"),
                        key: e(ExpressionKind::Literal(Literal::String("k".into()))),
                        value: e(ExpressionKind::CellGet {
                            cell: Box::new(name("c1")),
                        }),
                    },
                    // Channel send + receive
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
                            value: Box::new(i32_lit(5)),
                        }),
                    },
                    bind(
                        "msg",
                        opt_i32,
                        e(ExpressionKind::Receive {
                            channel: Box::new(name("ch")),
                            result_type: opt_i32,
                        }),
                    ),
                    bind("from_ch", I32, i32_lit(0)),
                    Statement::Match {
                        scrutinee: name("msg"),
                        arms: vec![
                            MatchArm {
                                pattern: Pattern::Some(Box::new(Pattern::Binding("v".into()))),
                                guard: None,
                                body: vec![Statement::Assign {
                                    name: "from_ch".into(),
                                    value: name("v"),
                                    span: Span::EMPTY,
                                }],
                            },
                            MatchArm {
                                pattern: Pattern::None,
                                guard: None,
                                body: vec![],
                            },
                        ],
                    },
                    // Spawn + Join
                    bind(
                        "h",
                        handle_ty,
                        e(ExpressionKind::Spawn {
                            callee: Box::new(e(ExpressionKind::Closure {
                                function: "compute".into(),
                                value_type: fn_ty,
                                captures: vec![],
                            })),
                            arguments: vec![],
                            result_type: handle_ty,
                        }),
                    ),
                    bind(
                        "from_task",
                        I32,
                        e(ExpressionKind::Join {
                            handle: Box::new(name("h")),
                        }),
                    ),
                    bind(
                        "from_map",
                        opt_i32,
                        e(ExpressionKind::MapGet {
                            map: Box::new(name("m")),
                            key: Box::new(e(ExpressionKind::Literal(Literal::String("k".into())))),
                            result_type: opt_i32,
                        }),
                    ),
                    Statement::Match {
                        scrutinee: name("from_map"),
                        arms: vec![
                            MatchArm {
                                pattern: Pattern::Some(Box::new(Pattern::Binding("v".into()))),
                                guard: None,
                                body: vec![ret(e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(e(ExpressionKind::Binary {
                                        op: BinaryOp::Add,
                                        left: Box::new(name("v")),
                                        right: Box::new(name("from_ch")),
                                    })),
                                    right: Box::new(name("from_task")),
                                }))],
                            },
                            MatchArm {
                                pattern: Pattern::None,
                                guard: None,
                                body: vec![ret(i32_lit(-1))],
                            },
                        ],
                    },
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };

    program.check().expect("checks");
    // 20 (cell via map) + 5 (channel) + 100 (spawn/join) = 125
    assert!(matches!(run_fn(program, "test"), Value::Int(125)));
}

#[test]
fn eval_fixed_width_checked_arithmetic_and_div_by_zero() {
    let opt_i32 = ValueType::Aggregate(TypeId(0));
    let u8_ty = ValueType::Fixed {
        bits: 8,
        signedness: Signedness::Unsigned,
    };
    let opt_u8 = ValueType::Aggregate(TypeId(1));
    let i128_ty = ValueType::Fixed {
        bits: 128,
        signedness: Signedness::Signed,
    };
    let opt_i128 = ValueType::Aggregate(TypeId(2));

    let u8_lit = |n: u8| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: n.to_string(),
            bits: 8,
            signedness: Signedness::Unsigned,
        }))
    };
    let i128_lit = |n: i128| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: n.to_string(),
            bits: 128,
            signedness: Signedness::Signed,
        }))
    };

    // 1. i32::MAX + 1 checked -> None; wrapping -> i32::MIN; saturating -> i32::MAX.
    //    u8::MAX + 1 checked -> None; wrapping -> 0; saturating -> 255.
    //    i128 upper bits preserved: (1 << 100) + (1 << 100) == (1 << 101).
    //    i32::MIN checked unary negate -> None.
    let program = Program {
        types: vec![
            TypeDefinition::Optional { value: I32 },
            TypeDefinition::Optional { value: u8_ty },
            TypeDefinition::Optional { value: i128_ty },
        ],
        functions: vec![Function {
            name: "test".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                bind("score", I32, i32_lit(0)),
                // Checked i32::MAX + 1 must be None!
                bind(
                    "c32",
                    opt_i32,
                    e(ExpressionKind::CheckedBinary {
                        op: BinaryOp::Add,
                        left: Box::new(i32_lit(i32::MAX)),
                        right: Box::new(i32_lit(1)),
                        mode: ArithmeticMode::Checked,
                        result_type: Some(opt_i32),
                    }),
                ),
                Statement::Match {
                    scrutinee: name("c32"),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::None,
                            guard: None,
                            body: vec![Statement::Assign {
                                name: "score".into(),
                                value: e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(name("score")),
                                    right: Box::new(i32_lit(1)),
                                }),
                                span: Span::EMPTY,
                            }],
                        },
                        MatchArm {
                            pattern: Pattern::Some(Box::new(Pattern::Wildcard)),
                            guard: None,
                            body: vec![],
                        },
                    ],
                },
                // Checked u8::MAX + 1 must be None!
                bind(
                    "cu8",
                    opt_u8,
                    e(ExpressionKind::CheckedBinary {
                        op: BinaryOp::Add,
                        left: Box::new(u8_lit(255)),
                        right: Box::new(u8_lit(1)),
                        mode: ArithmeticMode::Checked,
                        result_type: Some(opt_u8),
                    }),
                ),
                Statement::Match {
                    scrutinee: name("cu8"),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::None,
                            guard: None,
                            body: vec![Statement::Assign {
                                name: "score".into(),
                                value: e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(name("score")),
                                    right: Box::new(i32_lit(2)),
                                }),
                                span: Span::EMPTY,
                            }],
                        },
                        MatchArm {
                            pattern: Pattern::Some(Box::new(Pattern::Wildcard)),
                            guard: None,
                            body: vec![],
                        },
                    ],
                },
                // Saturating u8(250) + u8(20) == 255.
                bind(
                    "su8",
                    u8_ty,
                    e(ExpressionKind::CheckedBinary {
                        op: BinaryOp::Add,
                        left: Box::new(u8_lit(250)),
                        right: Box::new(u8_lit(20)),
                        mode: ArithmeticMode::Saturating,
                        result_type: None,
                    }),
                ),
                Statement::If {
                    condition: e(ExpressionKind::Binary {
                        op: BinaryOp::Equal,
                        left: Box::new(name("su8")),
                        right: Box::new(u8_lit(255)),
                    }),
                    then_body: vec![Statement::Assign {
                        name: "score".into(),
                        value: e(ExpressionKind::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(name("score")),
                            right: Box::new(i32_lit(4)),
                        }),
                        span: Span::EMPTY,
                    }],
                    else_body: vec![],
                },
                // 128-bit arithmetic keeps upper bits intact.
                bind(
                    "big",
                    i128_ty,
                    e(ExpressionKind::CheckedBinary {
                        op: BinaryOp::Add,
                        left: Box::new(i128_lit(1i128 << 100)),
                        right: Box::new(i128_lit(1i128 << 100)),
                        mode: ArithmeticMode::Wrapping,
                        result_type: None,
                    }),
                ),
                Statement::If {
                    condition: e(ExpressionKind::Binary {
                        op: BinaryOp::Equal,
                        left: Box::new(name("big")),
                        right: Box::new(i128_lit(1i128 << 101)),
                    }),
                    then_body: vec![Statement::Assign {
                        name: "score".into(),
                        value: e(ExpressionKind::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(name("score")),
                            right: Box::new(i32_lit(8)),
                        }),
                        span: Span::EMPTY,
                    }],
                    else_body: vec![],
                },
                // Checked i32::MIN unary negate must be None.
                bind(
                    "neg32",
                    opt_i32,
                    e(ExpressionKind::CheckedUnary {
                        op: uast_semantic::UnaryOp::Negate,
                        operand: Box::new(i32_lit(i32::MIN)),
                        mode: ArithmeticMode::Checked,
                        result_type: Some(opt_i32),
                    }),
                ),
                Statement::Match {
                    scrutinee: name("neg32"),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::None,
                            guard: None,
                            body: vec![Statement::Assign {
                                name: "score".into(),
                                value: e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(name("score")),
                                    right: Box::new(i32_lit(16)),
                                }),
                                span: Span::EMPTY,
                            }],
                        },
                        MatchArm {
                            pattern: Pattern::Some(Box::new(Pattern::Wildcard)),
                            guard: None,
                            body: vec![],
                        },
                    ],
                },
                // Checked i128::MAX + 1 must be None.
                bind(
                    "c128",
                    opt_i128,
                    e(ExpressionKind::CheckedBinary {
                        op: BinaryOp::Add,
                        left: Box::new(i128_lit(i128::MAX)),
                        right: Box::new(i128_lit(1)),
                        mode: ArithmeticMode::Checked,
                        result_type: Some(opt_i128),
                    }),
                ),
                Statement::Match {
                    scrutinee: name("c128"),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::None,
                            guard: None,
                            body: vec![Statement::Assign {
                                name: "score".into(),
                                value: e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(name("score")),
                                    right: Box::new(i32_lit(32)),
                                }),
                                span: Span::EMPTY,
                            }],
                        },
                        MatchArm {
                            pattern: Pattern::Some(Box::new(Pattern::Wildcard)),
                            guard: None,
                            body: vec![],
                        },
                    ],
                },
                ret(name("score")),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    program.check().expect("checks");
    assert!(matches!(run_fn(program, "test"), Value::Int(63)));

    // 2. Saturating division by zero returns ZeroDivision error (does not panic!).
    let mut div_zero = Program {
        functions: vec![Function {
            name: "test".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![ret(e(ExpressionKind::CheckedBinary {
                op: BinaryOp::Divide,
                left: Box::new(i32_lit(10)),
                right: Box::new(i32_lit(0)),
                mode: ArithmeticMode::Saturating,
                result_type: None,
            }))],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    div_zero.check().expect("checks");
    div_zero.body.push(Statement::Evaluate {
        value: e(ExpressionKind::Call {
            function: "test".into(),
            arguments: vec![],
        }),
    });
    let mut interp = Interpreter::new(BareHost);
    let err = interp
        .run(div_zero)
        .expect_err("saturating division by zero must error cleanly");
    assert_eq!(err.kind, Some(uast_eval::ErrorKind::ZeroDivision));
}

#[test]
fn eval_select_receive_can_send_back_and_typed_try_matches_types() {
    let ch_ty = ValueType::Aggregate(TypeId(0));
    let opt_i32 = ValueType::Aggregate(TypeId(1));
    let program = Program {
        types: vec![
            TypeDefinition::Channel {
                element: I32,
                capacity: Some(4),
            },
            TypeDefinition::Optional { value: I32 },
        ],
        functions: vec![Function {
            name: "test".into(),
            parameters: vec![],
            return_type: I32,
            body: vec![
                // Select receive arm sends back to the same channel without RefCell panic.
                bind(
                    "ch",
                    ch_ty,
                    e(ExpressionKind::ChannelNew { value_type: ch_ty }),
                ),
                Statement::Evaluate {
                    value: e(ExpressionKind::Send {
                        channel: Box::new(name("ch")),
                        value: Box::new(i32_lit(10)),
                    }),
                },
                Statement::Select {
                    arms: vec![SelectArm {
                        channel: name("ch"),
                        binding: Some("msg".into()),
                        send_value: None,
                        body: vec![Statement::Evaluate {
                            value: e(ExpressionKind::Send {
                                channel: Box::new(name("ch")),
                                value: Box::new(e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(name("msg")),
                                    right: Box::new(i32_lit(5)),
                                })),
                            }),
                        }],
                    }],
                    default_body: None,
                },
                bind("from_ch", I32, i32_lit(0)),
                bind(
                    "from_ch_opt",
                    opt_i32,
                    e(ExpressionKind::Receive {
                        channel: Box::new(name("ch")),
                        result_type: opt_i32,
                    }),
                ),
                Statement::Match {
                    scrutinee: name("from_ch_opt"),
                    arms: vec![
                        MatchArm {
                            pattern: Pattern::Some(Box::new(Pattern::Binding("v".into()))),
                            guard: None,
                            body: vec![Statement::Assign {
                                name: "from_ch".into(),
                                value: name("v"),
                                span: Span::EMPTY,
                            }],
                        },
                        MatchArm {
                            pattern: Pattern::None,
                            guard: None,
                            body: vec![],
                        },
                    ],
                },
                // TypedTry: outer catches I32; inner has ONLY Boolean handler + finally.
                // Raising I32(20) must NOT enter Boolean handler, MUST run finally (+7),
                // and MUST propagate I32(20) to outer handler!
                bind("fin", I32, i32_lit(0)),
                bind("caught", I32, i32_lit(0)),
                Statement::TypedTry {
                    body: vec![Statement::TypedTry {
                        body: vec![Statement::TypedRaise { value: i32_lit(20) }],
                        handlers: vec![TypedHandler {
                            exception_type: Some(ValueType::Boolean),
                            name: Some("b".into()),
                            body: vec![Statement::Assign {
                                name: "caught".into(),
                                value: i32_lit(999),
                                span: Span::EMPTY,
                            }],
                        }],
                        finally_body: vec![Statement::Assign {
                            name: "fin".into(),
                            value: i32_lit(7),
                            span: Span::EMPTY,
                        }],
                    }],
                    handlers: vec![
                        TypedHandler {
                            exception_type: Some(ValueType::Boolean),
                            name: None,
                            body: vec![Statement::Assign {
                                name: "caught".into(),
                                value: i32_lit(888),
                                span: Span::EMPTY,
                            }],
                        },
                        TypedHandler {
                            exception_type: Some(I32),
                            name: Some("code".into()),
                            body: vec![Statement::Assign {
                                name: "caught".into(),
                                value: name("code"),
                                span: Span::EMPTY,
                            }],
                        },
                    ],
                    finally_body: vec![],
                },
                // 15 (select roundtrip) + 20 (caught I32) + 7 (inner finally) = 42
                ret(e(ExpressionKind::Binary {
                    op: BinaryOp::Add,
                    left: Box::new(e(ExpressionKind::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(name("from_ch")),
                        right: Box::new(name("caught")),
                    })),
                    right: Box::new(name("fin")),
                })),
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };

    program.check().expect("checks");
    assert!(matches!(run_fn(program, "test"), Value::Int(42)));
}

#[test]
fn eval_defer_width_cell_exceptions_shifts_channels_decimal_isinstance_and_generators() {
    let i64_ty = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Signed,
    };
    let u8_ty = ValueType::Fixed {
        bits: 8,
        signedness: Signedness::Unsigned,
    };
    let i8_ty = ValueType::Fixed {
        bits: 8,
        signedness: Signedness::Signed,
    };
    let i16_ty = ValueType::Fixed {
        bits: 16,
        signedness: Signedness::Signed,
    };

    // 1. Top-level defer whose ONLY fixed-width expression is wrapping i64::MAX + 1 -> i64::MIN.
    let mut defer_prog = Program {
        body: vec![
            Statement::Let {
                name: "out".into(),
                value_type: None,
                value: int(0),
                span: Span::EMPTY,
            },
            Statement::Defer {
                body: vec![Statement::Assign {
                    name: "out".into(),
                    value: e(ExpressionKind::CheckedBinary {
                        op: BinaryOp::Add,
                        left: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                            value: i64::MAX.to_string(),
                            bits: 64,
                            signedness: Signedness::Signed,
                        }))),
                        right: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                            value: "1".into(),
                            bits: 64,
                            signedness: Signedness::Signed,
                        }))),
                        mode: ArithmeticMode::Wrapping,
                        result_type: None,
                    }),
                    span: Span::EMPTY,
                }],
            },
        ],
        ..Program::default()
    };
    let mut interp = Interpreter::new(BareHost);
    let module = interp.run(std::mem::take(&mut defer_prog)).expect("runs");
    assert!(matches!(
        interp.member(&module, "out").expect("out"),
        Value::Int(v) if v == i128::from(i64::MIN)
    ));

    // 2. CellGet checked negation of i64::MIN -> None; CellGet TypedRaise of i32 skips i16 handler;
    //    saturating shifts (128u8 << 1 == 255, 64i8 << 1 == 127, -65i8 << 1 == -128);
    //    IsInstance / Downcast mismatch returns false / None;
    //    Decimal 1.2 + 3.4 == 4.6;
    //    Generator yields 10, 12, 20 lazily into ForEach (sum = 42).
    let cell_i64 = ValueType::Aggregate(TypeId(0));
    let opt_i64 = ValueType::Aggregate(TypeId(1));
    let cell_i32 = ValueType::Aggregate(TypeId(2));
    let opt_str = ValueType::Aggregate(TypeId(3));
    let gen_ty = ValueType::Aggregate(TypeId(4));
    let dec_ty = ValueType::Decimal {
        precision: 10,
        scale: 1,
    };

    let mut function_meta = std::collections::BTreeMap::new();
    function_meta.insert(
        "gen_nums".into(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );

    let prog = Program {
        types: vec![
            TypeDefinition::Cell {
                inner: i64_ty,
                kind: CellKind::Copy,
            },
            TypeDefinition::Optional { value: i64_ty },
            TypeDefinition::Cell {
                inner: I32,
                kind: CellKind::Copy,
            },
            TypeDefinition::Optional {
                value: ValueType::String,
            },
            TypeDefinition::Generator {
                yielded: I32,
                returned: ValueType::Unit,
            },
        ],
        function_meta,
        functions: vec![
            Function {
                name: "gen_nums".into(),
                parameters: vec![],
                return_type: gen_ty,
                body: vec![
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(i32_lit(10)),
                        }),
                    },
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(i32_lit(12)),
                        }),
                    },
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(i32_lit(20)),
                        }),
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "signal_bool".into(),
                parameters: vec![],
                return_type: ValueType::Unit,
                body: vec![Statement::TypedRaise {
                    value: e(ExpressionKind::Literal(Literal::Boolean(true))),
                }],
                span: Span::EMPTY,
            },
            Function {
                name: "test".into(),
                parameters: vec![],
                return_type: I32,
                body: vec![
                    bind("ok", I32, i32_lit(0)),
                    // CellGet i64::MIN checked negate -> None
                    bind(
                        "c64",
                        cell_i64,
                        e(ExpressionKind::CellNew {
                            value_type: cell_i64,
                            value: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                                value: i64::MIN.to_string(),
                                bits: 64,
                                signedness: Signedness::Signed,
                            }))),
                        }),
                    ),
                    bind(
                        "neg_opt",
                        opt_i64,
                        e(ExpressionKind::CheckedUnary {
                            op: UnaryOp::Negate,
                            operand: Box::new(e(ExpressionKind::CellGet {
                                cell: Box::new(name("c64")),
                            })),
                            mode: ArithmeticMode::Checked,
                            result_type: Some(opt_i64),
                        }),
                    ),
                    Statement::Match {
                        scrutinee: name("neg_opt"),
                        arms: vec![
                            MatchArm {
                                pattern: Pattern::None,
                                guard: None,
                                body: vec![Statement::Assign {
                                    name: "ok".into(),
                                    value: e(ExpressionKind::Binary {
                                        op: BinaryOp::Add,
                                        left: Box::new(name("ok")),
                                        right: Box::new(i32_lit(1)),
                                    }),
                                    span: Span::EMPTY,
                                }],
                            },
                            MatchArm {
                                pattern: Pattern::Some(Box::new(Pattern::Wildcard)),
                                guard: None,
                                body: vec![],
                            },
                        ],
                    },
                    // CellGet i32 raised under i16 handler then i32 handler -> skips i16, enters i32
                    bind(
                        "c32",
                        cell_i32,
                        e(ExpressionKind::CellNew {
                            value_type: cell_i32,
                            value: Box::new(i32_lit(2)),
                        }),
                    ),
                    Statement::TypedTry {
                        body: vec![Statement::TypedRaise {
                            value: e(ExpressionKind::CellGet {
                                cell: Box::new(name("c32")),
                            }),
                        }],
                        handlers: vec![
                            TypedHandler {
                                exception_type: Some(i16_ty),
                                name: None,
                                body: vec![],
                            },
                            TypedHandler {
                                exception_type: Some(I32),
                                name: Some("v".into()),
                                body: vec![Statement::Assign {
                                    name: "ok".into(),
                                    value: e(ExpressionKind::Binary {
                                        op: BinaryOp::Add,
                                        left: Box::new(name("ok")),
                                        right: Box::new(name("v")),
                                    }),
                                    span: Span::EMPTY,
                                }],
                            },
                        ],
                        finally_body: vec![],
                    },
                    // Saturating shifts: 128u8 << 1 == 255, 64i8 << 1 == 127
                    bind(
                        "su",
                        u8_ty,
                        e(ExpressionKind::CheckedBinary {
                            op: BinaryOp::ShiftLeft,
                            left: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                                value: "128".into(),
                                bits: 8,
                                signedness: Signedness::Unsigned,
                            }))),
                            right: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                                value: "1".into(),
                                bits: 8,
                                signedness: Signedness::Unsigned,
                            }))),
                            mode: ArithmeticMode::Saturating,
                            result_type: None,
                        }),
                    ),
                    Statement::If {
                        condition: e(ExpressionKind::Binary {
                            op: BinaryOp::Equal,
                            left: Box::new(name("su")),
                            right: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                                value: "255".into(),
                                bits: 8,
                                signedness: Signedness::Unsigned,
                            }))),
                        }),
                        then_body: vec![Statement::Assign {
                            name: "ok".into(),
                            value: e(ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(name("ok")),
                                right: Box::new(i32_lit(4)),
                            }),
                            span: Span::EMPTY,
                        }],
                        else_body: vec![],
                    },
                    bind(
                        "ss",
                        i8_ty,
                        e(ExpressionKind::CheckedBinary {
                            op: BinaryOp::ShiftLeft,
                            left: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                                value: "64".into(),
                                bits: 8,
                                signedness: Signedness::Signed,
                            }))),
                            right: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                                value: "1".into(),
                                bits: 8,
                                signedness: Signedness::Signed,
                            }))),
                            mode: ArithmeticMode::Saturating,
                            result_type: None,
                        }),
                    ),
                    Statement::If {
                        condition: e(ExpressionKind::Binary {
                            op: BinaryOp::Equal,
                            left: Box::new(name("ss")),
                            right: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                                value: "127".into(),
                                bits: 8,
                                signedness: Signedness::Signed,
                            }))),
                        }),
                        then_body: vec![Statement::Assign {
                            name: "ok".into(),
                            value: e(ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(name("ok")),
                                right: Box::new(i32_lit(8)),
                            }),
                            span: Span::EMPTY,
                        }],
                        else_body: vec![],
                    },
                    // IsInstance / Downcast mismatch returns false / None
                    Statement::If {
                        condition: e(ExpressionKind::Unary {
                            op: UnaryOp::Not,
                            operand: Box::new(e(ExpressionKind::IsInstance {
                                value: Box::new(i32_lit(5)),
                                target: ValueType::String,
                            })),
                        }),
                        then_body: vec![Statement::Assign {
                            name: "ok".into(),
                            value: e(ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(name("ok")),
                                right: Box::new(i32_lit(16)),
                            }),
                            span: Span::EMPTY,
                        }],
                        else_body: vec![],
                    },
                    bind(
                        "dc",
                        opt_str,
                        e(ExpressionKind::Downcast {
                            value: Box::new(i32_lit(5)),
                            target: ValueType::String,
                            result_type: opt_str,
                        }),
                    ),
                    Statement::Match {
                        scrutinee: name("dc"),
                        arms: vec![
                            MatchArm {
                                pattern: Pattern::None,
                                guard: None,
                                body: vec![Statement::Assign {
                                    name: "ok".into(),
                                    value: e(ExpressionKind::Binary {
                                        op: BinaryOp::Add,
                                        left: Box::new(name("ok")),
                                        right: Box::new(i32_lit(32)),
                                    }),
                                    span: Span::EMPTY,
                                }],
                            },
                            MatchArm {
                                pattern: Pattern::Some(Box::new(Pattern::Wildcard)),
                                guard: None,
                                body: vec![],
                            },
                        ],
                    },
                    // Decimal exact arithmetic: 1.2 + 3.4 == 4.6
                    bind(
                        "dsum",
                        dec_ty,
                        e(ExpressionKind::Binary {
                            op: BinaryOp::Add,
                            left: Box::new(e(ExpressionKind::Literal(Literal::Decimal {
                                value: "1.2".into(),
                                precision: 10,
                                scale: 1,
                            }))),
                            right: Box::new(e(ExpressionKind::Literal(Literal::Decimal {
                                value: "3.4".into(),
                                precision: 10,
                                scale: 1,
                            }))),
                        }),
                    ),
                    Statement::If {
                        condition: e(ExpressionKind::Binary {
                            op: BinaryOp::Equal,
                            left: Box::new(name("dsum")),
                            right: Box::new(e(ExpressionKind::Literal(Literal::Decimal {
                                value: "4.6".into(),
                                precision: 10,
                                scale: 1,
                            }))),
                        }),
                        then_body: vec![Statement::Assign {
                            name: "ok".into(),
                            value: e(ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(name("ok")),
                                right: Box::new(i32_lit(64)),
                            }),
                            span: Span::EMPTY,
                        }],
                        else_body: vec![],
                    },
                    // Generator yields 10, 12, 20 into ForEach
                    bind("gsum", I32, i32_lit(0)),
                    Statement::ForEach {
                        name: "x".into(),
                        iterable: e(ExpressionKind::Call {
                            function: "gen_nums".into(),
                            arguments: vec![],
                        }),
                        body: vec![Statement::Assign {
                            name: "gsum".into(),
                            value: e(ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(name("gsum")),
                                right: Box::new(name("x")),
                            }),
                            span: Span::EMPTY,
                        }],
                        label: None,
                    },
                    // Loop calling raising helper repeatedly to verify frame cleanup
                    bind("iter", I32, i32_lit(0)),
                    Statement::While {
                        condition: e(ExpressionKind::Binary {
                            op: BinaryOp::Less,
                            left: Box::new(name("iter")),
                            right: Box::new(i32_lit(50)),
                        }),
                        body: vec![
                            Statement::TypedTry {
                                body: vec![Statement::Evaluate {
                                    value: e(ExpressionKind::Call {
                                        function: "signal_bool".into(),
                                        arguments: vec![],
                                    }),
                                }],
                                handlers: vec![TypedHandler {
                                    exception_type: Some(ValueType::Boolean),
                                    name: None,
                                    body: vec![],
                                }],
                                finally_body: vec![],
                            },
                            Statement::Assign {
                                name: "iter".into(),
                                value: e(ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(name("iter")),
                                    right: Box::new(i32_lit(1)),
                                }),
                                span: Span::EMPTY,
                            },
                        ],
                        label: None,
                    },
                    // ok == 1+2+4+8+16+32+64 == 127; gsum == 42 -> return 127 + 42 == 169
                    ret(e(ExpressionKind::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(name("ok")),
                        right: Box::new(name("gsum")),
                    })),
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    prog.check().expect("checks");
    assert!(matches!(run_fn(prog, "test"), Value::Int(169)));

    // 3. Bounded channel rejects Send past capacity
    let ch_ty = ValueType::Aggregate(TypeId(0));
    let mut cap_prog = Program {
        types: vec![TypeDefinition::Channel {
            element: I32,
            capacity: Some(1),
        }],
        body: vec![
            bind(
                "ch",
                ch_ty,
                e(ExpressionKind::ChannelNew { value_type: ch_ty }),
            ),
            Statement::Evaluate {
                value: e(ExpressionKind::Send {
                    channel: Box::new(name("ch")),
                    value: Box::new(i32_lit(1)),
                }),
            },
            Statement::Evaluate {
                value: e(ExpressionKind::Send {
                    channel: Box::new(name("ch")),
                    value: Box::new(i32_lit(2)),
                }),
            },
        ],
        ..Program::default()
    };
    let mut interp2 = Interpreter::new(BareHost);
    let err = interp2
        .run(std::mem::take(&mut cap_prog))
        .expect_err("bounded channel must reject send past capacity");
    assert_eq!(err.kind, Some(uast_eval::ErrorKind::Runtime));
}
