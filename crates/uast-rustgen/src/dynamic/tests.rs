use super::source;
use uast_core::Span;
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Function, Literal, Parameter, Program, Signedness,
    Statement, ValueType,
};

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn name(n: &str) -> Expression {
    e(K::Name(n.into()))
}

fn int(i: i64) -> Expression {
    e(K::Literal(Literal::Integer(i.to_string())))
}

/// The names of the functions of `rust`, a rendered module, in order.
fn items(rust: &str) -> Vec<String> {
    let words: Vec<&str> = rust.split_whitespace().collect();
    words
        .windows(2)
        .filter(|pair| pair[0] == "fn")
        .map(|pair| pair[1].to_string())
        .collect()
}

#[test]
fn a_program_is_one_rust_function_for_each_body() {
    // def scale(n, by=2):
    //     try:
    //         return n * by
    //     finally:
    //         print(n)
    // print(scale(4))
    let parameter = |n: &str| Parameter::new(n, ValueType::Dynamic, Span::EMPTY);
    let program = Program {
        functions: vec![Function {
            name: "scale".into(),
            parameters: vec![
                parameter("n"),
                Parameter {
                    default: Some(int(2)),
                    ..parameter("by")
                },
            ],
            return_type: ValueType::Dynamic,
            body: vec![Statement::Try {
                body: vec![Statement::Return {
                    value: e(K::Binary {
                        op: BinaryOp::Multiply,
                        left: Box::new(name("n")),
                        right: Box::new(name("by")),
                    }),
                }],
                handlers: vec![],
                else_body: vec![],
                finally_body: vec![Statement::Print {
                    values: vec![name("n")],
                }],
            }],
            span: Span::EMPTY,
        }],
        body: vec![Statement::Print {
            values: vec![e(K::Call {
                function: "scale".into(),
                arguments: vec![int(4)],
            })],
        }],
        ..Program::default()
    };
    let rust = source(&program).unwrap();
    // The code, the top level, the function with the parts of its try
    // (the body and its handlers; it has no else) and with its default.
    assert_eq!(
        items(&rust),
        [
            "code",
            "body",
            "function_0",
            "block_1",
            "handle_2",
            "default_0_1",
            "nothing"
        ]
    );
    assert!(rust.contains(r#"with_function ( "scale""#), "{rust}");
}

#[test]
fn text_is_spelled_so_that_rust_reads_the_same_text() {
    let program = Program {
        body: vec![Statement::Print {
            values: vec![
                e(K::Literal(Literal::String(
                    "quote\" back\\ line\n tab\t nul\0 {brace} \u{e9}\u{1f600}\u{7f}".into(),
                ))),
                e(K::Literal(Literal::Bytes(b"\"\\\x00\xffa".to_vec()))),
            ],
        }],
        ..Program::default()
    };
    let rust = source(&program).unwrap();
    assert!(
        rust.contains(r#""quote\" back\\ line\n tab\t nul\u{0} {brace} \u{e9}\u{1f600}\u{7f}""#),
        "{rust}"
    );
    assert!(rust.contains(r#"b"\x22\x5c\x00\xffa""#), "{rust}");
}

#[test]
fn a_conversion_the_runtime_does_not_do_is_an_error() {
    let program = Program {
        body: vec![Statement::Evaluate {
            value: e(K::Convert {
                to: ValueType::Fixed {
                    bits: 8,
                    signedness: Signedness::Unsigned,
                },
                value: Box::new(int(300)),
            }),
        }],
        ..Program::default()
    };
    let error = source(&program).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("has no rendering over the runtime"),
        "{error}"
    );
}
