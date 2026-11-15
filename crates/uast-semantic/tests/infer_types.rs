//! Infers the types of small semantic functions' variables and parameters, and checks
//! that the result still checks and computes the same.

mod semantic_run;

use semantic_run::{Interpreter, Printer, RunValue};
use uast_core::{ByteOrder, Span};
use uast_semantic::*;

const fn fixed(bits: u16, signedness: Signedness) -> ValueType {
    ValueType::Fixed { bits, signedness }
}

const WORD: ValueType = fixed(32, Signedness::Unsigned);
const WIDE: ValueType = fixed(64, Signedness::Unsigned);

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn name(n: &str) -> Expression {
    e(ExpressionKind::Name(n.into()))
}

fn constant(value: u128, ty: ValueType) -> Expression {
    let ValueType::Fixed { bits, signedness } = ty else {
        unreachable!("a fixed type")
    };
    e(ExpressionKind::Literal(Literal::Fixed {
        value: value.to_string(),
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

fn convert(to: ValueType, value: Expression) -> Expression {
    e(ExpressionKind::Convert {
        to,
        value: Box::new(value),
    })
}

fn load(address: Expression) -> Expression {
    e(ExpressionKind::Load {
        value_type: WORD,
        address: Box::new(convert(ValueType::Pointer, address)),
        order: Some(ByteOrder::Little),
    })
}

fn give(value: Expression) -> Statement {
    Statement::Return { value }
}

fn bind(n: &str, value_type: ValueType, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(value_type),
        value,
        span: Span::EMPTY,
    }
}

fn function(name: &str, parameters: &[&str], body: Vec<Statement>) -> Function {
    Function {
        name: name.into(),
        parameters: parameters
            .iter()
            .map(|n| Parameter::new(*n, WIDE, Span::EMPTY))
            .collect(),
        return_type: WORD,
        body,
        span: Span::EMPTY,
    }
}

/// `functions` with their types inferred, after checking that they check before and
/// after and that `f` gives the same results for some arguments.
fn typed(functions: Vec<Function>) -> Program {
    let before = Program {
        functions,
        body: vec![],
        declarations: vec![],
        ..Default::default()
    };
    before.check().unwrap();
    let mut after = before.clone();
    after.simplify();
    after.infer_types();
    if let Err(errors) = after.check() {
        panic!("{errors:?}\n{}", Printer::function(&after.functions[0]));
    }
    for (x, y) in [
        (0x1000, 3),
        (0x2000, 0xffff_ffff_0000_0007),
        (0x1004, 1 << 40),
    ] {
        let run = |p: &Program| {
            let f = p.functions.iter().find(|f| f.name == "f").unwrap();
            let arguments: Vec<RunValue> = f
                .parameters
                .iter()
                .zip([x, y])
                .map(|(parameter, value)| RunValue::fixed(value, parameter.value_type))
                .collect();
            let mut interpreter = Interpreter::new(p);
            for (i, byte) in (0..16u64).zip(1..) {
                interpreter.memory.insert(x as u64 + i, byte);
            }
            interpreter.call("f", &arguments).bits()
        };
        assert_eq!(run(&before), run(&after), "f({x}, {y})");
    }
    after
}

fn text(program: &Program, function: &str) -> String {
    let printed = Printer::function(
        program
            .functions
            .iter()
            .find(|f| f.name == function)
            .unwrap(),
    );
    printed.lines().map(str::trim).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_value_read_only_as_low_bits_narrows() {
    let byte = fixed(8, Signedness::Unsigned);
    let low = || convert(WORD, convert(byte, name("a")));
    let program = typed(vec![function(
        "f",
        &["x", "y"],
        vec![
            bind("a", WIDE, binary(BinaryOp::Add, name("x"), name("y"))),
            give(binary(BinaryOp::Add, low(), low())),
        ],
    )]);
    assert_eq!(
        text(&program, "f"),
        "fn f(x: u8, y: u8) -> u32 { let a: u8 = (x + y); return (u32(a) + u32(a)); }"
    );
}

#[test]
fn a_value_read_only_as_signed_becomes_signed() {
    let signed = fixed(32, Signedness::Signed);
    let program = typed(vec![function(
        "f",
        &["x", "y"],
        vec![give(convert(
            WORD,
            binary(
                BinaryOp::Less,
                convert(signed, convert(WORD, name("x"))),
                convert(signed, convert(WORD, name("y"))),
            ),
        ))],
    )]);
    assert_eq!(
        text(&program, "f"),
        "fn f(x: i32, y: i32) -> u32 { return u32((x < y)); }"
    );
}

#[test]
fn a_value_read_only_as_an_address_becomes_a_pointer() {
    // let p = x; p = p + 4; return *p + *(p - 4), with a wrapped constant for - 4.
    let program = typed(vec![function(
        "f",
        &["x", "y"],
        vec![
            bind("p", WIDE, name("x")),
            Statement::Assign {
                name: "p".into(),
                value: binary(BinaryOp::Add, name("p"), constant(4, WIDE)),
                span: Span::EMPTY,
            },
            give(binary(
                BinaryOp::Add,
                load(name("p")),
                load(binary(
                    BinaryOp::Add,
                    name("p"),
                    constant(u128::from(u64::MAX - 3), WIDE),
                )),
            )),
        ],
    )]);
    assert_eq!(
        text(&program, "f"),
        "fn f(x: pointer, y: u64) -> u32 { let p: pointer = (x + 4); \
         return (*(u32 *)p + *(u32 *)(p - 4)); }"
    );
}

#[test]
fn a_value_read_also_another_way_keeps_its_type() {
    let program = typed(vec![function(
        "f",
        &["x", "y"],
        vec![give(binary(
            BinaryOp::Add,
            load(name("x")),
            convert(WORD, name("x")),
        ))],
    )]);
    assert_eq!(
        text(&program, "f"),
        "fn f(x: u64, y: u64) -> u32 { return (*(u32 *)pointer(x) + u32(x)); }"
    );
}

#[test]
fn a_retyped_parameter_is_passed_converted() {
    let call = e(ExpressionKind::Call {
        function: "g".into(),
        arguments: vec![name("x"), name("y")],
    });
    let program = typed(vec![
        function("f", &["x", "y"], vec![give(call)]),
        function(
            "g",
            &["p", "q"],
            vec![give(binary(
                BinaryOp::Add,
                load(name("p")),
                convert(WORD, name("q")),
            ))],
        ),
    ]);
    assert_eq!(
        text(&program, "g"),
        "fn g(p: pointer, q: u32) -> u32 { return (*(u32 *)p + q); }"
    );
    assert_eq!(
        text(&program, "f"),
        "fn f(x: pointer, y: u32) -> u32 { return g(x, y); }"
    );
}

#[test]
fn a_value_widened_keeps_its_signedness() {
    // u64(a) >> 31 widens `a`, which depends on its signedness.
    let signed = fixed(32, Signedness::Signed);
    let program = typed(vec![function(
        "f",
        &["x", "y"],
        vec![
            bind("a", WORD, convert(WORD, name("x"))),
            give(binary(
                BinaryOp::Add,
                convert(
                    WORD,
                    binary(
                        BinaryOp::Less,
                        convert(signed, name("a")),
                        convert(signed, constant(0, WORD)),
                    ),
                ),
                convert(
                    WORD,
                    binary(
                        BinaryOp::ShiftRight,
                        convert(WIDE, name("a")),
                        constant(31, WIDE),
                    ),
                ),
            )),
        ],
    )]);
    assert!(
        text(&program, "f").contains("let a: u32 = "),
        "{}",
        text(&program, "f")
    );
}

#[test]
fn a_narrow_address_keeps_its_wrapping() {
    // load(pointer(u32(x) + 2)) wraps at 32 bits, so the 32-bit base stays bits.
    let program = typed(vec![function(
        "f",
        &["x", "y"],
        vec![
            bind("p", WORD, convert(WORD, name("x"))),
            give(load(binary(BinaryOp::Add, name("p"), constant(2, WORD)))),
        ],
    )]);
    assert!(
        !text(&program, "f").contains("pointer,") && !text(&program, "f").contains("p: pointer"),
        "{}",
        text(&program, "f")
    );
}

#[test]
fn a_long_chain_of_callers_narrows_throughout() {
    // f calls c1, which calls c2, ... up to c11, which reads only the low byte.
    let mut functions = Vec::new();
    for i in 0..12 {
        let me = if i == 0 {
            "f".to_string()
        } else {
            format!("c{i}")
        };
        let body = if i == 11 {
            give(convert(
                WORD,
                convert(fixed(8, Signedness::Unsigned), name("x")),
            ))
        } else {
            give(e(ExpressionKind::Call {
                function: format!("c{}", i + 1),
                arguments: vec![name("x"), name("y")],
            }))
        };
        functions.push(function(&me, &["x", "y"], vec![body]));
    }
    let program = typed(functions);
    assert!(
        text(&program, "f").starts_with("fn f(x: u8, "),
        "{}",
        text(&program, "f")
    );
}

#[test]
fn a_function_whose_address_is_taken_keeps_its_parameters_types() {
    // `h` reads its parameters only as low bits, which would narrow them,
    // but `f` calls it through its address as taking what it declares.
    let byte = fixed(8, Signedness::Unsigned);
    let low = |n: &str| convert(WORD, convert(byte, name(n)));
    let before = Program {
        functions: vec![
            function(
                "h",
                &["x", "y"],
                vec![give(binary(BinaryOp::Add, low("x"), low("y")))],
            ),
            function(
                "f",
                &["x", "y"],
                vec![give(e(ExpressionKind::CallAddress {
                    address: Box::new(e(ExpressionKind::FunctionAddress { name: "h".into() })),
                    arguments: vec![name("x"), name("y")],
                    return_type: WORD,
                }))],
            ),
        ],
        ..Default::default()
    };
    before.check().unwrap();
    let mut after = before.clone();
    after.simplify();
    after.infer_types();
    after.check().unwrap();
    assert!(
        text(&after, "h").starts_with("fn h(x: u64, y: u64) -> u32"),
        "{}",
        text(&after, "h")
    );
}
