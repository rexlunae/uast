use uast_core::{ByteOrder, Span};
use uast_semantic::*;
fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn int() -> Expression {
    e(ExpressionKind::Literal(Literal::Integer("42".into())))
}
fn name(n: &str) -> Expression {
    e(ExpressionKind::Name(n.into()))
}
fn binding(n: &str) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: None,
        value: int(),
        span: Span::EMPTY,
    }
}
#[test]
fn resolves_shadowing_to_distinct_symbols_and_round_trips() {
    let p = Program {
        declarations: vec![],
        functions: vec![],
        body: vec![
            binding("x"),
            Statement::If {
                condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
                then_body: vec![
                    binding("x"),
                    Statement::Print {
                        values: vec![name("x")],
                    },
                ],
                else_body: vec![],
            },
            Statement::Print {
                values: vec![name("x")],
            },
        ],
        ..Default::default()
    };
    let a = p.check().unwrap();
    assert_ne!(a.references[0].symbol, a.references[1].symbol);
    assert_eq!(
        serde_json::from_str::<Program>(&serde_json::to_string(&p).unwrap()).unwrap(),
        p
    );
}
#[test]
fn rejects_unresolved_and_changed_types() {
    let p = Program {
        declarations: vec![],
        functions: vec![],
        body: vec![
            binding("x"),
            Statement::Assign {
                name: "x".into(),
                value: e(ExpressionKind::Literal(Literal::Boolean(true))),
                span: Span::EMPTY,
            },
            Statement::Print {
                values: vec![name("missing")],
            },
        ],
        ..Default::default()
    };
    assert_eq!(p.check().unwrap_err().len(), 2);
}
#[test]
fn verifies_recursive_signatures_and_all_path_returns() {
    let f = Function {
        name: "recur".into(),
        parameters: vec![],
        return_type: ValueType::Integer,
        body: vec![Statement::Return {
            value: e(ExpressionKind::Call {
                function: "recur".into(),
                arguments: vec![],
            }),
        }],
        span: Span::EMPTY,
    };
    assert!(
        Program {
            declarations: vec![],
            functions: vec![f.clone()],
            body: vec![],
            ..Default::default()
        }
        .check()
        .is_ok()
    );
    let mut no_return = f;
    no_return.body.clear();
    assert!(
        Program {
            declarations: vec![],
            functions: vec![no_return],
            body: vec![],
            ..Default::default()
        }
        .check()
        .is_err()
    );
}
#[test]
fn integer_division_is_never_silently_float_or_truncating() {
    let p = Program {
        declarations: vec![],
        functions: vec![],
        body: vec![Statement::Evaluate {
            value: e(ExpressionKind::Binary {
                op: BinaryOp::Divide,
                left: Box::new(int()),
                right: Box::new(int()),
            }),
        }],
        ..Default::default()
    };
    assert!(p.check().is_err());
}
#[test]
fn malformed_literals_and_return_outside_function_are_errors() {
    let p = Program {
        declarations: vec![],
        functions: vec![],
        body: vec![
            Statement::Let {
                name: "x".into(),
                value_type: None,
                value: e(ExpressionKind::Literal(Literal::Integer("0xdead".into()))),
                span: Span::EMPTY,
            },
            Statement::Return { value: int() },
        ],
        ..Default::default()
    };
    assert_eq!(p.check().unwrap_err().len(), 2);
}
#[test]
fn function_bodies_do_not_capture_top_level_bindings() {
    let p = Program {
        declarations: vec![],
        functions: vec![Function {
            name: "f".into(),
            parameters: vec![],
            return_type: ValueType::Integer,
            body: vec![Statement::Return { value: name("x") }],
            span: Span::EMPTY,
        }],
        body: vec![binding("x")],
        ..Default::default()
    };
    assert!(p.check().is_err());
}

fn fixed(value: &str, bits: u16, signedness: Signedness) -> Expression {
    e(ExpressionKind::Literal(Literal::Fixed {
        value: value.into(),
        bits,
        signedness,
    }))
}

fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    e(ExpressionKind::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn evaluate(values: Vec<Expression>) -> Program {
    Program {
        body: values
            .into_iter()
            .map(|value| Statement::Evaluate { value })
            .collect(),
        ..Program::default()
    }
}

const U32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Unsigned,
};

