//! Interfaces (`uast_semantic::TypeDefinition::Interface`): a program
//! that calls methods through references to an interface gives the same
//! in the evaluator and compiled as the Rust it is written out as, where
//! the interface is a `trait`, each implementation an `impl` of it, and
//! a reference to it `&dyn`.
use std::collections::HashSet;
use std::{fs, path::Path, process::Command};
use uast_core::Span;
use uast_semantic::*;

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const SHAPE: ValueType = ValueType::Aggregate(TypeId(0));
const SQUARE: ValueType = ValueType::Aggregate(TypeId(1));
const RECT: ValueType = ValueType::Aggregate(TypeId(2));
/// `&dyn shape` and `&mut dyn shape`.
const READS: ValueType = ValueType::Reference(TypeId(3));
const WRITES: ValueType = ValueType::Reference(TypeId(4));
const SQUARE_READS: ValueType = ValueType::Reference(TypeId(5));
const SQUARE_WRITES: ValueType = ValueType::Reference(TypeId(6));
const RECT_READS: ValueType = ValueType::Reference(TypeId(7));
const RECT_WRITES: ValueType = ValueType::Reference(TypeId(8));

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn int(value: i64) -> Expression {
    e(ExpressionKind::Literal(Literal::Fixed {
        value: value.to_string(),
        bits: 32,
        signedness: Signedness::Signed,
    }))
}
fn name(n: &str) -> Expression {
    e(ExpressionKind::Name(n.into()))
}
fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    e(ExpressionKind::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}
fn add(left: Expression, right: Expression) -> Expression {
    binary(BinaryOp::Add, left, right)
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
fn ret(value: Expression) -> Statement {
    Statement::Return { value }
}
fn parameters(of: &[(&str, ValueType)]) -> Vec<Parameter> {
    of.iter()
        .map(|(p, t)| Parameter::new(*p, *t, Span::EMPTY))
        .collect()
}
fn function(
    n: &str,
    of: &[(&str, ValueType)],
    returns: ValueType,
    body: Vec<Statement>,
) -> Function {
    Function {
        name: n.into(),
        parameters: parameters(of),
        return_type: returns,
        body,
        span: Span::EMPTY,
    }
}
/// A borrow of the variable `root`, or of what it reaches.
fn lend(root: &str, path: Vec<Projection>, value_type: ValueType) -> Expression {
    e(ExpressionKind::Borrow {
        place: Place {
            root: root.into(),
            path,
        },
        value_type,
    })
}
/// The field `field` of the record the reference `root` reaches.
fn reached(root: &str, field: &str) -> Expression {
    e(ExpressionKind::Field {
        value: Box::new(e(ExpressionKind::Target {
            reference: Box::new(name(root)),
        })),
        field: field.into(),
    })
}
fn set(root: &str, field: &str, value: Expression) -> Statement {
    Statement::Set {
        place: Place {
            root: root.into(),
            path: vec![Projection::Target, Projection::Field(field.into())],
        },
        value,
        span: Span::EMPTY,
    }
}
fn record(n: &str, fields: &[&str]) -> TypeDefinition {
    TypeDefinition::Record {
        name: n.into(),
        fields: fields
            .iter()
            .map(|f| Field {
                name: (*f).into(),
                value_type: I32,
            })
            .collect(),
        overlapping: false,
        span: Span::EMPTY,
    }
}
fn access(target: ValueType, mutable: bool) -> TypeDefinition {
    TypeDefinition::Access {
        target,
        hold: Hold::Borrowed { mutable },
        nullable: false,
    }
}
fn made(ty: ValueType, fields: &[(&str, i64)]) -> Expression {
    e(ExpressionKind::Record {
        value_type: ty,
        fields: fields.iter().map(|(f, v)| ((*f).into(), int(*v))).collect(),
    })
}

/// A program with an interface `shape` (`area`, which reads, and
/// `grow`, which writes) that the records `square` and `rect`
/// implement, as a frontend whose language has interfaces (Go, Java,
/// Swift, Rust, C++ with virtual functions) states them. `run` gives 27.
fn with_shapes() -> Program {
    let method = |n: &str, function: &str, of: &[(&str, ValueType)], returns| InterfaceMethod {
        name: n.into(),
        function: function.into(),
        parameters: parameters(of),
        return_type: returns,
    };
    let member = |of: u32, function: &str, n: &str| Member {
        of: TypeId(of),
        function: function.into(),
        name: n.into(),
        role: MemberRole::Method,
    };
    Program {
        types: vec![
            TypeDefinition::Interface {
                name: "shape".into(),
                methods: vec![
                    method("area", "shape_area", &[("s", READS)], I32),
                    method(
                        "grow",
                        "shape_grow",
                        &[("s", WRITES), ("by", I32)],
                        ValueType::Unit,
                    ),
                ],
                span: Span::EMPTY,
            },
            record("square", &["side"]),
            record("rect", &["w", "h"]),
            access(SHAPE, false),
            access(SHAPE, true),
            access(SQUARE, false),
            access(SQUARE, true),
            access(RECT, false),
            access(RECT, true),
        ],
        functions: vec![
            function(
                "square_area",
                &[("q", SQUARE_READS)],
                I32,
                vec![ret(binary(
                    BinaryOp::Multiply,
                    reached("q", "side"),
                    reached("q", "side"),
                ))],
            ),
            function(
                "square_grow",
                &[("q", SQUARE_WRITES), ("by", I32)],
                ValueType::Unit,
                vec![set("q", "side", add(reached("q", "side"), name("by")))],
            ),
            function(
                "rect_area",
                &[("r", RECT_READS)],
                I32,
                vec![ret(binary(
                    BinaryOp::Multiply,
                    reached("r", "w"),
                    reached("r", "h"),
                ))],
            ),
            function(
                "rect_grow",
                &[("r", RECT_WRITES), ("by", I32)],
                ValueType::Unit,
                vec![set("r", "w", add(reached("r", "w"), name("by")))],
            ),
            // Which record each reaches is not known here.
            function(
                "total",
                &[("a", READS), ("b", READS)],
                I32,
                vec![ret(add(
                    call("shape_area", vec![name("a")]),
                    call("shape_area", vec![name("b")]),
                ))],
            ),
            // Writes through the interface, then lends it on to read.
            function(
                "grown",
                &[("s", WRITES), ("by", I32)],
                I32,
                vec![
                    Statement::Evaluate {
                        value: call(
                            "shape_grow",
                            vec![lend("s", vec![Projection::Target], WRITES), name("by")],
                        ),
                    },
                    ret(call(
                        "shape_area",
                        vec![lend("s", vec![Projection::Target], READS)],
                    )),
                ],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("q", SQUARE, made(SQUARE, &[("side", 3)])),
                    bind("r", RECT, made(RECT, &[("w", 2), ("h", 5)])),
                    // 16
                    bind(
                        "g",
                        I32,
                        call("grown", vec![lend("q", vec![], WRITES), int(1)]),
                    ),
                    // 16 + 10
                    bind(
                        "t",
                        I32,
                        call(
                            "total",
                            vec![lend("q", vec![], READS), lend("r", vec![], READS)],
                        ),
                    ),
                    // A reference kept in a variable.
                    bind("kept", READS, lend("r", vec![], READS)),
                    // 10, twice
                    bind("d", I32, call("shape_area", vec![lend("r", vec![], READS)])),
                    bind("k", I32, call("shape_area", vec![name("kept")])),
                    ret(binary(
                        BinaryOp::Subtract,
                        add(add(name("g"), name("t")), add(name("d"), name("k"))),
                        int(35),
                    )),
                ],
            ),
        ],
        members: vec![
            member(1, "square_area", "area"),
            member(1, "square_grow", "grow"),
            member(2, "rect_area", "area"),
        ],
        implementations: vec![
            Implementation {
                interface: TypeId(0),
                of: TypeId(1),
                functions: vec!["square_area".into(), "square_grow".into()],
            },
            Implementation {
                interface: TypeId(0),
                of: TypeId(2),
                functions: vec!["rect_area".into(), "rect_grow".into()],
            },
        ],
        ..Program::default()
    }
}

/// What `run` gives when the evaluator runs `program`.
fn evaluated(program: &Program) -> i128 {
    let mut program = program.clone();
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: call("run", vec![]),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    let module = interpreter
        .run(program)
        .unwrap_or_else(|e| panic!("runs: {:?}", e.value));
    let uast_eval::Value::Map(map) = module else {
        panic!("a module");
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => n,
        other => panic!("run gave {other:?}"),
    }
}

/// Compiles `program` to a Rust binary whose exit status is what `run`
/// gives; returns that status and the program's source, its tokens
/// separated by single spaces.
fn compiled(program: &Program, package: &str) -> (i32, String) {
    compiled_with(program, package, uast_rustgen::SimdBackend::default())
}

