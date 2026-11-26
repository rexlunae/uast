//! Simplifies small semantic functions and checks what folds, what stays, and that
//! the result still checks and computes the same.

mod semantic_run;

use semantic_run::{Interpreter, Printer, RunValue};
use uast_core::{ByteOrder, Span};
use uast_semantic::*;

const WORD: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Unsigned,
};

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn name(n: &str) -> Expression {
    e(ExpressionKind::Name(n.into()))
}

fn constant(value: u128) -> Expression {
    e(ExpressionKind::Literal(Literal::Fixed {
        value: value.to_string(),
        bits: 32,
        signedness: Signedness::Unsigned,
    }))
}

fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    e(ExpressionKind::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn convert(to: ValueType, value: Expression) -> Expression {
    e(ExpressionKind::Convert {
        to,
        value: Box::new(value),
    })
}

fn bind(n: &str, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(WORD),
        value,
        span: Span::EMPTY,
    }
}

fn assign(n: &str, value: Expression) -> Statement {
    Statement::Assign {
        name: n.into(),
        value,
        span: Span::EMPTY,
    }
}

fn give(value: Expression) -> Statement {
    Statement::Return { value }
}

fn load(address: Expression) -> Expression {
    e(ExpressionKind::Load {
        value_type: WORD,
        address: Box::new(convert(ValueType::Pointer, address)),
        order: Some(ByteOrder::Little),
    })
}

fn store(address: Expression, value: Expression) -> Statement {
    Statement::Store {
        address: convert(ValueType::Pointer, address),
        value,
        order: Some(ByteOrder::Little),
    }
}

/// A program of one function `f` of `x` and `y`, words, giving a word.
fn program(body: Vec<Statement>) -> Program {
    let parameter = |n: &str| Parameter::new(n, WORD, Span::EMPTY);
    Program {
        functions: vec![Function {
            name: "f".into(),
            parameters: vec![parameter("x"), parameter("y")],
            return_type: WORD,
            body,
            span: Span::EMPTY,
        }],
        body: vec![],
        declarations: vec![Declaration {
            name: "g".into(),
            parameters: vec![],
            return_type: WORD,
            span: Span::EMPTY,
            kind: uast_semantic::DeclarationKind::Function,
        }],
        ..Default::default()
    }
}

/// `body` simplified, after checking it and its simplification and that both give
/// the same results for some arguments.
fn simplified(body: Vec<Statement>) -> Vec<Statement> {
    let before = program(body);
    before.check().unwrap();
    let mut after = before.clone();
    after.simplify();
    if let Err(errors) = after.check() {
        panic!("{errors:?}\n{}", Printer::function(&after.functions[0]));
    }
    if !uses_g(&before.functions[0].body) {
        for (x, y) in [(0, 0), (3, 5), (7, 2), (5, 0x8000_0000)] {
            let arguments = [RunValue::fixed(x, WORD), RunValue::fixed(y, WORD)];
            let run = |p: &Program| {
                let mut interpreter = Interpreter::new(p);
                interpreter.memory.insert(x as u64, 9);
                interpreter.call("f", &arguments).bits()
            };
            assert_eq!(run(&before), run(&after), "f({x}, {y})");
        }
    }
    after.functions.remove(0).body
}

fn uses_g(body: &[Statement]) -> bool {
    format!("{body:?}").contains("\"g\"")
}

/// `body` as one line of text.
fn text(body: &[Statement]) -> String {
    let printed = Printer::function(&Function {
        name: String::new(),
        parameters: vec![],
        return_type: ValueType::Unit,
        body: body.to_vec(),
        span: Span::EMPTY,
    });
    let lines: Vec<&str> = printed.lines().map(str::trim).collect();
    lines[1..lines.len() - 1].join(" ")
}

#[test]
fn a_value_read_once_folds_into_its_reader() {
    let body = simplified(vec![
        bind("a", binary(BinaryOp::Add, name("x"), constant(1))),
        bind("b", binary(BinaryOp::Multiply, name("a"), name("y"))),
        give(name("b")),
    ]);
    assert_eq!(text(&body), "return ((x + 1) * y);");
}

#[test]
fn a_value_read_twice_stays() {
    let body = simplified(vec![
        bind("a", binary(BinaryOp::Add, name("x"), constant(1))),
        give(binary(BinaryOp::Multiply, name("a"), name("a"))),
    ]);
    assert_eq!(text(&body), "let a: u32 = (x + 1); return (a * a);");
}