#[test]
fn fixed_literals_must_fit() {
    use Signedness::*;
    let ok = [
        ("255", 8, Unsigned),
        ("0", 1, Unsigned),
        ("1", 1, Unsigned),
        ("-1", 1, Signed),
        ("0", 1, Signed),
        ("127", 8, Signed),
        ("-128", 8, Signed),
        ("18446744073709551615", 64, Unsigned),
        ("-9223372036854775808", 64, Signed),
        ("00042", 8, Unsigned),
        ("340282366920938463463374607431768211455", 128, Unsigned),
    ];
    for (value, bits, signedness) in ok {
        assert!(
            evaluate(vec![fixed(value, bits, signedness)])
                .check()
                .is_ok(),
            "{value} {bits} {signedness:?}"
        );
    }
    let bad = [
        ("256", 8, Unsigned),
        ("2", 1, Unsigned),
        ("1", 1, Signed),
        ("128", 8, Signed),
        ("-129", 8, Signed),
        ("-1", 8, Unsigned),
        ("18446744073709551616", 64, Unsigned),
        ("0x10", 8, Unsigned),
        ("", 8, Unsigned),
        ("0", 0, Unsigned),
    ];
    for (value, bits, signedness) in bad {
        assert!(
            evaluate(vec![fixed(value, bits, signedness)])
                .check()
                .is_err(),
            "{value} {bits} {signedness:?}"
        );
    }
}

#[test]
fn fixed_arithmetic_keeps_its_type() {
    use Signedness::Unsigned;
    let a = || fixed("7", 32, Unsigned);
    let byte = || fixed("3", 8, Unsigned);
    let good = vec![
        binary(BinaryOp::Add, a(), a()),
        binary(BinaryOp::Divide, a(), a()),
        binary(BinaryOp::Remainder, a(), a()),
        binary(BinaryOp::BitXor, a(), a()),
        binary(BinaryOp::ShiftLeft, a(), byte()),
        binary(BinaryOp::Less, a(), a()),
        e(ExpressionKind::Unary {
            op: UnaryOp::BitNot,
            operand: Box::new(a()),
        }),
        e(ExpressionKind::Convert {
            to: ValueType::Fixed {
                bits: 64,
                signedness: Signedness::Signed,
            },
            value: Box::new(a()),
        }),
    ];
    assert!(evaluate(good).check().is_ok());
    for wrong in [
        binary(BinaryOp::Add, a(), byte()),
        binary(BinaryOp::FloorDivide, a(), a()),
        binary(BinaryOp::BitAnd, int(), int()),
        binary(BinaryOp::ShiftLeft, int(), byte()),
        e(ExpressionKind::Convert {
            to: ValueType::String,
            value: Box::new(a()),
        }),
    ] {
        assert!(evaluate(vec![wrong.clone()]).check().is_err(), "{wrong:?}");
    }
}

#[test]
fn memory_goes_through_pointers() {
    let pointer = || {
        e(ExpressionKind::Convert {
            to: ValueType::Pointer,
            value: Box::new(fixed("4096", 64, Signedness::Unsigned)),
        })
    };
    let load = |address: Expression| {
        e(ExpressionKind::Load {
            value_type: U32,
            address: Box::new(address),
            order: Some(ByteOrder::Little),
        })
    };
    let ok = Program {
        body: vec![Statement::Store {
            address: binary(
                BinaryOp::Add,
                pointer(),
                fixed("8", 64, Signedness::Unsigned),
            ),
            value: load(pointer()),
            order: Some(ByteOrder::Little),
        }],
        ..Program::default()
    };
    assert!(ok.check().is_ok());
    let json = serde_json::to_string(&ok).unwrap();
    assert_eq!(serde_json::from_str::<Program>(&json).unwrap(), ok);
    let wrong = Program {
        body: vec![Statement::Store {
            address: fixed("8", 64, Signedness::Unsigned),
            value: int(),
            order: None,
        }],
        ..Program::default()
    };
    assert_eq!(wrong.check().unwrap_err().len(), 2);
    let byte = || fixed("1", 8, Signedness::Unsigned);
    for (value, order) in [
        (byte(), Some(ByteOrder::Big)),
        (fixed("1", 16, Signedness::Unsigned), None),
    ] {
        let program = Program {
            body: vec![Statement::Store {
                address: pointer(),
                value,
                order,
            }],
            ..Program::default()
        };
        assert!(program.check().is_err(), "{order:?}");
    }
    let program = Program {
        body: vec![Statement::Store {
            address: pointer(),
            value: byte(),
            order: None,
        }],
        ..Program::default()
    };
    assert!(program.check().is_ok());
}

