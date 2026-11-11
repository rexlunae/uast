//! The dynamic layer: values whose types are known only when the program runs.

use uast_core::Span;
use uast_semantic::{
    Argument, BinaryOp, Expression, ExpressionKind as K, Handler, Literal, Program, Statement,
    ValueType,
};

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn name(n: &str) -> Expression {
    e(K::Name(n.into()))
}
fn string(s: &str) -> Expression {
    e(K::Literal(Literal::String(s.into())))
}

/// `d = {"a": 1}; for k in d: try: print(f(k, *rest, **opts)) except: raise`
fn dynamic_program() -> Program {
    let map = e(K::Map {
        entries: vec![(string("a"), e(K::Literal(Literal::Integer("1".into()))))],
    });
    let call = e(K::Invoke {
        callee: Box::new(name("f")),
        arguments: vec![
            Argument::Positional(name("k")),
            Argument::Spread(name("rest")),
            Argument::SpreadKeywords(name("opts")),
        ],
    });
    let member = e(K::Binary {
        op: BinaryOp::In,
        left: Box::new(name("k")),
        right: Box::new(name("d")),
    });
    Program {
        body: vec![
            Statement::Let {
                name: "d".into(),
                value_type: Some(ValueType::Dynamic),
                value: map,
                span: Span::EMPTY,
            },
            Statement::ForEach {
                name: "k".into(),
                iterable: name("d"),
                label: None,
                body: vec![Statement::Try {
                    body: vec![Statement::Print {
                        values: vec![call, member],
                    }],
                    handlers: vec![Handler {
                        matches: None,
                        name: None,
                        body: vec![Statement::Raise { value: None }],
                    }],
                    else_body: vec![],
                    finally_body: vec![],
                }],
            },
        ],
        ..Program::default()
    }
}

#[test]
fn the_static_checker_refuses_dynamic_constructs() {
    let errors = dynamic_program()
        .check()
        .expect_err("dynamic code has no static types");
    assert!(
        errors.iter().any(|d| d.message.contains("dynamic")),
        "{errors:?}"
    );
}

#[test]
fn dynamic_programs_round_trip_through_serde() {
    let program = dynamic_program();
    let json = serde_json::to_string(&program).unwrap();
    let back: Program = serde_json::from_str(&json).unwrap();
    assert_eq!(program, back);
}

#[test]
fn simplifying_keeps_dynamic_statements() {
    let mut program = dynamic_program();
    program.simplify();
    assert!(
        program
            .body
            .iter()
            .any(|s| matches!(s, Statement::ForEach { .. })),
        "{:?}",
        program.body
    );
}
