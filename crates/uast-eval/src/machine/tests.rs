use super::*;
use crate::{BareHost, Interpreter, Value};
use uast_core::Span;
use uast_semantic::{
    BinaryOp, Expression, Field, Function, Global, Hold, Literal, Parameter, Place, Projection,
    Signedness, TypeId,
};

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn fixed(value: i64, bits: u16, signedness: Signedness) -> Expression {
    e(K::Literal(Literal::Fixed {
        value: value.to_string(),
        bits,
        signedness,
    }))
}

fn name(n: &str) -> Expression {
    e(K::Name(n.into()))
}

fn int32() -> ValueType {
    ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    }
}

fn point() -> TypeDefinition {
    TypeDefinition::Record {
        name: "P".into(),
        fields: ["x", "y"]
            .map(|n| Field {
                name: n.into(),
                value_type: int32(),
            })
            .into(),
        overlapping: false,
        span: Span::EMPTY,
    }
}

fn run(program: Program) -> Result<Value, crate::Exception> {
    let mut interpreter = Interpreter::new(BareHost);
    let module = interpreter.run(program)?;
    let Value::Map(map) = module else {
        panic!("a module")
    };
    let result = map.borrow().get_str("result");
    Ok(result.unwrap_or(Value::None))
}

fn let_(n: &str, ty: Option<ValueType>, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: ty,
        value,
        span: Span::EMPTY,
    }
}

#[test]
fn a_program_without_machine_constructs_is_left_as_it_is() {
    let program = Program {
        body: vec![let_(
            "result",
            None,
            e(K::Literal(Literal::Integer("1".into()))),
        )],
        ..Program::default()
    };
    assert!(!needs(&program));
    assert_eq!(lower(program.clone()), program);
}

#[test]
fn a_record_bound_again_is_a_copy() {
    let p = ValueType::Aggregate(TypeId(0));
    let program = Program {
        types: vec![point()],
        body: vec![
            let_(
                "a",
                Some(p),
                e(K::Record {
                    value_type: p,
                    fields: vec![("x".into(), fixed(1, 32, Signedness::Signed))],
                }),
            ),
            let_("b", Some(p), name("a")),
            Statement::Set {
                place: Place {
                    root: "b".into(),
                    path: vec![Projection::Field("x".into())],
                },
                value: fixed(5, 32, Signedness::Signed),
                span: Span::EMPTY,
            },
            let_(
                "result",
                None,
                e(K::Field {
                    value: Box::new(name("a")),
                    field: "x".into(),
                }),
            ),
        ],
        ..Program::default()
    };
    assert!(matches!(run(program).unwrap(), Value::Int(1)));
}

#[test]
fn fixed_arithmetic_wraps_to_its_width() {
    let byte = ValueType::Fixed {
        bits: 8,
        signedness: Signedness::Unsigned,
    };
    let program = Program {
        globals: vec![Global {
            name: "g".into(),
            value_type: byte,
            value: fixed(250, 8, Signedness::Unsigned),
            span: Span::EMPTY,
            constant: false,
        }],
        body: vec![let_(
            "result",
            None,
            e(K::Binary {
                op: BinaryOp::Add,
                left: Box::new(name("g")),
                right: Box::new(fixed(10, 8, Signedness::Unsigned)),
            }),
        )],
        ..Program::default()
    };
    assert!(matches!(run(program).unwrap(), Value::Int(4)));
}

#[test]
fn reading_outside_memory_is_an_error_not_a_value() {
    let program = Program {
        body: vec![let_(
            "result",
            None,
            e(K::Load {
                value_type: int32(),
                address: Box::new(e(K::Convert {
                    to: ValueType::Pointer,
                    value: Box::new(fixed(0, 64, Signedness::Unsigned)),
                })),
                order: None,
            }),
        )],
        ..Program::default()
    };
    let error = run(program).unwrap_err();
    assert!(
        format!("{:?}", error.value).contains("outside every live block"),
        "{:?}",
        error.value
    );
}

fn unsigned(bits: u16) -> ValueType {
    ValueType::Fixed {
        bits,
        signedness: Signedness::Unsigned,
    }
}

fn wide(value: &str, bits: u16) -> Expression {
    e(K::Literal(Literal::Fixed {
        value: value.into(),
        bits,
        signedness: Signedness::Unsigned,
    }))
}