#[test]
fn a_load_does_not_move_past_a_store() {
    let body = simplified(vec![
        bind("a", load(name("x"))),
        store(name("x"), constant(4)),
        give(name("a")),
    ]);
    assert_eq!(
        text(&body),
        "let a: u32 = *(u32 *)pointer(x); *pointer(x) = 4; return a;"
    );
}

#[test]
fn a_value_does_not_move_past_a_write_to_what_it_reads() {
    let body = simplified(vec![
        bind("a", binary(BinaryOp::Add, name("x"), constant(1))),
        assign("x", constant(5)),
        give(binary(
            BinaryOp::Add,
            binary(BinaryOp::Multiply, name("a"), name("x")),
            name("x"),
        )),
    ]);
    assert_eq!(
        text(&body),
        "let a: u32 = (x + 1); x = 5; return ((a * x) + x);"
    );
}

#[test]
fn a_value_reading_its_own_variable_folds() {
    let body = simplified(vec![
        assign("x", binary(BinaryOp::Add, name("x"), constant(1))),
        assign("x", binary(BinaryOp::Multiply, name("x"), constant(2))),
        give(name("x")),
    ]);
    assert_eq!(text(&body), "return ((x + 1) * 2);");
}

#[test]
fn dead_writes_go_and_calls_stay() {
    let call = e(ExpressionKind::Call {
        function: "g".into(),
        arguments: vec![],
    });
    let body = simplified(vec![
        bind("a", constant(0)),
        assign("a", constant(1)),
        assign("y", call),
        assign("a", constant(2)),
        give(name("a")),
    ]);
    assert_eq!(text(&body), "g(); return 2;");
}

#[test]
fn a_write_read_through_a_jump_back_stays() {
    // let n = 0; top: if n == x { return n } n = n + 1; goto top
    let body = simplified(vec![
        bind("n", constant(0)),
        Statement::Label { name: "top".into() },
        Statement::If {
            condition: binary(BinaryOp::Equal, name("n"), convert(WORD, name("x"))),
            then_body: vec![give(name("n"))],
            else_body: vec![],
        },
        assign("n", binary(BinaryOp::Add, name("n"), constant(1))),
        Statement::Goto {
            label: "top".into(),
        },
    ]);
    assert_eq!(
        text(&body),
        "let n: u32 = 0; top: if (n == x) { return n; } n = (n + 1); goto top;"
    );
}

#[test]
fn a_write_read_after_a_loop_stays() {
    // let n = x; while true { if n == 0 { break } n = n - 1 } return n + y
    let body = simplified(vec![
        bind("n", name("x")),
        bind("m", constant(7)),
        Statement::While {
            condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
            body: vec![
                assign("m", name("n")),
                Statement::If {
                    condition: binary(BinaryOp::Equal, name("n"), constant(0)),
                    then_body: vec![Statement::Break { label: None }],
                    else_body: vec![],
                },
                assign("n", binary(BinaryOp::Subtract, name("n"), constant(1))),
                Statement::Continue { label: None },
            ],
            label: None,
        },
        give(binary(BinaryOp::Add, name("m"), name("y"))),
    ]);
    assert_eq!(
        text(&body),
        "let n: u32 = x; let m: u32 = 7; while true { m = n; if (n == 0) { break ; } \
         n = (n - 1); } return (m + y);"
    );
}

#[test]
fn a_loop_that_leaves_first_tests_its_condition() {
    let body = simplified(vec![
        bind("n", name("x")),
        Statement::While {
            condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
            body: vec![
                Statement::If {
                    condition: binary(BinaryOp::Equal, name("n"), constant(0)),
                    then_body: vec![Statement::Break { label: None }],
                    else_body: vec![],
                },
                assign("n", binary(BinaryOp::Subtract, name("n"), constant(1))),
            ],
            label: None,
        },
        give(name("n")),
    ]);
    assert_eq!(
        text(&body),
        "let n: u32 = x; while (n != 0) { n = (n - 1); } return n;"
    );
}

#[test]
fn an_else_alone_tests_the_opposite() {
    let body = simplified(vec![
        bind("a", name("x")),
        Statement::If {
            condition: binary(BinaryOp::Less, name("x"), name("y")),
            then_body: vec![],
            else_body: vec![assign("a", name("y"))],
        },
        give(name("a")),
    ]);
    assert_eq!(
        text(&body),
        "let a: u32 = x; if (x >= y) { a = y; } return a;"
    );
}

