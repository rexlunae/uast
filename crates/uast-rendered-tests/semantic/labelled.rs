//! A program no Python source lowers to: loops left, and gone round again,
//! by their labels, through the parts of a try statement.

use uast_core::Span;
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Handler, Literal, Program, Statement, ValueType,
};

/// As a language with labelled loops would spell it:
///
/// ```text
/// outer: for a in [1, 2, 3, 4] {
///     inner: for b in [1, 2, 3, 4] {
///         if b > a { continue outer }
///         try {
///             if a * b == 6 { break outer }
///             if b == 2 { continue inner }
///         } finally {
///             print("seen", a, b)
///         }
///         print("kept", a, b)
///     }
///     print("never")
/// }
/// tries = 0
/// again: while true {
///     tries = tries + 1
///     for step in [1, 2] {
///         try {
///             if tries < 3 { raise "early" }
///             break again
///         } catch error {
///             print("caught", error, tries, step)
///             continue again
///         }
///     }
/// }
/// print(tries)
/// n = 0
/// while true {
///     n = n + 1
///     count: while true {
///         if n < 3 { break }
///         break count
///     }
///     if n == 5 { break }
/// }
/// print(n)
/// ```
pub fn program() -> Program {
    let e = |kind| Expression::new(kind, Span::EMPTY);
    let name = |n: &str| e(K::Name(n.into()));
    let int = |i: i64| e(K::Literal(Literal::Integer(i.to_string())));
    let string = |s: &str| e(K::Literal(Literal::String(s.into())));
    let truth = || e(K::Literal(Literal::Boolean(true)));
    let binary = |op, left, right| {
        e(K::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    };
    let list = |elements: &[i64]| {
        e(K::Sequence {
            value_type: ValueType::Dynamic,
            elements: elements.iter().map(|&i| int(i)).collect(),
        })
    };
    let bind = |n: &str, value| Statement::Let {
        name: n.into(),
        value_type: Some(ValueType::Dynamic),
        value,
        span: Span::EMPTY,
    };
    let assign = |n: &str, value| Statement::Assign {
        name: n.into(),
        value,
        span: Span::EMPTY,
    };
    let print = |values| Statement::Print { values };
    let when = |condition, then_body| Statement::If {
        condition,
        then_body,
        else_body: vec![],
    };
    let each = |label: Option<&str>, n: &str, elements: &[i64], body| Statement::ForEach {
        name: n.into(),
        iterable: list(elements),
        body,
        label: label.map(String::from),
    };
    let forever = |label: Option<&str>, body| Statement::While {
        condition: truth(),
        body,
        label: label.map(String::from),
    };
    let leave = |label: Option<&str>| Statement::Break {
        label: label.map(String::from),
    };
    let next = |label: Option<&str>| Statement::Continue {
        label: label.map(String::from),
    };
    let add_one = |n: &str| assign(n, binary(BinaryOp::Add, name(n), int(1)));

    let inner = each(
        Some("inner"),
        "b",
        &[1, 2, 3, 4],
        vec![
            when(
                binary(BinaryOp::Greater, name("b"), name("a")),
                vec![next(Some("outer"))],
            ),
            Statement::Try {
                body: vec![
                    when(
                        binary(
                            BinaryOp::Equal,
                            binary(BinaryOp::Multiply, name("a"), name("b")),
                            int(6),
                        ),
                        vec![leave(Some("outer"))],
                    ),
                    when(
                        binary(BinaryOp::Equal, name("b"), int(2)),
                        vec![next(Some("inner"))],
                    ),
                ],
                handlers: vec![],
                else_body: vec![],
                finally_body: vec![print(vec![string("seen"), name("a"), name("b")])],
            },
            print(vec![string("kept"), name("a"), name("b")]),
        ],
    );
    let outer = each(
        Some("outer"),
        "a",
        &[1, 2, 3, 4],
        vec![inner, print(vec![string("never")])],
    );
    let again = forever(
        Some("again"),
        vec![
            add_one("tries"),
            each(
                None,
                "step",
                &[1, 2],
                vec![Statement::Try {
                    body: vec![
                        when(
                            binary(BinaryOp::Less, name("tries"), int(3)),
                            vec![Statement::Raise {
                                value: Some(string("early")),
                            }],
                        ),
                        leave(Some("again")),
                    ],
                    handlers: vec![Handler {
                        matches: None,
                        name: Some("error".into()),
                        body: vec![
                            print(vec![
                                string("caught"),
                                name("error"),
                                name("tries"),
                                name("step"),
                            ]),
                            next(Some("again")),
                        ],
                    }],
                    else_body: vec![],
                    finally_body: vec![],
                }],
            ),
        ],
    );
    let counted = forever(
        None,
        vec![
            add_one("n"),
            forever(
                Some("count"),
                vec![
                    when(binary(BinaryOp::Less, name("n"), int(3)), vec![leave(None)]),
                    leave(Some("count")),
                ],
            ),
            when(
                binary(BinaryOp::Equal, name("n"), int(5)),
                vec![leave(None)],
            ),
        ],
    );
    Program {
        body: vec![
            outer,
            bind("tries", int(0)),
            again,
            print(vec![name("tries")]),
            bind("n", int(0)),
            counted,
            print(vec![name("n")]),
        ],
        ..Program::default()
    }
}