fn op(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    e(K::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn result_of(value: Expression) -> Result<Value, crate::Exception> {
    run(Program {
        body: vec![let_("result", None, value)],
        ..Program::default()
    })
}

fn function(
    n: &str,
    parameters: Vec<Parameter>,
    returns: ValueType,
    body: Vec<Statement>,
) -> Function {
    Function {
        name: n.into(),
        parameters,
        return_type: returns,
        body,
        span: Span::EMPTY,
    }
}

fn call_(n: &str) -> Expression {
    e(K::Call {
        function: n.into(),
        arguments: vec![],
    })
}

#[test]
fn wide_arithmetic_wraps_where_the_evaluator_would_overflow() {
    let max = "18446744073709551615";
    let product = op(BinaryOp::Multiply, wide(max, 64), wide(max, 64));
    assert!(matches!(result_of(product).unwrap(), Value::Int(1)));
    let top = format!("{}", 1u128 << 127);
    let sum = op(BinaryOp::Add, wide(&top, 128), wide(&top, 128));
    assert!(matches!(result_of(sum).unwrap(), Value::Int(0)));
}

#[test]
fn unsigned_128_bit_values_shift_and_compare_as_unsigned() {
    let top = format!("{}", 1u128 << 127);
    let shifted = op(BinaryOp::ShiftRight, wide(&top, 128), wide("1", 128));
    assert!(matches!(result_of(shifted).unwrap(), Value::Int(n) if n == 1 << 126));
    let greater = op(BinaryOp::Greater, wide(&top, 128), wide("1", 128));
    assert!(matches!(result_of(greater).unwrap(), Value::Bool(true)));
    let over = op(BinaryOp::ShiftLeft, wide("1", 32), wide("32", 32));
    assert!(result_of(over).is_err(), "a shift by the width");
}

#[test]
fn a_mathematical_integer_must_fit_the_width_it_converts_to() {
    let convert = |n: &str| {
        e(K::Convert {
            to: unsigned(8),
            value: Box::new(e(K::Literal(Literal::Integer(n.into())))),
        })
    };
    assert!(matches!(
        result_of(convert("255")).unwrap(),
        Value::Int(255)
    ));
    assert!(result_of(convert("256")).is_err());
    let cut = e(K::Convert {
        to: unsigned(8),
        value: Box::new(wide("256", 32)),
    });
    assert!(
        matches!(result_of(cut).unwrap(), Value::Int(0)),
        "a Fixed source is cut"
    );
}

#[test]
fn blocks_end_with_the_call_or_iteration_that_made_them() {
    let p = ValueType::Aggregate(TypeId(0));
    let point_of = |x: i64| {
        e(K::Record {
            value_type: p,
            fields: vec![("x".into(), fixed(x, 32, Signedness::Signed))],
        })
    };
    let field_x = |n: &str| {
        e(K::Field {
            value: Box::new(name(n)),
            field: "x".into(),
        })
    };
    let made = function(
        "made",
        vec![],
        p,
        vec![
            let_("local", Some(p), point_of(3)),
            Statement::Return { value: point_of(4) },
        ],
    );
    let i = || name("i");
    let program = Program {
        types: vec![point()],
        functions: vec![made],
        body: vec![
            let_("i", Some(int32()), fixed(0, 32, Signedness::Signed)),
            let_("total", Some(int32()), fixed(0, 32, Signedness::Signed)),
            Statement::While {
                condition: op(BinaryOp::Less, i(), fixed(1000, 32, Signedness::Signed)),
                body: vec![
                    let_("q", Some(p), call_("made")),
                    let_("r", Some(p), point_of(1)),
                    Statement::Assign {
                        name: "total".into(),
                        value: op(
                            BinaryOp::Add,
                            name("total"),
                            op(BinaryOp::Add, field_x("q"), field_x("r")),
                        ),
                        span: Span::EMPTY,
                    },
                    Statement::Assign {
                        name: "i".into(),
                        value: op(BinaryOp::Add, i(), fixed(1, 32, Signedness::Signed)),
                        span: Span::EMPTY,
                    },
                ],
                label: None,
            },
            let_("result", None, name("total")),
        ],
        ..Program::default()
    };
    let mut interpreter = Interpreter::new(BareHost);
    let module = interpreter.run(program).unwrap();
    let Value::Map(map) = module else {
        panic!("a module")
    };
    assert!(matches!(
        map.borrow().get_str("result"),
        Some(Value::Int(5000))
    ));
    assert!(
        interpreter.memory.live() < 10,
        "{} blocks live",
        interpreter.memory.live()
    );
}

#[test]
fn a_released_owner_ends_its_block() {
    // An owner is made in a loop body and released there. `Own` persists
    // its block, which no frame ends, so the release itself has to free
    // it: otherwise a loop that allocates and releases keeps every block.
    let p = ValueType::Aggregate(TypeId(0));
    let owned = ValueType::Reference(TypeId(1));
    let let_owner = || Statement::Let {
        name: "p".into(),
        value_type: Some(owned),
        value: e(K::Own {
            value: Box::new(e(K::Record {
                value_type: p,
                fields: vec![
                    ("x".into(), fixed(0, 32, Signedness::Signed)),
                    ("y".into(), fixed(0, 32, Signedness::Signed)),
                ],
            })),
            value_type: owned,
        }),
        span: Span::EMPTY,
    };
    let i = || name("i");
    let program = Program {
        types: vec![
            point(),
            TypeDefinition::Access {
                target: p,
                hold: Hold::Owned,
                nullable: false,
            },
        ],
        functions: vec![],
        body: vec![
            let_("i", Some(int32()), fixed(0, 32, Signedness::Signed)),
            Statement::While {
                condition: op(BinaryOp::Less, i(), fixed(1000, 32, Signedness::Signed)),
                body: vec![
                    let_owner(),
                    // The release: a move evaluated for nothing.
                    Statement::Evaluate {
                        value: e(K::Move {
                            place: Place {
                                root: "p".into(),
                                path: vec![],
                            },
                        }),
                    },
                    Statement::Assign {
                        name: "i".into(),
                        value: op(BinaryOp::Add, i(), fixed(1, 32, Signedness::Signed)),
                        span: Span::EMPTY,
                    },
                ],
                label: None,
            },
        ],
        ..Program::default()
    };
    let mut interpreter = Interpreter::new(BareHost);
    interpreter.run(program).unwrap();
    assert!(
        interpreter.memory.live() < 10,
        "{} blocks live after 1000 releases",
        interpreter.memory.live()
    );
}

#[test]
fn machine_values_inside_dynamic_expressions_are_lowered() {
    let count = op(
        BinaryOp::Divide,
        e(K::Length {
            value: Box::new(e(K::Literal(Literal::String("abcde".into())))),
            value_type: unsigned(32),
        }),
        wide("2", 32),
    );
    assert!(matches!(result_of(count).unwrap(), Value::Int(2)));
    let program = Program {
        globals: vec![Global {
            name: "g".into(),
            value_type: int32(),
            value: fixed(7, 32, Signedness::Signed),
            span: Span::EMPTY,
            constant: false,
        }],
        body: vec![
            let_(
                "m",
                None,
                e(K::Map {
                    entries: vec![(e(K::Literal(Literal::String("k".into()))), name("g"))],
                }),
            ),
            let_(
                "result",
                None,
                e(K::Index {
                    value: Box::new(name("m")),
                    index: Box::new(e(K::Literal(Literal::String("k".into())))),
                }),
            ),
        ],
        ..Program::default()
    };
    assert!(matches!(run(program).unwrap(), Value::Int(7)));
}

#[test]
fn a_default_is_lowered_and_globals_stay_apart_from_top_level_variables() {
    let g = Global {
        name: "g".into(),
        value_type: int32(),
        value: fixed(7, 32, Signedness::Signed),
        span: Span::EMPTY,
        constant: false,
    };
    let read = function(
        "read",
        vec![Parameter {
            name: "p".into(),
            value_type: ValueType::Pointer,
            span: Span::EMPTY,
            default: Some(e(K::Address(Place {
                root: "g".into(),
                path: vec![],
            }))),
            kind: Default::default(),
        }],
        int32(),
        vec![Statement::Return {
            value: e(K::Load {
                value_type: int32(),
                address: Box::new(name("p")),
                order: None,
            }),
        }],
    );
    let plain = function(
        "plain",
        vec![],
        int32(),
        vec![Statement::Return { value: name("g") }],
    );
    let program = Program {
        globals: vec![g],
        functions: vec![read, plain],
        body: vec![
            let_("g", Some(int32()), fixed(9, 32, Signedness::Signed)),
            let_(
                "result",
                None,
                op(
                    BinaryOp::Add,
                    op(
                        BinaryOp::Multiply,
                        call_("read"),
                        fixed(10, 32, Signedness::Signed),
                    ),
                    call_("plain"),
                ),
            ),
        ],
        ..Program::default()
    };
    assert!(matches!(run(program).unwrap(), Value::Int(77)));
}

#[test]
fn an_unsigned_divisor_cut_to_zero_is_a_division_by_zero() {
    let quotient = op(
        BinaryOp::Divide,
        wide("1", 8),
        e(K::Literal(Literal::Integer("256".into()))),
    );
    let error = result_of(quotient).unwrap_err();
    assert!(format!("{:?}", error.value).contains("division by zero"));
}

#[test]
fn a_finally_after_a_return_still_reads_the_function_s_blocks() {
    let p = ValueType::Aggregate(TypeId(0));
    let f = function(
        "f",
        vec![],
        int32(),
        vec![
            let_(
                "r",
                Some(p),
                e(K::Record {
                    value_type: p,
                    fields: vec![("x".into(), fixed(5, 32, Signedness::Signed))],
                }),
            ),
            Statement::Try {
                body: vec![Statement::Return {
                    value: fixed(1, 32, Signedness::Signed),
                }],
                handlers: vec![],
                else_body: vec![],
                finally_body: vec![Statement::Assign {
                    name: "g".into(),
                    value: e(K::Field {
                        value: Box::new(name("r")),
                        field: "x".into(),
                    }),
                    span: Span::EMPTY,
                }],
            },
        ],
    );
    let program = Program {
        types: vec![point()],
        globals: vec![Global {
            name: "g".into(),
            value_type: int32(),
            value: fixed(0, 32, Signedness::Signed),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![f],
        body: vec![
            let_("first", None, call_("f")),
            let_(
                "result",
                None,
                op(
                    BinaryOp::Add,
                    name("first"),
                    op(
                        BinaryOp::Multiply,
                        name("g"),
                        fixed(10, 32, Signedness::Signed),
                    ),
                ),
            ),
        ],
        ..Program::default()
    };
    assert!(matches!(run(program).unwrap(), Value::Int(51)));
}

#[test]
fn parameter_copies_and_cells_end_with_the_call() {
    let p = ValueType::Aggregate(TypeId(0));
    let parameter = |n: &str, ty| Parameter {
        name: n.into(),
        value_type: ty,
        span: Span::EMPTY,
        default: None,
        kind: Default::default(),
    };
    // `taking(q, n)` copies `q` and puts `n` in a cell, as its address is
    // taken.
    let taking = function(
        "taking",
        vec![parameter("q", p), parameter("n", int32())],
        int32(),
        vec![Statement::Return {
            value: op(
                BinaryOp::Add,
                e(K::Field {
                    value: Box::new(name("q")),
                    field: "x".into(),
                }),
                e(K::Load {
                    value_type: int32(),
                    address: Box::new(e(K::Address(Place {
                        root: "n".into(),
                        path: vec![],
                    }))),
                    order: None,
                }),
            ),
        }],
    );
    let i = || name("i");
    let program = Program {
        types: vec![point()],
        functions: vec![taking],
        body: vec![
            let_(
                "a",
                Some(p),
                e(K::Record {
                    value_type: p,
                    fields: vec![("x".into(), fixed(2, 32, Signedness::Signed))],
                }),
            ),
            let_("i", Some(int32()), fixed(0, 32, Signedness::Signed)),
            let_("total", Some(int32()), fixed(0, 32, Signedness::Signed)),
            Statement::While {
                condition: op(BinaryOp::Less, i(), fixed(1000, 32, Signedness::Signed)),
                body: vec![
                    Statement::Assign {
                        name: "total".into(),
                        value: op(
                            BinaryOp::Add,
                            name("total"),
                            e(K::Call {
                                function: "taking".into(),
                                arguments: vec![name("a"), fixed(1, 32, Signedness::Signed)],
                            }),
                        ),
                        span: Span::EMPTY,
                    },
                    Statement::Assign {
                        name: "i".into(),
                        value: op(BinaryOp::Add, i(), fixed(1, 32, Signedness::Signed)),
                        span: Span::EMPTY,
                    },
                ],
                label: None,
            },
            let_("result", None, name("total")),
        ],
        ..Program::default()
    };
    let mut interpreter = Interpreter::new(BareHost);
    let module = interpreter.run(program).unwrap();
    let Value::Map(map) = module else {
        panic!("a module")
    };
    assert!(matches!(
        map.borrow().get_str("result"),
        Some(Value::Int(3000))
    ));
    assert!(
        interpreter.memory.live() < 10,
        "{} blocks live",
        interpreter.memory.live()
    );
}

#[test]
fn a_parameter_s_cell_ends_with_its_call() {
    let leak = function(
        "leak",
        vec![Parameter {
            name: "n".into(),
            value_type: int32(),
            span: Span::EMPTY,
            default: None,
            kind: Default::default(),
        }],
        ValueType::Pointer,
        vec![Statement::Return {
            value: e(K::Address(Place {
                root: "n".into(),
                path: vec![],
            })),
        }],
    );
    let program = Program {
        functions: vec![leak],
        body: vec![
            let_(
                "p",
                Some(ValueType::Pointer),
                e(K::Call {
                    function: "leak".into(),
                    arguments: vec![fixed(1, 32, Signedness::Signed)],
                }),
            ),
            let_(
                "result",
                None,
                e(K::Load {
                    value_type: int32(),
                    address: Box::new(name("p")),
                    order: None,
                }),
            ),
        ],
        ..Program::default()
    };
    let error = run(program).unwrap_err();
    assert!(
        format!("{:?}", error.value).contains("outside every live block"),
        "{:?}",
        error.value
    );
}

#[test]
fn functions_are_called_through_their_addresses() {
    let parameter = |n: &str, value_type| Parameter {
        name: n.into(),
        value_type,
        span: Span::EMPTY,
        default: None,
        kind: Default::default(),
    };
    let twice = function(
        "twice",
        vec![parameter("x", int32())],
        int32(),
        vec![Statement::Return {
            value: e(K::Binary {
                op: BinaryOp::Multiply,
                left: Box::new(name("x")),
                right: Box::new(fixed(2, 32, Signedness::Signed)),
            }),
        }],
    );
    let store = function(
        "store",
        vec![parameter("p", ValueType::Pointer), parameter("v", int32())],
        ValueType::Unit,
        vec![Statement::Store {
            address: name("p"),
            value: name("v"),
            order: None,
        }],
    );
    let address = |f: &str| e(K::FunctionAddress { name: f.into() });
    let program = Program {
        functions: vec![twice, store],
        body: vec![
            let_("slot", Some(int32()), fixed(0, 32, Signedness::Signed)),
            let_("f", Some(ValueType::Pointer), address("twice")),
            Statement::Evaluate {
                value: e(K::CallAddress {
                    address: Box::new(address("store")),
                    arguments: vec![
                        e(K::Address(Place {
                            root: "slot".into(),
                            path: vec![],
                        })),
                        fixed(5, 32, Signedness::Signed),
                    ],
                    return_type: ValueType::Unit,
                }),
            },
            let_(
                "result",
                None,
                e(K::Binary {
                    op: BinaryOp::Add,
                    left: Box::new(e(K::CallAddress {
                        address: Box::new(name("f")),
                        arguments: vec![fixed(21, 32, Signedness::Signed)],
                        return_type: int32(),
                    })),
                    right: Box::new(name("slot")),
                }),
            ),
        ],
        ..Program::default()
    };
    assert!(needs(&program));
    assert!(matches!(run(program).unwrap(), Value::Int(47)));
}

/// `point` and the owner of one, with functions that make an owner and
/// give it (`make`), take one and hold it to their end (`hold`), make one
/// and never release it (`scoped`), and pass on what they were given
/// (`pass`), then `body` at the top level.
fn owners(body: Vec<Statement>) -> Program {
    let p = ValueType::Aggregate(TypeId(0));
    let owned = ValueType::Reference(TypeId(1));
    let new = |x: i64| {
        e(K::Own {
            value: Box::new(e(K::Record {
                value_type: p,
                fields: vec![
                    ("x".into(), fixed(x, 32, Signedness::Signed)),
                    ("y".into(), fixed(0, 32, Signedness::Signed)),
                ],
            })),
            value_type: owned,
        })
    };
    let moved = |n: &str| {
        e(K::Move {
            place: Place {
                root: n.into(),
                path: vec![],
            },
        })
    };
    let x_of = |n: &str| {
        e(K::Field {
            value: Box::new(e(K::Target {
                reference: Box::new(name(n)),
            })),
            field: "x".into(),
        })
    };
    let make = function(
        "make",
        vec![],
        owned,
        vec![
            let_("p", Some(owned), new(7)),
            Statement::Return { value: moved("p") },
        ],
    );
    let hold = function(
        "hold",
        vec![Parameter::new("q", owned, Span::EMPTY)],
        int32(),
        vec![Statement::Return { value: x_of("q") }],
    );
    let scoped = function(
        "scoped",
        vec![],
        int32(),
        vec![
            let_("p", Some(owned), new(1)),
            Statement::Return { value: x_of("p") },
        ],
    );
    let pass = function(
        "pass",
        vec![],
        int32(),
        vec![
            let_("p", Some(owned), call_("make")),
            Statement::Return {
                value: e(K::Call {
                    function: "hold".into(),
                    arguments: vec![moved("p")],
                }),
            },
        ],
    );
    Program {
        types: vec![
            point(),
            TypeDefinition::Access {
                target: p,
                hold: Hold::Owned,
                nullable: false,
            },
        ],
        functions: vec![make, hold, scoped, pass],
        body,
        ..Program::default()
    }
}

/// How many blocks live once `program` has run, and what it bound `r` to.
fn live_after(program: Program) -> (usize, Option<i128>) {
    let mut interpreter = Interpreter::new(BareHost);
    let module = interpreter.run(program).unwrap();
    let Value::Map(map) = module else {
        panic!("a module")
    };
    let r = match map.borrow().get_str("r") {
        Some(Value::Int(r)) => Some(r),
        _ => None,
    };
    (interpreter.memory.live(), r)
}

#[test]
fn an_owner_s_block_ends_with_its_scope_unless_it_is_moved_out() {
    let owned = ValueType::Reference(TypeId(1));
    let (none, _) = live_after(owners(vec![]));

    // Held to the end of its function and never released: the block ends
    // with the function.
    let (live, r) = live_after(owners(vec![let_("r", None, call_("scoped"))]));
    assert_eq!((live, r), (none, Some(1)));

    // Given by one function, moved into another that holds it to its
    // end: it lived through both moves, and ends with the last holder.
    let (live, r) = live_after(owners(vec![let_("r", None, call_("pass"))]));
    assert_eq!((live, r), (none, Some(7)));

    // Given to the top level, whose scope does not end: the block is kept,
    // and still holds its value.
    let (live, r) = live_after(owners(vec![
        let_("k", Some(owned), call_("make")),
        let_(
            "r",
            None,
            e(K::Field {
                value: Box::new(e(K::Target {
                    reference: Box::new(name("k")),
                })),
                field: "x".into(),
            }),
        ),
    ]));
    assert_eq!((live, r), (none + 1, Some(7)));
}

/// The evaluator holds an owner to its life whatever the checker said:
/// what a released owner reached is gone, and reading it is an error.
#[test]
fn a_released_owner_reaches_nothing() {
    let owned = ValueType::Reference(TypeId(1));
    let program = owners(vec![
        let_("k", Some(owned), call_("make")),
        Statement::Evaluate {
            value: e(K::Move {
                place: Place {
                    root: "k".into(),
                    path: vec![],
                },
            }),
        },
        let_(
            "r",
            None,
            e(K::Field {
                value: Box::new(e(K::Target {
                    reference: Box::new(name("k")),
                })),
                field: "x".into(),
            }),
        ),
    ]);
    let error = Interpreter::new(BareHost).run(program).unwrap_err();
    assert!(
        format!("{error:?}").contains("outside every live block"),
        "{error:?}"
    );
}

/// A reference to an interface holds the number of its implementation
/// above every bit of an address, so that no number is taken for
/// another. Where the evaluator's integers have no room for the number
/// there is none: nothing wraps.
#[test]
fn an_implementation_s_number_is_above_every_address_or_is_none() {
    use interfaces::mark;
    assert_eq!(mark(0), Some(1 << 64));
    assert_eq!(mark(65_535), Some(65_536 << 64));
    assert_eq!(mark(65_536), Some(65_537 << 64));
    // Where a `usize` goes that far.
    if let Ok(most) = usize::try_from(i64::MAX) {
        let last = most - 1;
        assert_eq!(mark(last), Some(i128::from(i64::MAX) << 64));
        // The highest address under the largest number is an integer
        // still.
        assert!(
            mark(last)
                .and_then(|mark| mark.checked_add(i128::from(u64::MAX)))
                .is_some()
        );
        assert_eq!(mark(most), None);
        assert_eq!(mark(usize::MAX), None);
    }
}

/// A record of `count` numbers and an owner that holds nothing, bound
/// to a value made of its fields, each number read into a variable, and
/// `result`, its last number.
fn numbers_and_an_owner(count: u32) -> Program {
    let record = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    let mut fields: Vec<Field> = (0..count)
        .map(|i| Field {
            name: format!("f{i}"),
            value_type: int32(),
        })
        .collect();
    fields.push(Field {
        name: "o".into(),
        value_type: owner,
    });
    let mut values: Vec<(String, Expression)> = (0..count)
        .map(|i| {
            (
                format!("f{i}"),
                fixed(i64::from(i) + 1, 32, Signedness::Signed),
            )
        })
        .collect();
    values.push(("o".into(), e(K::Zero(owner))));
    let read = |i: u32| {
        e(K::Field {
            value: Box::new(name("v")),
            field: format!("f{i}"),
        })
    };
    let mut body = vec![let_(
        "v",
        Some(record),
        e(K::Record {
            value_type: record,
            fields: values,
        }),
    )];
    body.extend((0..count).map(|i| let_(&format!("x{i}"), Some(int32()), read(i))));
    body.push(let_("result", Some(int32()), read(count - 1)));
    Program {
        types: vec![
            TypeDefinition::Record {
                name: "r".into(),
                fields,
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: int32(),
                hold: Hold::Owned,
                nullable: true,
            },
        ],
        body,
        ..Program::default()
    }
}

/// Where the owners of a record lie, and where each field a value made
/// or read names is, are found once for each record, from the offsets
/// of its fields found in one walk of them and kept by name, and only in
/// the parts that hold an owner; a step to a field reads the record's
/// definition where it is: so a record of four times as many numbers and
/// an owner, made once and each number read, is lowered in less than
/// eight times as long, where finding each field's offset by a walk of
/// the fields before it, for the owners and for each field named, and
/// copying the record's definition for each field read took sixteen.
/// The program gives its last number. Each size is timed as the least of
/// three runs, the two in turn.
#[test]
fn the_owners_in_a_record_of_many_fields_are_found_in_time_near_linear_in_them() {
    let small = numbers_and_an_owner(3);
    small.check().expect("checks");
    assert!(matches!(run(small).expect("runs"), Value::Int(3)));
    let lowering = |program: &Program| {
        let program = program.clone();
        let started = std::time::Instant::now();
        let lowered = lower(program);
        let took = started.elapsed();
        assert!(!lowered.body.is_empty());
        took
    };
    let (few, many) = (numbers_and_an_owner(1000), numbers_and_an_owner(4000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(lowering(&few));
        least_many = least_many.min(lowering(&many));
    }
    assert!(
        least_many < least_few * 8,
        "4000 fields took {least_many:?}, 1000 {least_few:?}"
    );
}

/// A chain of `count` records, each holding an owner and then the next,
/// but the last, which holds an owner alone; the program makes the
/// first, zero, and gives the number 1.
fn owners_nested(count: u32) -> Program {
    let owner = ValueType::Reference(TypeId(0));
    let mut types = vec![TypeDefinition::Access {
        target: int32(),
        hold: Hold::Owned,
        nullable: true,
    }];
    for i in 1..=count {
        let mut fields = vec![Field {
            name: "o".into(),
            value_type: owner,
        }];
        if i < count {
            fields.push(Field {
                name: "inner".into(),
                value_type: ValueType::Aggregate(TypeId(i + 1)),
            });
        }
        types.push(TypeDefinition::Record {
            name: format!("r{i}"),
            fields,
            overlapping: false,
            span: Span::EMPTY,
        });
    }
    let first = ValueType::Aggregate(TypeId(1));
    Program {
        types,
        body: vec![
            let_("v", Some(first), e(K::Zero(first))),
            let_("result", Some(int32()), fixed(1, 32, Signedness::Signed)),
        ],
        ..Program::default()
    }
}

/// Where the owners of a chain of nested records lie is kept as each
/// record's own parts that hold one, and as every owner only of the
/// record a value is made of, not of each record in the chain, so that
/// what is kept is linear in the records, not in their square: 40 and
/// 160 records keep 119 and 479 parts and offsets, where 821 and 12,881
/// offsets were kept. The program gives 1.
#[test]
fn the_owners_of_a_chain_of_nested_records_are_kept_in_memory_linear_in_them() {
    let small = owners_nested(3);
    small.check().expect("checks");
    assert!(matches!(run(small).expect("runs"), Value::Int(1)));
    for count in [40, 160] {
        let program = owners_nested(count);
        program.check().expect("checks");
        let before = Lowering::kept();
        let lowered = lower(program);
        let kept = Lowering::kept() - before;
        assert!(!lowered.body.is_empty());
        assert_eq!(kept, 3 * count as usize - 1, "{count}");
    }
}

/// A chain of `count` records, each with two fields of the one before it,
/// ending in an array of no owners; the top record holds the last of the
/// chain and an owner of its own. A value of the top holds one owner,
/// under a chain that holds none. A function makes a top whose owner
/// reaches 5 and writes it to a global; the top level then moves the
/// owner out of the global and binds `result` to what it reaches.
fn owners_over_an_empty_array(count: u32) -> Program {
    let owner = ValueType::Reference(TypeId(0));
    let array = TypeId(1);
    let mut types = vec![
        TypeDefinition::Access {
            target: int32(),
            hold: Hold::Owned,
            nullable: true,
        },
        TypeDefinition::Array {
            element: owner,
            length: 0,
        },
    ];
    for i in 0..count {
        let inner = match i {
            0 => ValueType::Aggregate(array),
            i => ValueType::Aggregate(TypeId(i + 1)),
        };
        types.push(TypeDefinition::Record {
            name: format!("r{i}"),
            fields: vec![
                Field {
                    name: "a".into(),
                    value_type: inner,
                },
                Field {
                    name: "b".into(),
                    value_type: inner,
                },
            ],
            overlapping: false,
            span: Span::EMPTY,
        });
    }
    let last = ValueType::Aggregate(TypeId(count + 1));
    types.push(TypeDefinition::Record {
        name: "top".into(),
        fields: vec![
            Field {
                name: "chain".into(),
                value_type: last,
            },
            Field {
                name: "o".into(),
                value_type: owner,
            },
        ],
        overlapping: false,
        span: Span::EMPTY,
    });
    let top = ValueType::Aggregate(TypeId(count + 2));
    // The top is made in a function and written to a global, which keeps
    // it once the function has returned: the owner's block lives on only
    // if the global's block holds it, as it does if the owner's offset is
    // found.
    let made = e(K::Record {
        value_type: top,
        fields: vec![
            ("chain".into(), e(K::Zero(last))),
            (
                "o".into(),
                e(K::Own {
                    value: Box::new(fixed(5, 32, Signedness::Signed)),
                    value_type: owner,
                }),
            ),
        ],
    });
    let held = function(
        "held",
        vec![],
        int32(),
        vec![
            Statement::Assign {
                name: "g".into(),
                value: made,
                span: Span::EMPTY,
            },
            Statement::Return {
                value: fixed(0, 32, Signedness::Signed),
            },
        ],
    );
    Program {
        types,
        globals: vec![Global {
            name: "g".into(),
            value_type: top,
            value: e(K::Zero(top)),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![held],
        body: vec![
            Statement::Evaluate {
                value: call_("held"),
            },
            let_(
                "o",
                Some(owner),
                e(K::Move {
                    place: Place {
                        root: "g".into(),
                        path: vec![Projection::Field("o".into())],
                    },
                }),
            ),
            let_(
                "result",
                Some(int32()),
                e(K::Target {
                    reference: Box::new(name("o")),
                }),
            ),
        ],
        ..Program::default()
    }
}

/// A chain whose records hold no owner is passed over where its type
/// occurs, so what a value of the top holds is found once: 30 records
/// over an array of none are walked as few steps as 3, not once per path
/// down the chain, of which there are over a billion. The one owner of
/// the top is still found where it lies, after the chain, which takes no
/// bytes: the only offset of an owner in a top is 0, and the global the
/// top is written to holds the block the owner reaches once the function
/// that made it has returned, so that the program gives 5, what the
/// owner reaches, where a lowering that passed the owner over too left
/// it to end with the function and the program read memory no block
/// holds.
#[test]
fn the_owners_over_an_empty_array_are_walked_once_not_per_path() {
    let small = owners_over_an_empty_array(3);
    small.check().expect("checks");
    assert!(matches!(run(small).expect("runs"), Value::Int(5)));
    // Each count checked as it is walked, so that a walk which takes a
    // step per path down the chain fails at 12, before 30 could take a
    // billion of them.
    let mut first = None;
    for count in [3, 12, 20, 30] {
        let program = owners_over_an_empty_array(count);
        program.check().expect("checks");
        let top = ValueType::Aggregate(TypeId(count + 2));
        let shape = Lowering::shape(&program);
        assert_eq!(
            Lowering::new(&program, &shape).owners(top),
            vec![0],
            "{count}"
        );
        assert!(
            matches!(run(program.clone()).expect("runs"), Value::Int(5)),
            "{count}"
        );
        let before = Lowering::walked();
        let lowered = lower(program);
        assert!(!lowered.body.is_empty());
        let steps = Lowering::walked() - before;
        let first = match first {
            Some(first) => first,
            None => *first.insert(steps),
        };
        assert_eq!(
            steps, first,
            "{count} records over an empty array were walked {steps} steps, 3 were walked {first}"
        );
        assert!(steps <= 8, "{count} records were walked {steps} steps");
    }
}

/// A chain of `count` records of one field each over one nullable
/// owner: the first holds the owner, each after it the one before, or,
/// where `arrays`, every second after it an array of one of the one
/// before. A function makes a value of the last, zero, and gives 7,
/// which the program binds to `r`.
fn one_field_chain(count: u32, arrays: bool) -> Program {
    let owner = ValueType::Reference(TypeId(0));
    let mut types = vec![TypeDefinition::Access {
        target: int32(),
        hold: Hold::Owned,
        nullable: true,
    }];
    for i in 1..=count {
        let before = ValueType::Aggregate(TypeId(i - 1));
        if arrays && i % 2 == 0 {
            types.push(TypeDefinition::Array {
                element: before,
                length: 1,
            });
            continue;
        }
        let field = match i {
            1 => Field {
                name: "o".into(),
                value_type: owner,
            },
            _ => Field {
                name: "inner".into(),
                value_type: before,
            },
        };
        types.push(TypeDefinition::Record {
            name: format!("r{i}"),
            fields: vec![field],
            overlapping: false,
            span: Span::EMPTY,
        });
    }
    let last = ValueType::Aggregate(TypeId(count));
    let made = function(
        "made",
        vec![],
        int32(),
        vec![
            let_("v", Some(last), e(K::Zero(last))),
            Statement::Return {
                value: fixed(7, 32, Signedness::Signed),
            },
        ],
    );
    Program {
        types,
        functions: vec![made],
        body: vec![let_("r", Some(int32()), call_("made"))],
        ..Program::default()
    }
}

/// Whether a value holds an owner is found for each record of a chain
/// with a list of what is left to find kept on the heap, not a call for
/// each record the chain nests: so a chain of 100,000 records of one
/// field over one nullable owner is lowered and run on a thread of
/// 256 KiB of stack, where each record took a call and the stack ran
/// out; so is a chain of records and arrays of one in turn, where the
/// walk of each array's element for its owners took a call too. The
/// function gives 7, and every block it made ends with it.
#[test]
fn a_deep_chain_of_records_over_one_owner_is_lowered_on_a_small_stack() {
    for arrays in [false, true] {
        let small = one_field_chain(3, arrays);
        small.check().expect("checks");
        let (none, _) = live_after(Program {
            body: vec![],
            ..one_field_chain(3, arrays)
        });
        assert_eq!(live_after(small), (none, Some(7)), "{arrays}");
        let (none, deep) = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let (none, _) = live_after(Program {
                    body: vec![],
                    ..one_field_chain(100_000, arrays)
                });
                (none, live_after(one_field_chain(100_000, arrays)))
            })
            .expect("a thread")
            .join()
            .expect("lowered and run without running out of stack");
        assert_eq!(deep, (none, Some(7)), "{arrays}");
    }
}

/// Each record's or array's layout is found once for the lowering, from
/// those found of its parts, and kept, where [`Program::layout`] laid
/// out again every record a chain nests below the one asked for, once
/// for each record's fields: so a chain of four times as many records of
/// one field over one owner is lowered in less than eight times as long,
/// where it took seventeen. Each size is timed as the least of five runs,
/// the two in turn.
#[test]
fn a_chain_of_nested_records_is_laid_out_in_time_near_linear_in_it() {
    let lowering = |program: &Program| {
        let program = program.clone();
        let started = std::time::Instant::now();
        let lowered = lower(program);
        let took = started.elapsed();
        assert!(!lowered.functions.is_empty());
        took
    };
    let (few, many) = (one_field_chain(1000, false), one_field_chain(4000, false));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..5 {
        least_few = least_few.min(lowering(&few));
        least_many = least_many.min(lowering(&many));
    }
    assert!(
        least_many < least_few * 8,
        "4000 records took {least_many:?}, 1000 {least_few:?}"
    );
}

/// An index of `i` into an array.
fn at(i: u64) -> Projection {
    Projection::Index(fixed(i as i64, 64, Signedness::Unsigned))
}

/// A record `top` of a number and a grid of two rows of three items,
/// each item a number and an owner, so that the owners lie 16 bytes
/// apart in a row and 48 apart from row to row, after the number. A
/// global holds a top. A function makes a top whose owner `r`, `c`
/// reaches `1 << (3r + c)` and writes it to the global; the top level
/// then adds 64 through the owner of row 1, item 2, moves each owner
/// out of the global and binds `result` to what they reach together.
fn owners_in_a_grid() -> Program {
    let owner = ValueType::Reference(TypeId(0));
    let item = ValueType::Aggregate(TypeId(1));
    let row = ValueType::Aggregate(TypeId(2));
    let grid = ValueType::Aggregate(TypeId(3));
    let top = ValueType::Aggregate(TypeId(4));
    let types = vec![
        TypeDefinition::Access {
            target: int32(),
            hold: Hold::Owned,
            nullable: true,
        },
        TypeDefinition::Record {
            name: "item".into(),
            fields: vec![
                Field {
                    name: "n".into(),
                    value_type: int32(),
                },
                Field {
                    name: "o".into(),
                    value_type: owner,
                },
            ],
            overlapping: false,
            span: Span::EMPTY,
        },
        TypeDefinition::Array {
            element: item,
            length: 3,
        },
        TypeDefinition::Array {
            element: row,
            length: 2,
        },
        TypeDefinition::Record {
            name: "top".into(),
            fields: vec![
                Field {
                    name: "x".into(),
                    value_type: int32(),
                },
                Field {
                    name: "cells".into(),
                    value_type: grid,
                },
            ],
            overlapping: false,
            span: Span::EMPTY,
        },
    ];
    let made_item = |r: u64, c: u64| {
        e(K::Record {
            value_type: item,
            fields: vec![
                ("n".into(), fixed(7, 32, Signedness::Signed)),
                (
                    "o".into(),
                    e(K::Own {
                        value: Box::new(fixed(1 << (3 * r + c), 32, Signedness::Signed)),
                        value_type: owner,
                    }),
                ),
            ],
        })
    };
    let made_row = |r: u64| {
        e(K::Array {
            value_type: row,
            elements: (0..3).map(|c| (c, made_item(r, c))).collect(),
        })
    };
    let made = e(K::Record {
        value_type: top,
        fields: vec![
            ("x".into(), fixed(1, 32, Signedness::Signed)),
            (
                "cells".into(),
                e(K::Array {
                    value_type: grid,
                    elements: (0..2).map(|r| (r, made_row(r))).collect(),
                }),
            ),
        ],
    });
    let fill = function(
        "fill",
        vec![],
        int32(),
        vec![
            Statement::Assign {
                name: "g".into(),
                value: made,
                span: Span::EMPTY,
            },
            Statement::Return {
                value: fixed(0, 32, Signedness::Signed),
            },
        ],
    );
    let owner_at = |r: u64, c: u64| {
        vec![
            Projection::Field("cells".into()),
            at(r),
            at(c),
            Projection::Field("o".into()),
        ]
    };
    let mut target = owner_at(1, 2);
    target.push(Projection::Target);
    let mut body = vec![
        Statement::Evaluate {
            value: call_("fill"),
        },
        Statement::Set {
            place: Place {
                root: "g".into(),
                path: target,
            },
            value: fixed(64 + 32, 32, Signedness::Signed),
            span: Span::EMPTY,
        },
    ];
    let mut sum = fixed(0, 32, Signedness::Signed);
    for r in 0..2 {
        for c in 0..3 {
            let n = format!("o{r}{c}");
            body.push(let_(
                &n,
                Some(owner),
                e(K::Move {
                    place: Place {
                        root: "g".into(),
                        path: owner_at(r, c),
                    },
                }),
            ));
            sum = op(
                BinaryOp::Add,
                sum,
                e(K::Target {
                    reference: Box::new(name(&n)),
                }),
            );
        }
    }
    body.push(let_("result", Some(int32()), sum));
    Program {
        types,
        globals: vec![Global {
            name: "g".into(),
            value_type: top,
            value: e(K::Zero(top)),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![fill],
        body,
        ..Program::default()
    }
}

/// The owners in arrays of several elements are found at each element,
/// one element's apart, in arrays of arrays too: the six owners of a
/// grid in a record written to a global are where the lowering finds
/// them, 16, 32, 48, 64, 80 and 96 bytes after the record's number, and
/// the global's block holds the blocks each reaches once the function
/// that made them has returned, so that the program writes through one
/// and reads all six back, 63 and the 64 written, 127. A lowering that
/// dropped the offsets, or put each element's at the wrong distance
/// from the one before, left those blocks to end with the function, and
/// the program read memory no block holds.
#[test]
fn the_owners_in_arrays_of_several_elements_are_found_at_each() {
    let program = owners_in_a_grid();
    program.check().expect("checks");
    let shape = Lowering::shape(&program);
    let top = ValueType::Aggregate(TypeId(4));
    assert_eq!(
        Lowering::new(&program, &shape).owners(top),
        vec![16, 32, 48, 64, 80, 96]
    );
    assert!(matches!(run(program).expect("runs"), Value::Int(127)));
}
