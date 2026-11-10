//! Shared objects and growable lists, built in the semantic IR by hand (as a
//! Python, Java or JavaScript frontend would) and compiled to a Rust crate
//! that is then built and run.
use std::collections::HashSet;
use std::{fs, path::Path, process::Command};
use uast_core::Span;
use uast_semantic::*;

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn int(value: i64) -> Expression {
    e(ExpressionKind::Literal(Literal::Fixed {
        value: value.to_string(),
        bits: 64,
        signedness: Signedness::Signed,
    }))
}
fn name(n: &str) -> Expression {
    e(ExpressionKind::Name(n.into()))
}
fn field(value: Expression, f: &str) -> Expression {
    e(ExpressionKind::Field {
        value: Box::new(value),
        field: f.into(),
    })
}
fn index(value: Expression, at: Expression) -> Expression {
    e(ExpressionKind::Index {
        value: Box::new(value),
        index: Box::new(at),
    })
}
fn add(left: Expression, right: Expression) -> Expression {
    e(ExpressionKind::Binary {
        op: BinaryOp::Add,
        left: Box::new(left),
        right: Box::new(right),
    })
}
fn length(value: Expression) -> Expression {
    e(ExpressionKind::Length {
        value: Box::new(value),
        value_type: I64,
    })
}
fn call(function: &str, arguments: Vec<Expression>) -> Expression {
    e(ExpressionKind::Call {
        function: function.into(),
        arguments,
    })
}
fn bind(n: &str, ty: ValueType, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(ty),
        value,
        span: Span::EMPTY,
    }
}
fn set(root: &str, path: Vec<Projection>, value: Expression) -> Statement {
    Statement::Set {
        place: Place {
            root: root.into(),
            path,
        },
        value,
        span: Span::EMPTY,
    }
}
fn push(list: Expression, value: Expression) -> Statement {
    Statement::Push { list, value }
}

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const I64: ValueType = ValueType::Fixed {
    bits: 64,
    signedness: Signedness::Signed,
};
const COUNTER: ValueType = ValueType::Reference(TypeId(0));
const LIST: ValueType = ValueType::Reference(TypeId(1));
const COUNTERS: ValueType = ValueType::Reference(TypeId(2));

/// `class Counter { n: int; items: list[int] }` and `list[int]`.
fn types() -> Vec<TypeDefinition> {
    vec![
        TypeDefinition::Object {
            name: "Counter".into(),
            fields: vec![
                Field {
                    name: "n".into(),
                    value_type: I64,
                },
                Field {
                    name: "items".into(),
                    value_type: LIST,
                },
            ],
            span: Span::EMPTY,
        },
        TypeDefinition::List { element: I64 },
        TypeDefinition::List { element: COUNTER },
    ]
}

fn function(
    n: &str,
    parameters: &[(&str, ValueType)],
    returns: ValueType,
    body: Vec<Statement>,
) -> Function {
    Function {
        name: n.into(),
        parameters: parameters
            .iter()
            .map(|(p, t)| Parameter {
                name: (*p).into(),
                value_type: *t,
                span: Span::EMPTY,
            })
            .collect(),
        return_type: returns,
        body,
        span: Span::EMPTY,
    }
}