/// [`compiled`], with vector operations carried out by `simd`.
fn compiled_with(
    program: &Program,
    package: &str,
    simd: uast_rustgen::SimdBackend,
) -> (i32, String) {
    let exported: HashSet<String> = program.claims.exported.iter().cloned().collect();
    let tree = uast_rustgen::compile_program_with(program, &exported, Some("run"), package, simd)
        .unwrap_or_else(|e| panic!("{e}"));
    let files = uast_rustgen::render_crate(&tree).unwrap_or_else(|e| panic!("{e}"));
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-rustgen-interfaces")
        .join(package);
    let _ = fs::remove_dir_all(&dir);
    let mut main = String::new();
    for (path, contents) in &files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        if path == "src/main.rs" {
            main = contents.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        fs::write(target, contents).unwrap();
    }
    let output = Command::new(env!("CARGO"))
        // Not `--offline`: the fixture crate has its own `[workspace]` and
        // lockfile, so it resolves its SIMD backend afresh. A machine that
        // has the source but not the crates.io index entry cannot do that
        // offline, and the fixture then fails to build for the wrong reason.
        .args(["run", "--quiet", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .unwrap();
    let status = output
        .status
        .code()
        .unwrap_or_else(|| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    // A program that panics still gives a code (101), so the stderr is the
    // only place the reason is written. It is returned so a failing
    // assertion can show it beside the code.
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !stderr.trim().is_empty() {
        eprintln!("{package} exited {status}: {stderr}");
    }
    (status, main)
}

/// Compiles `program` to a Rust library that exposes the functions it
/// exports; returns the library's source, its tokens separated by
/// single spaces.
fn library(program: &Program, package: &str) -> String {
    let exported: HashSet<String> = program.claims.exported.iter().cloned().collect();
    let tree = uast_rustgen::compile_program(program, &exported, None, package)
        .unwrap_or_else(|e| panic!("{e}"));
    let files = uast_rustgen::render_crate(&tree).unwrap_or_else(|e| panic!("{e}"));
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-rustgen-interfaces")
        .join(package);
    let _ = fs::remove_dir_all(&dir);
    let mut lib = String::new();
    for (path, contents) in &files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        if path == "src/lib.rs" {
            lib = contents.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        fs::write(target, contents).unwrap();
    }
    let output = Command::new(env!("CARGO"))
        // Not `--offline`, for the reason the run above gives.
        .args(["build", "--quiet", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{lib}",
        String::from_utf8_lossy(&output.stderr)
    );
    lib
}

/// An interface is a `trait`, each record that implements it has an
/// `impl` whose methods call the functions the program names, a
/// reference to the interface is `&dyn`, and a call of a method runs
/// the function of the record the reference was borrowed from: in the
/// evaluator and in the Rust.
#[test]
fn an_interface_is_a_trait_called_through_dyn() {
    let program = with_shapes();
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "shapes");
    assert_eq!(status, 27, "{main}");
    for expected in [
        "pub trait shape { fn area ( & self ) -> i32 ; fn grow ( & mut self , by : i32 ) ; }",
        "impl shape for square { fn area ( & self ) -> i32 { square :: area ( self ) } \
         fn grow ( & mut self , by : i32 ) { square :: grow ( self , by ) } }",
        // A function that is no member of its record is called as it is.
        "impl shape for rect { fn area ( & self ) -> i32 { rect :: area ( self ) } \
         fn grow ( & mut self , by : i32 ) { rect_grow ( self , by ) } }",
        "fn total ( mut a : & dyn shape , mut b : & dyn shape ) -> i32 { \
         return a . area ( ) . wrapping_add ( b . area ( ) ) ; }",
        "fn grown ( mut s : & mut dyn shape , mut by : i32 ) -> i32 { \
         s . grow ( by ) ; return s . area ( ) ; }",
        "grown ( & mut q , 1i32 )",
        "total ( & q , & r )",
        "let mut kept : & dyn shape = & r ;",
        // The record is known where the value is borrowed.
        "let mut d : i32 = r . area ( ) ;",
        "let mut k : i32 = kept . area ( ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("unsafe {"), "{main}");
}

/// A parameter of a method is named as a parameter of a function is.
/// It has the name of nothing the program calls, since the method
/// written out passes it on to the function that implements it, by
/// name: one that has is refused, and
/// `Program::name_variables_apart` gives it a name of its own. It may
/// have the name of a global, which it hides; the Rust, where a
/// parameter does not hide a `static`, gives the global another name.
#[test]
fn a_method_s_parameters_are_named_as_a_function_s_are() {
    let parameter = |program: &mut Program, name: &str| {
        let TypeDefinition::Interface { methods, .. } = &mut program.types[0] else {
            panic!("an interface");
        };
        methods[1].parameters[1].name = name.into();
    };
    // Named as the function that implements the method for a record.
    let mut program = with_shapes();
    parameter(&mut program, "rect_grow");
    let errors = program.check().expect_err("refused");
    assert!(
        errors.iter().any(|d| d.message.contains("\"rect_grow\"")),
        "{errors:?}"
    );
    program.name_variables_apart();
    program
        .check()
        .unwrap_or_else(|e| panic!("checks apart: {e:?}"));
    let TypeDefinition::Interface { methods, .. } = &program.types[0] else {
        panic!("an interface");
    };
    assert_eq!(methods[1].parameters[1].name, "rect_grow_");
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "shapes_parameter_function");
    assert_eq!(status, 27, "{main}");
    assert!(
        main.contains(
            "fn grow ( & mut self , rect_grow_ : i32 ) { rect_grow ( self , rect_grow_ ) }"
        ),
        "{main}"
    );

    // Named as a global, which `run` reads where no parameter hides it.
    let mut program = with_shapes();
    program.globals.push(Global {
        name: "by".into(),
        value_type: I32,
        value: int(1),
        span: Span::EMPTY,
        constant: false,
    });
    let run = program.functions.len() - 1;
    for statement in &mut program.functions[run].body {
        if let Statement::Let {
            name: bound, value, ..
        } = statement
            && bound == "g"
        {
            *value = call("grown", vec![lend("q", vec![], WRITES), name("by")]);
        }
    }
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "shapes_parameter_global");
    assert_eq!(status, 27, "{main}");
    for expected in [
        "static mut by_ : i32 = 1i32 ;",
        "fn grow ( & mut self , by : i32 ) { rect_grow ( self , by ) }",
        "grown ( & mut q , unsafe { by_ } )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// What is stated of an interface is checked.
#[test]
fn interfaces_are_held_to_what_is_stated() {
    let refused = |change: &dyn Fn(&mut Program)| {
        let mut program = with_shapes();
        change(&mut program);
        let errors = program.check().expect_err("refused");
        errors
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("; ")
    };
    let body = |function: usize, statements: Vec<Statement>| {
        move |p: &mut Program| p.functions[function].body = statements.clone()
    };
    type Change = Box<dyn Fn(&mut Program)>;
    let cases: Vec<(Change, &str)> = vec![
        // A record that does not implement the interface is not lent as it.
        (
            Box::new(|p: &mut Program| {
                p.implementations.pop();
            }),
            "borrows a",
        ),
        // An implementation names a function for each method.
        (
            Box::new(|p: &mut Program| {
                p.implementations[0].functions.pop();
            }),
            "names a function for each method",
        ),
        // Whose signature is the method's: `rect_area` takes a `rect`.
        (
            Box::new(|p: &mut Program| p.implementations[0].functions[0] = "rect_area".into()),
            "implements \"area\" of \"shape\"",
        ),
        // One that writes does not implement a method that only reads.
        (
            Box::new(|p: &mut Program| {
                p.functions[0].parameters[0].value_type = SQUARE_WRITES;
            }),
            "implements \"area\" of \"shape\"",
        ),
        // A record implements an interface once.
        (
            Box::new(|p: &mut Program| {
                let again = p.implementations[0].clone();
                p.implementations.push(again);
            }),
            "more than once",
        ),
        // A method is called by a name of its own.
        (
            Box::new(|p: &mut Program| {
                let TypeDefinition::Interface { methods, .. } = &mut p.types[0] else {
                    unreachable!()
                };
                methods[0].function = "total".into();
            }),
            "duplicate function name",
        ),
        // No variable holds an interface.
        (
            Box::new(body(
                4,
                vec![
                    bind(
                        "v",
                        SHAPE,
                        e(ExpressionKind::Target {
                            reference: Box::new(name("a")),
                        }),
                    ),
                    ret(int(0)),
                ],
            )),
            "is not a defined record or array",
        ),
        // Its target is not read.
        (
            Box::new(body(
                4,
                vec![
                    Statement::Evaluate {
                        value: e(ExpressionKind::Target {
                            reference: Box::new(name("a")),
                        }),
                    },
                    ret(int(0)),
                ],
            )),
            "is lent, and nothing else",
        ),
        // Nor its address taken.
        (
            Box::new(body(
                4,
                vec![
                    bind(
                        "p",
                        ValueType::Pointer,
                        e(ExpressionKind::Address(Place {
                            root: "a".into(),
                            path: vec![Projection::Target],
                        })),
                    ),
                    ret(int(0)),
                ],
            )),
            "is lent, and nothing else",
        ),
        // A method has no address.
        (
            Box::new(body(
                4,
                vec![
                    bind(
                        "p",
                        ValueType::Pointer,
                        e(ExpressionKind::FunctionAddress {
                            name: "shape_area".into(),
                        }),
                    ),
                    ret(int(0)),
                ],
            )),
            "has no address",
        ),
        // A reference that only reads is not lent on to write.
        (
            Box::new(body(
                4,
                vec![
                    Statement::Evaluate {
                        value: call(
                            "shape_grow",
                            vec![lend("a", vec![Projection::Target], WRITES), int(1)],
                        ),
                    },
                    ret(int(0)),
                ],
            )),
            "borrows to write through a reference that only reads",
        ),
        // An interface is not owned.
        (
            Box::new(|p: &mut Program| {
                p.types.push(TypeDefinition::Access {
                    target: SHAPE,
                    hold: Hold::Owned,
                    nullable: false,
                });
            }),
            "owns an interface",
        ),
    ];
    for (change, expected) in cases {
        let errors = refused(&*change);
        assert!(errors.contains(expected), "`{expected}` not in: {errors}");
    }
}

/// A program in which a method gives a record that has a destructor:
/// `maker` (`make`, giving a `token`, and `other`, giving an `other`)
/// implemented by `factory`. `token_end` and `other_end` each put their
/// digit after those of `counter`; `other_end` is `other`'s finalizer,
/// and `token_end` is `token`'s, as `role`. Where not `ordered`, `held`
/// binds the token a method gives, with no type stated, and ends it
/// nowhere: `run` gives the digits of `counter` and then 1. Where
/// `ordered`, `held` binds a token written out, then the `other` a
/// method gives, with no type stated, and ends the token before the
/// other ends: `run` gives the digits of `counter`.
fn with_makers(role: MemberRole, ordered: bool) -> Program {
    const MAKER: ValueType = ValueType::Aggregate(TypeId(0));
    const FACTORY: ValueType = ValueType::Aggregate(TypeId(1));
    const TOKEN: ValueType = ValueType::Aggregate(TypeId(2));
    const OTHER: ValueType = ValueType::Aggregate(TypeId(3));
    const MAKER_READS: ValueType = ValueType::Reference(TypeId(4));
    const FACTORY_READS: ValueType = ValueType::Reference(TypeId(5));
    const TOKEN_WRITES: ValueType = ValueType::Reference(TypeId(6));
    const OTHER_WRITES: ValueType = ValueType::Reference(TypeId(7));
    let untyped = |n: &str, value: Expression| Statement::Let {
        name: n.into(),
        value_type: None,
        value,
        span: Span::EMPTY,
    };
    let digit = |n: i64| Statement::Assign {
        name: "counter".into(),
        value: add(binary(BinaryOp::Multiply, name("counter"), int(10)), int(n)),
        span: Span::EMPTY,
    };
    let held = if ordered {
        vec![
            bind("a", TOKEN, made(TOKEN, &[("id", 1)])),
            untyped(
                "b",
                call(
                    "maker_other",
                    vec![lend("m", vec![Projection::Target], MAKER_READS)],
                ),
            ),
            Statement::Evaluate {
                value: call("token_end", vec![lend("a", vec![], TOKEN_WRITES)]),
            },
            ret(int(0)),
        ]
    } else {
        vec![
            untyped(
                "t",
                call(
                    "maker_make",
                    vec![lend("m", vec![Projection::Target], MAKER_READS)],
                ),
            ),
            ret(e(ExpressionKind::Field {
                value: Box::new(name("t")),
                field: "id".into(),
            })),
        ]
    };
    let method = |n: &str, returns| InterfaceMethod {
        name: n.into(),
        function: format!("maker_{n}"),
        parameters: parameters(&[("m", MAKER_READS)]),
        return_type: returns,
    };
    let member = |of: u32, function: &str, n: &str, role| Member {
        of: TypeId(of),
        function: function.into(),
        name: n.into(),
        role,
    };
    Program {
        types: vec![
            TypeDefinition::Interface {
                name: "maker".into(),
                methods: vec![method("make", TOKEN), method("other", OTHER)],
                span: Span::EMPTY,
            },
            record("factory", &["n"]),
            record("token", &["id"]),
            record("other", &["id"]),
            access(MAKER, false),
            access(FACTORY, false),
            access(TOKEN, true),
            access(OTHER, true),
        ],
        globals: vec![Global {
            name: "counter".into(),
            value_type: I32,
            value: int(0),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![
            function(
                "factory_make",
                &[("f", FACTORY_READS)],
                TOKEN,
                vec![ret(made(TOKEN, &[("id", 1)]))],
            ),
            function(
                "factory_other",
                &[("f", FACTORY_READS)],
                OTHER,
                vec![ret(made(OTHER, &[("id", 2)]))],
            ),
            function(
                "token_end",
                &[("t", TOKEN_WRITES)],
                ValueType::Unit,
                vec![digit(1)],
            ),
            function(
                "other_end",
                &[("o", OTHER_WRITES)],
                ValueType::Unit,
                vec![digit(2)],
            ),
            function("held", &[("m", MAKER_READS)], I32, held),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("f", FACTORY, made(FACTORY, &[("n", 0)])),
                    bind("r", I32, call("held", vec![lend("f", vec![], MAKER_READS)])),
                    ret(add(
                        binary(BinaryOp::Multiply, name("counter"), int(10)),
                        name("r"),
                    )),
                ],
            ),
        ],
        members: vec![
            member(1, "factory_make", "make", MemberRole::Method),
            member(1, "factory_other", "other", MemberRole::Method),
            member(2, "token_end", "end", role),
            member(3, "other_end", "end", MemberRole::Finalizer),
        ],
        implementations: vec![Implementation {
            interface: TypeId(0),
            of: TypeId(1),
            functions: vec!["factory_make".into(), "factory_other".into()],
        }],
        ..Program::default()
    }
}

/// A value a method gives is held by the variable bound to it, as one a
/// function gives is, whether or not the `Let` states its type: where
/// its record has a finalizer, the evaluator runs it where the variable
/// ends, as Rust drops the value; and a destructor is made a finalizer
/// only where every variable that holds its record is ended by it, in
/// order, those bound to what a method gives among them.
#[test]
fn a_value_a_method_gives_is_held_as_a_function_s_is() {
    let role = |program: &Program| {
        program
            .members
            .iter()
            .find(|m| m.function == "token_end")
            .map(|m| m.role)
    };
    // A finalizer already: the token `held` binds ends with it.
    let program = with_makers(MemberRole::Finalizer, false);
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 11);
    let (status, main) = compiled(&program, "made_finalized");
    assert_eq!(status, 11, "{main}");
    // So does the other bound after a token, first: the token is ended
    // where `held` calls `token_end`, then by its finalizer.
    let program = with_makers(MemberRole::Finalizer, true);
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 1210);
    let (status, main) = compiled(&program, "made_finalized_ordered");
    assert_eq!(status, 1210 & 0xff, "{main}");

    // A destructor not called where `held` holds its record stays one.
    let mut program = with_makers(MemberRole::Destructor, false);
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 1);
    assert_eq!(program.infer_references(), vec![]);
    assert_eq!(role(&program), Some(MemberRole::Destructor));
    assert_eq!(evaluated(&program), 1);
    let (status, main) = compiled(&program, "made_unended");
    assert_eq!(status, 1, "{main}");

    // Nor where it ends its record before the other, which a finalizer
    // would end after.
    let mut program = with_makers(MemberRole::Destructor, true);
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 120);
    assert_eq!(program.infer_references(), vec![]);
    assert_eq!(role(&program), Some(MemberRole::Destructor));
    assert_eq!(evaluated(&program), 120);
    let (status, main) = compiled(&program, "made_ordered");
    assert_eq!(status, 120, "{main}");
}

/// A member, or a method of an interface, named `simd_into` is called by
/// its path where the crate holds vector operations carried out by
/// `fearless_simd`, whose prelude, which the crate imports, has a
/// `simd_into` that every value has and that takes it as it stands:
/// `q.simd_into(1)` would be that one, and fail to compile.
#[test]
fn a_member_named_as_a_method_of_the_simd_prelude_is_called_by_its_path() {
    const U128: ValueType = ValueType::Fixed {
        bits: 128,
        signedness: Signedness::Unsigned,
    };
    const U32X4: ValueType = ValueType::Vector {
        lanes: 4,
        bits: 32,
        signedness: Signedness::Unsigned,
    };
    const T: ValueType = ValueType::Aggregate(TypeId(0));
    const SPIN: ValueType = ValueType::Aggregate(TypeId(1));
    const T_READS: ValueType = ValueType::Reference(TypeId(2));
    const SPIN_READS: ValueType = ValueType::Reference(TypeId(3));
    const SPIN_WRITES: ValueType = ValueType::Reference(TypeId(4));
    let convert = |to, value| {
        e(ExpressionKind::Convert {
            to,
            value: Box::new(value),
        })
    };
    let program = Program {
        types: vec![
            record("t", &["n"]),
            TypeDefinition::Interface {
                name: "spin".into(),
                methods: vec![InterfaceMethod {
                    name: "simd_into".into(),
                    function: "spin_simd_into".into(),
                    parameters: parameters(&[("s", SPIN_READS), ("x", I32)]),
                    return_type: I32,
                }],
                span: Span::EMPTY,
            },
            access(T, false),
            access(SPIN, false),
            access(SPIN, true),
        ],
        functions: vec![
            function(
                "t_simd_into",
                &[("q", T_READS), ("x", I32)],
                I32,
                vec![ret(add(reached("q", "n"), name("x")))],
            ),
            // Called on a `&mut dyn spin`.
            function(
                "turned",
                &[("s", SPIN_WRITES)],
                I32,
                vec![ret(call(
                    "spin_simd_into",
                    vec![lend("s", vec![Projection::Target], SPIN_READS), int(2)],
                ))],
            ),
            // A vector operation, which the crate carries out by
            // `fearless_simd`.
            function(
                "doubled",
                &[("a", U128)],
                U128,
                vec![ret(convert(
                    U128,
                    add(convert(U32X4, name("a")), convert(U32X4, name("a"))),
                ))],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("q", T, made(T, &[("n", 4)])),
                    // 5
                    bind(
                        "a",
                        I32,
                        call("t_simd_into", vec![lend("q", vec![], T_READS), int(1)]),
                    ),
                    // 6
                    bind(
                        "b",
                        I32,
                        call("turned", vec![lend("q", vec![], SPIN_WRITES)]),
                    ),
                    ret(add(name("a"), name("b"))),
                ],
            ),
        ],
        members: vec![Member {
            of: TypeId(0),
            function: "t_simd_into".into(),
            name: "simd_into".into(),
            role: MemberRole::Method,
        }],
        implementations: vec![Implementation {
            interface: TypeId(1),
            of: TypeId(0),
            functions: vec!["t_simd_into".into()],
        }],
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 11);
    let (status, main) = compiled_with(
        &program,
        "simd_named",
        uast_rustgen::SimdBackend::FearlessSimd,
    );
    assert_eq!(status, 11, "{main}");
    for expected in [
        "use :: fearless_simd :: prelude :: * ;",
        "t :: simd_into ( & q , 1i32 )",
        "spin :: simd_into ( & * s , 2i32 )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// A member called by its path, as one named as a method every value
/// has is, whose receiver it borrows to write, while another argument
/// reads the variable the receiver is a part of: the other arguments are
/// evaluated first, into variables of their own, as Rust evaluates them
/// before it uses the borrow where the call is written `q.as_mut(q.n)`,
/// so that the borrow lasts through no read of what it borrows.
#[test]
fn a_member_called_by_its_path_lends_its_receiver_after_the_other_arguments() {
    const COUNTER: ValueType = ValueType::Aggregate(TypeId(0));
    const HOLDER: ValueType = ValueType::Aggregate(TypeId(1));
    const COUNTER_WRITES: ValueType = ValueType::Reference(TypeId(2));
    let field = |value: Expression, f: &str| {
        e(ExpressionKind::Field {
            value: Box::new(value),
            field: f.into(),
        })
    };
    let program = Program {
        types: vec![
            record("counter", &["n"]),
            TypeDefinition::Record {
                name: "holder".into(),
                fields: vec![Field {
                    name: "c".into(),
                    value_type: COUNTER,
                }],
                overlapping: false,
                span: Span::EMPTY,
            },
            access(COUNTER, true),
        ],
        functions: vec![
            function(
                "counter_as_mut",
                &[("c", COUNTER_WRITES), ("by", I32)],
                ValueType::Unit,
                vec![set("c", "n", add(reached("c", "n"), name("by")))],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("q", COUNTER, made(COUNTER, &[("n", 1)])),
                    // 2
                    Statement::Evaluate {
                        value: call(
                            "counter_as_mut",
                            vec![lend("q", vec![], COUNTER_WRITES), field(name("q"), "n")],
                        ),
                    },
                    bind(
                        "h",
                        HOLDER,
                        e(ExpressionKind::Record {
                            value_type: HOLDER,
                            fields: vec![("c".into(), made(COUNTER, &[("n", 5)]))],
                        }),
                    ),
                    // 10
                    Statement::Evaluate {
                        value: call(
                            "counter_as_mut",
                            vec![
                                lend("h", vec![Projection::Field("c".into())], COUNTER_WRITES),
                                field(field(name("h"), "c"), "n"),
                            ],
                        ),
                    },
                    ret(add(
                        field(name("q"), "n"),
                        field(field(name("h"), "c"), "n"),
                    )),
                ],
            ),
        ],
        members: vec![Member {
            of: TypeId(0),
            function: "counter_as_mut".into(),
            name: "as_mut".into(),
            role: MemberRole::Method,
        }],
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 12);
    let (status, main) = compiled(&program, "two_phase");
    assert_eq!(status, 12, "{main}");
    for expected in [
        "{ let argument = q . n ; counter :: as_mut ( & mut q , argument ) }",
        "{ let argument = h . c . n ; counter :: as_mut ( & mut h . c , argument ) }",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// A function named as the variables the other arguments are
/// evaluated into is called by that name, which no such variable then
/// has.
#[test]
fn a_function_named_argument_is_not_hidden_by_what_is_evaluated_first() {
    const COUNTER: ValueType = ValueType::Aggregate(TypeId(0));
    const COUNTER_WRITES: ValueType = ValueType::Reference(TypeId(1));
    let program = Program {
        types: vec![record("counter", &["n"]), access(COUNTER, true)],
        functions: vec![
            function(
                "argument",
                &[("c", COUNTER_WRITES), ("by", I32)],
                ValueType::Unit,
                vec![set("c", "n", add(reached("c", "n"), name("by")))],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("q", COUNTER, made(COUNTER, &[("n", 1)])),
                    Statement::Evaluate {
                        value: call(
                            "argument",
                            vec![
                                lend("q", vec![], COUNTER_WRITES),
                                e(ExpressionKind::Field {
                                    value: Box::new(name("q")),
                                    field: "n".into(),
                                }),
                            ],
                        ),
                    },
                    ret(e(ExpressionKind::Field {
                        value: Box::new(name("q")),
                        field: "n".into(),
                    })),
                ],
            ),
        ],
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 2);
    let (status, main) = compiled(&program, "argument_named");
    assert_eq!(status, 2, "{main}");
    assert!(
        main.contains("{ let argument_ = q . n ; argument ( & mut q , argument_ ) }"),
        "{main}"
    );
}

/// A method of an interface with the name of one every value has,
/// called by its path on what a reference to the interface reaches,
/// lends it to write after the other arguments, as one called by the
/// path of a record's function does: `I::as_mut(&mut *s, s.get())`
/// would hold the borrow that writes from where it is written, through
/// the read the other argument makes.
#[test]
fn an_interface_method_called_by_its_path_lends_its_receiver_after_the_other_arguments() {
    const I: ValueType = ValueType::Aggregate(TypeId(0));
    const COUNTER: ValueType = ValueType::Aggregate(TypeId(1));
    const I_WRITES: ValueType = ValueType::Reference(TypeId(2));
    const I_READS: ValueType = ValueType::Reference(TypeId(3));
    const COUNTER_WRITES: ValueType = ValueType::Reference(TypeId(4));
    const COUNTER_READS: ValueType = ValueType::Reference(TypeId(5));
    let method = |n: &str, function: &str, of: &[(&str, ValueType)], returns| InterfaceMethod {
        name: n.into(),
        function: function.into(),
        parameters: parameters(of),
        return_type: returns,
    };
    let get = || call("i_get", vec![lend("s", vec![Projection::Target], I_READS)]);
    let program = Program {
        types: vec![
            TypeDefinition::Interface {
                name: "i".into(),
                methods: vec![
                    method(
                        "as_mut",
                        "i_as_mut",
                        &[("s", I_WRITES), ("by", I32)],
                        ValueType::Unit,
                    ),
                    method("get", "i_get", &[("s", I_READS)], I32),
                ],
                span: Span::EMPTY,
            },
            record("counter", &["n"]),
            access(I, true),
            access(I, false),
            access(COUNTER, true),
            access(COUNTER, false),
        ],
        functions: vec![
            function(
                "counter_as_mut",
                &[("c", COUNTER_WRITES), ("by", I32)],
                ValueType::Unit,
                vec![set("c", "n", add(reached("c", "n"), name("by")))],
            ),
            function(
                "counter_get",
                &[("c", COUNTER_READS)],
                I32,
                vec![ret(reached("c", "n"))],
            ),
            function(
                "twice",
                &[("s", I_WRITES)],
                I32,
                vec![
                    Statement::Evaluate {
                        value: call(
                            "i_as_mut",
                            vec![lend("s", vec![Projection::Target], I_WRITES), get()],
                        ),
                    },
                    ret(get()),
                ],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("q", COUNTER, made(COUNTER, &[("n", 1)])),
                    ret(call("twice", vec![lend("q", vec![], I_WRITES)])),
                ],
            ),
        ],
        implementations: vec![Implementation {
            interface: TypeId(0),
            of: TypeId(1),
            functions: vec!["counter_as_mut".into(), "counter_get".into()],
        }],
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 2);
    let (status, main) = compiled(&program, "interface_as_mut");
    assert_eq!(status, 2, "{main}");
    assert!(
        main.contains("{ let argument = s . get ( ) ; i :: as_mut ( & mut * s , argument ) }"),
        "{main}"
    );
}

/// A place lent through a reference is lent after the other arguments
/// only where none of them may write the reference: then it reaches
/// the same place after them as before. Where another argument may
/// write it, as one that swaps the two owners of a record and so
/// changes what one of them reaches, the program lends what the owner
/// reached before the swap, and Rust can lend that place neither after
/// the swap (another place) nor before it (two borrows that write at
/// once): the call is refused, with why.
#[test]
fn a_place_reached_through_a_reference_another_argument_may_write_is_not_lent_last() {
    const OWNER: ValueType = ValueType::Reference(TypeId(0));
    const PAIR: ValueType = ValueType::Aggregate(TypeId(1));
    const PAIR_WRITES: ValueType = ValueType::Reference(TypeId(2));
    const PAIR_READS: ValueType = ValueType::Reference(TypeId(3));
    const I32_WRITES: ValueType = ValueType::Reference(TypeId(4));
    let place = |root: &str, path: Vec<Projection>| Place {
        root: root.into(),
        path,
    };
    let field = |f: &str| Projection::Field(f.into());
    let moved = |root: &str, path: Vec<Projection>| {
        e(ExpressionKind::Move {
            place: place(root, path),
        })
    };
    let target = |value: Expression| {
        e(ExpressionKind::Target {
            reference: Box::new(value),
        })
    };
    let of_h = |f: &str| {
        e(ExpressionKind::Field {
            value: Box::new(name("h")),
            field: f.into(),
        })
    };
    let owned = |value: i64| {
        e(ExpressionKind::Own {
            value: Box::new(int(value)),
            value_type: OWNER,
        })
    };
    // `run` writes into what `h.active` reaches what the second
    // argument gives, and gives `active * 10 + spare`.
    let program = |second: Expression| {
        let program = Program {
            types: vec![
                TypeDefinition::Access {
                    target: I32,
                    hold: Hold::Owned,
                    nullable: true,
                },
                TypeDefinition::Record {
                    name: "pair".into(),
                    fields: vec![
                        Field {
                            name: "active".into(),
                            value_type: OWNER,
                        },
                        Field {
                            name: "spare".into(),
                            value_type: OWNER,
                        },
                    ],
                    overlapping: false,
                    span: Span::EMPTY,
                },
                access(PAIR, true),
                access(PAIR, false),
                access(I32, true),
            ],
            functions: vec![
                function(
                    "write",
                    &[("p", I32_WRITES), ("v", I32)],
                    ValueType::Unit,
                    vec![Statement::Set {
                        place: place("p", vec![Projection::Target]),
                        value: name("v"),
                        span: Span::EMPTY,
                    }],
                ),
                // Swaps the two owners, and gives 7.
                function(
                    "swap_and_get",
                    &[("h", PAIR_WRITES)],
                    I32,
                    vec![
                        bind(
                            "t",
                            OWNER,
                            moved("h", vec![Projection::Target, field("active")]),
                        ),
                        Statement::Set {
                            place: place("h", vec![Projection::Target, field("active")]),
                            value: moved("h", vec![Projection::Target, field("spare")]),
                            span: Span::EMPTY,
                        },
                        Statement::Set {
                            place: place("h", vec![Projection::Target, field("spare")]),
                            value: moved("t", vec![]),
                            span: Span::EMPTY,
                        },
                        ret(int(7)),
                    ],
                ),
                // Reads what the spare owner reaches.
                function(
                    "spare_of",
                    &[("h", PAIR_READS)],
                    I32,
                    vec![ret(target(e(ExpressionKind::Field {
                        value: Box::new(target(name("h"))),
                        field: "spare".into(),
                    })))],
                ),
                function(
                    "run",
                    &[],
                    I32,
                    vec![
                        bind(
                            "h",
                            PAIR,
                            e(ExpressionKind::Record {
                                value_type: PAIR,
                                fields: vec![
                                    ("active".into(), owned(1)),
                                    ("spare".into(), owned(2)),
                                ],
                            }),
                        ),
                        Statement::Evaluate {
                            value: call(
                                "write",
                                vec![
                                    lend(
                                        "h",
                                        vec![field("active"), Projection::Target],
                                        I32_WRITES,
                                    ),
                                    second,
                                ],
                            ),
                        },
                        ret(add(
                            binary(BinaryOp::Multiply, target(of_h("active")), int(10)),
                            target(of_h("spare")),
                        )),
                    ],
                ),
            ],
            ..Program::default()
        };
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        program
    };

    // Another argument that only reads: the place is lent after it.
    let read = program(call("spare_of", vec![lend("h", vec![], PAIR_READS)]));
    assert_eq!(evaluated(&read), 22);
    let (status, main) = compiled(&read, "lent_last_read");
    assert_eq!(status, 22, "{main}");
    assert!(main.contains("let argument = spare_of ( & h ) ;"), "{main}");

    // Another argument that swaps the owners: 7 is written where
    // `active` reached before the swap, which is then `spare`.
    let swapped = program(call("swap_and_get", vec![lend("h", vec![], PAIR_WRITES)]));
    assert_eq!(evaluated(&swapped), 27);
    let refused = uast_rustgen::compile_program(&swapped, &HashSet::new(), Some("run"), "swapped")
        .err()
        .map(|e| e.to_string());
    assert_eq!(
        refused.as_deref(),
        Some(
            "a call of `write` lends `h.active.*` to write, reached through a reference \
             another argument may write: the program lends the place before that argument \
             runs, and Rust can lend it neither after (it may be another place) nor before \
             (two borrows that write would be held at once)"
        )
    );
}

/// Another argument that only asks whether a reference reaches
/// anything reads it, and writes nothing of what the place lent first is
/// reached through: the place is lent after it, as one reached through a
/// reference no argument writes is. This holds of the reference whose
/// target is lent and of one further out on the way to the place, with
/// the lent reference present and absent. One that passes such a
/// reference on to a call, which may write through it, still keeps the
/// call from being written.
#[test]
fn a_reference_another_argument_compares_with_null_is_read_not_written() {
    const MAYBE: ValueType = ValueType::Reference(TypeId(0));
    const OWNER: ValueType = ValueType::Reference(TypeId(1));
    const BOXED: ValueType = ValueType::Aggregate(TypeId(2));
    const MAYBE_BOXED: ValueType = ValueType::Reference(TypeId(3));
    let place = |root: &str, path: Vec<Projection>| Place {
        root: root.into(),
        path,
    };
    let p = || Projection::Field("p".into());
    let zero = |ty| e(ExpressionKind::Zero(ty));
    let present = |n: &str, ty| binary(BinaryOp::NotEqual, name(n), zero(ty));
    let target = |value: Expression| {
        e(ExpressionKind::Target {
            reference: Box::new(value),
        })
    };
    let field_p = |n: &str| {
        e(ExpressionKind::Field {
            value: Box::new(name(n)),
            field: "p".into(),
        })
    };
    let boxed = |value: Expression| {
        e(ExpressionKind::Record {
            value_type: BOXED,
            fields: vec![("p".into(), value)],
        })
    };
    let program = |second: Expression| {
        let program = Program {
            types: vec![
                TypeDefinition::Access {
                    target: I32,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: true,
                },
                TypeDefinition::Access {
                    target: I32,
                    hold: Hold::Owned,
                    nullable: true,
                },
                TypeDefinition::Record {
                    name: "boxed".into(),
                    fields: vec![Field {
                        name: "p".into(),
                        value_type: OWNER,
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                },
                TypeDefinition::Access {
                    target: BOXED,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: true,
                },
            ],
            functions: vec![
                // Writes 7 where `q` reaches anything, and gives 1 where
                // it was told it does.
                function(
                    "put",
                    &[("q", MAYBE), ("present", ValueType::Boolean)],
                    I32,
                    vec![
                        Statement::If {
                            condition: present("q", MAYBE),
                            then_body: vec![Statement::Set {
                                place: place("q", vec![Projection::Target]),
                                value: int(7),
                                span: Span::EMPTY,
                            }],
                            else_body: vec![],
                        },
                        Statement::If {
                            condition: name("present"),
                            then_body: vec![ret(int(1))],
                            else_body: vec![],
                        },
                        ret(int(0)),
                    ],
                ),
                function(
                    "direct",
                    &[("p", MAYBE)],
                    I32,
                    vec![ret(call(
                        "put",
                        vec![
                            lend("p", vec![Projection::Target], MAYBE),
                            present("p", MAYBE),
                        ],
                    ))],
                ),
                function(
                    "held",
                    &[("r", MAYBE_BOXED)],
                    I32,
                    vec![ret(call(
                        "put",
                        vec![
                            lend(
                                "r",
                                vec![Projection::Target, p(), Projection::Target],
                                MAYBE,
                            ),
                            second,
                        ],
                    ))],
                ),
                function(
                    "passed",
                    &[("r", MAYBE_BOXED)],
                    ValueType::Boolean,
                    vec![ret(present("r", MAYBE_BOXED))],
                ),
                function(
                    "run",
                    &[],
                    I32,
                    vec![
                        bind("x", I32, int(1)),
                        bind("a", I32, call("direct", vec![lend("x", vec![], MAYBE)])),
                        bind("b", I32, call("direct", vec![zero(MAYBE)])),
                        bind(
                            "full",
                            BOXED,
                            boxed(e(ExpressionKind::Own {
                                value: Box::new(int(2)),
                                value_type: OWNER,
                            })),
                        ),
                        bind(
                            "c",
                            I32,
                            call("held", vec![lend("full", vec![], MAYBE_BOXED)]),
                        ),
                        bind("empty", BOXED, boxed(zero(OWNER))),
                        bind(
                            "d",
                            I32,
                            call("held", vec![lend("empty", vec![], MAYBE_BOXED)]),
                        ),
                        Statement::If {
                            condition: binary(BinaryOp::NotEqual, field_p("empty"), zero(OWNER)),
                            then_body: vec![ret(int(200))],
                            else_body: vec![],
                        },
                        // 7 + 10 + 0 + 30 + 40 + 7
                        ret(add(
                            add(
                                add(name("x"), binary(BinaryOp::Multiply, name("a"), int(10))),
                                add(
                                    binary(BinaryOp::Multiply, name("b"), int(20)),
                                    binary(BinaryOp::Multiply, name("c"), int(30)),
                                ),
                            ),
                            add(
                                binary(BinaryOp::Multiply, name("d"), int(40)),
                                target(field_p("full")),
                            ),
                        )),
                    ],
                ),
            ],
            ..Program::default()
        };
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        program
    };

    let compared = program(present("r", MAYBE_BOXED));
    assert_eq!(evaluated(&compared), 94);
    let (status, main) = compiled(&compared, "null_compared");
    assert_eq!(status, 94, "{main}");
    for expected in [
        "let argument = p . is_some ( ) ;",
        "let argument = r . is_some ( ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }

    let passed = program(call("passed", vec![name("r")]));
    assert_eq!(evaluated(&passed), 94);
    let refused = uast_rustgen::compile_program(&passed, &HashSet::new(), Some("run"), "passed")
        .err()
        .map(|e| e.to_string());
    assert_eq!(
        refused.as_deref(),
        Some(
            "a call of `put` lends `r.*.p.*` to write, reached through a reference \
             another argument may write: the program lends the place before that argument \
             runs, and Rust can lend it neither after (it may be another place) nor before \
             (two borrows that write would be held at once)"
        )
    );
}

/// What a place lent through a reference is reached through may be
/// written by a call given another name for it: here a borrow of the
/// record, bound before the call, that a call swapping the record's
/// owners is given. The program lends what `active` reached before the
/// swap, so the call is refused, as where the argument names the
/// variable the place is reached from; whether the place is reached
/// through a reference the variable is, one that may be null and that
/// another argument compares with null, or through a field of a record
/// the variable is, which the borrow bound before lends. An argument
/// that only reads through the other name calls nothing that may write,
/// and the place is lent after it.
#[test]
fn a_place_another_name_reaches_is_not_lent_after_a_call_that_may_write_it() {
    const OWNER: ValueType = ValueType::Reference(TypeId(0));
    const PAIR: ValueType = ValueType::Aggregate(TypeId(1));
    const PAIR_WRITES: ValueType = ValueType::Reference(TypeId(2));
    const MAYBE_PAIR: ValueType = ValueType::Reference(TypeId(3));
    const I32_WRITES: ValueType = ValueType::Reference(TypeId(4));
    let place = |root: &str, path: Vec<Projection>| Place {
        root: root.into(),
        path,
    };
    let field = |f: &str| Projection::Field(f.into());
    let moved = |root: &str, path: Vec<Projection>| {
        e(ExpressionKind::Move {
            place: place(root, path),
        })
    };
    let target = |value: Expression| {
        e(ExpressionKind::Target {
            reference: Box::new(value),
        })
    };
    let of = |value: Expression, f: &str| {
        e(ExpressionKind::Field {
            value: Box::new(value),
            field: f.into(),
        })
    };
    let owned = |value: i64| {
        e(ExpressionKind::Own {
            value: Box::new(int(value)),
            value_type: OWNER,
        })
    };
    let zero = |ty| e(ExpressionKind::Zero(ty));
    let made = || {
        e(ExpressionKind::Record {
            value_type: PAIR,
            fields: vec![("active".into(), owned(1)), ("spare".into(), owned(2))],
        })
    };
    // `active * 10 + spare`, of the record `pair` gives.
    let weighed = |pair: &dyn Fn() -> Expression| {
        ret(add(
            binary(BinaryOp::Multiply, target(of(pair(), "active")), int(10)),
            target(of(pair(), "spare")),
        ))
    };
    // `write` writes what the second argument gives where `active`
    // reached when it was lent, through `r`, a reference that may be
    // null, or through `h`, a record; `alias` is a borrow of the record
    // bound before.
    let program = |through: bool, second: Expression| {
        let lent = if through {
            lend(
                "r",
                vec![Projection::Target, field("active"), Projection::Target],
                I32_WRITES,
            )
        } else {
            lend("h", vec![field("active"), Projection::Target], I32_WRITES)
        };
        let present = if through {
            binary(BinaryOp::NotEqual, name("r"), zero(MAYBE_PAIR))
        } else {
            binary(BinaryOp::NotEqual, of(name("h"), "spare"), zero(OWNER))
        };
        let written = vec![
            bind(
                "alias",
                PAIR_WRITES,
                if through {
                    lend("r", vec![Projection::Target], PAIR_WRITES)
                } else {
                    lend("h", vec![], PAIR_WRITES)
                },
            ),
            Statement::Evaluate {
                value: call("write", vec![lent, second, present]),
            },
        ];
        let mut functions = vec![
            function(
                "write",
                &[
                    ("p", I32_WRITES),
                    ("v", I32),
                    ("present", ValueType::Boolean),
                ],
                ValueType::Unit,
                vec![Statement::If {
                    condition: name("present"),
                    then_body: vec![Statement::Set {
                        place: place("p", vec![Projection::Target]),
                        value: name("v"),
                        span: Span::EMPTY,
                    }],
                    else_body: vec![],
                }],
            ),
            // Swaps the two owners, and gives 7.
            function(
                "swap_and_get",
                &[("h", PAIR_WRITES)],
                I32,
                vec![
                    bind(
                        "t",
                        OWNER,
                        moved("h", vec![Projection::Target, field("active")]),
                    ),
                    Statement::Set {
                        place: place("h", vec![Projection::Target, field("active")]),
                        value: moved("h", vec![Projection::Target, field("spare")]),
                        span: Span::EMPTY,
                    },
                    Statement::Set {
                        place: place("h", vec![Projection::Target, field("spare")]),
                        value: moved("t", vec![]),
                        span: Span::EMPTY,
                    },
                    ret(int(7)),
                ],
            ),
        ];
        let run = if through {
            functions.push(function(
                "through",
                &[("r", MAYBE_PAIR)],
                I32,
                written
                    .into_iter()
                    .chain([weighed(&|| target(name("r")))])
                    .collect(),
            ));
            vec![
                bind("h", PAIR, made()),
                ret(call("through", vec![lend("h", vec![], MAYBE_PAIR)])),
            ]
        } else {
            [bind("h", PAIR, made())]
                .into_iter()
                .chain(written)
                .chain([weighed(&|| name("h"))])
                .collect()
        };
        functions.push(function("run", &[], I32, run));
        let program = Program {
            types: vec![
                TypeDefinition::Access {
                    target: I32,
                    hold: Hold::Owned,
                    nullable: true,
                },
                TypeDefinition::Record {
                    name: "pair".into(),
                    fields: vec![
                        Field {
                            name: "active".into(),
                            value_type: OWNER,
                        },
                        Field {
                            name: "spare".into(),
                            value_type: OWNER,
                        },
                    ],
                    overlapping: false,
                    span: Span::EMPTY,
                },
                access(PAIR, true),
                TypeDefinition::Access {
                    target: PAIR,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: true,
                },
                access(I32, true),
            ],
            functions,
            ..Program::default()
        };
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        program
    };
    let refusal = |lent: &str| {
        format!(
            "a call of `write` lends `{lent}` to write, reached through a reference another \
             argument may write: the program lends the place before that argument runs, and \
             Rust can lend it neither after (it may be another place) nor before (two borrows \
             that write would be held at once)"
        )
    };

    for (through, lent) in [(true, "r.*.active.*"), (false, "h.active.*")] {
        // A read through the other name: 2 is written where `active`
        // reaches.
        let read = program(through, target(of(target(name("alias")), "spare")));
        assert_eq!(evaluated(&read), 22, "{lent}");
        let (status, main) = compiled(&read, "alias_read");
        assert_eq!(status, 22, "{main}");
        assert!(main.contains("let argument_ = "), "{main}");

        // A swap through the other name: 7 is written where `active`
        // reached before the swap, which is then `spare`.
        let swapped = program(through, call("swap_and_get", vec![name("alias")]));
        assert_eq!(evaluated(&swapped), 27, "{lent}");
        let refused =
            uast_rustgen::compile_program(&swapped, &HashSet::new(), Some("run"), "alias_swapped")
                .err()
                .map(|e| e.to_string());
        assert_eq!(refused, Some(refusal(lent)));
    }
}

/// The reference a variable is, the first on the way to the place a
/// call lends, is written only where the variable is named, unless the
/// function lends the variable to write: a borrow of it held apart from
/// its name may write it. Here a borrow of an owner of a record, bound
/// before the call, is given to a call that swaps the owner with
/// another; the program lends what the owner reached before the swap,
/// so the call is refused. Without the borrow, nothing but the name
/// writes the owner, and a call in another argument leaves the place as
/// it is.
#[test]
fn the_reference_a_variable_is_may_be_written_through_a_borrow_of_it_held_apart() {
    const PAIR: ValueType = ValueType::Aggregate(TypeId(0));
    const OWNED: ValueType = ValueType::Reference(TypeId(1));
    const OWNED_WRITES: ValueType = ValueType::Reference(TypeId(2));
    const I32_WRITES: ValueType = ValueType::Reference(TypeId(3));
    let place = |root: &str, path: Vec<Projection>| Place {
        root: root.into(),
        path,
    };
    let moved = |root: &str, path: Vec<Projection>| {
        e(ExpressionKind::Move {
            place: place(root, path),
        })
    };
    let active = |n: &str| {
        e(ExpressionKind::Field {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(name(n)),
            })),
            field: "active".into(),
        })
    };
    let made = |a: i64, s: i64| {
        e(ExpressionKind::Own {
            value: Box::new(made(PAIR, &[("active", a), ("spare", s)])),
            value_type: OWNED,
        })
    };
    // `run` writes what the second argument gives where `o.*.active`
    // was when it was lent, and gives `o`'s active * 10 + `x`'s.
    let program = |held: bool, second: Expression| {
        let mut run = vec![bind("o", OWNED, made(1, 2)), bind("x", OWNED, made(3, 4))];
        if held {
            run.push(bind("b", OWNED_WRITES, lend("o", vec![], OWNED_WRITES)));
        }
        run.extend([
            Statement::Evaluate {
                value: call(
                    "write",
                    vec![
                        lend(
                            "o",
                            vec![Projection::Target, Projection::Field("active".into())],
                            I32_WRITES,
                        ),
                        second,
                        binary(
                            BinaryOp::NotEqual,
                            name("o"),
                            e(ExpressionKind::Zero(OWNED)),
                        ),
                    ],
                ),
            },
            ret(add(
                binary(BinaryOp::Multiply, active("o"), int(10)),
                active("x"),
            )),
        ]);
        let program = Program {
            types: vec![
                record("pair", &["active", "spare"]),
                TypeDefinition::Access {
                    target: PAIR,
                    hold: Hold::Owned,
                    nullable: true,
                },
                access(OWNED, true),
                access(I32, true),
            ],
            functions: vec![
                function(
                    "write",
                    &[
                        ("p", I32_WRITES),
                        ("v", I32),
                        ("present", ValueType::Boolean),
                    ],
                    ValueType::Unit,
                    vec![Statement::If {
                        condition: name("present"),
                        then_body: vec![Statement::Set {
                            place: place("p", vec![Projection::Target]),
                            value: name("v"),
                            span: Span::EMPTY,
                        }],
                        else_body: vec![],
                    }],
                ),
                // Swaps the two owners, and gives 7.
                function(
                    "swap_and_get",
                    &[("a", OWNED_WRITES), ("b", OWNED_WRITES)],
                    I32,
                    vec![
                        bind("t", OWNED, moved("a", vec![Projection::Target])),
                        Statement::Set {
                            place: place("a", vec![Projection::Target]),
                            value: moved("b", vec![Projection::Target]),
                            span: Span::EMPTY,
                        },
                        Statement::Set {
                            place: place("b", vec![Projection::Target]),
                            value: moved("t", vec![]),
                            span: Span::EMPTY,
                        },
                        ret(int(7)),
                    ],
                ),
                // Gives 5, and writes nothing.
                function("five", &[], I32, vec![ret(int(5))]),
                function("run", &[], I32, run),
            ],
            ..Program::default()
        };
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        program
    };

    // No borrow of `o` held apart: a call in another argument leaves `o`
    // as it is, and the place is lent after it.
    let alone = program(false, call("five", vec![]));
    assert_eq!(evaluated(&alone), 53);
    let (status, main) = compiled(&alone, "owner_alone");
    assert_eq!(status, 53, "{main}");
    assert!(main.contains("let argument = five ( ) ;"), "{main}");

    // A borrow of `o` held apart, given to a call that swaps `o` and `x`:
    // the program writes 7 where `o` reached before the swap, which `x`
    // then holds, and gives 37 (the evaluator holds no variable that is
    // a reference where a borrow of it reaches, and does not run it);
    // lent after the swap, 7 was written where `o` reaches after it, and
    // the Rust gave 71.
    let swapped = program(
        true,
        call(
            "swap_and_get",
            vec![name("b"), lend("x", vec![], OWNED_WRITES)],
        ),
    );
    let refused =
        uast_rustgen::compile_program(&swapped, &HashSet::new(), Some("run"), "owner_swapped")
            .err()
            .map(|e| e.to_string());
    assert_eq!(
        refused.as_deref(),
        Some(
            "a call of `write` lends `o.*.active` to write, reached through a reference \
             another argument may write: the program lends the place before that argument \
             runs, and Rust can lend it neither after (it may be another place) nor before \
             (two borrows that write would be held at once)"
        )
    );
}

/// A global that holds a reference that may reach nothing is read as
/// the reference its block holds, and set through it: one that reaches
/// nothing tests null, as in Rust, where it is an `Option` that is
/// `None`; for a reference to an interface and to a number alike.
#[test]
fn a_global_holds_a_reference_that_reaches_nothing() {
    const MAYBE_SHAPE: ValueType = ValueType::Reference(TypeId(9));
    const MAYBE_I32: ValueType = ValueType::Reference(TypeId(10));
    let mut program = with_shapes();
    program.types.push(TypeDefinition::Access {
        target: SHAPE,
        hold: Hold::Borrowed { mutable: false },
        nullable: true,
    });
    program.types.push(TypeDefinition::Access {
        target: I32,
        hold: Hold::Borrowed { mutable: false },
        nullable: true,
    });
    let zero = |ty| e(ExpressionKind::Zero(ty));
    let global = |n: &str, ty| Global {
        name: n.into(),
        value_type: ty,
        value: zero(ty),
        span: Span::EMPTY,
        constant: false,
    };
    program.globals = vec![global("g", MAYBE_SHAPE), global("h", MAYBE_I32)];
    let counted = |n: &str, ty| Statement::If {
        condition: binary(BinaryOp::Equal, name(n), zero(ty)),
        then_body: vec![Statement::Assign {
            name: "found".into(),
            value: add(name("found"), int(1)),
            span: Span::EMPTY,
        }],
        else_body: vec![],
    };
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .expect("run");
    run.body = vec![
        bind("found", I32, int(0)),
        counted("g", MAYBE_SHAPE),
        Statement::Assign {
            name: "h".into(),
            value: zero(MAYBE_I32),
            span: Span::EMPTY,
        },
        counted("h", MAYBE_I32),
        ret(name("found")),
    ];
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 2);
    let (status, main) = compiled(&program, "null_globals");
    assert_eq!(status, 2, "{main}");
    for expected in [
        "static mut g : Option < & dyn shape > = None ;",
        "static mut h : Option < & i32 > = None ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// What a reference that may reach nothing reaches, lent as an interface
/// as a reference that may reach nothing, reaches nothing where the
/// first does, wherever that reference is held: in a variable, a field
/// or an element. The holder is read once, so an index that calls a
/// function calls it once, as in Rust, where the borrow is
/// `holder.as_deref().map(|lent| lent as &dyn I)`.
#[test]
fn what_a_held_reference_that_reaches_nothing_lends_as_an_interface_reaches_nothing() {
    const MAYBE: ValueType = ValueType::Reference(TypeId(9));
    const OWN_SQUARE: ValueType = ValueType::Reference(TypeId(10));
    const HOLDER: ValueType = ValueType::Aggregate(TypeId(11));
    const PAIR: ValueType = ValueType::Aggregate(TypeId(12));
    let mut program = with_shapes();
    program.types.extend([
        TypeDefinition::Access {
            target: SHAPE,
            hold: Hold::Borrowed { mutable: false },
            nullable: true,
        },
        TypeDefinition::Access {
            target: SQUARE,
            hold: Hold::Owned,
            nullable: true,
        },
        TypeDefinition::Record {
            name: "holder".into(),
            fields: vec![Field {
                name: "q".into(),
                value_type: OWN_SQUARE,
            }],
            overlapping: false,
            span: Span::EMPTY,
        },
        TypeDefinition::Array {
            element: OWN_SQUARE,
            length: 2,
        },
    ]);
    program.globals.push(Global {
        name: "reads".into(),
        value_type: I32,
        value: int(0),
        span: Span::EMPTY,
        constant: false,
    });
    let zero = |ty| e(ExpressionKind::Zero(ty));
    let lent = |root: &str, path: Vec<Projection>| call("maybe", vec![lend(root, path, MAYBE)]);
    let field = |f: &str| Projection::Field(f.into());
    program.functions.extend([
        function(
            "maybe",
            &[("m", MAYBE)],
            I32,
            vec![
                Statement::If {
                    condition: binary(BinaryOp::Equal, name("m"), zero(MAYBE)),
                    then_body: vec![ret(int(10))],
                    else_body: vec![],
                },
                ret(call(
                    "shape_area",
                    vec![lend("m", vec![Projection::Target], READS)],
                )),
            ],
        ),
        function(
            "next",
            &[],
            I32,
            vec![
                Statement::Assign {
                    name: "reads".into(),
                    value: add(name("reads"), int(1)),
                    span: Span::EMPTY,
                },
                ret(int(1)),
            ],
        ),
    ]);
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .expect("run");
    run.body = vec![
        bind(
            "h",
            HOLDER,
            e(ExpressionKind::Record {
                value_type: HOLDER,
                fields: vec![("q".into(), zero(OWN_SQUARE))],
            }),
        ),
        bind(
            "full",
            HOLDER,
            e(ExpressionKind::Record {
                value_type: HOLDER,
                fields: vec![(
                    "q".into(),
                    e(ExpressionKind::Own {
                        value: Box::new(made(SQUARE, &[("side", 3)])),
                        value_type: OWN_SQUARE,
                    }),
                )],
            }),
        ),
        bind("p", PAIR, zero(PAIR)),
        // 10, 9 and 10
        bind("a", I32, lent("h", vec![field("q"), Projection::Target])),
        bind("b", I32, lent("full", vec![field("q"), Projection::Target])),
        bind(
            "c",
            I32,
            lent(
                "p",
                vec![Projection::Index(call("next", vec![])), Projection::Target],
            ),
        ),
        ret(add(
            add(add(name("a"), name("b")), name("c")),
            binary(BinaryOp::Multiply, name("reads"), int(100)),
        )),
    ];
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 129);
    let (status, main) = compiled(&program, "held_none");
    assert_eq!(status, 129, "{main}");
}

/// No record or interface of the program hides a name Rust's prelude
/// gives every module, which the Rust written out names things by: an
/// interface named `Drop` beside a record whose finalizer is an `impl`
/// of the trait, and a record named `Option` beside a reference that
/// may reach nothing.
#[test]
fn no_record_or_interface_hides_a_name_of_the_prelude() {
    const DROP: ValueType = ValueType::Aggregate(TypeId(8));
    const DROP_WRITES: ValueType = ValueType::Reference(TypeId(9));
    const MAYBE_TOKEN: ValueType = ValueType::Reference(TypeId(10));
    let mut program = with_makers(MemberRole::Finalizer, false);
    program.types.push(TypeDefinition::Interface {
        name: "Drop".into(),
        methods: vec![InterfaceMethod {
            name: "drop".into(),
            function: "Drop_drop".into(),
            parameters: parameters(&[("d", DROP_WRITES)]),
            return_type: ValueType::Unit,
        }],
        span: Span::EMPTY,
    });
    program.types.push(access(DROP, true));
    program.types.push(TypeDefinition::Access {
        target: ValueType::Aggregate(TypeId(2)),
        hold: Hold::Borrowed { mutable: false },
        nullable: true,
    });
    let TypeDefinition::Record { name: other, .. } = &mut program.types[3] else {
        panic!("a record");
    };
    *other = "Option".into();
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .expect("run");
    run.body.insert(
        0,
        bind("none", MAYBE_TOKEN, e(ExpressionKind::Zero(MAYBE_TOKEN))),
    );
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 11);
    let (status, main) = compiled(&program, "prelude_names");
    assert_eq!(status, 11, "{main}");
    for expected in [
        "pub trait Drop_ { fn drop ( & mut self ) ; }",
        "impl core :: ops :: Drop for token",
        "pub struct Option_ {",
        "let mut none : Option < & token > = None ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// A program whose lowering wrote its own dispatch over addresses, as
/// `Claims::dispatchers` and `Claims::tagged` state it: an interface
/// `shape` that the records `a` (number 1) and `b` (number 2) implement,
/// with the method `area` written out as the function `area`, which
/// gives 100 for a number no record has; `use` calls it on what it is
/// given. `run` is `main`, whose `a` is lent to `use` after `before`.
fn numbered(before: Vec<Statement>) -> Program {
    const U64: ValueType = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    const A: ValueType = ValueType::Aggregate(TypeId(1));
    let pointer = |n: &str| Parameter::new(n, ValueType::Pointer, Span::EMPTY);
    let raw = |n: &str, parameters: Vec<Parameter>, returns, body| Function {
        name: n.into(),
        parameters,
        return_type: returns,
        body,
        span: Span::EMPTY,
    };
    let at = |offset: i64| {
        e(ExpressionKind::Binary {
            op: BinaryOp::Add,
            left: Box::new(name("this")),
            right: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                value: offset.to_string(),
                bits: 64,
                signedness: Signedness::Signed,
            }))),
        })
    };
    let load = |ty: ValueType, address: Expression| {
        e(ExpressionKind::Load {
            value_type: ty,
            address: Box::new(address),
            order: Some(uast_core::ByteOrder::Little),
        })
    };
    let number = |n: i64| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: n.to_string(),
            bits: 64,
            signedness: Signedness::Unsigned,
        }))
    };
    let case = |n: i64, function: &str| Statement::If {
        condition: binary(BinaryOp::Equal, name("t"), number(n)),
        then_body: vec![ret(call(function, vec![name("this")]))],
        else_body: vec![],
    };
    let record = |n: &str, field: &str| TypeDefinition::Record {
        name: n.into(),
        fields: vec![
            Field {
                name: "tag__".into(),
                value_type: U64,
            },
            Field {
                name: field.into(),
                value_type: I32,
            },
        ],
        overlapping: false,
        span: Span::EMPTY,
    };
    let mut run = vec![bind(
        "a",
        A,
        e(ExpressionKind::Record {
            value_type: A,
            fields: vec![("tag__".into(), number(1)), ("x".into(), int(5))],
        }),
    )];
    run.extend(before);
    run.push(bind(
        "p",
        ValueType::Pointer,
        e(ExpressionKind::Address(Place {
            root: "a".into(),
            path: vec![],
        })),
    ));
    run.push(ret(call("use", vec![name("p")])));
    let mut program = Program {
        types: vec![
            TypeDefinition::Interface {
                name: "shape".into(),
                methods: vec![],
                span: Span::EMPTY,
            },
            record("a", "x"),
            record("b", "y"),
        ],
        functions: vec![
            raw(
                "a_area",
                vec![pointer("this")],
                I32,
                vec![ret(load(I32, at(8)))],
            ),
            raw(
                "b_area",
                vec![pointer("this")],
                I32,
                vec![ret(add(load(I32, at(8)), int(100)))],
            ),
            raw(
                "area",
                vec![pointer("this")],
                I32,
                vec![
                    bind("t", U64, load(U64, name("this"))),
                    case(1, "a_area"),
                    case(2, "b_area"),
                    ret(int(100)),
                ],
            ),
            raw(
                "use",
                vec![pointer("s")],
                I32,
                vec![ret(call("area", vec![name("s")]))],
            ),
            raw(
                "scramble",
                vec![pointer("p")],
                ValueType::Unit,
                vec![Statement::Store {
                    address: name("p"),
                    value: number(2),
                    order: Some(uast_core::ByteOrder::Little),
                }],
            ),
            raw("run", vec![], I32, run),
        ],
        ..Program::default()
    };
    let claims = &mut program.claims;
    for (record, tag) in [(1, 1), (2, 2)] {
        claims.tagged.insert(
            TypeId(record),
            Tagged {
                interface: TypeId(0),
                field: "tag__".into(),
                tag,
            },
        );
    }
    claims.dispatchers.insert(
        "area".into(),
        Dispatcher {
            of: TypeId(0),
            method: "area".into(),
        },
    );
    for (function, target) in [
        ("area", SHAPE),
        ("a_area", ValueType::Aggregate(TypeId(1))),
        ("b_area", ValueType::Aggregate(TypeId(2))),
        ("use", SHAPE),
    ] {
        claims.targets.insert(function.into(), vec![Some(target)]);
    }
    program
}