#[test]
fn declared_functions_are_callable() {
    let call = e(ExpressionKind::Call {
        function: "external".into(),
        arguments: vec![fixed("1", 32, Signedness::Unsigned)],
    });
    let mut program = evaluate(vec![call]);
    assert!(program.check().is_err());
    program.declarations.push(Declaration {
        name: "external".into(),
        parameters: vec![Parameter::new("x", U32, Span::EMPTY)],
        return_type: U32,
        span: Span::EMPTY,
        kind: uast_semantic::DeclarationKind::Function,
    });
    assert!(program.check().is_ok());
}

fn always() -> Expression {
    e(ExpressionKind::Literal(Literal::Boolean(true)))
}

#[test]
fn loops_name_their_exits() {
    let nested = |inner: Statement| Statement::While {
        condition: always(),
        label: Some("outer".into()),
        body: vec![Statement::While {
            condition: always(),
            label: None,
            body: vec![inner],
        }],
    };
    for exit in [
        Statement::Break { label: None },
        Statement::Break {
            label: Some("outer".into()),
        },
        Statement::Continue {
            label: Some("outer".into()),
        },
    ] {
        let program = Program {
            body: vec![nested(exit.clone())],
            ..Program::default()
        };
        assert!(program.check().is_ok(), "{exit:?}");
    }
    for wrong in [
        vec![Statement::Break { label: None }],
        vec![nested(Statement::Continue {
            label: Some("missing".into()),
        })],
    ] {
        let program = Program {
            body: wrong.clone(),
            ..Program::default()
        };
        assert!(program.check().is_err(), "{wrong:?}");
    }
}

#[test]
fn a_loop_without_a_break_out_never_ends() {
    let function = |body: Vec<Statement>| Function {
        name: "f".into(),
        parameters: vec![],
        return_type: ValueType::Integer,
        body,
        span: Span::EMPTY,
    };
    let forever = |exit: Statement| Statement::While {
        condition: always(),
        label: Some("outer".into()),
        body: vec![Statement::While {
            condition: always(),
            label: None,
            body: vec![
                Statement::If {
                    condition: always(),
                    then_body: vec![Statement::Return { value: int() }],
                    else_body: vec![],
                },
                exit,
            ],
        }],
    };
    // Leaving the inner loop only restarts the outer one.
    let program = Program {
        functions: vec![function(vec![forever(Statement::Break { label: None })])],
        ..Program::default()
    };
    assert!(program.check().is_ok());
    let program = Program {
        functions: vec![function(vec![forever(Statement::Break {
            label: Some("outer".into()),
        })])],
        ..Program::default()
    };
    assert!(program.check().is_err());
}

#[test]
fn gotos_reach_labels_in_their_body() {
    let function = |body: Vec<Statement>| Function {
        name: "f".into(),
        parameters: vec![],
        return_type: ValueType::Integer,
        body,
        span: Span::EMPTY,
    };
    let jump = |label: &str| Statement::Goto {
        label: label.into(),
    };
    let label = |name: &str| Statement::Label { name: name.into() };
    let ok = Program {
        functions: vec![function(vec![
            Statement::If {
                condition: always(),
                then_body: vec![jump("out")],
                else_body: vec![Statement::Return { value: int() }],
            },
            label("out"),
            Statement::Return { value: int() },
        ])],
        ..Program::default()
    };
    assert!(ok.check().is_ok());
    // Code after a label must return again, whatever came before it.
    let falls_off = Program {
        functions: vec![function(vec![jump("out"), label("out")])],
        ..Program::default()
    };
    assert!(falls_off.check().is_err());
    let elsewhere = Program {
        functions: vec![function(vec![
            jump("out"),
            Statement::Return { value: int() },
        ])],
        body: vec![label("out")],
        ..Program::default()
    };
    assert!(elsewhere.check().is_err());
    let twice = Program {
        body: vec![label("a"), label("a")],
        ..Program::default()
    };
    assert!(twice.check().is_err());
}

