use super::renderer::{BUDGET, runs};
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

/// The Rust functions of `rust`, a rendered module, each as its text.
fn functions(rust: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = rust.match_indices("\nfn ").map(|(at, _)| at).collect();
    starts.push(rust.len());
    starts
        .windows(2)
        .map(|pair| &rust[pair[0]..pair[1]])
        .collect()
}

/// The length of the longest function of `program` rendered, and how many
/// of its functions have names that start with `prefix`.
fn longest(program: &Program, prefix: &str) -> (usize, usize) {
    let rust = source(program).unwrap();
    let functions = functions(&rust);
    let named = items(&rust)
        .iter()
        .filter(|name| name.starts_with(prefix))
        .count();
    (functions.iter().map(|f| f.len()).max().unwrap(), named)
}

#[test]
fn runs_are_no_heavier_than_a_function_or_a_share_of_the_whole() {
    // Light enough together, things stay together.
    let whole = 0..BUDGET;
    assert_eq!(runs(&[1; BUDGET]), [whole]);
    // Past that they go in runs that each fit a function.
    assert_eq!(runs(&[BUDGET / 2; 5]), [0..2, 2..4, 4..5]);
    // A heavy thing is a run of its own, and what is light around it is
    // not put with it.
    assert_eq!(runs(&[1, 10 * BUDGET, 1, 1]), [0..1, 1..2, 2..4]);
    // Far more than a function holds: a bounded number of runs, each of
    // which is divided again where it is rendered.
    let many = runs(&vec![1; 1000 * BUDGET]);
    assert!(many.len() <= 16, "{} runs", many.len());
    assert_eq!(many.last().unwrap().end, 1000 * BUDGET);
}

#[test]
fn no_function_grows_with_a_body() {
    // print(0); print(1); ... : as one function, the longer the body the
    // longer the function.
    let body = |statements: i64| Program {
        body: (0..statements)
            .map(|n| Statement::Print {
                values: vec![int(n)],
            })
            .collect(),
        ..Program::default()
    };
    let (short, blocks) = longest(&body(10), "block_");
    assert_eq!(blocks, 0);
    let (long, blocks) = longest(&body(500), "block_");
    assert!(blocks > 10, "{blocks} blocks");
    let (longer, more) = longest(&body(5000), "block_");
    assert!(more > 5 * blocks, "{more} blocks");
    // Ten statements are well under what a function holds, so twenty
    // times their length is over it.
    assert!(long < 20 * short, "{long} against {short}");
    assert!(longer < 20 * short, "{longer} against {short}");
}

#[test]
fn no_function_grows_with_an_expression() {
    // [0, 1, 2, ...]: the elements are added by functions in turn.
    let list = |elements: i64| Program {
        body: vec![Statement::Evaluate {
            value: e(K::Sequence {
                elements: (0..elements).map(int).collect(),
                value_type: ValueType::Dynamic,
            }),
        }],
        ..Program::default()
    };
    let (short, parts) = longest(&list(10), "part_");
    assert_eq!(parts, 0);
    let (long, parts) = longest(&list(10_000), "part_");
    assert!(parts > 100, "{parts} parts");
    assert!(long < 20 * short, "{long} against {short}");
    // a + a + a + ...: each sum is in the one after it, and a function
    // gives the value of as much as it has room for.
    let sum = |terms: usize| Program {
        body: vec![Statement::Evaluate {
            value: (1..terms).fold(name("a"), |sum, _| {
                e(K::Binary {
                    op: BinaryOp::Add,
                    left: Box::new(sum),
                    right: Box::new(name("a")),
                })
            }),
        }],
        ..Program::default()
    };
    let (short, values) = longest(&sum(5), "value_");
    assert_eq!(values, 0);
    let (long, values) = longest(&sum(1000), "value_");
    assert!(values > 30, "{values} values");
    assert!(long < 20 * short, "{long} against {short}");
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