/// A number written where no statement names it is seen, and the
/// interface is not made: through an address the variable is lent as,
/// to a function that stays one of addresses; as the zero of the record
/// written over the value; and as what a global holds, copied. The
/// program runs the function the number it holds says, before its
/// references are made, after, and as Rust.
#[test]
fn a_number_written_where_no_statement_names_it_leaves_the_interface() {
    const A: ValueType = ValueType::Aggregate(TypeId(1));
    let p = |root: &str| {
        e(ExpressionKind::Address(Place {
            root: root.into(),
            path: vec![],
        }))
    };
    // Written only where it is named: `use` takes `&dyn shape`.
    let mut program = numbered(vec![]);
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 5);
    let fallbacks = program.infer_references();
    assert_eq!(program.implementations.len(), 2, "{fallbacks:?}");
    assert!(!program.functions.iter().any(|f| f.name == "area"));
    assert_eq!(evaluated(&program), 5);
    let (status, main) = compiled(&program, "numbered");
    assert_eq!(status, 5, "{main}");
    assert!(
        main.contains("fn r#use ( mut s : & dyn shape ) -> i32 { return s . area ( ) ; }"),
        "{main}"
    );

    // Each case, what it gives, and why `run`'s `a` is lent as no
    // interface.
    let cases: Vec<(&str, Program, i128, FallbackReason)> = vec![
        (
            "scrambled",
            numbered(vec![Statement::Evaluate {
                value: call("scramble", vec![p("a")]),
            }]),
            105,
            FallbackReason::SharedVariable,
        ),
        (
            "zeroed",
            numbered(vec![Statement::Assign {
                name: "a".into(),
                value: e(ExpressionKind::Zero(A)),
                span: Span::EMPTY,
            }]),
            100,
            FallbackReason::Unnumbered,
        ),
        (
            "copied",
            {
                let mut program = numbered(vec![Statement::Assign {
                    name: "a".into(),
                    value: name("g"),
                    span: Span::EMPTY,
                }]);
                program.globals.push(Global {
                    name: "g".into(),
                    value_type: A,
                    value: e(ExpressionKind::Record {
                        value_type: A,
                        fields: vec![
                            (
                                "tag__".into(),
                                e(ExpressionKind::Literal(Literal::Fixed {
                                    value: "7".into(),
                                    bits: 64,
                                    signedness: Signedness::Unsigned,
                                })),
                            ),
                            ("x".into(), int(5)),
                        ],
                    }),
                    span: Span::EMPTY,
                    constant: false,
                });
                program
            },
            100,
            FallbackReason::Unnumbered,
        ),
    ];
    for (case, mut program, expected, reason) in cases {
        program
            .check()
            .unwrap_or_else(|e| panic!("{case} checks: {e:?}"));
        assert_eq!(evaluated(&program), expected, "{case}");
        let fallbacks = program.infer_references();
        program
            .check()
            .unwrap_or_else(|e| panic!("{case} checks with references: {e:?}"));
        assert!(program.implementations.is_empty(), "{case}: {fallbacks:?}");
        assert!(
            fallbacks
                .iter()
                .any(|f| f.function == "run" && f.name == "a" && f.reason == reason),
            "{case}: {fallbacks:?}"
        );
        assert!(
            program.functions.iter().any(|f| f.name == "area"),
            "{case}: {fallbacks:?}"
        );
        assert_eq!(evaluated(&program), expected, "{case} with references");
        let (status, main) = compiled(&program, case);
        assert_eq!(i128::from(status), expected, "{case}: {main}");
    }
}