#[test]
fn return_checking_follows_jumps() {
    let function = |body: Vec<Statement>| Program {
        functions: vec![Function {
            name: "f".into(),
            parameters: vec![],
            return_type: ValueType::Integer,
            body,
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    let jump = |label: &str| Statement::Goto {
        label: label.into(),
    };
    let label = |name: &str| Statement::Label { name: name.into() };
    let ret = || Statement::Return { value: int() };
    // A jump into a nested label whose arm then falls off the function.
    let nested = function(vec![
        jump("end"),
        Statement::If {
            condition: always(),
            then_body: vec![label("end")],
            else_body: vec![],
        },
    ]);
    assert!(nested.check().is_err());
    // A label no jump reaches does not need a return after it.
    assert!(function(vec![ret(), label("unused")]).check().is_ok());
    // A jump out of a loop to a label after it, which returns.
    let out = function(vec![
        Statement::While {
            condition: always(),
            label: None,
            body: vec![jump("out")],
        },
        label("out"),
        ret(),
    ]);
    assert!(out.check().is_ok());
    // ...and one that falls off after it.
    let falls = function(vec![
        Statement::While {
            condition: always(),
            label: None,
            body: vec![jump("out")],
        },
        ret(),
        label("out"),
    ]);
    assert!(falls.check().is_err());
    // A jump into a loop whose body returns never tests the condition.
    let never = || e(ExpressionKind::Literal(Literal::Boolean(false)));
    let into = |tail: Vec<Statement>| {
        let mut body = vec![label("inside")];
        body.extend(tail);
        function(vec![
            jump("inside"),
            Statement::While {
                condition: never(),
                label: None,
                body,
            },
        ])
    };
    assert!(into(vec![ret()]).check().is_ok());
    // ...but one whose body runs on reaches the condition and leaves the loop.
    assert!(into(vec![]).check().is_err());
    assert!(
        into(vec![Statement::Continue { label: None }])
            .check()
            .is_err()
    );
}

#[test]
fn zero_width_integers_and_bad_declarations_are_errors() {
    let empty = ValueType::Fixed {
        bits: 0,
        signedness: Signedness::Unsigned,
    };
    let declaration = |parameters: Vec<Parameter>, return_type| Program {
        declarations: vec![Declaration {
            name: "external".into(),
            parameters,
            return_type,
            span: Span::EMPTY,
            kind: uast_semantic::DeclarationKind::Function,
        }],
        ..Program::default()
    };
    let parameter = |name: &str, value_type| Parameter::new(name, value_type, Span::EMPTY);
    assert!(declaration(vec![], empty).check().is_err());
    assert!(
        declaration(vec![parameter("x", empty)], U32)
            .check()
            .is_err()
    );
    assert!(
        declaration(vec![parameter("x", U32), parameter("x", U32)], U32)
            .check()
            .is_err()
    );
    assert!(declaration(vec![parameter("", U32)], U32).check().is_err());
    assert!(declaration(vec![parameter("x", U32)], U32).check().is_ok());
}

#[test]
fn vectors_act_lane_by_lane_and_keep_their_width() {
    use Signedness::Unsigned;
    let u32x4 = ValueType::Vector {
        lanes: 4,
        bits: 32,
        signedness: Unsigned,
    };
    let u16x8 = ValueType::Vector {
        lanes: 8,
        bits: 16,
        signedness: Unsigned,
    };
    let convert = |to: ValueType, value: Expression| {
        e(ExpressionKind::Convert {
            to,
            value: Box::new(value),
        })
    };
    let wide = || fixed("1", 128, Unsigned);
    let v = || convert(u32x4, wide());
    let w = || convert(u16x8, wide());
    let typed = |name: &str, value_type: ValueType, value: Expression| Statement::Let {
        name: name.into(),
        value_type: Some(value_type),
        value,
        span: Span::EMPTY,
    };
    let good = Program {
        body: vec![
            typed("sum", u32x4, binary(BinaryOp::Add, v(), v())),
            typed("mask", u32x4, binary(BinaryOp::Equal, v(), v())),
            typed(
                "shifted",
                u32x4,
                binary(BinaryOp::ShiftLeft, v(), fixed("3", 32, Unsigned)),
            ),
            typed("each", u32x4, binary(BinaryOp::ShiftRight, v(), v())),
            typed("halves", u16x8, convert(u16x8, v())),
            typed(
                "lane",
                U32,
                e(ExpressionKind::Index {
                    value: Box::new(v()),
                    index: Box::new(fixed("2", 32, Unsigned)),
                }),
            ),
            typed(
                "inverted",
                u32x4,
                e(ExpressionKind::Unary {
                    op: UnaryOp::BitNot,
                    operand: Box::new(v()),
                }),
            ),
        ],
        ..Program::default()
    };
    if let Err(errors) = good.check() {
        panic!("{errors:?}");
    }
    // One byte has no byte order, whether a number or a vector of one lane.
    let byte_vector = ValueType::Vector {
        lanes: 1,
        bits: 8,
        signedness: Unsigned,
    };
    let at = || convert(ValueType::Pointer, fixed("4096", 64, Unsigned));
    let one_byte = Program {
        body: vec![
            Statement::Evaluate {
                value: e(ExpressionKind::Load {
                    value_type: byte_vector,
                    address: Box::new(at()),
                    order: None,
                }),
            },
            Statement::Store {
                address: at(),
                value: convert(byte_vector, fixed("7", 8, Unsigned)),
                order: None,
            },
        ],
        ..Program::default()
    };
    if let Err(errors) = one_byte.check() {
        panic!("{errors:?}");
    }
    let bad = [
        // Only conversions that keep every bit.
        convert(u32x4, fixed("1", 64, Unsigned)),
        convert(U32, v()),
        // Lane-wise operators need one vector type on both sides.
        binary(BinaryOp::Add, v(), w()),
        binary(BinaryOp::Add, v(), fixed("1", 32, Unsigned)),
        // A shift by a vector needs one amount per lane.
        binary(BinaryOp::ShiftLeft, v(), w()),
        convert(
            ValueType::Vector {
                lanes: 0,
                bits: 32,
                signedness: Unsigned,
            },
            fixed("0", 128, Unsigned),
        ),
    ];
    for value in bad {
        let shown = format!("{value:?}");
        assert!(evaluate(vec![value]).check().is_err(), "{shown}");
    }
}

/// A function given another name has it wherever an expression names
/// it, however deep: in the arms of a conditional, in what is assigned,
/// and where the function is a value.
#[test]
fn a_renamed_function_is_renamed_inside_every_expression() {
    let call = || {
        e(ExpressionKind::Call {
            function: "one".into(),
            arguments: vec![],
        })
    };
    let mut program = Program {
        functions: vec![Function {
            name: "one".into(),
            parameters: vec![],
            return_type: ValueType::Integer,
            body: vec![Statement::Return { value: int() }],
            span: Span::EMPTY,
        }],
        body: vec![
            Statement::Let {
                name: "chosen".into(),
                value_type: None,
                value: e(ExpressionKind::Conditional {
                    condition: Box::new(e(ExpressionKind::Literal(Literal::Boolean(true)))),
                    then_value: Box::new(call()),
                    else_value: Box::new(e(ExpressionKind::Tuple {
                        elements: vec![call()],
                    })),
                }),
                span: Span::EMPTY,
            },
            Statement::Let {
                name: "held".into(),
                value_type: None,
                value: e(ExpressionKind::Function { name: "one".into() }),
                span: Span::EMPTY,
            },
            Statement::Evaluate {
                value: e(ExpressionKind::Assign {
                    name: "chosen".into(),
                    value: Box::new(call()),
                }),
            },
        ],
        ..Program::default()
    };
    program.rename_function("one", "uno");
    assert_eq!(program.functions[0].name, "uno");
    let written = format!("{:?}", program.body);
    assert!(!written.contains("\"one\""), "{written}");
    assert_eq!(written.matches("\"uno\"").count(), 4, "{written}");
}

/// A variable that has the name of a function is given a name of its
/// own where the name is the variable's, and a call by the name is
/// still of the function: a parameter throughout its function, a
/// variable a statement binds from there to the end of its list.
#[test]
fn a_variable_named_as_a_function_gets_a_name_of_its_own() {
    let call = || {
        e(ExpressionKind::Call {
            function: "one".into(),
            arguments: vec![],
        })
    };
    let bind = |n: &str, value: Expression| Statement::Let {
        name: n.into(),
        value_type: Some(U32),
        value,
        span: Span::EMPTY,
    };
    let function = |n: &str, parameters: Vec<Parameter>, body: Vec<Statement>| Function {
        name: n.into(),
        parameters,
        return_type: U32,
        body,
        span: Span::EMPTY,
    };
    let add = |left, right| binary(BinaryOp::Add, left, right);
    let mut program = Program {
        functions: vec![
            function(
                "one",
                vec![],
                vec![Statement::Return {
                    value: fixed("1", 32, Signedness::Unsigned),
                }],
            ),
            // A parameter, with the name it would be given taken.
            function(
                "two",
                vec![Parameter::new("one", U32, Span::EMPTY)],
                vec![
                    bind("one_", add(name("one"), call())),
                    Statement::Return {
                        value: add(name("one_"), name("one")),
                    },
                ],
            ),
            // A variable of one list: the call before it and the call
            // after its list are of the function.
            function(
                "three",
                vec![],
                vec![
                    bind("first", call()),
                    Statement::If {
                        condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
                        then_body: vec![
                            bind("one", add(call(), name("first"))),
                            Statement::Return {
                                value: add(name("one"), call()),
                            },
                        ],
                        else_body: vec![],
                    },
                    Statement::Return {
                        value: add(name("first"), call()),
                    },
                ],
            ),
        ],
        ..Program::default()
    };
    program.claims.locals.insert(
        "three".into(),
        std::collections::BTreeMap::from([("one".to_string(), U32)]),
    );
    assert!(program.check().is_err());
    program.name_variables_apart();
    program
        .check()
        .unwrap_or_else(|e| panic!("checks apart: {e:?}"));
    assert_eq!(program.functions[1].parameters[0].name, "one__");
    let two = format!("{:?}", program.functions[1].body);
    assert_eq!(two.matches("Name(\"one__\")").count(), 2, "{two}");
    assert_eq!(two.matches("function: \"one\"").count(), 1, "{two}");
    let three = format!("{:?}", program.functions[2].body);
    assert_eq!(three.matches("name: \"one_\"").count(), 1, "{three}");
    assert_eq!(three.matches("Name(\"one_\")").count(), 1, "{three}");
    assert_eq!(three.matches("function: \"one\"").count(), 4, "{three}");
    assert!(program.claims.locals["three"].contains_key("one_"));
    assert!(!program.claims.locals["three"].contains_key("one"));
    // Nothing is left to rename.
    let named = program.clone();
    program.name_variables_apart();
    assert_eq!(program, named);
}

/// `count` records, each holding a number and then the next, but the
/// last, which holds a number alone: the first holds every other, each
/// nested in the one before.
fn nested(count: usize) -> Program {
    let i32 = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let field = |name: &str, value_type: ValueType| Field {
        name: name.into(),
        value_type,
    };
    Program {
        types: (0..count)
            .map(|i| TypeDefinition::Record {
                name: format!("r{i}"),
                fields: if i + 1 < count {
                    vec![
                        field("n", i32),
                        field("next", ValueType::Aggregate(TypeId(i as u32 + 1))),
                    ]
                } else {
                    vec![field("n", i32)]
                },
                overlapping: false,
                span: Span::EMPTY,
            })
            .collect(),
        ..Program::default()
    }
}

/// A record nested in as many as four thousand others is laid out, and
/// the program that defines them checked, on a thread with Rust's
/// default stack of two mebibytes: each record is laid out by a walk
/// that keeps the records it is laying out on the heap, where a call
/// for each record nested took near a kibibyte of the stack in a build
/// for tests, and so more than three mebibytes for the first record.
#[test]
fn a_record_nested_in_thousands_is_laid_out_on_a_thread_of_the_default_stack() {
    const COUNT: usize = 4000;
    let program = nested(COUNT);
    let laid = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            program.check().expect("checks");
            program.layout(ValueType::Aggregate(TypeId(0)))
        })
        .expect("spawns")
        .join()
        .expect("lays out");
    assert_eq!(
        laid,
        Some(Layout {
            size: 4 * COUNT as u64,
            align: 4
        })
    );
}

/// A program of `count` records, each with a finalizer that adds its
/// `id` to the global `log`, and a function that binds a variable of
/// it, reads its `id` many times and lets it end.
fn records_finalized(count: u32) -> Program {
    const I32: ValueType = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let fixed = |value: i64| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: value.to_string(),
            bits: 32,
            signedness: Signedness::Signed,
        }))
    };
    let field = |root: &str, field: &str| {
        e(ExpressionKind::Field {
            value: Box::new(name(root)),
            field: field.into(),
        })
    };
    let add = |left: Expression, right: Expression| {
        e(ExpressionKind::Binary {
            op: BinaryOp::Add,
            left: Box::new(left),
            right: Box::new(right),
        })
    };
    let mut program = Program {
        globals: vec![Global {
            name: "log".into(),
            value_type: I32,
            value: fixed(0),
            span: Span::EMPTY,
            constant: false,
        }],
        ..Program::default()
    };
    for i in 0..count {
        let record = ValueType::Aggregate(TypeId(2 * i));
        program.types.push(TypeDefinition::Record {
            name: format!("r{i}"),
            fields: vec![Field {
                name: "id".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        });
        program.types.push(TypeDefinition::Access {
            target: record,
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        });
        let reached = e(ExpressionKind::Field {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(name("t")),
            })),
            field: "id".into(),
        });
        program.functions.push(Function {
            name: format!("end_{i}"),
            parameters: vec![Parameter::new(
                "t",
                ValueType::Reference(TypeId(2 * i + 1)),
                Span::EMPTY,
            )],
            return_type: ValueType::Unit,
            body: vec![Statement::Assign {
                name: "log".into(),
                value: add(name("log"), reached),
                span: Span::EMPTY,
            }],
            span: Span::EMPTY,
        });
        let mut body = vec![Statement::Let {
            name: "v".into(),
            value_type: Some(record),
            value: e(ExpressionKind::Record {
                value_type: record,
                fields: vec![("id".into(), fixed(i64::from(i) + 1))],
            }),
            span: Span::EMPTY,
        }];
        for _ in 0..64 {
            body.push(Statement::Assign {
                name: "log".into(),
                value: add(name("log"), field("v", "id")),
                span: Span::EMPTY,
            });
        }
        program.functions.push(Function {
            name: format!("hold_{i}"),
            parameters: vec![],
            return_type: ValueType::Unit,
            body,
            span: Span::EMPTY,
        });
        program.members.push(Member {
            of: TypeId(2 * i),
            function: format!("end_{i}"),
            name: "end".into(),
            role: MemberRole::Finalizer,
        });
    }
    program
}