#[test]
fn the_flags_of_a_subtraction_become_a_comparison() {
    let signed = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let bit = ValueType::Fixed {
        bits: 1,
        signedness: Signedness::Unsigned,
    };
    let negative = |value: Expression| {
        convert(
            bit,
            binary(
                BinaryOp::Less,
                convert(signed, value),
                convert(signed, constant(0)),
            ),
        )
    };
    let difference = || binary(BinaryOp::Subtract, name("x"), name("y"));
    let overflow = negative(binary(
        BinaryOp::BitAnd,
        binary(BinaryOp::BitXor, name("x"), name("y")),
        binary(BinaryOp::BitXor, name("x"), difference()),
    ));
    let flag = |n: &str, value: Expression| Statement::Let {
        name: n.into(),
        value_type: Some(bit),
        value,
        span: Span::EMPTY,
    };
    let body = simplified(vec![
        flag("sign", negative(difference())),
        flag("overflow", overflow),
        Statement::If {
            condition: binary(BinaryOp::NotEqual, name("sign"), name("overflow")),
            then_body: vec![give(name("x"))],
            else_body: vec![give(name("y"))],
        },
    ]);
    assert_eq!(
        text(&body),
        "if (i32(x) < i32(y)) { return x; } else { return y; }"
    );
}

#[test]
fn a_body_binding_a_name_twice_stays() {
    let body = vec![
        bind("a", name("x")),
        Statement::If {
            condition: binary(BinaryOp::Equal, name("x"), name("y")),
            then_body: vec![bind("a", name("y")), give(name("a"))],
            else_body: vec![],
        },
        give(name("a")),
    ];
    assert_eq!(simplified(body.clone()), body);
}

#[test]
fn a_write_read_after_a_tested_loop_stays() {
    let body = simplified(vec![
        bind("n", name("x")),
        bind("m", constant(0)),
        assign("m", binary(BinaryOp::Add, name("y"), constant(1))),
        Statement::While {
            condition: binary(BinaryOp::NotEqual, name("n"), constant(0)),
            body: vec![assign(
                "n",
                binary(BinaryOp::Subtract, name("n"), constant(1)),
            )],
            label: None,
        },
        give(binary(BinaryOp::Add, name("m"), name("n"))),
    ]);
    assert_eq!(
        text(&body),
        "let n: u32 = x; let m: u32 = (y + 1); while (n != 0) { n = (n - 1); } \
         return (m + n);"
    );
}

#[test]
fn code_after_a_return_stays_when_a_goto_reaches_into_it() {
    let body = simplified(vec![
        Statement::If {
            condition: binary(BinaryOp::Equal, name("x"), constant(0)),
            then_body: vec![Statement::Goto {
                label: "inside".into(),
            }],
            else_body: vec![],
        },
        give(name("y")),
        assign("y", constant(3)),
        Statement::While {
            condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
            body: vec![
                Statement::Label {
                    name: "inside".into(),
                },
                give(name("x")),
            ],
            label: None,
        },
    ]);
    assert_eq!(
        text(&body),
        "if (x == 0) { goto inside; } return y; while true { inside: return x; }"
    );
}

#[test]
fn a_number_plus_a_pointer_keeps_its_conversion() {
    let body = simplified(vec![give(convert(
        WORD,
        binary(
            BinaryOp::Add,
            name("x"),
            convert(ValueType::Pointer, name("y")),
        ),
    ))]);
    assert_eq!(text(&body), "return u32((x + pointer(y)));");
}

#[test]
fn constants_wider_than_128_bits_are_not_folded() {
    let wide = ValueType::Fixed {
        bits: 129,
        signedness: Signedness::Unsigned,
    };
    let literal = |value: u128| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: value.to_string(),
            bits: 129,
            signedness: Signedness::Unsigned,
        }))
    };
    let mut program = program(vec![
        Statement::Let {
            name: "w".into(),
            value_type: Some(wide),
            value: binary(BinaryOp::Add, literal(u128::MAX), literal(1)),
            span: Span::EMPTY,
        },
        give(convert(
            WORD,
            binary(BinaryOp::ShiftRight, name("w"), literal(128)),
        )),
    ]);
    program.check().unwrap();
    program.simplify();
    program.check().unwrap();
    assert_eq!(
        text(&program.functions[0].body),
        format!("return u32((({} + 1) >> 128));", u128::MAX)
    );
}

/// A comparison of vectors is a vector of masks, not a Boolean: converting it to
/// an integer and testing that is kept.
#[test]
fn a_vector_comparison_is_not_a_boolean() {
    let u32x4 = ValueType::Vector {
        lanes: 4,
        bits: 32,
        signedness: Signedness::Unsigned,
    };
    let u128 = ValueType::Fixed {
        bits: 128,
        signedness: Signedness::Unsigned,
    };
    let a = || convert(u32x4, name("a"));
    let mask = convert(u128, binary(BinaryOp::Equal, a(), a()));
    let mut p = Program {
        functions: vec![Function {
            name: "f".into(),
            parameters: vec![Parameter::new("a", u128, Span::EMPTY)],
            return_type: ValueType::Boolean,
            body: vec![Statement::Return {
                value: convert(ValueType::Boolean, mask),
            }],
            span: Span::EMPTY,
        }],
        ..Default::default()
    };
    p.check().unwrap();
    p.simplify();
    if let Err(errors) = p.check() {
        panic!("{errors:?}\n{}", Printer::function(&p.functions[0]));
    }
}

