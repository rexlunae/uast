//! Records, arrays, globals and places in the semantic IR.
use uast_core::Span;
use uast_semantic::*;

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn fixed(value: &str, bits: u16) -> Expression {
    e(ExpressionKind::Literal(Literal::Fixed {
        value: value.into(),
        bits,
        signedness: Signedness::Signed,
    }))
}
const I8: ValueType = ValueType::Fixed {
    bits: 8,
    signedness: Signedness::Signed,
};
const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const I64: ValueType = ValueType::Fixed {
    bits: 64,
    signedness: Signedness::Signed,
};

/// `struct pair { i8 a; i64 b; }`, `union u { i32 w; i8 b; }` and `pair[3]`.
fn types() -> Vec<TypeDefinition> {
    vec![
        TypeDefinition::Record {
            name: "pair".into(),
            fields: vec![
                Field {
                    name: "a".into(),
                    value_type: I8,
                },
                Field {
                    name: "b".into(),
                    value_type: I64,
                },
            ],
            overlapping: false,
            span: Span::EMPTY,
        },
        TypeDefinition::Record {
            name: "u".into(),
            fields: vec![
                Field {
                    name: "w".into(),
                    value_type: I32,
                },
                Field {
                    name: "b".into(),
                    value_type: I8,
                },
            ],
            overlapping: true,
            span: Span::EMPTY,
        },
        TypeDefinition::Array {
            element: ValueType::Aggregate(TypeId(0)),
            length: 3,
        },
    ]
}

#[test]
fn layouts_follow_c() {
    let p = Program {
        types: types(),
        ..Default::default()
    };
    let pair = ValueType::Aggregate(TypeId(0));
    assert_eq!(p.layout(pair), Some(Layout { size: 16, align: 8 }));
    assert_eq!(p.field_offset(TypeId(0), "b"), Some((8, I64)));
    assert_eq!(
        p.layout(ValueType::Aggregate(TypeId(1))),
        Some(Layout { size: 4, align: 4 })
    );
    assert_eq!(p.field_offset(TypeId(1), "b"), Some((0, I8)));
    assert_eq!(
        p.layout(ValueType::Aggregate(TypeId(2))),
        Some(Layout { size: 48, align: 8 })
    );
}

fn global(name: &str, value_type: ValueType, value: Expression) -> Global {
    Global {
        name: name.into(),
        value_type,
        value,
        span: Span::EMPTY,
    }
}

#[test]
fn checks_globals_places_and_aggregate_values() {
    let pairs = ValueType::Aggregate(TypeId(2));
    let pair = ValueType::Aggregate(TypeId(0));
    let element = |i: &str| Place {
        root: "pairs".into(),
        path: vec![
            Projection::Index(fixed(i, 64)),
            Projection::Field("b".into()),
        ],
    };
    let p = Program {
        types: types(),
        globals: vec![
            global(
                "pairs",
                pairs,
                e(ExpressionKind::Array {
                    value_type: pairs,
                    elements: vec![(
                        1,
                        e(ExpressionKind::Record {
                            value_type: pair,
                            fields: vec![("b".into(), fixed("5", 64))],
                        }),
                    )],
                }),
            ),
            global(
                "middle",
                ValueType::Pointer,
                e(ExpressionKind::Address(element("1"))),
            ),
        ],
        body: vec![
            Statement::Set {
                place: element("2"),
                value: fixed("7", 64),
                span: Span::EMPTY,
            },
            Statement::Print {
                values: vec![e(ExpressionKind::Field {
                    value: Box::new(e(ExpressionKind::Index {
                        value: Box::new(e(ExpressionKind::Name("pairs".into()))),
                        index: Box::new(fixed("2", 64)),
                    })),
                    field: "b".into(),
                })],
            },
        ],
        ..Default::default()
    };
    p.check().unwrap();
}

#[test]
fn rejects_bad_types_places_and_initializers() {
    let pair = ValueType::Aggregate(TypeId(0));
    let errors = |p: Program| {
        p.check()
            .unwrap_err()
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
            .join("\n")
    };
    // A record that contains itself has no layout.
    let looped = Program {
        types: vec![TypeDefinition::Record {
            name: "loop".into(),
            fields: vec![Field {
                name: "again".into(),
                value_type: ValueType::Aggregate(TypeId(0)),
            }],
            overlapping: false,
            span: Span::EMPTY,
        }],
        ..Default::default()
    };
    assert!(!errors(looped).is_empty());
    // A global's initial value must be a constant.
    let p = Program {
        types: types(),
        globals: vec![
            global("a", I32, fixed("1", 32)),
            global("b", I32, e(ExpressionKind::Name("a".into()))),
        ],
        ..Default::default()
    };
    assert!(!errors(p).is_empty());
    // No such field, and an element past the end.
    let p = Program {
        types: types(),
        globals: vec![global("x", pair, e(ExpressionKind::Zero(pair)))],
        body: vec![Statement::Set {
            place: Place {
                root: "x".into(),
                path: vec![Projection::Field("c".into())],
            },
            value: fixed("1", 8),
            span: Span::EMPTY,
        }],
        ..Default::default()
    };
    assert!(!errors(p).is_empty());
    let pairs = ValueType::Aggregate(TypeId(2));
    let p = Program {
        types: types(),
        globals: vec![global(
            "y",
            pairs,
            e(ExpressionKind::Array {
                value_type: pairs,
                elements: vec![(3, e(ExpressionKind::Zero(pair)))],
            }),
        )],
        ..Default::default()
    };
    assert!(!errors(p).is_empty());
    // Records are not compared for equality.
    let p = Program {
        types: types(),
        body: vec![Statement::Print {
            values: vec![e(ExpressionKind::Binary {
                op: BinaryOp::Equal,
                left: Box::new(e(ExpressionKind::Zero(pair))),
                right: Box::new(e(ExpressionKind::Zero(pair))),
            })],
        }],
        ..Default::default()
    };
    assert!(!errors(p).is_empty());
}