/// A method written out for an interface no record is stated to
/// implement does what it does where no number is found for every value
/// it is given: here it gives 100. A function the program exports may
/// be given such a value by a caller the program does not hold, so the
/// interface is not made, and the function is reported; the interface
/// whose records the program makes is made as before. Such a caller,
/// written into the program once its references are made, gives the
/// exported function the address of a number no record has, and the
/// method written out runs and gives 100, in the evaluator before and
/// after and in the Rust, where the function is exported. With no
/// function that may be given one from outside, a call of the method is
/// of a value the program made, and the interface is made.
#[test]
fn a_method_written_out_for_no_record_stays_written_out_where_a_caller_is_not_seen() {
    const U64: ValueType = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    const SOLID: ValueType = ValueType::Aggregate(TypeId(3));
    let null = || {
        e(ExpressionKind::Convert {
            to: ValueType::Pointer,
            value: Box::new(e(ExpressionKind::Literal(Literal::Fixed {
                value: "0".into(),
                bits: 64,
                signedness: Signedness::Unsigned,
            }))),
        })
    };
    let with_solid = |exported: bool| {
        let mut program = numbered(vec![]);
        program.types.push(TypeDefinition::Interface {
            name: "solid".into(),
            methods: vec![],
            span: Span::EMPTY,
        });
        program.functions.push(Function {
            name: "volume".into(),
            parameters: vec![Parameter::new("this", ValueType::Pointer, Span::EMPTY)],
            return_type: I32,
            body: vec![
                bind(
                    "t",
                    U64,
                    e(ExpressionKind::Load {
                        value_type: U64,
                        address: Box::new(name("this")),
                        order: Some(uast_core::ByteOrder::Little),
                    }),
                ),
                ret(int(100)),
            ],
            span: Span::EMPTY,
        });
        program.functions.push(Function {
            name: "peek".into(),
            parameters: vec![Parameter::new("s", ValueType::Pointer, Span::EMPTY)],
            return_type: I32,
            body: vec![
                Statement::If {
                    condition: binary(BinaryOp::Equal, name("s"), null()),
                    then_body: vec![ret(int(0))],
                    else_body: vec![],
                },
                ret(call("volume", vec![name("s")])),
            ],
            span: Span::EMPTY,
        });
        let run = program
            .functions
            .iter_mut()
            .find(|f| f.name == "run")
            .expect("run");
        let Some(Statement::Return { value }) = run.body.pop() else {
            panic!("run returns");
        };
        run.body.push(ret(add(value, call("peek", vec![null()]))));
        let claims = &mut program.claims;
        claims.dispatchers.insert(
            "volume".into(),
            Dispatcher {
                of: TypeId(3),
                method: "volume".into(),
            },
        );
        for function in ["volume", "peek"] {
            claims.targets.insert(function.into(), vec![Some(SOLID)]);
        }
        if exported {
            claims.exported.insert("peek".into());
        }
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        program
    };
    let methods = |program: &Program, of: u32| match &program.types[of as usize] {
        TypeDefinition::Interface { methods, .. } => methods.len(),
        other => panic!("{other:?}"),
    };
    // A caller that gives `peek` the address of a number no record
    // has, as one outside the program may: `run` gives what it gives
    // and what `peek` gives then.
    let outside = |program: &Program| {
        let mut program = program.clone();
        let run = program
            .functions
            .iter_mut()
            .find(|f| f.name == "run")
            .expect("run");
        let Some(Statement::Return { value }) = run.body.pop() else {
            panic!("run returns");
        };
        run.body.push(bind(
            "unseen",
            U64,
            e(ExpressionKind::Literal(Literal::Fixed {
                value: "9".into(),
                bits: 64,
                signedness: Signedness::Unsigned,
            })),
        ));
        run.body.push(ret(add(
            value,
            call(
                "peek",
                vec![e(ExpressionKind::Address(Place {
                    root: "unseen".into(),
                    path: vec![],
                }))],
            ),
        )));
        program
            .check()
            .unwrap_or_else(|e| panic!("checks with the caller: {e:?}"));
        program
    };

    let mut program = with_solid(true);
    assert_eq!(evaluated(&program), 5);
    assert_eq!(evaluated(&outside(&program)), 105);
    let fallbacks = program.infer_references();
    program
        .check()
        .unwrap_or_else(|e| panic!("checks with references: {e:?}"));
    assert_eq!(
        fallbacks
            .iter()
            .filter(|f| f.reason == FallbackReason::Exposed)
            .map(|f| (f.function.as_str(), f.name.as_str()))
            .collect::<Vec<_>>(),
        [("peek", "s")],
        "{fallbacks:?}"
    );
    assert_eq!(methods(&program, 3), 0, "{fallbacks:?}");
    assert!(program.functions.iter().any(|f| f.name == "volume"));
    assert_eq!(methods(&program, 0), 1, "{fallbacks:?}");
    assert_eq!(program.implementations.len(), 2, "{fallbacks:?}");
    assert_eq!(evaluated(&program), 5);
    let (status, main) = compiled(&program, "solid_exported");
    assert_eq!(status, 5, "{main}");
    assert!(
        main.contains("fn r#use ( mut s : & dyn shape ) -> i32 { return s . area ( ) ; }"),
        "{main}"
    );
    assert!(!main.contains("dyn solid"), "{main}");
    let called = outside(&program);
    assert_eq!(evaluated(&called), 105);
    let (status, main) = compiled(&called, "solid_exported_called");
    assert_eq!(status, 105, "{main}");
    assert!(main.contains("fn peek ("), "{main}");
    assert!(main.contains("fn volume ("), "{main}");
    // A binary makes nothing public; as a library, `peek` is.
    let lib = library(&program, "solid_exported_library");
    assert!(
        lib.contains("pub unsafe fn peek ( mut s : * mut u8 ) -> i32"),
        "{lib}"
    );
    assert!(!lib.contains("dyn solid"), "{lib}");

    let mut program = with_solid(false);
    let fallbacks = program.infer_references();
    assert!(
        !fallbacks
            .iter()
            .any(|f| f.reason == FallbackReason::Exposed),
        "{fallbacks:?}"
    );
    assert_eq!(methods(&program, 3), 1, "{fallbacks:?}");
    assert_eq!(evaluated(&program), 5);
    let (status, main) = compiled(&program, "solid_held");
    assert_eq!(status, 5, "{main}");
}

