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
        constant: false,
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

#[test]
fn objects_and_lists_are_shared_and_may_reach_themselves() {
    let node = ValueType::Reference(TypeId(0));
    let nodes = ValueType::Reference(TypeId(1));
    let errors = |p: Program| {
        p.check()
            .unwrap_err()
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
            .join("\n")
    };
    // An object holding a list of its own type has no layout and needs none.
    let types = vec![
        TypeDefinition::Object {
            name: "node".into(),
            fields: vec![
                Field {
                    name: "value".into(),
                    value_type: I64,
                },
                Field {
                    name: "children".into(),
                    value_type: nodes,
                },
            ],
            span: Span::EMPTY,
        },
        TypeDefinition::List { element: node },
    ];
    let leaf = |value: &str| {
        e(ExpressionKind::New {
            value_type: node,
            fields: vec![
                ("value".into(), fixed(value, 64)),
                (
                    "children".into(),
                    e(ExpressionKind::Sequence {
                        value_type: nodes,
                        elements: vec![],
                    }),
                ),
            ],
        })
    };
    let name = |n: &str| e(ExpressionKind::Name(n.into()));
    let p = Program {
        types: types.clone(),
        body: vec![
            Statement::Let {
                name: "root".into(),
                value_type: Some(node),
                value: leaf("1"),
                span: Span::EMPTY,
            },
            Statement::Push {
                list: e(ExpressionKind::Field {
                    value: Box::new(name("root")),
                    field: "children".into(),
                }),
                value: leaf("2"),
            },
            Statement::Set {
                place: Place {
                    root: "root".into(),
                    path: vec![
                        Projection::Field("children".into()),
                        Projection::Index(e(ExpressionKind::Literal(Literal::Integer("0".into())))),
                        Projection::Field("value".into()),
                    ],
                },
                value: fixed("3", 64),
                span: Span::EMPTY,
            },
        ],
        ..Default::default()
    };
    p.check().unwrap();
    assert_eq!(p.layout(node), None);

    // A record cannot hold a reference: it would have no layout.
    let mut boxed = types.clone();
    boxed.push(TypeDefinition::Record {
        name: "holder".into(),
        fields: vec![Field {
            name: "n".into(),
            value_type: node,
        }],
        overlapping: false,
        span: Span::EMPTY,
    });
    assert!(
        !errors(Program {
            types: boxed,
            ..Default::default()
        })
        .is_empty()
    );

    // A new object names every field; references are not compared.
    let p = Program {
        types,
        body: vec![
            Statement::Evaluate {
                value: e(ExpressionKind::New {
                    value_type: node,
                    fields: vec![("value".into(), fixed("1", 64))],
                }),
            },
            Statement::Evaluate {
                value: e(ExpressionKind::Binary {
                    op: BinaryOp::Equal,
                    left: Box::new(leaf("1")),
                    right: Box::new(leaf("2")),
                }),
            },
        ],
        ..Default::default()
    };
    let message = errors(p);
    assert_eq!(message.lines().count(), 2, "{message}");
}

/// A vector in a record lies as an array of its lanes does: aligned as one lane,
/// so `{ u8, u32x4 }` puts the vector at 4 and is 20 bytes, as `#[repr(C)]` lays
/// out `{ u8, [u32; 4] }`.
#[test]
fn a_vector_lies_as_its_lanes_do() {
    let u32x4 = ValueType::Vector {
        lanes: 4,
        bits: 32,
        signedness: Signedness::Unsigned,
    };
    let p = Program {
        types: vec![TypeDefinition::Record {
            name: "holder".into(),
            fields: vec![
                Field {
                    name: "tag".into(),
                    value_type: ValueType::Fixed {
                        bits: 8,
                        signedness: Signedness::Unsigned,
                    },
                },
                Field {
                    name: "lanes".into(),
                    value_type: u32x4,
                },
            ],
            overlapping: false,
            span: Span::EMPTY,
        }],
        ..Default::default()
    };
    assert_eq!(p.layout(u32x4), Some(Layout { size: 16, align: 4 }));
    assert_eq!(p.field_offset(TypeId(0), "lanes"), Some((4, u32x4)));
    assert_eq!(
        p.layout(ValueType::Aggregate(TypeId(0))),
        Some(Layout { size: 20, align: 4 })
    );
}

