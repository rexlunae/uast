use uast_core::Span;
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
            functions: vec![f.clone()],
            body: vec![]
        }
        .check()
        .is_ok()
    );
    let mut no_return = f;
    no_return.body.clear();
    assert!(
        Program {
            functions: vec![no_return],
            body: vec![]
        }
        .check()
        .is_err()
    );
}
#[test]
fn integer_division_is_never_silently_float_or_truncating() {
    let p = Program {
        functions: vec![],
        body: vec![Statement::Evaluate {
            value: e(ExpressionKind::Binary {
                op: BinaryOp::Divide,
                left: Box::new(int()),
                right: Box::new(int()),
            }),
        }],
    };
    assert!(p.check().is_err());
}
#[test]
fn malformed_literals_and_return_outside_function_are_errors() {
    let p = Program {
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
    };
    assert_eq!(p.check().unwrap_err().len(), 2);
}
#[test]
fn function_bodies_do_not_capture_top_level_bindings() {
    let p = Program {
        functions: vec![Function {
            name: "f".into(),
            parameters: vec![],
            return_type: ValueType::Integer,
            body: vec![Statement::Return { value: name("x") }],
            span: Span::EMPTY,
        }],
        body: vec![binding("x")],
    };
    assert!(p.check().is_err());
}