#[test]
fn a_call_through_an_address_stays_where_it_is() {
    // Its result is unused, but the call may have effects.
    let mut p = program(vec![
        Statement::Evaluate {
            value: e(ExpressionKind::CallAddress {
                address: Box::new(e(ExpressionKind::FunctionAddress { name: "f".into() })),
                arguments: vec![name("x"), name("y")],
                return_type: WORD,
            }),
        },
        give(name("x")),
    ]);
    p.check().unwrap();
    p.simplify();
    p.check().unwrap();
    assert!(
        text(&p.functions[0].body).contains("x"),
        "{}",
        text(&p.functions[0].body)
    );
    assert!(format!("{:?}", p.functions[0].body).contains("CallAddress"));
}

/// `count` records, each with a finalizer, a function that gives the
/// zero of each, and one that binds what that gives and reads its
/// number.
fn finalized_given(count: u32) -> Program {
    let i32 = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let mut program = Program::default();
    for i in 0..count {
        let record = ValueType::Aggregate(TypeId(2 * i));
        program.types.push(TypeDefinition::Record {
            name: format!("r{i}"),
            fields: vec![Field {
                name: "n".into(),
                value_type: i32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        });
        program.types.push(TypeDefinition::Access {
            target: record,
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        });
        program.functions.push(Function {
            name: format!("end{i}"),
            parameters: vec![Parameter::new(
                "t",
                ValueType::Reference(TypeId(2 * i + 1)),
                Span::EMPTY,
            )],
            return_type: ValueType::Unit,
            body: vec![],
            span: Span::EMPTY,
        });
        program.functions.push(Function {
            name: format!("make{i}"),
            parameters: vec![],
            return_type: record,
            body: vec![Statement::Return {
                value: e(ExpressionKind::Zero(record)),
            }],
            span: Span::EMPTY,
        });
        let made = || {
            e(ExpressionKind::Call {
                function: format!("make{i}"),
                arguments: vec![],
            })
        };
        program.functions.push(Function {
            name: format!("use{i}"),
            parameters: vec![],
            return_type: i32,
            body: vec![
                Statement::Let {
                    name: "v".into(),
                    value_type: Some(record),
                    value: made(),
                    span: Span::EMPTY,
                },
                Statement::Let {
                    name: "w".into(),
                    value_type: Some(record),
                    value: made(),
                    span: Span::EMPTY,
                },
                Statement::Let {
                    name: "x".into(),
                    value_type: Some(record),
                    value: made(),
                    span: Span::EMPTY,
                },
                Statement::Return {
                    value: e(ExpressionKind::Field {
                        value: Box::new(name("v")),
                        field: "n".into(),
                    }),
                },
            ],
            span: Span::EMPTY,
        });
        program.members.push(Member {
            of: TypeId(2 * i),
            function: format!("end{i}"),
            name: "end".into(),
            role: MemberRole::Finalizer,
        });
    }
    program
}

/// Which records have a finalizer is read once where bodies are
/// simplified, not by a scan of the members for each call that gives a
/// record: four times as many records with finalizers, each given by
/// three calls, are simplified in less than eight times as long, where
/// they took eleven. A body that makes such a value is left as it is,
/// and the program still checks. Each size is timed as the least of
/// three runs, the two in turn.
#[test]
fn calls_that_give_records_of_many_with_finalizers_are_simplified_in_time_near_linear_in_them() {
    const COUNT: u32 = 4000;
    let simplifying = |program: &Program| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        program.simplify();
        started.elapsed()
    };
    let (few, many) = (finalized_given(COUNT / 4), finalized_given(COUNT));
    many.check()
        .unwrap_or_else(|e| panic!("checks: {:?}", e.first()));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(simplifying(&few));
        least_many = least_many.min(simplifying(&many));
    }
    assert!(
        least_many < least_few * 8,
        "simplifying {COUNT} took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
    let mut simplified = few.clone();
    simplified.simplify();
    assert_eq!(simplified.functions, few.functions);
    simplified
        .check()
        .unwrap_or_else(|e| panic!("checks after: {:?}", e.first()));
}