/// The check finds a member's function by its name, and whether a
/// value's record has a finalizer, in what it reads of the program once,
/// so that a program of four times as many records with finalizers,
/// each read many times, is checked in less than eight times as long,
/// where looking through every member for each value took sixteen.
/// Each size is timed as the least of three runs, the two in turn.
#[test]
fn a_program_of_many_finalized_records_is_checked_in_time_near_linear_in_them() {
    const COUNT: u32 = 2400;
    let checking = |program: &Program| {
        let started = std::time::Instant::now();
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        started.elapsed()
    };
    let (few, many) = (records_finalized(COUNT / 4), records_finalized(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(checking(&few));
        least_many = least_many.min(checking(&many));
    }
    assert!(
        least_many < least_few * 8,
        "checking {COUNT} records took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
}

/// What [`Owners`] reads of a program's types and members once answers
/// as the program does for each type: which records have a finalizer,
/// the first stated, and which types hold an owner, whether a reference
/// that owns what it reaches or a record with a finalizer, as a field, an
/// element of an array or of a run, or a part of a part.
#[test]
fn what_is_read_of_the_owners_once_is_what_the_program_says() {
    let at = |i: u32| ValueType::Aggregate(TypeId(i));
    let reaching = |i: u32| ValueType::Reference(TypeId(i));
    let record = |name: &str, fields: &[ValueType]| TypeDefinition::Record {
        name: name.into(),
        fields: fields
            .iter()
            .enumerate()
            .map(|(i, value_type)| Field {
                name: format!("f{i}"),
                value_type: *value_type,
            })
            .collect(),
        overlapping: false,
        span: Span::EMPTY,
    };
    let access = |target: ValueType, hold: Hold| TypeDefinition::Access {
        target,
        hold,
        nullable: true,
    };
    let i32 = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let program = Program {
        types: vec![
            // 0: a plain record; 1: an owner of one; 2: a borrow of one.
            record("plain", &[i32]),
            access(at(0), Hold::Owned),
            access(at(0), Hold::Borrowed { mutable: true }),
            // 3: holds the owner; 4: holds the borrow.
            record("owning", &[i32, reaching(1)]),
            record("lending", &[reaching(2)]),
            // 5: an array of 3; 6: a run of 3; 7: an array of 0.
            TypeDefinition::Array {
                element: at(3),
                length: 2,
            },
            TypeDefinition::Run {
                element: at(3),
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Array {
                element: at(0),
                length: 2,
            },
            // 8: holds 10, defined after it; 9: has two finalizers.
            record("before", &[at(10)]),
            record("finalized", &[i32]),
            // 10: holds the array of 3, after 8 that holds it.
            record("after", &[at(5)]),
            // 11: holds the finalized record; 12: an array of it.
            record("holding", &[at(9)]),
            TypeDefinition::Array {
                element: at(9),
                length: 1,
            },
            // 13: holds the plain record, its array and the borrow.
            record("none", &[at(0), at(7), at(4)]),
        ],
        members: vec![
            Member {
                of: TypeId(9),
                function: "end_9".into(),
                name: "end".into(),
                role: MemberRole::Finalizer,
            },
            Member {
                of: TypeId(9),
                function: "also_9".into(),
                name: "also".into(),
                role: MemberRole::Finalizer,
            },
        ],
        ..Program::default()
    };
    let owners = Owners::new(&program);
    let mut holding = vec![];
    for i in 0..program.types.len() as u32 {
        for ty in [at(i), reaching(i)] {
            assert_eq!(owners.holds_owner(ty), program.holds_owner(ty), "{ty:?}");
            assert_eq!(owners.finalized(ty), program.finalized(ty), "{ty:?}");
            if owners.holds_owner(ty) {
                holding.push(ty);
            }
        }
        assert_eq!(
            owners.finalizer(TypeId(i)),
            program
                .finalizer(TypeId(i))
                .map(|member| member.function.as_str()),
        );
    }
    assert_eq!(
        holding,
        vec![
            reaching(1),
            at(3),
            at(5),
            at(6),
            at(8),
            at(9),
            at(10),
            at(11),
            at(12)
        ]
    );
    assert!(owners.any_finalized());
    assert!(!Owners::new(&Program::default()).any_finalized());
}

/// `depth` records, each holding the next, the last an owner of a number
/// that may hold nothing; and a function that makes the first as its
/// zero and reads it whole into another variable.
fn owner_nested(depth: u32) -> Program {
    let i32 = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let mut types: Vec<TypeDefinition> = (0..depth)
        .map(|i| TypeDefinition::Record {
            name: format!("r{i}"),
            fields: vec![Field {
                name: "next".into(),
                value_type: if i + 1 < depth {
                    ValueType::Aggregate(TypeId(i + 1))
                } else {
                    ValueType::Reference(TypeId(depth))
                },
            }],
            overlapping: false,
            span: Span::EMPTY,
        })
        .collect();
    types.push(TypeDefinition::Access {
        target: i32,
        hold: Hold::Owned,
        nullable: true,
    });
    let first = ValueType::Aggregate(TypeId(0));
    Program {
        types,
        functions: vec![Function {
            name: "f".into(),
            parameters: vec![],
            return_type: ValueType::Unit,
            body: vec![
                Statement::Let {
                    name: "v".into(),
                    value_type: Some(first),
                    value: e(ExpressionKind::Zero(first)),
                    span: Span::EMPTY,
                },
                Statement::Let {
                    name: "w".into(),
                    value_type: Some(first),
                    value: name("v"),
                    span: Span::EMPTY,
                },
            ],
            span: Span::EMPTY,
        }],
        ..Program::default()
    }
}

/// A value holds an owner however deep in it the owner is: a record
/// that holds one a hundred records down is not copied, and the program
/// and what is read of its owners once both say that it holds one,
/// where the program looked no more than sixty-four records down and
/// the check let the copy be.
#[test]
fn a_record_that_holds_an_owner_nested_deep_is_not_copied() {
    let program = owner_nested(100);
    let first = ValueType::Aggregate(TypeId(0));
    assert!(program.holds_owner(first));
    assert!(Owners::new(&program).holds_owner(first));
    let errors = program.check().expect_err("a copy of an owner");
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("an owner is not copied")),
        "{errors:?}"
    );
    // Without the owner the copy is a value's.
    let mut plain = program;
    plain.types.pop();
    let TypeDefinition::Record { fields, .. } = &mut plain.types[99] else {
        panic!("a record");
    };
    fields[0].value_type = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    assert!(!plain.holds_owner(first));
    plain.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
}

/// A record of `count` numbers, and a function that makes one as its zero
/// and reads it whole into four times `count` other variables.
fn read_whole(count: u32) -> Program {
    let i32 = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let record = ValueType::Aggregate(TypeId(0));
    let mut body = vec![Statement::Let {
        name: "v".into(),
        value_type: Some(record),
        value: e(ExpressionKind::Zero(record)),
        span: Span::EMPTY,
    }];
    for i in 0..4 * count {
        body.push(Statement::Let {
            name: format!("w{i}"),
            value_type: Some(record),
            value: name("v"),
            span: Span::EMPTY,
        });
    }
    Program {
        types: vec![TypeDefinition::Record {
            name: "r".into(),
            fields: (0..count)
                .map(|i| Field {
                    name: format!("f{i}"),
                    value_type: i32,
                })
                .collect(),
            overlapping: false,
            span: Span::EMPTY,
        }],
        functions: vec![Function {
            name: "f".into(),
            parameters: vec![],
            return_type: ValueType::Unit,
            body,
            span: Span::EMPTY,
        }],
        ..Program::default()
    }
}

/// Whether a value read whole holds an owner is found in what the check
/// reads of the program's types once, not by a walk of the value's
/// parts for each read: a record of four times as many fields, read
/// whole four times as many times, is checked in less than eight times
/// as long, where it took thirteen. Each size is timed as the least of
/// three runs, the two in turn.
#[test]
fn a_record_of_many_fields_read_whole_many_times_is_checked_in_time_near_linear_in_them() {
    const COUNT: u32 = 4000;
    let checking = |program: &Program| {
        let started = std::time::Instant::now();
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        started.elapsed()
    };
    let (few, many) = (read_whole(COUNT / 4), read_whole(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(checking(&few));
        least_many = least_many.min(checking(&many));
    }
    assert!(
        least_many < least_few * 8,
        "checking {COUNT} fields read {} times took {least_many:?}, {} {least_few:?}",
        4 * COUNT,
        COUNT / 4
    );
}