/// Aliasing, appending, writing through two references, an index that reads
/// the list it indexes, an index computed by a call, and an empty list.
fn program() -> Program {
    let bump = function(
        "bump",
        &[("c", COUNTER)],
        ValueType::Unit,
        vec![set(
            "c",
            vec![Projection::Field("n".into())],
            add(field(name("c"), "n"), int(1)),
        )],
    );
    let first = function(
        "first",
        &[("xs", LIST)],
        I64,
        vec![Statement::Return {
            value: index(name("xs"), int(0)),
        }],
    );
    // Reads `c.n` as an argument while the call writes it.
    let store = function(
        "store",
        &[("c", COUNTER), ("v", I64)],
        ValueType::Unit,
        vec![set("c", vec![Projection::Field("n".into())], name("v"))],
    );
    let run = function(
        "run",
        &[],
        I32,
        vec![
            bind(
                "xs",
                LIST,
                e(ExpressionKind::Sequence {
                    value_type: LIST,
                    elements: vec![int(1), int(2), int(3)],
                }),
            ),
            bind(
                "c",
                COUNTER,
                e(ExpressionKind::New {
                    value_type: COUNTER,
                    fields: vec![("n".into(), int(10)), ("items".into(), name("xs"))],
                }),
            ),
            bind("d", COUNTER, name("c")),
            Statement::Evaluate {
                value: call("bump", vec![name("d")]),
            },
            Statement::Evaluate {
                value: call("store", vec![name("c"), field(name("c"), "n")]),
            },
            push(name("xs"), int(4)),
            push(field(name("c"), "items"), field(name("c"), "n")),
            set(
                "c",
                vec![
                    Projection::Field("items".into()),
                    Projection::Index(add(length(name("xs")), int(-1))),
                ],
                int(7),
            ),
            set(
                "xs",
                vec![Projection::Index(call("first", vec![name("xs")]))],
                int(20),
            ),
            bind(
                "empty",
                LIST,
                e(ExpressionKind::Sequence {
                    value_type: LIST,
                    elements: vec![],
                }),
            ),
            push(name("empty"), length(name("xs"))),
            bind(
                "cs",
                COUNTERS,
                e(ExpressionKind::Sequence {
                    value_type: COUNTERS,
                    elements: vec![name("c"), name("d")],
                }),
            ),
            // cs[0].items[0] = cs[1].n: two objects and a list on the path.
            set(
                "cs",
                vec![
                    Projection::Index(int(0)),
                    Projection::Field("items".into()),
                    Projection::Index(int(0)),
                ],
                field(index(name("cs"), int(1)), "n"),
            ),
            bind(
                "total",
                I64,
                add(
                    add(
                        add(field(name("d"), "n"), index(name("xs"), int(4))),
                        add(index(name("xs"), int(1)), index(name("empty"), int(0))),
                    ),
                    add(length(field(name("c"), "items")), index(name("xs"), int(0))),
                ),
            ),
            Statement::Return {
                value: e(ExpressionKind::Convert {
                    to: I32,
                    value: Box::new(name("total")),
                }),
            },
        ],
    );
    Program {
        functions: vec![bump, first, store, run],
        types: types(),
        ..Default::default()
    }
}

#[test]
fn shared_objects_and_lists_run() {
    let tree = uast_rustgen::compile_program(&program(), &HashSet::new(), Some("run"), "shared")
        .expect("compiles");
    let files = uast_rustgen::render_crate(&tree).expect("renders");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uast-rustgen-references");
    let _ = fs::remove_dir_all(&dir);
    for (path, contents) in &files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        fs::write(target, contents).unwrap();
    }
    let main = &files.iter().find(|(p, _)| p == "src/main.rs").unwrap().1;
    assert!(main.contains("Rc"), "{main}");
    let output = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    // 11 (bumped through an alias) + 7 + 20 + 5 + 5 items + 11.
    assert_eq!(
        output.status.code(),
        Some(59),
        "{}\n{main}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_place_inside_a_shared_object_has_no_address() {
    let mut p = program();
    p.functions[3].body.insert(
        3,
        bind(
            "a",
            ValueType::Pointer,
            e(ExpressionKind::Address(Place {
                root: "c".into(),
                path: vec![Projection::Field("n".into())],
            })),
        ),
    );
    let error = uast_rustgen::compile_program(&p, &HashSet::new(), Some("run"), "shared")
        .unwrap_err()
        .to_string();
    assert!(error.contains("address"), "{error}");
}

#[test]
fn references_are_not_compared() {
    let mut p = program();
    p.functions[3].body.insert(
        3,
        bind(
            "same",
            ValueType::Boolean,
            e(ExpressionKind::Binary {
                op: BinaryOp::Equal,
                left: Box::new(name("c")),
                right: Box::new(name("d")),
            }),
        ),
    );
    assert!(uast_rustgen::compile_program(&p, &HashSet::new(), Some("run"), "shared").is_err());
}

#[test]
fn a_list_of_its_own_lists_is_refused() {
    let mut p = program();
    p.types[1] = TypeDefinition::List { element: LIST };
    p.functions.truncate(1);
    p.functions[0].parameters[0].value_type = LIST;
    p.functions[0].body.clear();
    let error = uast_rustgen::compile_program(&p, &HashSet::new(), None, "shared")
        .unwrap_err()
        .to_string();
    assert!(error.contains("own type"), "{error}");
}
