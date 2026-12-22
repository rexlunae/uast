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