/// A global may name a named constant that comes before it, as globals take
/// their values in order; one that comes after would still read as zero.
#[test]
fn a_global_names_only_earlier_constants() {
    let constant = |name: &str, value: Expression| Global {
        constant: true,
        ..global(name, I32, value)
    };
    let name = |n: &str| e(ExpressionKind::Name(n.into()));
    let p = Program {
        globals: vec![
            constant("LIMIT", fixed("4", 32)),
            global("x", I32, name("LIMIT")),
        ],
        ..Default::default()
    };
    p.check().unwrap();
    let p = Program {
        globals: vec![
            global("x", I32, name("LIMIT")),
            constant("LIMIT", fixed("4", 32)),
        ],
        ..Default::default()
    };
    let errors = p.check().unwrap_err();
    assert!(
        errors.iter().any(|d| d.message.contains("not a constant")),
        "{errors:?}"
    );
}

/// The fields a record value, a new object and a lent place name are
/// found in an index of their record's or object's fields by name, made
/// once for the check, not by a scan from the first field for each.
/// With 1000 and with 4000 fields, checking four times as many takes
/// less than eight times as long, where a scan for each would take
/// sixteen. Each of the three is timed at each size as the least of
/// three runs, the two sizes in turn.
#[test]
fn the_fields_a_check_names_are_found_in_time_near_linear_in_them() {
    let wide = ValueType::Aggregate(TypeId(0));
    let tall = ValueType::Reference(TypeId(1));
    let lent = ValueType::Reference(TypeId(2));
    let fields = |count: usize| -> Vec<Field> {
        (0..count)
            .map(|i| Field {
                name: format!("f{i}"),
                value_type: I32,
            })
            .collect()
    };
    let given = |count: usize| -> Vec<(String, Expression)> {
        (0..count)
            .map(|i| (format!("f{i}"), fixed("1", 32)))
            .collect()
    };
    let bind = |name: &str, value_type: ValueType, value: Expression| Statement::Let {
        name: name.into(),
        value_type: Some(value_type),
        value,
        span: Span::EMPTY,
    };
    let record = |count: usize| {
        vec![bind(
            "w",
            wide,
            e(ExpressionKind::Record {
                value_type: wide,
                fields: given(count),
            }),
        )]
    };
    let new = |count: usize| {
        vec![bind(
            "o",
            tall,
            e(ExpressionKind::New {
                value_type: tall,
                fields: given(count),
            }),
        )]
    };
    let borrowed = |count: usize| {
        let mut body = vec![bind("w", wide, e(ExpressionKind::Zero(wide)))];
        for i in 0..count {
            body.push(bind(
                &format!("r{i}"),
                lent,
                e(ExpressionKind::Borrow {
                    place: Place {
                        root: "w".into(),
                        path: vec![Projection::Field(format!("f{i}"))],
                    },
                    value_type: lent,
                }),
            ));
        }
        body
    };
    let program = |count: usize, body: Vec<Statement>| Program {
        types: vec![
            TypeDefinition::Record {
                name: "wide".into(),
                fields: fields(count),
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Object {
                name: "tall".into(),
                fields: fields(count),
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: I32,
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
        ],
        body,
        ..Program::default()
    };
    let checking = |program: &Program| {
        let started = std::time::Instant::now();
        let checked = program.check();
        let took = started.elapsed();
        assert!(checked.is_ok(), "{:?}", checked.err());
        took
    };
    // What a program of each shape does, for a number of fields.
    type Body<'a> = &'a dyn Fn(usize) -> Vec<Statement>;
    let shapes: [(&str, Body); 3] = [
        ("a record value", &record),
        ("a new object", &new),
        ("lent places", &borrowed),
    ];
    for (shape, body) in shapes {
        let (few, many) = (program(1000, body(1000)), program(4000, body(4000)));
        let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
        for _ in 0..3 {
            least_few = least_few.min(checking(&few));
            least_many = least_many.min(checking(&many));
        }
        assert!(
            least_many < least_few * 8,
            "{shape} of 4000 fields took {least_many:?}, 1000 {least_few:?}"
        );
    }
}
