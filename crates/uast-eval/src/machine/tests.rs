use super::*;
use crate::{BareHost, Interpreter, Value};
use uast_core::Span;
use uast_semantic::{
    BinaryOp, Expression, Field, Global, Literal, Place, Projection, Signedness, TypeId,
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