/// An owner bound to what an allocation gives, and lent as an interface
/// that is not made, is an address wherever it goes in the inference
/// that follows, as nothing else is: so each function it is passed to
/// takes one there, and the interfaces of what those functions are
/// given elsewhere are not made either. `run` allocates an `a` (number
/// 1, `one`) and gives it to `use1`, which calls the method of `one`
/// written out, and its `n` to `peek`; its `c` (number 3, `three`) is
/// lent to `use3` and its `m` given to `peek` too. `one` is not made,
/// as what an owner holds is not shown to keep its number; the owner
/// then takes `peek` to addresses, and with it what `peek` is given of
/// `c`, so `three` is not made in the same inference, and none follows.
/// The program gives 12 before its references are made, after, and as
/// Rust.
#[test]
fn an_owner_lent_as_an_interface_not_made_takes_what_it_is_passed_to_to_addresses() {
    const U64: ValueType = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    const ONE: ValueType = ValueType::Aggregate(TypeId(0));
    const A: ValueType = ValueType::Aggregate(TypeId(1));
    const THREE: ValueType = ValueType::Aggregate(TypeId(2));
    const C: ValueType = ValueType::Aggregate(TypeId(3));
    let pointer = |n: &str| Parameter::new(n, ValueType::Pointer, Span::EMPTY);
    let raw = |n: &str, parameters: Vec<Parameter>, returns, body| Function {
        name: n.into(),
        parameters,
        return_type: returns,
        body,
        span: Span::EMPTY,
    };
    let number = |n: i64| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: n.to_string(),
            bits: 64,
            signedness: Signedness::Unsigned,
        }))
    };
    let at = |root: &str, offset: i64| add(name(root), number(offset));
    let load = |ty: ValueType, address: Expression| {
        e(ExpressionKind::Load {
            value_type: ty,
            address: Box::new(address),
            order: Some(uast_core::ByteOrder::Little),
        })
    };
    let store = |address: Expression, value: Expression| Statement::Store {
        address,
        value,
        order: Some(uast_core::ByteOrder::Little),
    };
    let record = |n: &str, field: &str| TypeDefinition::Record {
        name: n.into(),
        fields: vec![
            Field {
                name: "tag__".into(),
                value_type: U64,
            },
            Field {
                name: field.into(),
                value_type: I32,
            },
        ],
        overlapping: false,
        span: Span::EMPTY,
    };
    let interface = |n: &str| TypeDefinition::Interface {
        name: n.into(),
        methods: vec![],
        span: Span::EMPTY,
    };
    // The method written out: the function for the number the record
    // holds, or 100.
    let dispatch = |n: &str, tag: i64, function: &str| {
        raw(
            n,
            vec![pointer("this")],
            I32,
            vec![
                bind("t", U64, load(U64, name("this"))),
                Statement::If {
                    condition: binary(BinaryOp::Equal, name("t"), number(tag)),
                    then_body: vec![ret(call(function, vec![name("this")]))],
                    else_body: vec![],
                },
                ret(int(100)),
            ],
        )
    };
    let address = |root: &str, path: Vec<Projection>| {
        e(ExpressionKind::Address(Place {
            root: root.into(),
            path,
        }))
    };
    let mut program = Program {
        types: vec![
            interface("one"),
            record("a", "n"),
            interface("three"),
            record("c", "m"),
        ],
        functions: vec![
            raw(
                "a_f",
                vec![pointer("this")],
                I32,
                vec![ret(load(I32, at("this", 8)))],
            ),
            raw(
                "c_h",
                vec![pointer("this")],
                I32,
                vec![ret(load(I32, at("this", 8)))],
            ),
            dispatch("f", 1, "a_f"),
            dispatch("h", 3, "c_h"),
            raw(
                "use1",
                vec![pointer("s")],
                I32,
                vec![ret(call("f", vec![name("s")]))],
            ),
            raw(
                "use3",
                vec![pointer("s")],
                I32,
                vec![ret(call("h", vec![name("s")]))],
            ),
            raw(
                "peek",
                vec![pointer("q")],
                I32,
                vec![ret(load(I32, name("q")))],
            ),
            raw(
                "run",
                vec![],
                I32,
                vec![
                    bind("o", ValueType::Pointer, call("malloc", vec![number(16)])),
                    store(name("o"), number(1)),
                    store(at("o", 8), int(2)),
                    bind(
                        "r",
                        I32,
                        add(
                            call("use1", vec![name("o")]),
                            call("peek", vec![at("o", 8)]),
                        ),
                    ),
                    Statement::Evaluate {
                        value: call("free", vec![name("o")]),
                    },
                    bind(
                        "c",
                        C,
                        e(ExpressionKind::Record {
                            value_type: C,
                            fields: vec![("tag__".into(), number(3)), ("m".into(), int(4))],
                        }),
                    ),
                    bind(
                        "pm",
                        ValueType::Pointer,
                        address("c", vec![Projection::Field("m".into())]),
                    ),
                    bind("pc", ValueType::Pointer, address("c", vec![])),
                    ret(add(
                        add(name("r"), call("peek", vec![name("pm")])),
                        call("use3", vec![name("pc")]),
                    )),
                ],
            ),
        ],
        declarations: vec![
            Declaration {
                name: "malloc".into(),
                parameters: vec![Parameter::new("size", U64, Span::EMPTY)],
                return_type: ValueType::Pointer,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            },
            Declaration {
                name: "free".into(),
                parameters: vec![pointer("p")],
                return_type: ValueType::Unit,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            },
        ],
        ..Program::default()
    };
    let claims = &mut program.claims;
    claims
        .roles
        .insert("malloc".into(), MemoryRole::Allocates { size: 0 });
    claims
        .roles
        .insert("free".into(), MemoryRole::Releases { pointer: 0 });
    claims
        .locals
        .entry("run".into())
        .or_default()
        .insert("o".into(), A);
    for (record, interface, tag) in [(1, 0, 1), (3, 2, 3)] {
        claims.tagged.insert(
            TypeId(record),
            Tagged {
                interface: TypeId(interface),
                field: "tag__".into(),
                tag,
            },
        );
    }
    for (dispatcher, interface) in [("f", 0), ("h", 2)] {
        claims.dispatchers.insert(
            dispatcher.into(),
            Dispatcher {
                of: TypeId(interface),
                method: dispatcher.into(),
            },
        );
    }
    for (function, target) in [
        ("f", ONE),
        ("a_f", A),
        ("use1", ONE),
        ("h", THREE),
        ("c_h", C),
        ("use3", THREE),
        ("peek", I32),
    ] {
        claims.targets.insert(function.into(), vec![Some(target)]);
    }
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 12);
    let before = Program::inferences();
    let fallbacks = program.infer_references();
    assert_eq!(Program::inferences() - before, 2, "{fallbacks:?}");
    let said: Vec<(&str, &str, FallbackReason)> = fallbacks
        .iter()
        .map(|f| (f.function.as_str(), f.name.as_str(), f.reason))
        .collect();
    assert_eq!(
        said,
        [
            ("a_f", "this", FallbackReason::CallerAddress),
            ("c_h", "this", FallbackReason::CallerAddress),
            ("f", "this", FallbackReason::OutsideTarget),
            ("h", "this", FallbackReason::OutsideTarget),
            ("use1", "s", FallbackReason::Escapes),
            ("use3", "s", FallbackReason::Escapes),
            ("peek", "q", FallbackReason::CallerAddress),
            ("run", "o", FallbackReason::Escapes),
            ("run", "o", FallbackReason::Unnumbered),
            ("", "three", FallbackReason::InterfaceReached),
        ]
    );
    program
        .check()
        .unwrap_or_else(|e| panic!("checks after: {e:?}"));
    assert_eq!(evaluated(&program), 12);
    let (status, main) = compiled(&program, "owner_lent");
    assert_eq!(status, 12, "{main}");
}

/// A method written out for one record, which the inference drops for
/// the function it calls, takes no address where its interface is not
/// made: the next inference, which no longer takes it for a method,
/// keeps it a function of a reference to its record, and so what it is
/// given, so the interface of another record held beside that one is
/// made. `square_virtual` is `area` written out for `square` alone
/// (number 1, `shape`), and `g` the method of `two` written out for
/// `b` (number 2); `run` writes a byte of its own `x` through an
/// address, so `shape` is not made, and gives `sq_area` the `square`
/// its `h` holds beside a `b`, and `use2` a `b` of its own, lent as
/// `two`, which is made. The program gives 10 before its references
/// are made, after, and as Rust.
#[test]
fn a_method_written_out_for_one_record_takes_no_address_where_its_interface_is_not_made() {
    const U64: ValueType = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    const SQUARE: ValueType = ValueType::Aggregate(TypeId(1));
    const TWO: ValueType = ValueType::Aggregate(TypeId(2));
    const B: ValueType = ValueType::Aggregate(TypeId(3));
    const HOLDER: ValueType = ValueType::Aggregate(TypeId(4));
    let pointer = |n: &str| Parameter::new(n, ValueType::Pointer, Span::EMPTY);
    let raw = |n: &str, parameters: Vec<Parameter>, returns, body| Function {
        name: n.into(),
        parameters,
        return_type: returns,
        body,
        span: Span::EMPTY,
    };
    let number = |n: i64| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: n.to_string(),
            bits: 64,
            signedness: Signedness::Unsigned,
        }))
    };
    let load = |ty: ValueType, address: Expression| {
        e(ExpressionKind::Load {
            value_type: ty,
            address: Box::new(address),
            order: Some(uast_core::ByteOrder::Little),
        })
    };
    let record = |n: &str, fields: &[(&str, ValueType)]| TypeDefinition::Record {
        name: n.into(),
        fields: fields
            .iter()
            .map(|(f, t)| Field {
                name: (*f).into(),
                value_type: *t,
            })
            .collect(),
        overlapping: false,
        span: Span::EMPTY,
    };
    let interface = |n: &str| TypeDefinition::Interface {
        name: n.into(),
        methods: vec![],
        span: Span::EMPTY,
    };
    let dispatch = |n: &str, tag: i64, function: &str| {
        raw(
            n,
            vec![pointer("this")],
            I32,
            vec![
                bind("t", U64, load(U64, name("this"))),
                Statement::If {
                    condition: binary(BinaryOp::Equal, name("t"), number(tag)),
                    then_body: vec![ret(call(function, vec![name("this")]))],
                    else_body: vec![],
                },
                ret(int(100)),
            ],
        )
    };
    let read_side = |n: &str| {
        raw(
            n,
            vec![pointer("this")],
            I32,
            vec![ret(load(I32, add(name("this"), number(8))))],
        )
    };
    let address = |root: &str, path: Vec<Projection>| {
        e(ExpressionKind::Address(Place {
            root: root.into(),
            path,
        }))
    };
    let made = |of: ValueType, tag: i64, value: i64| {
        let field = if of == SQUARE { "side" } else { "k" };
        e(ExpressionKind::Record {
            value_type: of,
            fields: vec![("tag__".into(), number(tag)), (field.into(), int(value))],
        })
    };
    let mut program = Program {
        types: vec![
            interface("shape"),
            record("square", &[("tag__", U64), ("side", I32)]),
            interface("two"),
            record("b", &[("tag__", U64), ("k", I32)]),
            record("holder", &[("sq", SQUARE), ("b", B)]),
        ],
        functions: vec![
            read_side("square_area"),
            dispatch("square_virtual", 1, "square_area"),
            raw(
                "sq_area",
                vec![pointer("s")],
                I32,
                vec![ret(call("square_virtual", vec![name("s")]))],
            ),
            read_side("b_g"),
            dispatch("g", 2, "b_g"),
            raw(
                "use2",
                vec![pointer("s")],
                I32,
                vec![ret(call("g", vec![name("s")]))],
            ),
            raw(
                "run",
                vec![],
                I32,
                vec![
                    bind("x", SQUARE, made(SQUARE, 1, 2)),
                    bind("px", ValueType::Pointer, address("x", vec![])),
                    Statement::Store {
                        address: add(name("px"), number(8)),
                        value: e(ExpressionKind::Literal(Literal::Fixed {
                            value: "5".into(),
                            bits: 8,
                            signedness: Signedness::Unsigned,
                        })),
                        order: None,
                    },
                    bind(
                        "h",
                        HOLDER,
                        e(ExpressionKind::Record {
                            value_type: HOLDER,
                            fields: vec![
                                ("sq".into(), made(SQUARE, 1, 3)),
                                ("b".into(), made(B, 2, 4)),
                            ],
                        }),
                    ),
                    bind("b2", B, made(B, 2, 7)),
                    bind(
                        "ps",
                        ValueType::Pointer,
                        address("h", vec![Projection::Field("sq".into())]),
                    ),
                    bind("pb", ValueType::Pointer, address("b2", vec![])),
                    ret(add(
                        call("sq_area", vec![name("ps")]),
                        call("use2", vec![name("pb")]),
                    )),
                ],
            ),
        ],
        ..Program::default()
    };
    let claims = &mut program.claims;
    for (record, interface, tag) in [(1, 0, 1), (3, 2, 2)] {
        claims.tagged.insert(
            TypeId(record),
            Tagged {
                interface: TypeId(interface),
                field: "tag__".into(),
                tag,
            },
        );
    }
    claims.dispatchers.insert(
        "square_virtual".into(),
        Dispatcher {
            of: TypeId(1),
            method: "area".into(),
        },
    );
    claims.dispatchers.insert(
        "g".into(),
        Dispatcher {
            of: TypeId(2),
            method: "g".into(),
        },
    );
    for (function, target) in [
        ("square_area", SQUARE),
        ("square_virtual", SQUARE),
        ("sq_area", SQUARE),
        ("b_g", B),
        ("g", TWO),
        ("use2", TWO),
    ] {
        claims.targets.insert(function.into(), vec![Some(target)]);
    }
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 10);
    let before = Program::inferences();
    let fallbacks = program.infer_references();
    assert_eq!(Program::inferences() - before, 2, "{fallbacks:?}");
    let said: Vec<(&str, &str, FallbackReason)> = fallbacks
        .iter()
        .map(|f| (f.function.as_str(), f.name.as_str(), f.reason))
        .collect();
    assert_eq!(
        said,
        [
            ("run", "x", FallbackReason::OutsideTarget),
            ("run", "x", FallbackReason::Exposed),
            ("run", "h", FallbackReason::Unnumbered),
        ]
    );
    program
        .check()
        .unwrap_or_else(|e| panic!("checks after: {e:?}"));
    assert_eq!(evaluated(&program), 10);
    let (status, main) = compiled(&program, "written_for_one");
    assert_eq!(status, 10, "{main}");
    for expected in [
        "fn sq_area ( mut s : & square ) -> i32 { return square_virtual ( s ) ; }",
        "impl two for b { fn g ( & self ) -> i32 { b_g ( self ) }",
        "fn use2 ( mut s : & dyn two ) -> i32 { return s . g ( ) ; }",
        "return sq_area ( & h . sq ) . wrapping_add ( use2 ( & b2 ) ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// An owner lent as an interface that is not made reaches the bytes it
/// owns, the records it holds there, and not the other values of its
/// type that a reference borrows elsewhere. `run` allocates an `a`
/// (number 1, `one`) and gives it to `use1`, which calls the method of
/// `one` written out, so `one` is not made; it then makes a `c` (number
/// 3, `three`) that holds an `a`, gives `peek_a` a reference to that
/// `a`, and lends the `c` to `use3` as `three`. What the allocation
/// gives cannot reach the `c`, so `three` is made, and its trait is in
/// the Rust. The program gives 10 before its references are made,
/// after, and as Rust.
#[test]
fn an_owner_lent_as_an_interface_not_made_reaches_no_record_a_borrow_of_its_type_is_in() {
    const U64: ValueType = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };
    const ONE: ValueType = ValueType::Aggregate(TypeId(0));
    const A: ValueType = ValueType::Aggregate(TypeId(1));
    const THREE: ValueType = ValueType::Aggregate(TypeId(2));
    const C: ValueType = ValueType::Aggregate(TypeId(3));
    let pointer = |n: &str| Parameter::new(n, ValueType::Pointer, Span::EMPTY);
    let raw = |n: &str, parameters: Vec<Parameter>, returns, body| Function {
        name: n.into(),
        parameters,
        return_type: returns,
        body,
        span: Span::EMPTY,
    };
    let number = |n: i64| {
        e(ExpressionKind::Literal(Literal::Fixed {
            value: n.to_string(),
            bits: 64,
            signedness: Signedness::Unsigned,
        }))
    };
    let at = |root: &str, offset: i64| add(name(root), number(offset));
    let load = |ty: ValueType, address: Expression| {
        e(ExpressionKind::Load {
            value_type: ty,
            address: Box::new(address),
            order: Some(uast_core::ByteOrder::Little),
        })
    };
    let store = |address: Expression, value: Expression| Statement::Store {
        address,
        value,
        order: Some(uast_core::ByteOrder::Little),
    };
    let record = |n: &str, field: &str, ty: ValueType| TypeDefinition::Record {
        name: n.into(),
        fields: vec![
            Field {
                name: "tag__".into(),
                value_type: U64,
            },
            Field {
                name: field.into(),
                value_type: ty,
            },
        ],
        overlapping: false,
        span: Span::EMPTY,
    };
    let interface = |n: &str| TypeDefinition::Interface {
        name: n.into(),
        methods: vec![],
        span: Span::EMPTY,
    };
    // The method written out: the function for the number the record
    // holds, or 100.
    let dispatch = |n: &str, tag: i64, function: &str| {
        raw(
            n,
            vec![pointer("this")],
            I32,
            vec![
                bind("t", U64, load(U64, name("this"))),
                Statement::If {
                    condition: binary(BinaryOp::Equal, name("t"), number(tag)),
                    then_body: vec![ret(call(function, vec![name("this")]))],
                    else_body: vec![],
                },
                ret(int(100)),
            ],
        )
    };
    let address = |root: &str, path: Vec<Projection>| {
        e(ExpressionKind::Address(Place {
            root: root.into(),
            path,
        }))
    };
    let made = |ty: ValueType, fields: Vec<(&str, Expression)>| {
        e(ExpressionKind::Record {
            value_type: ty,
            fields: fields.into_iter().map(|(n, v)| (n.into(), v)).collect(),
        })
    };
    let mut program = Program {
        types: vec![
            interface("one"),
            record("a", "n", I32),
            interface("three"),
            record("c", "a", A),
        ],
        functions: vec![
            raw(
                "a_f",
                vec![pointer("this")],
                I32,
                vec![ret(load(I32, at("this", 8)))],
            ),
            raw(
                "c_h",
                vec![pointer("this")],
                I32,
                vec![ret(load(I32, at("this", 16)))],
            ),
            dispatch("f", 1, "a_f"),
            dispatch("h", 3, "c_h"),
            raw(
                "use1",
                vec![pointer("s")],
                I32,
                vec![ret(call("f", vec![name("s")]))],
            ),
            raw(
                "use3",
                vec![pointer("s")],
                I32,
                vec![ret(call("h", vec![name("s")]))],
            ),
            raw(
                "peek_a",
                vec![pointer("q")],
                I32,
                vec![ret(load(I32, at("q", 8)))],
            ),
            raw(
                "run",
                vec![],
                I32,
                vec![
                    bind("o", ValueType::Pointer, call("malloc", vec![number(16)])),
                    store(name("o"), number(1)),
                    store(at("o", 8), int(2)),
                    bind("r", I32, call("use1", vec![name("o")])),
                    Statement::Evaluate {
                        value: call("free", vec![name("o")]),
                    },
                    bind(
                        "c",
                        C,
                        made(
                            C,
                            vec![
                                ("tag__", number(3)),
                                ("a", made(A, vec![("tag__", number(1)), ("n", int(4))])),
                            ],
                        ),
                    ),
                    bind(
                        "pa",
                        ValueType::Pointer,
                        address("c", vec![Projection::Field("a".into())]),
                    ),
                    bind("pc", ValueType::Pointer, address("c", vec![])),
                    ret(add(
                        add(name("r"), call("peek_a", vec![name("pa")])),
                        call("use3", vec![name("pc")]),
                    )),
                ],
            ),
        ],
        declarations: vec![
            Declaration {
                name: "malloc".into(),
                parameters: vec![Parameter::new("size", U64, Span::EMPTY)],
                return_type: ValueType::Pointer,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            },
            Declaration {
                name: "free".into(),
                parameters: vec![pointer("p")],
                return_type: ValueType::Unit,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            },
        ],
        ..Program::default()
    };
    let claims = &mut program.claims;
    claims
        .roles
        .insert("malloc".into(), MemoryRole::Allocates { size: 0 });
    claims
        .roles
        .insert("free".into(), MemoryRole::Releases { pointer: 0 });
    claims
        .locals
        .entry("run".into())
        .or_default()
        .insert("o".into(), A);
    for (record, interface, tag) in [(1, 0, 1), (3, 2, 3)] {
        claims.tagged.insert(
            TypeId(record),
            Tagged {
                interface: TypeId(interface),
                field: "tag__".into(),
                tag,
            },
        );
    }
    for (dispatcher, interface) in [("f", 0), ("h", 2)] {
        claims.dispatchers.insert(
            dispatcher.into(),
            Dispatcher {
                of: TypeId(interface),
                method: dispatcher.into(),
            },
        );
    }
    for (function, target) in [
        ("f", ONE),
        ("a_f", A),
        ("use1", ONE),
        ("h", THREE),
        ("c_h", C),
        ("use3", THREE),
        ("peek_a", A),
    ] {
        claims.targets.insert(function.into(), vec![Some(target)]);
    }
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 10);
    let before = Program::inferences();
    let fallbacks = program.infer_references();
    assert_eq!(Program::inferences() - before, 2, "{fallbacks:?}");
    let said: Vec<(&str, &str, FallbackReason)> = fallbacks
        .iter()
        .map(|f| (f.function.as_str(), f.name.as_str(), f.reason))
        .collect();
    assert_eq!(
        said,
        [
            ("a_f", "this", FallbackReason::CallerAddress),
            ("f", "this", FallbackReason::OutsideTarget),
            ("use1", "s", FallbackReason::Escapes),
            ("run", "o", FallbackReason::Escapes),
            ("run", "o", FallbackReason::Unnumbered),
        ]
    );
    program
        .check()
        .unwrap_or_else(|e| panic!("checks after: {e:?}"));
    assert_eq!(evaluated(&program), 10);
    let (status, main) = compiled(&program, "owner_apart");
    assert_eq!(status, 10, "{main}");
    for expected in [
        "pub trait three { fn h ( & self ) -> i32 ; }",
        "impl three for c { fn h ( & self ) -> i32 { c_h ( self ) } }",
        "fn use3 ( mut s : & dyn three ) -> i32 { return s . h ( ) ; }",
        "fn peek_a ( mut q : & a ) -> i32 { return q . n ; }",
        "return r . wrapping_add ( peek_a ( & c . a ) ) . wrapping_add ( use3 ( & c ) ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}
