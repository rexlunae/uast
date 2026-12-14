//! References to one value, in programs built in the semantic IR by hand:
//! as a frontend whose language has pointers (Pascal, Go, Zig, lifted
//! machine code) would build them, with addresses the semantic layer then
//! finds to be references; and as a frontend whose language has references
//! of its own (C# `ref`, Swift `inout`, Ada `in out`, Rust `&mut`) would,
//! with the references stated. Nothing here goes through C syntax. Each
//! program gives the same value in the evaluator and as compiled Rust.
use std::collections::HashSet;
use std::{fs, path::Path, process::Command};
use uast_core::{ByteOrder, Span};
use uast_semantic::*;

/// Makes the references of `program` that `claims` and its uses allow.
fn infer(program: &mut Program, claims: &Claims) -> Vec<Fallback> {
    program.claims = claims.clone();
    program.infer_references()
}

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}
fn int(value: i64, bits: u16) -> Expression {
    e(ExpressionKind::Literal(Literal::Fixed {
        value: value.to_string(),
        bits,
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
fn convert(to: ValueType, value: Expression) -> Expression {
    e(ExpressionKind::Convert {
        to,
        value: Box::new(value),
    })
}
fn null() -> Expression {
    convert(
        ValueType::Pointer,
        e(ExpressionKind::Literal(Literal::Fixed {
            value: "0".into(),
            bits: 64,
            signedness: Signedness::Unsigned,
        })),
    )
}
fn load(value_type: ValueType, address: Expression) -> Expression {
    e(ExpressionKind::Load {
        value_type,
        address: Box::new(address),
        order: Some(ByteOrder::Little),
    })
}
fn store(address: Expression, value: Expression) -> Statement {
    Statement::Store {
        address,
        value,
        order: Some(ByteOrder::Little),
    }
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
fn address(root: &str) -> Expression {
    e(ExpressionKind::Address(Place {
        root: root.into(),
        path: vec![],
    }))
}
fn ret(value: Expression) -> Statement {
    Statement::Return { value }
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
            .map(|(p, t)| Parameter::new(*p, *t, Span::EMPTY))
            .collect(),
        return_type: returns,
        body,
        span: Span::EMPTY,
    }
}

const I16: ValueType = ValueType::Fixed {
    bits: 16,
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
const PAIR: ValueType = ValueType::Aggregate(TypeId(0));
const POINTER: ValueType = ValueType::Pointer;

/// `record pair { a: i16; b: i64 }`.
fn pair() -> TypeDefinition {
    TypeDefinition::Record {
        name: "pair".into(),
        fields: vec![
            Field {
                name: "a".into(),
                value_type: I16,
            },
            Field {
                name: "b".into(),
                value_type: I64,
            },
        ],
        overlapping: false,
        span: Span::EMPTY,
    }
}

/// A program that passes the addresses of its variables to procedures that
/// read and write through them, as Pascal's `var` parameters or Go's
/// pointers to locals lower: `run` gives 27.
fn with_addresses() -> (Program, Claims) {
    let bump = function(
        "bump",
        &[("p", POINTER), ("k", I32)],
        ValueType::Unit,
        vec![store(
            add(name("p"), int(8, 64)),
            add(
                load(I64, add(name("p"), int(8, 64))),
                convert(I64, name("k")),
            ),
        )],
    );
    let swap = function(
        "swap",
        &[("a", POINTER), ("b", POINTER)],
        ValueType::Unit,
        vec![
            bind("t", I32, load(I32, name("a"))),
            store(name("a"), load(I32, name("b"))),
            store(name("b"), name("t")),
        ],
    );
    let peek = function(
        "peek",
        &[("p", POINTER)],
        I32,
        vec![
            Statement::If {
                condition: binary(BinaryOp::Equal, name("p"), null()),
                then_body: vec![ret(int(-1, 32))],
                else_body: vec![],
            },
            ret(load(I32, name("p"))),
        ],
    );
    let run = function(
        "run",
        &[],
        I32,
        vec![
            bind(
                "x",
                PAIR,
                e(ExpressionKind::Record {
                    value_type: PAIR,
                    fields: vec![("a".into(), int(1, 16)), ("b".into(), int(2, 64))],
                }),
            ),
            bind("px", POINTER, address("x")),
            Statement::Evaluate {
                value: call("bump", vec![name("px"), int(3, 32)]),
            },
            bind("u", I32, int(5, 32)),
            bind("pu", POINTER, address("u")),
            bind("v", I32, int(9, 32)),
            bind("pv", POINTER, address("v")),
            Statement::Evaluate {
                value: call("swap", vec![name("pu"), name("pv")]),
            },
            ret(add(
                add(
                    convert(I32, load(I64, add(name("px"), int(8, 64)))),
                    binary(BinaryOp::Multiply, load(I32, name("pu")), int(2, 32)),
                ),
                add(call("peek", vec![name("pv")]), call("peek", vec![null()])),
            )),
        ],
    );
    let program = Program {
        functions: vec![bump, swap, peek, run],
        types: vec![pair()],
        ..Program::default()
    };
    let mut claims = Claims::default();
    claims.targets.insert("bump".into(), vec![Some(PAIR), None]);
    claims
        .targets
        .insert("swap".into(), vec![Some(I32), Some(I32)]);
    claims.targets.insert("peek".into(), vec![Some(I32)]);
    (program, claims)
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
    let tree = uast_rustgen::compile_program(program, &HashSet::new(), Some("run"), package)
        .unwrap_or_else(|e| panic!("{e}"));
    let files = uast_rustgen::render_crate(&tree).unwrap_or_else(|e| panic!("{e}"));
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-rustgen-borrows")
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
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .unwrap();
    let status = output
        .status
        .code()
        .unwrap_or_else(|| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    (status, main)
}

/// The semantic layer finds the references in a program of addresses, with
/// no help from any one language's syntax: the program means the same
/// before and after, in the evaluator and as Rust, and the Rust takes
/// references.
#[test]
fn addresses_of_variables_become_references() {
    let (mut program, claims) = with_addresses();
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 27);

    let fallbacks = infer(&mut program, &claims);
    assert_eq!(fallbacks, vec![], "every pointer is a reference");
    program.check().expect("still checks");
    let access = |function: &str, index: usize| {
        let f = program
            .functions
            .iter()
            .find(|f| f.name == function)
            .unwrap();
        match f.parameters[index].value_type {
            ValueType::Reference(id) => program.definition(id).cloned(),
            other => panic!("{function}'s parameter {index} is a {other:?}"),
        }
    };
    assert_eq!(
        access("bump", 0),
        Some(TypeDefinition::Access {
            target: PAIR,
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        })
    );
    assert_eq!(
        access("peek", 0),
        Some(TypeDefinition::Access {
            target: I32,
            hold: Hold::Borrowed { mutable: false },
            nullable: true,
        })
    );
    assert_eq!(evaluated(&program), 27, "the references mean the same");

    let (status, main) = compiled(&program, "borrowed");
    assert_eq!(status, 27);
    for expected in [
        "fn bump ( mut p : & mut pair , mut k : i32 )",
        "fn swap ( mut a : & mut i32 , mut b : & mut i32 )",
        "fn peek ( mut p : Option < & i32 > ) -> i32",
        "fn run ( ) -> i32",
        "bump ( & mut x , 3i32 )",
        "swap ( & mut u , & mut v )",
        "peek ( Some ( & v ) )",
        "peek ( None )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("* mut u8"), "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
}

/// The rewrite reads the type of what a call gives as the scan read it,
/// from the program as it was: a function that stores through the
/// pointer it is given what a call of itself gives, which the rewrite
/// found no function of while it rewrote it, takes a reference that
/// writes, where the whole inference fell back since the program did
/// not check. `run` gives 19 before the inference and after, in the
/// evaluator and as Rust.
#[test]
fn a_function_that_stores_through_its_pointer_what_it_gives_itself_takes_a_reference() {
    let f = function(
        "f",
        &[("p", POINTER), ("n", I32)],
        I32,
        vec![
            Statement::If {
                condition: binary(BinaryOp::Equal, name("n"), int(0, 32)),
                then_body: vec![ret(int(7, 32))],
                else_body: vec![],
            },
            store(
                name("p"),
                call(
                    "f",
                    vec![name("p"), binary(BinaryOp::Subtract, name("n"), int(1, 32))],
                ),
            ),
            ret(add(load(I32, name("p")), int(1, 32))),
        ],
    );
    let run = function(
        "run",
        &[],
        I32,
        vec![
            bind("x", I32, int(0, 32)),
            bind("px", POINTER, address("x")),
            bind("r", I32, call("f", vec![name("px"), int(3, 32)])),
            ret(add(load(I32, name("px")), name("r"))),
        ],
    );
    let mut program = Program {
        functions: vec![f, run],
        ..Program::default()
    };
    let mut claims = Claims::default();
    claims.targets.insert("f".into(), vec![Some(I32), None]);
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 19);
    let fallbacks = infer(&mut program, &claims);
    assert_eq!(fallbacks, vec![]);
    program.check().expect("checks with references");
    let f = &program.functions[0];
    assert_eq!(
        match f.parameters[0].value_type {
            ValueType::Reference(id) => program.definition(id).cloned(),
            other => panic!("f takes a {other:?}"),
        },
        Some(TypeDefinition::Access {
            target: I32,
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        })
    );
    assert_eq!(evaluated(&program), 19, "the reference means the same");
    let (status, main) = compiled(&program, "stores_its_own");
    assert_eq!(status, 19, "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
}

/// Without the inference the same program compiles as it did before: raw
/// addresses, and the same value.
#[test]
fn a_program_of_addresses_still_compiles_as_addresses() {
    let (program, _) = with_addresses();
    let (status, main) = compiled(&program, "addressed");
    assert_eq!(status, 27);
    assert!(
        main.contains("unsafe fn bump ( mut p : * mut u8 , mut k : i32 )"),
        "{main}"
    );
}

/// A frontend whose language states its references builds them directly:
/// `procedure incr(var r: integer)`, `void Incr(ref int r)`,
/// `func incr(_ r: inout Int32)`.
#[test]
fn stated_references_compile_and_run() {
    let reference = ValueType::Reference(TypeId(0));
    let optional = ValueType::Reference(TypeId(1));
    let target = |root: &str| Place {
        root: root.into(),
        path: vec![Projection::Target],
    };
    let reached = |root: &str| {
        e(ExpressionKind::Target {
            reference: Box::new(name(root)),
        })
    };
    let incr = function(
        "incr",
        &[("r", reference)],
        ValueType::Unit,
        vec![Statement::Set {
            place: target("r"),
            value: add(reached("r"), int(1, 32)),
            span: Span::EMPTY,
        }],
    );
    // Adds one through a reference that may reach nothing, and says
    // whether it did.
    let incr_if = function(
        "incr_if",
        &[("r", optional)],
        I32,
        vec![
            Statement::If {
                condition: binary(
                    BinaryOp::Equal,
                    name("r"),
                    e(ExpressionKind::Zero(optional)),
                ),
                then_body: vec![ret(int(0, 32))],
                else_body: vec![],
            },
            Statement::Set {
                place: target("r"),
                value: add(reached("r"), int(1, 32)),
                span: Span::EMPTY,
            },
            ret(int(1, 32)),
        ],
    );
    let borrow = |root: &str, value_type| {
        e(ExpressionKind::Borrow {
            place: Place {
                root: root.into(),
                path: vec![],
            },
            value_type,
        })
    };
    let run = function(
        "run",
        &[],
        I32,
        vec![
            bind("n", I32, int(39, 32)),
            Statement::Evaluate {
                value: call("incr", vec![borrow("n", reference)]),
            },
            bind("done", I32, call("incr_if", vec![borrow("n", optional)])),
            bind(
                "skipped",
                I32,
                call("incr_if", vec![e(ExpressionKind::Zero(optional))]),
            ),
            ret(add(add(name("n"), name("done")), name("skipped"))),
        ],
    );
    let access = |nullable| TypeDefinition::Access {
        target: I32,
        hold: Hold::Borrowed { mutable: true },
        nullable,
    };
    let program = Program {
        functions: vec![incr, incr_if, run],
        types: vec![access(false), access(true)],
        ..Program::default()
    };
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 42);
    let (status, main) = compiled(&program, "stated");
    assert_eq!(status, 42);
    assert!(main.contains("fn incr ( mut r : & mut i32 )"), "{main}");
    assert!(
        main.contains("fn incr_if ( mut r : Option < & mut i32 > ) -> i32"),
        "{main}"
    );
    assert!(main.contains("incr ( & mut n )"), "{main}");
    assert!(main.contains("incr_if ( None )"), "{main}");
}

/// The checker holds a reference to what it says: nothing is written
/// through one that only reads, a place is borrowed as its own type, and a
/// reference is compared with nothing but the zero of its type.
#[test]
fn misused_references_are_refused() {
    let shared = ValueType::Reference(TypeId(0));
    let access = TypeDefinition::Access {
        target: I32,
        hold: Hold::Borrowed { mutable: false },
        nullable: true,
    };
    let check = |body: Vec<Statement>| {
        let program = Program {
            functions: vec![function(
                "f",
                &[("r", shared), ("s", shared)],
                ValueType::Unit,
                body,
            )],
            types: vec![access.clone()],
            ..Program::default()
        };
        let errors = program.check().expect_err("is refused");
        errors
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("; ")
    };
    let written = check(vec![Statement::Set {
        place: Place {
            root: "r".into(),
            path: vec![Projection::Target],
        },
        value: int(1, 32),
        span: Span::EMPTY,
    }]);
    assert!(written.contains("only reads"), "{written}");
    let mistyped = check(vec![
        bind("wide", I64, int(1, 64)),
        Statement::Evaluate {
            value: e(ExpressionKind::Borrow {
                place: Place {
                    root: "wide".into(),
                    path: vec![],
                },
                value_type: shared,
            }),
        },
    ]);
    assert!(mistyped.contains("borrows a"), "{mistyped}");
    let compared = check(vec![Statement::Assert {
        condition: binary(BinaryOp::Equal, name("r"), name("s")),
    }]);
    assert!(compared.contains("not defined"), "{compared}");
}

/// A load or store that states the order a variable does not hold its
/// bytes in reads or writes another value than the variable's, so the
/// pointer stays an address and the bytes are still swapped: `run` gives
/// the same before and after, in the evaluator and as Rust.
#[test]
fn bytes_in_another_order_stay_behind_an_address() {
    let big = |address| {
        e(ExpressionKind::Load {
            value_type: I32,
            address: Box::new(address),
            order: Some(ByteOrder::Big),
        })
    };
    let read = function("read", &[("p", POINTER)], I32, vec![ret(big(name("p")))]);
    let write = function(
        "write",
        &[("p", POINTER)],
        ValueType::Unit,
        vec![Statement::Store {
            address: name("p"),
            value: int(0x0000_0102, 32),
            order: Some(ByteOrder::Big),
        }],
    );
    // x = 0x01000000 reads as 1 with its bytes swapped; y, written as
    // 0x00000102 with its bytes swapped, holds 0x02010000.
    let run = function(
        "run",
        &[],
        I32,
        vec![
            bind("x", I32, int(0x0100_0000, 32)),
            bind("y", I32, int(0, 32)),
            bind("px", POINTER, address("x")),
            bind("py", POINTER, address("y")),
            Statement::Evaluate {
                value: call("write", vec![name("py")]),
            },
            ret(add(
                call("read", vec![name("px")]),
                binary(BinaryOp::ShiftRight, name("y"), int(24, 32)),
            )),
        ],
    );
    let mut program = Program {
        functions: vec![read, write, run],
        ..Program::default()
    };
    let mut claims = Claims::default();
    claims.targets.insert("read".into(), vec![Some(I32)]);
    claims.targets.insert("write".into(), vec![Some(I32)]);
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 3);

    let fallbacks = infer(&mut program, &claims);
    program.check().expect("still checks");
    for function in ["read", "write"] {
        assert!(
            fallbacks.iter().any(|f| f.function == function
                && f.name == "p"
                && f.reason == FallbackReason::ByteOrder),
            "{fallbacks:?}"
        );
    }
    assert_eq!(evaluated(&program), 3);
    let (status, main) = compiled(&program, "reordered");
    assert_eq!(status, 3);
    assert!(main.contains("fn read ( mut p : * mut u8 )"), "{main}");
    assert!(main.contains("from_be_bytes"), "{main}");
    assert!(main.contains("to_be_bytes"), "{main}");
}

/// The address of a field of a record whose fields overlap is not a
/// reference to one value: the record's other fields reach the same
/// bytes. It stays an address, and the program compiles as it did.
#[test]
fn a_part_of_overlapping_fields_stays_behind_an_address() {
    let both = TypeDefinition::Record {
        name: "both".into(),
        fields: vec![
            Field {
                name: "whole".into(),
                value_type: I32,
            },
            Field {
                name: "again".into(),
                value_type: I32,
            },
        ],
        overlapping: true,
        span: Span::EMPTY,
    };
    let bump = function(
        "bump",
        &[("p", POINTER)],
        ValueType::Unit,
        vec![store(name("p"), add(load(I32, name("p")), int(4, 32)))],
    );
    let run = function(
        "run",
        &[],
        I32,
        vec![
            bind("u", PAIR, e(ExpressionKind::Zero(PAIR))),
            bind(
                "p",
                POINTER,
                e(ExpressionKind::Address(Place {
                    root: "u".into(),
                    path: vec![Projection::Field("whole".into())],
                })),
            ),
            Statement::Evaluate {
                value: call("bump", vec![name("p")]),
            },
            Statement::Evaluate {
                value: call("bump", vec![name("p")]),
            },
            ret(add(
                load(I32, name("p")),
                e(ExpressionKind::Field {
                    value: Box::new(name("u")),
                    field: "again".into(),
                }),
            )),
        ],
    );
    // `both` takes the place of `pair` as type 0.
    let mut program = Program {
        functions: vec![bump, run],
        types: vec![both],
        ..Program::default()
    };
    let mut claims = Claims::default();
    claims.targets.insert("bump".into(), vec![Some(I32)]);
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 16);

    let fallbacks = infer(&mut program, &claims);
    program.check().expect("still checks");
    assert!(
        fallbacks
            .iter()
            .any(|f| f.function == "run" && f.reason == FallbackReason::Overlapping),
        "{fallbacks:?}"
    );
    assert_eq!(evaluated(&program), 16);
    let (status, main) = compiled(&program, "overlapping");
    assert_eq!(status, 16);
    assert!(main.contains("fn bump ( mut p : * mut u8 )"), "{main}");

    // A borrow of such a part, stated outright, is refused.
    let reference = ValueType::Reference(TypeId(1));
    let mut stated = program.clone();
    stated.types.push(TypeDefinition::Access {
        target: I32,
        hold: Hold::Borrowed { mutable: true },
        nullable: false,
    });
    stated.functions[1].body.insert(
        1,
        bind(
            "r",
            reference,
            e(ExpressionKind::Borrow {
                place: Place {
                    root: "u".into(),
                    path: vec![Projection::Field("whole".into())],
                },
                value_type: reference,
            }),
        ),
    );
    let errors = stated.check().expect_err("refused");
    assert!(
        errors.iter().any(|d| d.message.contains("fields overlap")),
        "{errors:?}"
    );
}

/// A program whose only use of memory is a reference to a Boolean runs in
/// the evaluator: `procedure set(var flag: boolean)`.
#[test]
fn a_lone_reference_to_a_boolean_evaluates() {
    let reference = ValueType::Reference(TypeId(0));
    let truth = |value| e(ExpressionKind::Literal(Literal::Boolean(value)));
    let set = function(
        "set",
        &[("flag", reference)],
        ValueType::Unit,
        vec![Statement::Set {
            place: Place {
                root: "flag".into(),
                path: vec![Projection::Target],
            },
            value: truth(true),
            span: Span::EMPTY,
        }],
    );
    let run = function(
        "run",
        &[],
        ValueType::Boolean,
        vec![
            bind("done", ValueType::Boolean, truth(false)),
            Statement::Evaluate {
                value: call(
                    "set",
                    vec![e(ExpressionKind::Borrow {
                        place: Place {
                            root: "done".into(),
                            path: vec![],
                        },
                        value_type: reference,
                    })],
                ),
            },
            ret(name("done")),
        ],
    );
    let mut program = Program {
        functions: vec![set, run],
        types: vec![TypeDefinition::Access {
            target: ValueType::Boolean,
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        }],
        ..Program::default()
    };
    program.check().expect("checks");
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
    assert!(
        matches!(result, Some(uast_eval::Value::Bool(true))),
        "{result:?}"
    );
}

/// A function the program calls and does not define.
fn declared(n: &str, parameters: &[(&str, ValueType)], returns: ValueType) -> Declaration {
    Declaration {
        name: n.into(),
        parameters: parameters
            .iter()
            .map(|(p, t)| Parameter::new(*p, *t, Span::EMPTY))
            .collect(),
        return_type: returns,
        span: Span::EMPTY,
        kind: DeclarationKind::Function,
    }
}

const U64: ValueType = ValueType::Fixed {
    bits: 64,
    signedness: Signedness::Unsigned,
};

/// A program that obtains memory for one `pair` from its language's
/// library, fills it in, lends it and gives it back, as Pascal's `New` and
/// `Dispose` or C's `malloc` and `free` lower. `obtain` and `dispose` are
/// whatever the frontend says they are; `run`, which obtains `bytes` bytes
/// and ends with `last`, gives 27.
fn with_an_allocation(bytes: i64, last: Statement) -> (Program, Claims) {
    let part = |offset| add(name("p"), int(offset, 64));
    let bump = function(
        "bump",
        &[("p", POINTER), ("k", I64)],
        ValueType::Unit,
        vec![store(part(8), add(load(I64, part(8)), name("k")))],
    );
    let run = function(
        "run",
        &[],
        I32,
        vec![
            bind(
                "p",
                POINTER,
                call(
                    "obtain",
                    vec![e(ExpressionKind::Literal(Literal::Fixed {
                        value: bytes.to_string(),
                        bits: 64,
                        signedness: Signedness::Unsigned,
                    }))],
                ),
            ),
            store(part(8), int(20, 64)),
            Statement::Evaluate {
                value: call("bump", vec![name("p"), int(7, 64)]),
            },
            bind("result", I32, convert(I32, load(I64, part(8)))),
            last,
        ],
    );
    let program = Program {
        functions: vec![bump, run],
        types: vec![pair()],
        declarations: vec![
            declared("obtain", &[("size", U64)], POINTER),
            declared("dispose", &[("p", POINTER)], ValueType::Unit),
        ],
        ..Program::default()
    };
    let mut claims = Claims::default();
    claims.targets.insert("bump".into(), vec![Some(PAIR), None]);
    claims
        .locals
        .entry("run".into())
        .or_default()
        .insert("p".into(), PAIR);
    claims
        .roles
        .insert("obtain".into(), MemoryRole::Allocates { size: 0 });
    claims
        .roles
        .insert("dispose".into(), MemoryRole::Releases { pointer: 0 });
    (program, claims)
}

/// An allocator called with an argument that does something is not an
/// owner: the rewrite replaces the call with a new value written field by
/// field, so that argument would never be evaluated and its effect would
/// be lost. The variable stays an address.
#[test]
fn an_allocation_with_a_side_effecting_argument_is_not_an_owner() {
    let (mut program, mut claims) = with_an_allocation(
        16,
        Statement::Evaluate {
            value: call("dispose", vec![name("p")]),
        },
    );
    // `obtain2` takes the size and a second allocation, whose evaluation
    // does something the rewrite cannot drop.
    program.declarations.push(declared(
        "obtain2",
        &[("size", U64), ("tail", POINTER)],
        POINTER,
    ));
    claims
        .roles
        .insert("obtain2".into(), MemoryRole::Allocates { size: 0 });
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .unwrap();
    let Statement::Let { value, .. } = &mut run.body[0] else {
        panic!("p is bound");
    };
    let ExpressionKind::Call {
        function,
        arguments,
    } = &mut value.kind
    else {
        panic!("p is obtained by a call");
    };
    *function = "obtain2".into();
    arguments.push(call(
        "obtain",
        vec![e(ExpressionKind::Literal(Literal::Fixed {
            value: "8".to_string(),
            bits: 64,
            signedness: Signedness::Unsigned,
        }))],
    ));
    run.body.push(ret(name("result")));
    program.check().expect("checks");
    infer(&mut program, &claims);
    assert!(
        matches!(bound_type(&program, "run", "p"), Some(ValueType::Pointer)),
        "p stays an address when its allocation has a side effect"
    );
}

/// A release function that takes the owner somewhere other than its first
/// argument still releases it: the role says which argument, and the rest
/// are not the owner.
#[test]
fn a_release_taking_the_owner_not_first_still_releases_it() {
    let (mut program, mut claims) = with_an_allocation(
        16,
        Statement::Evaluate {
            value: call("release", vec![int(1, 32), name("p")]),
        },
    );
    program.declarations.push(declared(
        "release",
        &[("why", I32), ("p", POINTER)],
        ValueType::Unit,
    ));
    // The owner is the second argument, as a `release(ctx, p)` is.
    claims
        .roles
        .insert("release".into(), MemoryRole::Releases { pointer: 1 });
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .unwrap();
    run.body.push(ret(name("result")));
    program.check().expect("checks");
    infer(&mut program, &claims);
    let ValueType::Reference(id) = bound_type(&program, "run", "p").expect("p") else {
        panic!("p is still an address: the release was not seen");
    };
    assert!(
        matches!(
            program.definition(id),
            Some(TypeDefinition::Access {
                hold: crate::Hold::Owned,
                ..
            })
        ),
        "the owner is found through the role's own argument index"
    );
}

/// The type of the variable `variable` that `function` binds.
fn bound_type(program: &Program, function: &str, variable: &str) -> Option<ValueType> {
    let f = program.functions.iter().find(|f| f.name == function)?;
    f.body.iter().find_map(|s| match s {
        Statement::Let {
            name, value_type, ..
        } if name == variable => *value_type,
        _ => None,
    })
}

/// The semantic layer finds the owner in a program of addresses, whatever
/// the language's library calls its allocator: the variable owns a new
/// value, lends it, and the value ends with the variable. It runs in the
/// evaluator and as Rust, where it is a `Box`.
#[test]
fn what_one_allocation_returned_is_owned() {
    let release = Statement::Evaluate {
        value: call("dispose", vec![name("p")]),
    };
    let (mut program, claims) = with_an_allocation(16, release);
    program.functions[1].body.push(ret(name("result")));
    program.check().expect("checks");

    let fallbacks = infer(&mut program, &claims);
    assert_eq!(fallbacks, vec![]);
    program.check().expect("still checks");
    let ValueType::Reference(id) = bound_type(&program, "run", "p").expect("p") else {
        panic!("p is still an address");
    };
    assert_eq!(
        program.definition(id),
        Some(&TypeDefinition::Access {
            target: PAIR,
            hold: Hold::Owned,
            nullable: false,
        })
    );
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "owned");
    assert_eq!(status, 27);
    for expected in [
        "let mut p : Box < pair > = Box :: new (",
        "p . b = 20i64 ;",
        "bump ( & mut * p , 7i64 )",
        "core :: mem :: drop ( p ) ;",
        "fn bump ( mut p : & mut pair , mut k : i64 )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("sys :: obtain"), "{main}");
    assert!(!main.contains("sys :: dispose"), "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
}

/// Without the evidence the pointer stays an address: memory that is not
/// exactly one value, an address handed to the caller, a library whose
/// functions nothing is said of.
#[test]
fn an_allocation_without_the_evidence_stays_an_address() {
    let release = || Statement::Evaluate {
        value: call("dispose", vec![name("p")]),
    };
    let inferred = |mut program: Program, claims: &Claims| {
        let claims = claims.clone();
        program.check().expect("checks");
        let fallbacks = infer(&mut program, &claims);
        program.check().expect("still checks");
        (program, fallbacks)
    };

    // Room for two.
    let (mut program, claims) = with_an_allocation(32, release());
    program.functions[1].body.push(ret(name("result")));
    let (program, _) = inferred(program, &claims);
    assert_eq!(bound_type(&program, "run", "p"), Some(POINTER));

    // Returned to a caller that holds it as an address.
    let (mut program, claims) = with_an_allocation(16, ret(name("p")));
    program.functions[1].return_type = POINTER;
    program.functions.push(function(
        "keeper",
        &[],
        POINTER,
        vec![bind("q", POINTER, call("run", vec![])), ret(name("q"))],
    ));
    let (program, fallbacks) = inferred(program, &claims);
    assert_eq!(bound_type(&program, "run", "p"), Some(POINTER));
    assert!(
        fallbacks
            .iter()
            .any(|f| f.function == "run" && f.name == "p" && f.reason == FallbackReason::Escapes),
        "{fallbacks:?}"
    );

    // Used after its release: the source's fault, and still not Rust
    // that moves a value and then reaches it.
    let (mut program, claims) = with_an_allocation(16, release());
    program.functions[1]
        .body
        .push(ret(convert(I32, load(I64, add(name("p"), int(8, 64))))));
    let (program, fallbacks) = inferred(program, &claims);
    assert_eq!(bound_type(&program, "run", "p"), Some(POINTER));
    assert!(
        fallbacks
            .iter()
            .any(|f| f.function == "run" && f.name == "p" && f.reason == FallbackReason::Released),
        "{fallbacks:?}"
    );

    // Released inside a loop the owner was bound outside of.
    let truth = e(ExpressionKind::Literal(Literal::Boolean(false)));
    let (mut program, claims) = with_an_allocation(
        16,
        Statement::While {
            condition: truth,
            body: vec![release()],
            label: None,
        },
    );
    program.functions[1].body.push(ret(name("result")));
    let (program, fallbacks) = inferred(program, &claims);
    assert_eq!(bound_type(&program, "run", "p"), Some(POINTER));
    assert!(
        fallbacks
            .iter()
            .any(|f| f.function == "run" && f.reason == FallbackReason::Released),
        "{fallbacks:?}"
    );

    // Nothing says what `obtain` does.
    let (mut program, mut claims) = with_an_allocation(16, release());
    program.functions[1].body.push(ret(name("result")));
    claims.roles.clear();
    let (program, _) = inferred(program, &claims);
    assert_eq!(bound_type(&program, "run", "p"), Some(POINTER));
}

/// The program's own names of the values Rust's prelude gives, a
/// function `drop` or `Some` and a variable `None`, are not those the
/// Rust written out means: an owner that ends is ended by the prelude's
/// `drop`, named by its path, and a value of an `Option` is the
/// prelude's `Some`, which no function or variable of the program is
/// then called.
#[test]
fn a_function_or_variable_named_as_a_prelude_value_hides_none_of_it() {
    const OWN: ValueType = ValueType::Reference(TypeId(1));
    const MAYBE: ValueType = ValueType::Reference(TypeId(2));
    let own = |value_type, a: i64| {
        e(ExpressionKind::Own {
            value: Box::new(e(ExpressionKind::Record {
                value_type: PAIR,
                fields: vec![("a".into(), int(a, 16)), ("b".into(), int(0, 64))],
            })),
            value_type,
        })
    };
    let moved = |root: &str| {
        e(ExpressionKind::Move {
            place: Place {
                root: root.into(),
                path: vec![],
            },
        })
    };
    let program = Program {
        types: vec![
            pair(),
            TypeDefinition::Access {
                target: PAIR,
                hold: Hold::Owned,
                nullable: false,
            },
            TypeDefinition::Access {
                target: PAIR,
                hold: Hold::Owned,
                nullable: true,
            },
        ],
        globals: vec![Global {
            name: "dropped".into(),
            value_type: I32,
            value: int(0, 32),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![
            function(
                "drop",
                &[("q", OWN)],
                ValueType::Unit,
                vec![Statement::Assign {
                    name: "dropped".into(),
                    value: add(name("dropped"), int(1, 32)),
                    span: Span::EMPTY,
                }],
            ),
            function(
                "Some",
                &[("v", I32)],
                I32,
                vec![ret(add(name("v"), int(1, 32)))],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("p", OWN, own(OWN, 1)),
                    bind("r", OWN, own(OWN, 2)),
                    Statement::Evaluate {
                        value: call("drop", vec![moved("r")]),
                    },
                    Statement::Evaluate { value: moved("p") },
                    bind("None", I32, call("Some", vec![name("dropped")])),
                    bind("maybe", MAYBE, own(MAYBE, 3)),
                    Statement::If {
                        condition: binary(
                            BinaryOp::NotEqual,
                            name("maybe"),
                            e(ExpressionKind::Zero(MAYBE)),
                        ),
                        then_body: vec![Statement::Assign {
                            name: "None".into(),
                            value: add(name("None"), int(10, 32)),
                            span: Span::EMPTY,
                        }],
                        else_body: vec![],
                    },
                    ret(name("None")),
                ],
            ),
        ],
        ..Program::default()
    };
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 12);
    let (status, main) = compiled(&program, "prelude_values");
    assert_eq!(status, 12, "{main}");
    for expected in [
        "fn drop ( mut q : Box < pair > )",
        "drop ( r ) ;",
        "core :: mem :: drop ( p ) ;",
        "fn Some_ ( mut v : i32 ) -> i32",
        "let mut None_ : i32 = Some_ ( unsafe { dropped } ) ;",
        "Some ( Box :: new (",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// An owner is the one holder of its value: it is not copied, and a new
/// value is not made for a borrow.
#[test]
fn misused_owners_are_refused() {
    let owner = ValueType::Reference(TypeId(0));
    let borrow = ValueType::Reference(TypeId(1));
    let own = |value_type| {
        e(ExpressionKind::Own {
            value: Box::new(int(1, 32)),
            value_type,
        })
    };
    let check = |body: Vec<Statement>| {
        let program = Program {
            functions: vec![function("f", &[], ValueType::Unit, body)],
            types: vec![
                TypeDefinition::Access {
                    target: I32,
                    hold: Hold::Owned,
                    nullable: false,
                },
                TypeDefinition::Access {
                    target: I32,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: false,
                },
            ],
            ..Program::default()
        };
        match program.check() {
            Ok(_) => String::new(),
            Err(errors) => errors
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
                .join("; "),
        }
    };
    assert_eq!(check(vec![bind("p", owner, own(owner))]), "");
    let copied = check(vec![
        bind("p", owner, own(owner)),
        bind("q", owner, name("p")),
    ]);
    assert!(copied.contains("an owner is not copied"), "{copied}");
    let borrowed = check(vec![bind("r", borrow, own(borrow))]);
    assert!(borrowed.contains("held by an owner"), "{borrowed}");
    // Moved out once, and not reached after.
    let moved = || Statement::Evaluate {
        value: e(ExpressionKind::Move {
            place: Place {
                root: "p".into(),
                path: vec![],
            },
        }),
    };
    assert_eq!(check(vec![bind("p", owner, own(owner)), moved()]), "");
    let twice = check(vec![bind("p", owner, own(owner)), moved(), moved()]);
    assert!(twice.contains("moved once at most"), "{twice}");
    let after = check(vec![
        bind("p", owner, own(owner)),
        moved(),
        bind(
            "v",
            I32,
            e(ExpressionKind::Target {
                reference: Box::new(name("p")),
            }),
        ),
    ]);
    assert!(after.contains("not used after"), "{after}");
}

/// A function that returns the owner it made gives it to its caller, which
/// holds it as an owner in turn: a constructor, in any language that has
/// one. `run` gives 27.
#[test]
fn a_function_that_returns_its_owner_gives_it() {
    let (mut program, mut claims) = with_an_allocation(16, ret(name("p")));
    // `run` becomes `make`, which returns what it allocated and filled in.
    program.functions[1].name = "make".into();
    program.functions[1].return_type = POINTER;
    claims.locals.clear();
    for (function, local) in [("make", "p"), ("run", "q")] {
        claims
            .locals
            .entry(function.into())
            .or_default()
            .insert(local.into(), PAIR);
    }
    program.functions.push(function(
        "run",
        &[],
        I32,
        vec![
            bind("q", POINTER, call("make", vec![])),
            bind(
                "result",
                I32,
                convert(I32, load(I64, add(name("q"), int(8, 64)))),
            ),
            Statement::Evaluate {
                value: call("dispose", vec![name("q")]),
            },
            ret(name("result")),
        ],
    ));
    program.check().expect("checks");
    let fallbacks = infer(&mut program, &claims);
    assert_eq!(fallbacks, vec![]);
    program.check().expect("still checks");
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "given");
    assert_eq!(status, 27);
    for expected in [
        "fn make ( ) -> Box < pair >",
        "return p ;",
        "let mut q : Box < pair > = make ( ) ;",
        "core :: mem :: drop ( q ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("unsafe fn"), "{main}");

    // A second caller that keeps the address as an address: `make` no
    // longer gives an owner to every caller, so nothing here is one.
    let (mut program, mut claims) = with_an_allocation(16, ret(name("p")));
    program.functions[1].name = "make".into();
    program.functions[1].return_type = POINTER;
    claims.locals.clear();
    claims
        .locals
        .entry("make".into())
        .or_default()
        .insert("p".into(), PAIR);
    program.functions.push(function(
        "run",
        &[],
        POINTER,
        vec![bind("q", POINTER, call("make", vec![])), ret(name("q"))],
    ));
    program.check().expect("checks");
    let fallbacks = infer(&mut program, &claims);
    program.check().expect("still checks");
    assert_eq!(bound_type(&program, "make", "p"), Some(POINTER));
    assert!(
        fallbacks
            .iter()
            .any(|f| f.function == "make" && f.name == "p" && f.reason == FallbackReason::Escapes),
        "{fallbacks:?}"
    );
}

/// A function that ends the life of what it is passed, on every path,
/// takes the owner: a destructor, or any procedure that consumes its
/// argument. The call moves the owner in. `run` gives 27.
#[test]
fn a_function_that_releases_what_it_is_passed_takes_it() {
    let finish = |body: Vec<Statement>| function("finish", &[("f", POINTER)], I32, body);
    let read = || convert(I32, load(I64, add(name("f"), int(8, 64))));
    let dispose = || Statement::Evaluate {
        value: call("dispose", vec![name("f")]),
    };
    let build = |finish: Function| {
        let (mut program, mut claims) =
            with_an_allocation(16, ret(call("finish", vec![name("p")])));
        program.functions.push(finish);
        claims.targets.insert("finish".into(), vec![Some(PAIR)]);
        (program, claims)
    };

    let (mut program, claims) = build(finish(vec![
        bind("r", I32, read()),
        dispose(),
        ret(name("r")),
    ]));
    program.check().expect("checks");
    let fallbacks = infer(&mut program, &claims);
    assert_eq!(fallbacks, vec![]);
    program.check().expect("still checks");
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "taken");
    assert_eq!(status, 27);
    for expected in [
        "fn finish ( mut f : Box < pair > ) -> i32",
        "core :: mem :: drop ( f ) ;",
        "return finish ( p ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("unsafe fn"), "{main}");

    // Released on one path only: the caller may still hold it, so it is
    // an address on both sides.
    let (mut program, claims) = build(finish(vec![
        Statement::If {
            condition: binary(BinaryOp::Equal, read(), int(0, 32)),
            then_body: vec![dispose(), ret(int(0, 32))],
            else_body: vec![],
        },
        ret(read()),
    ]));
    program.check().expect("checks");
    let fallbacks = infer(&mut program, &claims);
    program.check().expect("still checks");
    assert_eq!(bound_type(&program, "run", "p"), Some(POINTER));
    assert!(
        fallbacks.iter().any(|f| f.function == "finish"
            && f.name == "f"
            && f.reason == FallbackReason::Released),
        "{fallbacks:?}"
    );
}

/// A function that returns null where it made nothing gives an owner or
/// none, and one that ends what it is passed when something is there
/// takes one: a constructor that may fail and a destructor that allows
/// for it, in any language. `run` gives 27.
#[test]
fn an_owner_that_may_hold_nothing_is_given_and_taken() {
    let obtain = || {
        call(
            "obtain",
            vec![e(ExpressionKind::Literal(Literal::Fixed {
                value: "16".into(),
                bits: 64,
                signedness: Signedness::Unsigned,
            }))],
        )
    };
    let make = function(
        "make",
        &[("k", I64)],
        POINTER,
        vec![
            Statement::If {
                condition: binary(BinaryOp::Less, name("k"), int(0, 64)),
                then_body: vec![ret(null())],
                else_body: vec![],
            },
            bind("m", POINTER, obtain()),
            store(add(name("m"), int(8, 64)), name("k")),
            ret(name("m")),
        ],
    );
    let finish = function(
        "finish",
        &[("f", POINTER)],
        I32,
        vec![
            Statement::If {
                condition: binary(BinaryOp::Equal, name("f"), null()),
                then_body: vec![ret(int(5, 32))],
                else_body: vec![],
            },
            bind(
                "r",
                I32,
                convert(I32, load(I64, add(name("f"), int(8, 64)))),
            ),
            Statement::Evaluate {
                value: call("dispose", vec![name("f")]),
            },
            ret(name("r")),
        ],
    );
    let run = function(
        "run",
        &[],
        I32,
        vec![
            bind("p", POINTER, call("make", vec![int(22, 64)])),
            bind("q", POINTER, call("make", vec![int(-1, 64)])),
            bind("first", I32, call("finish", vec![name("p")])),
            ret(add(name("first"), call("finish", vec![name("q")]))),
        ],
    );
    let mut program = Program {
        functions: vec![make, finish, run],
        types: vec![pair()],
        declarations: vec![
            declared("obtain", &[("size", U64)], POINTER),
            declared("dispose", &[("p", POINTER)], ValueType::Unit),
        ],
        ..Program::default()
    };
    let mut claims = Claims::default();
    claims.targets.insert("finish".into(), vec![Some(PAIR)]);
    for (function, variable) in [("make", "m"), ("run", "p"), ("run", "q")] {
        claims
            .locals
            .entry(function.into())
            .or_default()
            .insert(variable.into(), PAIR);
    }
    claims
        .roles
        .insert("obtain".into(), MemoryRole::Allocates { size: 0 });
    claims
        .roles
        .insert("dispose".into(), MemoryRole::Releases { pointer: 0 });

    program.check().expect("checks");
    let fallbacks = infer(&mut program, &claims);
    assert_eq!(fallbacks, vec![]);
    program.check().expect("still checks");
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "perhaps");
    assert_eq!(status, 27);
    for expected in [
        "fn make ( mut k : i64 ) -> Option < Box < pair > > { if k < 0i64 { return None ; }",
        "let mut m : Box < pair > = Box :: new ( pair { a : 0i16 , b : 0i64 } ) ;",
        "return Some ( m ) ;",
        "fn finish ( mut f : Option < Box < pair > > ) -> i32 { if f . is_none ( ) { return 5i32 ; }",
        "core :: mem :: drop ( f ) ;",
        "let mut q : Option < Box < pair > > = make ( - 1i64 ) ;",
        "finish ( q )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("unsafe fn"), "{main}");
}

/// A role names the arguments it speaks of by where they are: the size
/// need not come first, nor the count before the size.
#[test]
fn a_role_names_its_arguments_by_index() {
    let owned = |arguments: [i64; 2], role: MemoryRole| {
        let (mut program, mut claims) = with_an_allocation(
            16,
            Statement::Evaluate {
                value: call("dispose", vec![name("p")]),
            },
        );
        program.functions[1].body.push(ret(name("result")));
        program.declarations[0] = declared("obtain", &[("a", U64), ("b", U64)], POINTER);
        let Statement::Let { value, .. } = &mut program.functions[1].body[0] else {
            panic!("`run` binds `p` first");
        };
        *value = call(
            "obtain",
            arguments
                .iter()
                .map(|n| {
                    e(ExpressionKind::Literal(Literal::Fixed {
                        value: n.to_string(),
                        bits: 64,
                        signedness: Signedness::Unsigned,
                    }))
                })
                .collect(),
        );
        claims.roles.insert("obtain".into(), role);
        program.check().expect("checks");
        infer(&mut program, &claims);
        program.check().expect("still checks");
        bound_type(&program, "run", "p") != Some(POINTER)
    };
    assert!(owned([0, 16], MemoryRole::Allocates { size: 1 }));
    assert!(!owned([16, 0], MemoryRole::Allocates { size: 1 }));
    assert!(owned(
        [16, 1],
        MemoryRole::AllocatesZeroed { count: 1, size: 0 }
    ));
    assert!(owned(
        [2, 8],
        MemoryRole::AllocatesZeroed { count: 0, size: 1 }
    ));
    assert!(!owned(
        [2, 16],
        MemoryRole::AllocatesZeroed { count: 0, size: 1 }
    ));
    // An index the call has no argument at says nothing.
    assert!(!owned([16, 1], MemoryRole::Allocates { size: 2 }));
}

/// An array of owners that may hold nothing is made holding nothing,
/// each element made anew: `core::array::from_fn(|_| None)`, whose
/// closure takes the element's index as the pattern `_`.
#[test]
fn an_array_of_owners_is_made_holding_nothing() {
    let owner = ValueType::Reference(TypeId(0));
    let pair = ValueType::Aggregate(TypeId(1));
    let mut program = Program {
        types: vec![
            TypeDefinition::Access {
                target: I32,
                hold: Hold::Owned,
                nullable: true,
            },
            TypeDefinition::Array {
                element: owner,
                length: 2,
            },
        ],
        ..Program::default()
    };
    program.functions.push(function(
        "run",
        &[],
        I32,
        vec![
            bind("p", pair, e(ExpressionKind::Zero(pair))),
            Statement::If {
                condition: binary(
                    BinaryOp::Equal,
                    e(ExpressionKind::Index {
                        value: Box::new(name("p")),
                        index: Box::new(int(1, 32)),
                    }),
                    e(ExpressionKind::Zero(owner)),
                ),
                then_body: vec![ret(int(7, 32))],
                else_body: vec![],
            },
            ret(int(0, 32)),
        ],
    ));
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    assert_eq!(evaluated(&program), 7);
    let (status, main) = compiled(&program, "owners_array");
    assert_eq!(status, 7, "{main}");
    assert!(
        main.contains("core :: array :: from_fn ( | _ | None )"),
        "{main}"
    );
}

/// A record whose field owns a value, as a frontend whose language states
/// ownership builds it (a Rust `Option<Box<T>>` field, a C++
/// `std::unique_ptr` member, a Swift optional of a class with one
/// holder): the field is given a new value, reached, tested and emptied
/// through a reference to the record, which is moved and never copied.
/// `run` gives 27.
#[test]
fn a_record_holds_an_owner_that_may_hold_nothing() {
    let owner = ValueType::Reference(TypeId(1));
    let holder = ValueType::Aggregate(TypeId(2));
    let lent = ValueType::Reference(TypeId(3));
    let inner = || Place {
        root: "h".into(),
        path: vec![Projection::Target, Projection::Field("inner".into())],
    };
    let held = || {
        e(ExpressionKind::Field {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(name("h")),
            })),
            field: "inner".into(),
        })
    };
    let fill = function(
        "fill",
        &[("h", lent), ("k", I64)],
        ValueType::Unit,
        vec![Statement::Set {
            place: inner(),
            value: e(ExpressionKind::Own {
                value: Box::new(e(ExpressionKind::Record {
                    value_type: PAIR,
                    fields: vec![("a".into(), int(0, 16)), ("b".into(), name("k"))],
                })),
                value_type: owner,
            }),
            span: Span::EMPTY,
        }],
    );
    let total = function(
        "total",
        &[("h", lent)],
        I32,
        vec![
            Statement::If {
                condition: binary(BinaryOp::Equal, held(), e(ExpressionKind::Zero(owner))),
                then_body: vec![ret(int(5, 32))],
                else_body: vec![],
            },
            ret(convert(
                I32,
                e(ExpressionKind::Field {
                    value: Box::new(e(ExpressionKind::Target {
                        reference: Box::new(held()),
                    })),
                    field: "b".into(),
                }),
            )),
        ],
    );
    let empty = function(
        "empty",
        &[("h", lent)],
        ValueType::Unit,
        vec![Statement::Evaluate {
            value: e(ExpressionKind::Move { place: inner() }),
        }],
    );
    let lend = || {
        e(ExpressionKind::Borrow {
            place: Place {
                root: "h".into(),
                path: vec![],
            },
            value_type: lent,
        })
    };
    let run = |last: Statement| {
        function(
            "run",
            &[],
            I32,
            vec![
                bind("h", holder, e(ExpressionKind::Zero(holder))),
                bind("first", I32, call("total", vec![lend()])),
                Statement::Evaluate {
                    value: call("fill", vec![lend(), int(22, 64)]),
                },
                bind("second", I32, call("total", vec![lend()])),
                Statement::Evaluate {
                    value: call("empty", vec![lend()]),
                },
                bind("third", I32, call("total", vec![lend()])),
                last,
            ],
        )
    };
    let sum = || {
        binary(
            BinaryOp::Subtract,
            add(add(name("first"), name("second")), name("third")),
            int(5, 32),
        )
    };
    let program = |last: Statement| Program {
        functions: vec![fill.clone(), total.clone(), empty.clone(), run(last)],
        types: vec![
            pair(),
            TypeDefinition::Access {
                target: PAIR,
                hold: Hold::Owned,
                nullable: true,
            },
            TypeDefinition::Record {
                name: "holder".into(),
                fields: vec![
                    Field {
                        name: "inner".into(),
                        value_type: owner,
                    },
                    Field {
                        name: "tag".into(),
                        value_type: I32,
                    },
                ],
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: holder,
                hold: Hold::Borrowed { mutable: true },
                nullable: false,
            },
        ],
        ..Program::default()
    };
    let built = program(ret(sum()));
    built.check().expect("checks");
    assert_eq!(evaluated(&built), 27);
    let (status, main) = compiled(&built, "held");
    assert_eq!(status, 27);
    for expected in [
        "# [ repr ( C ) ] pub struct holder { pub inner : Option < Box < pair > > , pub tag : i32 }",
        "h . inner = Some ( Box :: new ( pair { a : 0i16 , b : k } ) ) ;",
        "if h . inner . is_none ( ) { return 5i32 ; }",
        "core :: mem :: drop ( h . inner . take ( ) ) ;",
        "let mut h : holder = holder { inner : None , tag : 0i32 } ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("unsafe fn"), "{main}");
    assert!(!main.contains("zeroed"), "{main}");

    // The record is not copied whole, nor is what its field holds.
    for copied in [name("h"), held_in("h")] {
        let errors = program(Statement::If {
            condition: e(ExpressionKind::Literal(Literal::Boolean(true))),
            then_body: vec![
                Statement::Let {
                    name: "copy".into(),
                    value_type: None,
                    value: copied,
                    span: Span::EMPTY,
                },
                ret(sum()),
            ],
            else_body: vec![ret(sum())],
        })
        .check()
        .expect_err("a copy of an owner");
        assert!(
            errors.iter().any(|d| d.message.contains("not copied")),
            "{errors:?}"
        );
    }
}

/// The field `inner` of the record variable `root`, read whole.
fn held_in(root: &str) -> Expression {
    e(ExpressionKind::Field {
        value: Box::new(name(root)),
        field: "inner".into(),
    })
}

/// A program whose records hold owners, for
/// [`what_a_record_owns_lives_and_ends_with_it`]: each function of
/// [`HELD_CASES`] gives an `i32`.
fn with_held_owners() -> Program {
    let owner = ValueType::Reference(TypeId(1));
    let holder = ValueType::Aggregate(TypeId(2));
    let lent = ValueType::Reference(TypeId(3));
    let own = |b: Expression| {
        e(ExpressionKind::Own {
            value: Box::new(e(ExpressionKind::Record {
                value_type: PAIR,
                fields: vec![("a".into(), int(0, 16)), ("b".into(), b)],
            })),
            value_type: owner,
        })
    };
    let inner = |root: &str, through: bool| Place {
        root: root.into(),
        path: through
            .then_some(Projection::Target)
            .into_iter()
            .chain([Projection::Field("inner".into())])
            .collect(),
    };
    let set = |place: Place, value: Expression| Statement::Set {
        place,
        value,
        span: Span::EMPTY,
    };
    // The `b` of what `reference` reaches.
    let b_of = |reference: Expression| {
        e(ExpressionKind::Field {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(reference),
            })),
            field: "b".into(),
        })
    };
    let b_in = |root: &str, through: bool| {
        let mut place = inner(root, through);
        place
            .path
            .extend([Projection::Target, Projection::Field("b".into())]);
        place
    };
    let lend = |root: &str| {
        e(ExpressionKind::Borrow {
            place: Place {
                root: root.into(),
                path: vec![],
            },
            value_type: lent,
        })
    };
    let make = function(
        "make",
        &[("k", I64)],
        holder,
        vec![ret(e(ExpressionKind::Record {
            value_type: holder,
            fields: vec![("inner".into(), own(name("k"))), ("tag".into(), int(1, 32))],
        }))],
    );
    // Gives the field a new value, over whatever it held.
    let refill = function(
        "refill",
        &[("h", lent), ("k", I64)],
        ValueType::Unit,
        vec![set(inner("h", true), own(name("k")))],
    );
    // Writes through the field's owner, reached through a reference.
    let poke = function(
        "poke",
        &[("h", lent), ("k", I64)],
        ValueType::Unit,
        vec![set(
            b_in("h", true),
            add(
                b_of(e(ExpressionKind::Field {
                    value: Box::new(e(ExpressionKind::Target {
                        reference: Box::new(name("h")),
                    })),
                    field: "inner".into(),
                })),
                name("k"),
            ),
        )],
    );
    let scoped = function(
        "scoped",
        &[],
        I32,
        vec![
            bind("h", holder, e(ExpressionKind::Zero(holder))),
            set(inner("h", false), own(int(7, 64))),
            ret(convert(I32, b_of(held_in("h")))),
        ],
    );
    let overwritten = function(
        "overwritten",
        &[],
        I32,
        vec![
            bind("h", holder, e(ExpressionKind::Zero(holder))),
            Statement::Evaluate {
                value: call("refill", vec![lend("h"), int(2, 64)]),
            },
            Statement::Evaluate {
                value: call("refill", vec![lend("h"), int(3, 64)]),
            },
            ret(convert(I32, b_of(held_in("h")))),
        ],
    );
    let returned = function(
        "returned",
        &[],
        I32,
        vec![
            bind("h", holder, call("make", vec![int(9, 64)])),
            ret(add(
                convert(I32, b_of(held_in("h"))),
                e(ExpressionKind::Field {
                    value: Box::new(name("h")),
                    field: "tag".into(),
                }),
            )),
        ],
    );
    let taken = function(
        "taken",
        &[],
        I32,
        vec![
            bind("h", holder, call("make", vec![int(5, 64)])),
            bind(
                "p",
                owner,
                e(ExpressionKind::Move {
                    place: inner("h", false),
                }),
            ),
            Statement::If {
                condition: binary(
                    BinaryOp::Equal,
                    held_in("h"),
                    e(ExpressionKind::Zero(owner)),
                ),
                then_body: vec![ret(add(convert(I32, b_of(name("p"))), int(100, 32)))],
                else_body: vec![],
            },
            ret(int(0, 32)),
        ],
    );
    let written = function(
        "written",
        &[],
        I32,
        vec![
            bind("h", holder, call("make", vec![int(1, 64)])),
            set(b_in("h", false), int(4, 64)),
            Statement::Evaluate {
                value: call("poke", vec![lend("h"), int(10, 64)]),
            },
            ret(convert(I32, b_of(held_in("h")))),
        ],
    );
    let run = function(
        "run",
        &[],
        I32,
        vec![ret(HELD_CASES
            .iter()
            .map(|(case, _)| call(case, vec![]))
            .reduce(add)
            .expect("cases"))],
    );
    Program {
        functions: vec![
            make,
            refill,
            poke,
            scoped,
            overwritten,
            returned,
            taken,
            written,
            run,
        ],
        types: vec![
            pair(),
            TypeDefinition::Access {
                target: PAIR,
                hold: Hold::Owned,
                nullable: true,
            },
            TypeDefinition::Record {
                name: "holder".into(),
                fields: vec![
                    Field {
                        name: "inner".into(),
                        value_type: owner,
                    },
                    Field {
                        name: "tag".into(),
                        value_type: I32,
                    },
                ],
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: holder,
                hold: Hold::Borrowed { mutable: true },
                nullable: false,
            },
        ],
        ..Program::default()
    }
}

/// The functions of [`with_held_owners`], with what each gives and how
/// many blocks it leaves live that were not before it ran.
const HELD_CASES: [(&str, (i128, usize)); 5] = [
    // A record's scope ends: so does what its field owns.
    ("scoped", (7, 0)),
    // A field written twice holds the second value.
    ("overwritten", (3, 0)),
    // A record returned takes what it owns to the caller, where it ends.
    ("returned", (10, 0)),
    // An owner taken out of a field is the variable's, and the field
    // holds nothing.
    ("taken", (105, 0)),
    // What a field owns is written through the field, directly and
    // through a reference to the record.
    ("written", (14, 0)),
];

/// The evaluator holds what a record's field owns for as long as the
/// record lives and no longer, as the Rust the program compiles to does:
/// each case gives the same value under both, and under the evaluator
/// leaves live only the blocks a top-level variable still holds.
#[test]
fn what_a_record_owns_lives_and_ends_with_it() {
    let program = with_held_owners();
    program.check().expect("checks");
    let live = |body: Vec<Statement>| {
        let mut program = program.clone();
        program.body = body;
        let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
        let module = interpreter
            .run(program)
            .unwrap_or_else(|e| panic!("runs: {:?}", e.value));
        let uast_eval::Value::Map(map) = module else {
            panic!("a module");
        };
        let result = match map.borrow().get_str("result") {
            Some(uast_eval::Value::Int(n)) => n,
            _ => 0,
        };
        (result, interpreter.live_blocks())
    };
    let (_, before) = live(vec![]);
    for (case, (gives, leaves)) in HELD_CASES {
        let (result, after) = live(vec![Statement::Let {
            name: "result".into(),
            value_type: None,
            value: call(case, vec![]),
            span: Span::EMPTY,
        }]);
        assert_eq!((result, after - before), (gives, leaves), "{case}");
    }
    // A record at the top level, whose scope does not end, written twice:
    // the record and the second value stay, and the first ended when it
    // was written over.
    let kept = ValueType::Aggregate(TypeId(2));
    let refill = |k| Statement::Evaluate {
        value: call(
            "refill",
            vec![
                e(ExpressionKind::Borrow {
                    place: Place {
                        root: "kept".into(),
                        path: vec![],
                    },
                    value_type: ValueType::Reference(TypeId(3)),
                }),
                int(k, 64),
            ],
        ),
    };
    let (_, after) = live(vec![
        bind("kept", kept, e(ExpressionKind::Zero(kept))),
        refill(2),
        refill(3),
    ]);
    assert_eq!(after - before, 2);
    let total: i128 = HELD_CASES.iter().map(|(_, (gives, _))| gives).sum();
    assert_eq!(evaluated(&program), total);
    let (status, main) = compiled(&program, "held_owners");
    assert_eq!(i128::from(status), total, "{main}");
    for expected in [
        "h . inner . as_deref_mut ( )",
        "h . inner . take ( )",
        "return holder { inner : Some ( Box :: new ( pair { a : 0i16 , b : k } ) ) , tag : 1i32 } ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("unsafe fn"), "{main}");
}

/// A program whose functions reach the elements of a run through
/// references: `run` gives `last`.
fn with_runs(last: Expression) -> Program {
    let cells = ValueType::Aggregate(TypeId(0));
    let run = ValueType::Aggregate(TypeId(1));
    let read = ValueType::Reference(TypeId(2));
    let write = ValueType::Reference(TypeId(3));
    let maybe = ValueType::Reference(TypeId(4));
    let at = |index: Expression| Place {
        root: "xs".into(),
        path: vec![Projection::Target, Projection::Index(index)],
    };
    let element = |index: Expression| {
        e(ExpressionKind::Index {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(name("xs")),
            })),
            index: Box::new(index),
        })
    };
    let assign = |n: &str, value: Expression| Statement::Assign {
        name: n.into(),
        value,
        span: Span::EMPTY,
    };
    // Runs `body` with `i` from 0 up to `n`.
    let counted = |body: Vec<Statement>| {
        let mut body = body;
        body.push(assign("i", add(name("i"), int(1, 32))));
        vec![
            bind("i", I32, int(0, 32)),
            Statement::While {
                condition: binary(BinaryOp::Less, name("i"), name("n")),
                body,
                label: None,
            },
        ]
    };
    let mut summing = vec![bind("t", I32, int(0, 32))];
    summing.extend(counted(vec![assign(
        "t",
        add(name("t"), element(name("i"))),
    )]));
    summing.push(ret(name("t")));
    let sum = function("sum", &[("xs", read), ("n", I32)], I32, summing);
    let scale = function(
        "scale",
        &[("xs", write), ("n", I32), ("by", I32)],
        ValueType::Unit,
        counted(vec![Statement::Set {
            place: at(name("i")),
            value: binary(BinaryOp::Multiply, element(name("i")), name("by")),
            span: Span::EMPTY,
        }]),
    );
    let first_or = function(
        "first_or",
        &[("xs", maybe), ("otherwise", I32)],
        I32,
        vec![
            Statement::If {
                condition: binary(BinaryOp::Equal, name("xs"), e(ExpressionKind::Zero(maybe))),
                then_body: vec![ret(name("otherwise"))],
                else_body: vec![],
            },
            ret(element(int(0, 32))),
        ],
    );
    let lend = |root: &str, as_: ValueType| {
        e(ExpressionKind::Borrow {
            place: Place {
                root: root.into(),
                path: vec![],
            },
            value_type: as_,
        })
    };
    let run_ = function(
        "run",
        &[],
        I32,
        vec![
            bind(
                "a",
                cells,
                e(ExpressionKind::Array {
                    value_type: cells,
                    elements: (0..4).map(|i| (i, int(i as i64 + 1, 32))).collect(),
                }),
            ),
            bind("one", I32, int(5, 32)),
            Statement::Evaluate {
                value: call("scale", vec![lend("a", write), int(4, 32), int(2, 32)]),
            },
            Statement::Evaluate {
                value: call("scale", vec![lend("one", write), int(1, 32), int(3, 32)]),
            },
            bind(
                "whole",
                I32,
                add(
                    call("sum", vec![lend("a", read), int(4, 32)]),
                    call("sum", vec![lend("one", read), int(1, 32)]),
                ),
            ),
            bind(
                "firsts",
                I32,
                add(
                    call("first_or", vec![e(ExpressionKind::Zero(maybe)), int(7, 32)]),
                    call("first_or", vec![lend("a", maybe), int(0, 32)]),
                ),
            ),
            ret(last),
        ],
    );
    let access = |mutable, nullable| TypeDefinition::Access {
        target: run,
        hold: Hold::Borrowed { mutable },
        nullable,
    };
    Program {
        functions: vec![sum, scale, first_or, run_],
        types: vec![
            TypeDefinition::Array {
                element: I32,
                length: 4,
            },
            TypeDefinition::Run {
                element: I32,
                terminated: false,
                utf8: false,
            },
            access(false, false),
            access(true, false),
            access(false, true),
        ],
        ..Program::default()
    }
}

/// A reference to a run reaches as many elements as what it was lent has:
/// those of an array, or one value. The evaluator and the Rust the
/// program compiles to give the same, and both stop at an index the run
/// has no element for.
#[test]
fn a_run_is_reached_by_its_elements() {
    let program = with_runs(add(name("whole"), name("firsts")));
    program.check().expect("checks");
    // (1+2+3+4)*2 + 5*3 + 7 + 2.
    assert_eq!(evaluated(&program), 44);
    let (status, main) = compiled(&program, "runs");
    assert_eq!(status, 44, "{main}");
    for expected in [
        "fn sum ( mut xs : & [ i32 ] , mut n : i32 ) -> i32",
        "t = t . wrapping_add ( xs [ i as usize ] ) ;",
        "fn scale ( mut xs : & mut [ i32 ] , mut n : i32 , mut by : i32 )",
        "xs [ i as usize ] = xs [ i as usize ] . wrapping_mul ( by ) ;",
        "fn first_or ( mut xs : Option < & [ i32 ] > , mut otherwise : i32 ) -> i32",
        "scale ( & mut a [ .. ] , 4i32 , 2i32 )",
        "scale ( core :: slice :: from_mut ( & mut one ) , 1i32 , 3i32 )",
        "sum ( & a [ .. ] , 4i32 )",
        "first_or ( Some ( & a [ .. ] ) , 0i32 )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(
        !main.contains("unsafe fn") && !main.contains("unsafe {"),
        "{main}"
    );

    // One value is a run of one: the element after it is not in the run.
    let lend = e(ExpressionKind::Borrow {
        place: Place {
            root: "one".into(),
            path: vec![],
        },
        value_type: ValueType::Reference(TypeId(2)),
    });
    let outside = with_runs(call("sum", vec![lend, int(2, 32)]));
    outside.check().expect("checks");
    let mut running = outside.clone();
    running.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: call("run", vec![]),
        span: Span::EMPTY,
    });
    let error = uast_eval::Interpreter::new(uast_eval::BareHost)
        .run(running)
        .expect_err("an index outside the run");
    assert!(
        format!("{:?}", error.value).contains("outside the run"),
        "{:?}",
        error.value
    );
    let (status, _) = compiled(&outside, "runs_outside");
    assert_eq!(status, 101, "a panic");

    // A run is not a value: it is not read or written whole.
    let whole = with_runs(e(ExpressionKind::Target {
        reference: Box::new(e(ExpressionKind::Borrow {
            place: Place {
                root: "a".into(),
                path: vec![],
            },
            value_type: ValueType::Reference(TypeId(2)),
        })),
    }));
    let errors = whole.check().expect_err("a run read whole");
    assert!(
        errors.iter().any(|d| d.message.contains("not read whole")),
        "{errors:?}"
    );
}

/// An owner of a run is made with a count of one value, reached by its
/// elements, lent as a run and ended like any owner: a `Vec` in Rust, one
/// block in the evaluator that ends when the owner does.
#[test]
fn an_owner_holds_a_run_it_made() {
    let run = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    let read = ValueType::Reference(TypeId(2));
    let element = |root: &str, index: Expression| {
        e(ExpressionKind::Index {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(name(root)),
            })),
            index: Box::new(index),
        })
    };
    let last = function(
        "last",
        &[("xs", read), ("n", I32)],
        I32,
        vec![ret(element(
            "xs",
            binary(BinaryOp::Subtract, name("n"), int(1, 32)),
        ))],
    );
    let filled = |released: bool| {
        let mut body = vec![
            bind(
                "v",
                owner,
                e(ExpressionKind::Own {
                    value: Box::new(e(ExpressionKind::Repeat {
                        value: Box::new(int(4, 32)),
                        count: Box::new(name("n")),
                        value_type: run,
                    })),
                    value_type: owner,
                }),
            ),
            Statement::Set {
                place: Place {
                    root: "v".into(),
                    path: vec![Projection::Target, Projection::Index(int(0, 32))],
                },
                value: int(30, 32),
                span: Span::EMPTY,
            },
            bind(
                "r",
                I32,
                add(
                    element("v", int(0, 32)),
                    call(
                        "last",
                        vec![
                            e(ExpressionKind::Borrow {
                                place: Place {
                                    root: "v".into(),
                                    path: vec![Projection::Target],
                                },
                                value_type: read,
                            }),
                            name("n"),
                        ],
                    ),
                ),
            ),
        ];
        if released {
            body.push(Statement::Evaluate {
                value: e(ExpressionKind::Move {
                    place: Place {
                        root: "v".into(),
                        path: vec![],
                    },
                }),
            });
        }
        body.push(ret(name("r")));
        function("filled", &[("n", I32)], I32, body)
    };
    let program = |released: bool| Program {
        functions: vec![
            last.clone(),
            filled(released),
            function("run", &[], I32, vec![ret(call("filled", vec![int(3, 32)]))]),
        ],
        types: vec![
            TypeDefinition::Run {
                element: I32,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Owned,
                nullable: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
        ],
        ..Program::default()
    };
    for released in [true, false] {
        let built = program(released);
        built.check().expect("checks");
        assert_eq!(evaluated(&built), 34);
        // The run ends with its owner, released or not.
        let mut running = built.clone();
        let before = uast_eval::Interpreter::new(uast_eval::BareHost);
        running.body.push(Statement::Evaluate {
            value: call("run", vec![]),
        });
        let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
        interpreter
            .run(running)
            .unwrap_or_else(|e| panic!("{:?}", e.value));
        assert_eq!(interpreter.live_blocks(), before.live_blocks());
        let (status, main) = compiled(&built, if released { "owned_run" } else { "kept_run" });
        assert_eq!(status, 34, "{main}");
        for expected in [
            "let mut v : Vec < i32 > = Vec :: from_iter ( core :: iter :: repeat_n ( 4i32 , n as usize ) ) ;",
            "v [ 0i32 as usize ] = 30i32 ;",
            "last ( & * v , n )",
        ] {
            assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
        }
        assert_eq!(
            main.contains("core :: mem :: drop ( v ) ;"),
            released,
            "{main}"
        );
    }

    // A run is made only for an owner of it.
    let mut stray = program(false);
    stray.functions[2].body.insert(
        0,
        Statement::Evaluate {
            value: e(ExpressionKind::Repeat {
                value: Box::new(int(4, 32)),
                count: Box::new(int(2, 32)),
                value_type: run,
            }),
        },
    );
    let errors = stray.check().expect_err("a run no owner takes");
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("only where an owner takes it")),
        "{errors:?}"
    );
}

/// The owner of a run gives it another count of elements where it is: the
/// first stay as they were and each new one is the value given. It is
/// `resize` on a `Vec` in Rust, and in the evaluator one block still,
/// which ends when the owner does and is indexed within its new count.
#[test]
fn an_owner_resizes_the_run_it_holds() {
    let run = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    let read = ValueType::Reference(TypeId(2));
    let element = |root: &str, index: Expression| {
        e(ExpressionKind::Index {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(name(root)),
            })),
            index: Box::new(index),
        })
    };
    let resize = |root: &str, count: Expression, value: Expression| Statement::Evaluate {
        value: e(ExpressionKind::Resize {
            place: Place {
                root: root.into(),
                path: vec![],
            },
            count: Box::new(count),
            value: Box::new(value),
        }),
    };
    let last = function(
        "last",
        &[("xs", read), ("n", I32)],
        I32,
        vec![ret(element(
            "xs",
            binary(BinaryOp::Subtract, name("n"), int(1, 32)),
        ))],
    );
    // What is read once the run has one element left.
    let grown = |after: i64| {
        function(
            "grown",
            &[("n", I32)],
            I32,
            vec![
                bind(
                    "v",
                    owner,
                    e(ExpressionKind::Own {
                        value: Box::new(e(ExpressionKind::Repeat {
                            value: Box::new(int(4, 32)),
                            count: Box::new(int(2, 32)),
                            value_type: run,
                        })),
                        value_type: owner,
                    }),
                ),
                Statement::Set {
                    place: Place {
                        root: "v".into(),
                        path: vec![Projection::Target, Projection::Index(int(1, 32))],
                    },
                    value: int(30, 32),
                    span: Span::EMPTY,
                },
                resize("v", name("n"), int(7, 32)),
                bind(
                    "r",
                    I32,
                    add(
                        add(element("v", int(0, 32)), element("v", int(1, 32))),
                        call(
                            "last",
                            vec![
                                e(ExpressionKind::Borrow {
                                    place: Place {
                                        root: "v".into(),
                                        path: vec![Projection::Target],
                                    },
                                    value_type: read,
                                }),
                                name("n"),
                            ],
                        ),
                    ),
                ),
                resize("v", int(1, 32), int(0, 32)),
                ret(add(name("r"), element("v", int(after, 32)))),
            ],
        )
    };
    let program = |after: i64| Program {
        functions: vec![
            last.clone(),
            grown(after),
            function("run", &[], I32, vec![ret(call("grown", vec![int(5, 32)]))]),
        ],
        types: vec![
            TypeDefinition::Run {
                element: I32,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Owned,
                nullable: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
        ],
        ..Program::default()
    };
    let built = program(0);
    built.check().expect("checks");
    // 4 and 30 stay, the last of five is a new 7, and the 4 is still first.
    assert_eq!(evaluated(&built), 45);
    let before = uast_eval::Interpreter::new(uast_eval::BareHost);
    let mut running = built.clone();
    running.body.push(Statement::Evaluate {
        value: call("run", vec![]),
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    interpreter
        .run(running)
        .unwrap_or_else(|e| panic!("{:?}", e.value));
    assert_eq!(interpreter.live_blocks(), before.live_blocks());
    let (status, main) = compiled(&built, "resized_run");
    assert_eq!(status, 45, "{main}");
    for expected in [
        "v . resize ( n as usize , 7i32 ) ;",
        "v . resize ( 1i32 as usize , 0i32 ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }

    // An element past the new count is not there to read.
    let mut past = program(1);
    past.check().expect("checks");
    past.body.push(Statement::Evaluate {
        value: call("run", vec![]),
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    assert!(interpreter.run(past).is_err());

    // Only an owner of a run is resized, not what borrows one.
    let mut borrowed = program(0);
    borrowed.functions[0]
        .body
        .insert(0, resize("xs", int(1, 32), int(0, 32)));
    let errors = borrowed.check().expect_err("a borrowed run resized");
    assert!(
        errors.iter().any(|d| d
            .message
            .contains("only a variable or a field that owns a run")),
        "{errors:?}"
    );
}

/// Elements of `run`, a variable that owns a run: the one at `index`.
fn element_of(run: &str, index: i64) -> Expression {
    e(ExpressionKind::Index {
        value: Box::new(e(ExpressionKind::Target {
            reference: Box::new(name(run)),
        })),
        index: Box::new(int(index, 32)),
    })
}

fn resize_of(run: &str, count: Expression, value: Expression) -> Statement {
    Statement::Evaluate {
        value: e(ExpressionKind::Resize {
            place: Place {
                root: run.into(),
                path: vec![],
            },
            count: Box::new(count),
            value: Box::new(value),
        }),
    }
}

/// Whether `program`, run for nothing, leaves no block behind.
fn leaves_no_block(program: &Program) -> bool {
    let before = uast_eval::Interpreter::new(uast_eval::BareHost);
    let mut running = program.clone();
    running.body.push(Statement::Evaluate {
        value: call("run", vec![]),
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    interpreter
        .run(running)
        .unwrap_or_else(|e| panic!("{:?}", e.value));
    interpreter.live_blocks() == before.live_blocks()
}

/// What makes and what resizes a run evaluate their operands in the
/// order their definitions give, in the evaluator and in Rust alike: a
/// new run's value and then its count, a resize's count and then its
/// value.
#[test]
fn a_run_evaluates_its_value_and_count_in_one_order() {
    let run = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    // Counts its calls: 1, 2, 3, ...
    let next = function(
        "next",
        &[],
        I32,
        vec![
            Statement::Assign {
                name: "ticks".into(),
                value: add(name("ticks"), int(1, 32)),
                span: Span::EMPTY,
            },
            ret(name("ticks")),
        ],
    );
    let program = Program {
        globals: vec![Global {
            name: "ticks".into(),
            value_type: I32,
            value: int(0, 32),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![
            next,
            function(
                "run",
                &[],
                I32,
                vec![
                    // Two elements, each 1.
                    bind(
                        "v",
                        owner,
                        e(ExpressionKind::Own {
                            value: Box::new(e(ExpressionKind::Repeat {
                                value: Box::new(call("next", vec![])),
                                count: Box::new(call("next", vec![])),
                                value_type: run,
                            })),
                            value_type: owner,
                        }),
                    ),
                    // Three elements, the new one 4.
                    resize_of("v", call("next", vec![]), call("next", vec![])),
                    ret(add(
                        binary(BinaryOp::Multiply, element_of("v", 1), int(10, 32)),
                        element_of("v", 2),
                    )),
                ],
            ),
        ],
        types: vec![
            TypeDefinition::Run {
                element: I32,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Owned,
                nullable: false,
            },
        ],
        ..Program::default()
    };
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 14);
    let (status, main) = compiled(&program, "ordered_run");
    assert_eq!(status, 14, "{main}");
}

/// A run whose elements hold owners is made, and grown, with elements
/// that hold nothing: each element then takes an owner of its own, the
/// run is returned whole and all of it ends with the run. A value that
/// holds an owner is not copied to each element.
#[test]
fn a_run_of_elements_that_hold_owners_starts_holding_nothing() {
    let run = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    let inner = ValueType::Reference(TypeId(2));
    let holder = ValueType::Aggregate(TypeId(3));
    let own = |value: i64| {
        e(ExpressionKind::Own {
            value: Box::new(int(value, 32)),
            value_type: inner,
        })
    };
    let fill = |index: i64, value: i64| Statement::Set {
        place: Place {
            root: "v".into(),
            path: vec![
                Projection::Target,
                Projection::Index(int(index, 32)),
                Projection::Field("inner".into()),
            ],
        },
        value: own(value),
        span: Span::EMPTY,
    };
    let held = |index: i64| {
        e(ExpressionKind::Target {
            reference: Box::new(e(ExpressionKind::Field {
                value: Box::new(element_of("v", index)),
                field: "inner".into(),
            })),
        })
    };
    let made = |each: Expression| {
        bind(
            "v",
            owner,
            e(ExpressionKind::Own {
                value: Box::new(e(ExpressionKind::Repeat {
                    value: Box::new(each),
                    count: Box::new(name("n")),
                    value_type: run,
                })),
                value_type: owner,
            }),
        )
    };
    let moved = || {
        e(ExpressionKind::Move {
            place: Place {
                root: "v".into(),
                path: vec![],
            },
        })
    };
    let program = |each: Expression| Program {
        functions: vec![
            function(
                "make",
                &[("n", I32)],
                owner,
                vec![made(each), fill(0, 7), fill(1, 30), ret(moved())],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("v", owner, call("make", vec![int(3, 32)])),
                    resize_of("v", int(4, 32), e(ExpressionKind::Zero(holder))),
                    fill(3, 5),
                    bind("r", I32, add(add(held(0), held(1)), held(3))),
                    Statement::Evaluate { value: moved() },
                    ret(name("r")),
                ],
            ),
        ],
        types: vec![
            TypeDefinition::Run {
                element: holder,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Owned,
                nullable: false,
            },
            TypeDefinition::Access {
                target: I32,
                hold: Hold::Owned,
                nullable: true,
            },
            TypeDefinition::Record {
                name: "holder".into(),
                fields: vec![
                    Field {
                        name: "inner".into(),
                        value_type: inner,
                    },
                    Field {
                        name: "tag".into(),
                        value_type: I32,
                    },
                ],
                overlapping: false,
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };
    let built = program(e(ExpressionKind::Zero(holder)));
    built.check().expect("checks");
    assert_eq!(evaluated(&built), 42);
    assert!(leaves_no_block(&built));
    let (status, main) = compiled(&built, "run_of_owners");
    assert_eq!(status, 42, "{main}");
    for expected in ["repeat_with", "resize_with"] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }

    // One owner is not what each of several elements holds.
    let copied = program(e(ExpressionKind::Record {
        value_type: holder,
        fields: vec![("inner".into(), own(1)), ("tag".into(), int(0, 32))],
    }));
    let errors = copied.check().expect_err("an owner for each element");
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("is the element's zero")),
        "{errors:?}"
    );
}

/// A resize gives no value and stands only as a statement; a run has
/// elements that take room, so that each index is one place; and an
/// index a run has no element for stops the program, in an empty run as
/// in any other.
#[test]
fn a_resize_is_a_statement_and_a_run_has_elements_with_a_size() {
    let run = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    let made = |count: i64| {
        bind(
            "v",
            owner,
            e(ExpressionKind::Own {
                value: Box::new(e(ExpressionKind::Repeat {
                    value: Box::new(int(4, 32)),
                    count: Box::new(int(count, 32)),
                    value_type: run,
                })),
                value_type: owner,
            }),
        )
    };
    let program = |element: ValueType, functions: Vec<Function>| Program {
        functions,
        types: vec![
            TypeDefinition::Run {
                element,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Owned,
                nullable: false,
            },
            TypeDefinition::Record {
                name: "nothing".into(),
                fields: vec![],
                overlapping: false,
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    };

    // Returned as a value, a resize is refused.
    let valued = program(
        I32,
        vec![function(
            "shrink",
            &[],
            ValueType::Unit,
            vec![
                made(2),
                Statement::Return {
                    value: e(ExpressionKind::Resize {
                        place: Place {
                            root: "v".into(),
                            path: vec![],
                        },
                        count: Box::new(int(1, 32)),
                        value: Box::new(int(0, 32)),
                    }),
                },
            ],
        )],
    );
    let errors = valued.check().expect_err("a resize for a value");
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("a statement of its own")),
        "{errors:?}"
    );

    // Elements of no size are refused.
    let sizeless = program(ValueType::Aggregate(TypeId(2)), vec![]);
    let errors = sizeless.check().expect_err("a run of nothing");
    assert!(
        errors.iter().any(|d| d.message.contains("has no size")),
        "{errors:?}"
    );

    // An empty run has no first element, and one of two no third.
    for (count, index, package) in [(0, 0, "empty_run"), (2, 2, "short_run")] {
        let past = program(
            I32,
            vec![function(
                "run",
                &[],
                I32,
                vec![made(count), ret(element_of("v", index))],
            )],
        );
        past.check().expect("checks");
        let mut running = past.clone();
        running.body.push(Statement::Evaluate {
            value: call("run", vec![]),
        });
        let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
        assert!(interpreter.run(running).is_err(), "{package}");
        let (status, main) = compiled(&past, package);
        assert_eq!(status, 101, "{main}");
    }
    // The last element of two is there.
    let within = program(
        I32,
        vec![function(
            "run",
            &[],
            I32,
            vec![made(2), ret(element_of("v", 1))],
        )],
    );
    assert_eq!(evaluated(&within), 4);
    assert_eq!(compiled(&within, "whole_run").0, 4);
}

/// Text is a run that is never written, its bytes and then a zero. Where
/// no byte of it is zero it ends at its first zero, which its type may
/// say: `CStr` in Rust, read by its bytes. A run or an array is measured
/// up to its first zero, and one that has none stops the program.
#[test]
fn text_is_a_run_that_ends_at_its_first_zero() {
    let i8_ = ValueType::Fixed {
        bits: 8,
        signedness: Signedness::Signed,
    };
    let ended = ValueType::Reference(TypeId(1));
    let bytes = ValueType::Reference(TypeId(3));
    let four = ValueType::Aggregate(TypeId(4));
    let text = |of: &[u8], value_type: ValueType| {
        e(ExpressionKind::Text {
            bytes: of.to_vec(),
            value_type,
        })
    };
    let reached = |root: &str| Place {
        root: root.into(),
        path: vec![Projection::Target],
    };
    let measure = |place: Place| {
        e(ExpressionKind::Measure {
            place,
            value_type: I32,
        })
    };
    let element = |root: &str, index: Expression| {
        convert(
            I32,
            e(ExpressionKind::Index {
                value: Box::new(e(ExpressionKind::Target {
                    reference: Box::new(name(root)),
                })),
                index: Box::new(index),
            }),
        )
    };
    let array = |of: &[i64]| {
        e(ExpressionKind::Array {
            value_type: four,
            elements: of
                .iter()
                .enumerate()
                .map(|(at, value)| (at as u64, int(*value, 8)))
                .collect(),
        })
    };
    let whole = |root: &str| Place {
        root: root.into(),
        path: vec![],
    };
    let program = |held: &[i64]| Program {
        functions: vec![
            function(
                "at",
                &[("s", ended), ("i", I32)],
                I32,
                vec![ret(element("s", name("i")))],
            ),
            function(
                "length",
                &[("s", ended)],
                I32,
                vec![ret(measure(reached("s")))],
            ),
            function(
                "plain",
                &[("xs", bytes)],
                I32,
                vec![ret(add(measure(reached("xs")), element("xs", int(0, 32))))],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("a", four, array(held)),
                    ret(add(
                        add(
                            add(
                                call("length", vec![text(b"hello", ended)]),
                                // The byte 0xff, read as the element it is.
                                call("at", vec![text(b"A\xff\"", ended), int(1, 32)]),
                            ),
                            // Text with a zero in it is bytes: 2 and 'a'.
                            call("plain", vec![text(b"ab\0cd", bytes)]),
                        ),
                        add(
                            measure(whole("a")),
                            call(
                                "plain",
                                vec![e(ExpressionKind::Borrow {
                                    place: whole("a"),
                                    value_type: bytes,
                                })],
                            ),
                        ),
                    )),
                ],
            ),
        ],
        types: vec![
            TypeDefinition::Run {
                element: i8_,
                terminated: true,
                utf8: false,
            },
            TypeDefinition::Access {
                target: ValueType::Aggregate(TypeId(0)),
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
            TypeDefinition::Run {
                element: i8_,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: ValueType::Aggregate(TypeId(2)),
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
            TypeDefinition::Array {
                element: i8_,
                length: 4,
            },
        ],
        ..Program::default()
    };
    let built = program(&[104, 105]);
    built.check().expect("checks");
    // 5, -1, 2 + 97, 2, 2 + 104.
    assert_eq!(evaluated(&built), 211);
    // Each text is there until the program ends, and nothing else is.
    let before = uast_eval::Interpreter::new(uast_eval::BareHost).live_blocks();
    let mut running = built.clone();
    running.body.push(Statement::Evaluate {
        value: call("run", vec![]),
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    interpreter
        .run(running)
        .unwrap_or_else(|e| panic!("{:?}", e.value));
    assert_eq!(interpreter.live_blocks(), before + 3);
    let (status, main) = compiled(&built, "text");
    assert_eq!(status, 211, "{main}");
    for expected in [
        "fn at ( mut s : & core :: ffi :: CStr , mut i : i32 ) -> i32",
        "( s . to_bytes_with_nul ( ) [ i as usize ] as i8 ) as i32",
        "s . to_bytes ( ) . len ( ) as i32",
        "fn plain ( mut xs : & [ i8 ] ) -> i32",
        "length ( c\"hello\" )",
        "at ( c\"A\\xff\\\"\" , 1i32 )",
        "plain ( & [ 97i8 , 98i8 , 0i8 , 99i8 , 100i8 , 0i8 ] )",
        "a . iter ( ) . position ( | each | ( * each ) == 0i8 ) . expect ( \"no zero ends what is measured\" ) as i32",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }

    // An array with no zero in it has no end to measure to.
    let endless = program(&[1, 2, 3, 4]);
    endless.check().expect("checks");
    let mut running = endless.clone();
    running.body.push(Statement::Evaluate {
        value: call("run", vec![]),
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    assert!(interpreter.run(running).is_err());
    assert_eq!(compiled(&endless, "endless_text").0, 101);

    // Text with a zero in it does not end at its first zero.
    let mut early = program(&[104, 105]);
    early.functions[3].body.insert(
        0,
        Statement::Evaluate {
            value: call("length", vec![text(b"a\0b", ended)]),
        },
    );
    let errors = early.check().expect_err("a zero inside");
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("does not end at its first zero")),
        "{errors:?}"
    );

    // What ends at a zero is only read, and is lent only as what it is.
    let mut written = program(&[104, 105]);
    written.types[1] = TypeDefinition::Access {
        target: ValueType::Aggregate(TypeId(0)),
        hold: Hold::Borrowed { mutable: true },
        nullable: false,
    };
    let errors = written.check().expect_err("a write to text");
    assert!(
        errors.iter().any(|d| d.message.contains("is only read")),
        "{errors:?}"
    );
    let mut widened = program(&[104, 105]);
    widened.functions[3].body.insert(
        1,
        Statement::Evaluate {
            value: call(
                "length",
                vec![e(ExpressionKind::Borrow {
                    place: whole("a"),
                    value_type: ended,
                })],
            ),
        },
    );
    let errors = widened.check().expect_err("an array lent as text");
    assert!(
        errors.iter().any(|d| d.message.contains("borrows a")),
        "{errors:?}"
    );
}

/// Text is there for as long as the program runs: a function that gives
/// a reference to it gives one its caller can read, each time.
#[test]
fn text_a_function_returns_outlives_the_call() {
    let ended = ValueType::Reference(TypeId(1));
    let program = Program {
        functions: vec![
            function(
                "make",
                &[],
                ended,
                vec![ret(e(ExpressionKind::Text {
                    bytes: b"hi".to_vec(),
                    value_type: ended,
                }))],
            ),
            function(
                "length",
                &[],
                I32,
                vec![
                    bind("s", ended, call("make", vec![])),
                    ret(e(ExpressionKind::Measure {
                        place: Place {
                            root: "s".into(),
                            path: vec![Projection::Target],
                        },
                        value_type: I32,
                    })),
                ],
            ),
            function(
                "run",
                &[],
                I32,
                vec![ret(add(call("length", vec![]), call("length", vec![])))],
            ),
        ],
        types: vec![
            TypeDefinition::Run {
                element: ValueType::Fixed {
                    bits: 8,
                    signedness: Signedness::Unsigned,
                },
                terminated: true,
                utf8: false,
            },
            TypeDefinition::Access {
                target: ValueType::Aggregate(TypeId(0)),
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
        ],
        ..Program::default()
    };
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 4);
    // Made once, however often it is reached.
    let blocks = |program: &Program| {
        let mut running = program.clone();
        running.body.push(Statement::Evaluate {
            value: call("run", vec![]),
        });
        let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
        interpreter
            .run(running)
            .unwrap_or_else(|e| panic!("{:?}", e.value));
        interpreter.live_blocks()
    };
    let mut twice = program.clone();
    twice.functions[2].body = vec![ret(add(
        add(call("length", vec![]), call("length", vec![])),
        add(call("length", vec![]), call("length", vec![])),
    ))];
    assert_eq!(blocks(&program), blocks(&twice));
    let (status, main) = compiled(&program, "returned_text");
    assert_eq!(status, 4, "{main}");
    assert!(
        main.contains("fn make ( ) -> & 'static core :: ffi :: CStr { return c\"hi\" ; }"),
        "{main}"
    );
}

/// A run that ends at a zero and is UTF-8 is a string: `&str` in Rust,
/// its text a string literal and its measure `len()`. Its elements are
/// the bytes of the encoding still, the zero after the last among them,
/// and one past that stops the program. Only well-formed text is given
/// as it, and only what ends at a zero is it.
#[test]
fn text_that_is_utf8_is_a_string() {
    let i8_ = ValueType::Fixed {
        bits: 8,
        signedness: Signedness::Signed,
    };
    let string = ValueType::Reference(TypeId(1));
    let ended = ValueType::Reference(TypeId(3));
    let text = |of: &[u8], value_type: ValueType| {
        e(ExpressionKind::Text {
            bytes: of.to_vec(),
            value_type,
        })
    };
    let measure = |root: &str| {
        e(ExpressionKind::Measure {
            place: Place {
                root: root.into(),
                path: vec![Projection::Target],
            },
            value_type: I32,
        })
    };
    let element = |root: &str, index: Expression| {
        convert(
            I32,
            e(ExpressionKind::Index {
                value: Box::new(e(ExpressionKind::Target {
                    reference: Box::new(name(root)),
                })),
                index: Box::new(index),
            }),
        )
    };
    let program = |last: Expression| Program {
        functions: vec![
            function(
                "at",
                &[("s", string), ("i", I32)],
                I32,
                vec![ret(element("s", name("i")))],
            ),
            function("length", &[("s", string)], I32, vec![ret(measure("s"))]),
            // The length, and the zero found there.
            function(
                "end",
                &[("s", string)],
                I32,
                vec![ret(add(
                    call("length", vec![name("s")]),
                    call("at", vec![name("s"), call("length", vec![name("s")])]),
                ))],
            ),
            function(
                "bytes",
                &[("s", ended)],
                I32,
                vec![ret(e(ExpressionKind::Measure {
                    place: Place {
                        root: "s".into(),
                        path: vec![Projection::Target],
                    },
                    value_type: I32,
                }))],
            ),
            function(
                "run",
                &[],
                I32,
                vec![ret(add(
                    add(
                        // Six bytes, of five characters.
                        call("length", vec![text("h\u{e9}llo".as_bytes(), string)]),
                        // The second byte of two that are one character.
                        call("at", vec![text("A\u{e9}".as_bytes(), string), int(2, 32)]),
                    ),
                    add(
                        add(
                            call("end", vec![text(b"abc", string)]),
                            call("at", vec![text(b"A\"\n", string), int(0, 32)]),
                        ),
                        last,
                    ),
                ))],
            ),
        ],
        types: vec![
            TypeDefinition::Run {
                element: i8_,
                terminated: true,
                utf8: true,
            },
            TypeDefinition::Access {
                target: ValueType::Aggregate(TypeId(0)),
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
            TypeDefinition::Run {
                element: i8_,
                terminated: true,
                utf8: false,
            },
            TypeDefinition::Access {
                target: ValueType::Aggregate(TypeId(2)),
                hold: Hold::Borrowed { mutable: false },
                nullable: false,
            },
        ],
        ..Program::default()
    };
    let built = program(call("bytes", vec![text(b"\xff", ended)]));
    built.check().expect("checks");
    // 6, 0xa9 as a signed byte, 3 + 0, 'A', 1.
    assert_eq!(evaluated(&built), 6 - 87 + 3 + 65 + 1);
    let (status, main) = compiled(&built, "utf8_text");
    assert_eq!(status, 6 - 87 + 3 + 65 + 1 + 256, "{main}");
    for expected in [
        "fn at ( mut s : & str , mut i : i32 ) -> i32",
        "( text_element ( s , i as usize ) as i8 ) as i32",
        "fn length ( mut s : & str ) -> i32 { return s . len ( ) as i32 ; }",
        "length ( \"h\\u{e9}llo\" )",
        "at ( \"A\\\"\\x0a\" , 0i32 )",
        "bytes ( c\"\\xff\" )",
        "fn text_element ( text : & str , index : usize ) -> u8",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }

    // Past the zero there is nothing to read.
    let past = program(call("at", vec![text(b"ab", string), int(4, 32)]));
    past.check().expect("checks");
    let mut running = past.clone();
    running.body.push(Statement::Evaluate {
        value: call("run", vec![]),
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    assert!(interpreter.run(running).is_err());
    assert_eq!(compiled(&past, "utf8_text_past").0, 101);

    // Text that is not well-formed is not given as UTF-8.
    let errors = program(call("length", vec![text(b"\xff", string)]))
        .check()
        .expect_err("bytes given as text");
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("not well-formed UTF-8")),
        "{errors:?}"
    );
    // Nor is text that is only known to end at a zero.
    let errors = program(call("length", vec![text(b"ok", ended)]))
        .check()
        .expect_err("bytes passed as text");
    assert!(!errors.is_empty());
    // Only 8-bit elements that end at a zero are UTF-8.
    let mut endless = program(int(0, 32));
    endless.types[0] = TypeDefinition::Run {
        element: i8_,
        terminated: false,
        utf8: true,
    };
    let errors = endless.check().expect_err("UTF-8 with no end");
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("said to be UTF-8")),
        "{errors:?}"
    );
}

/// `record counter { count: i32; step: i32 }`, with a shared and a
/// writing borrow of it as types 1 and 2.
fn counter_types() -> Vec<TypeDefinition> {
    vec![
        TypeDefinition::Record {
            name: "counter".into(),
            fields: vec![
                Field {
                    name: "count".into(),
                    value_type: I32,
                },
                Field {
                    name: "step".into(),
                    value_type: I32,
                },
            ],
            overlapping: false,
            span: Span::EMPTY,
        },
        TypeDefinition::Access {
            target: ValueType::Aggregate(TypeId(0)),
            hold: Hold::Borrowed { mutable: false },
            nullable: false,
        },
        TypeDefinition::Access {
            target: ValueType::Aggregate(TypeId(0)),
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        },
    ]
}

fn member(function: &str, name: &str, role: MemberRole) -> Member {
    Member {
        of: TypeId(0),
        function: function.into(),
        name: name.into(),
        role,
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
fn reached_field(root: &str, field: &str) -> Expression {
    e(ExpressionKind::Field {
        value: Box::new(e(ExpressionKind::Target {
            reference: Box::new(name(root)),
        })),
        field: field.into(),
    })
}

/// A program whose functions belong to `counter`, as a frontend whose
/// language has methods (C++, Java, Swift, Go, Rust) states them.
fn with_members() -> Program {
    let counter = ValueType::Aggregate(TypeId(0));
    let shared = ValueType::Reference(TypeId(1));
    let writing = ValueType::Reference(TypeId(2));
    Program {
        functions: vec![
            function(
                "counter_new",
                &[("step", I32)],
                counter,
                vec![ret(e(ExpressionKind::Record {
                    value_type: counter,
                    fields: vec![("count".into(), int(0, 32)), ("step".into(), name("step"))],
                }))],
            ),
            function(
                "counter_get",
                &[("c", shared)],
                I32,
                vec![ret(reached_field("c", "count"))],
            ),
            function(
                "counter_bump",
                &[("c", writing)],
                ValueType::Unit,
                vec![Statement::Set {
                    place: Place {
                        root: "c".into(),
                        path: vec![Projection::Target, Projection::Field("count".into())],
                    },
                    value: add(reached_field("c", "count"), reached_field("c", "step")),
                    span: Span::EMPTY,
                }],
            ),
            // Calls its own type's methods on what it was lent.
            function(
                "counter_twice",
                &[("c", writing)],
                I32,
                vec![
                    Statement::Evaluate {
                        value: call(
                            "counter_bump",
                            vec![lend("c", vec![Projection::Target], writing)],
                        ),
                    },
                    Statement::Evaluate {
                        value: call(
                            "counter_bump",
                            vec![lend("c", vec![Projection::Target], writing)],
                        ),
                    },
                    ret(call(
                        "counter_get",
                        vec![lend("c", vec![Projection::Target], shared)],
                    )),
                ],
            ),
            function("counter_zero", &[], I32, vec![ret(int(0, 32))]),
            // Assigns its receiver: no `self`.
            function(
                "counter_again",
                &[("c", shared)],
                I32,
                vec![
                    Statement::Assign {
                        name: "c".into(),
                        value: name("c"),
                        span: Span::EMPTY,
                    },
                    ret(call("counter_get", vec![name("c")])),
                ],
            ),
            function(
                "run",
                &[],
                I32,
                vec![
                    bind("k", counter, call("counter_new", vec![int(3, 32)])),
                    Statement::Evaluate {
                        value: call("counter_bump", vec![lend("k", vec![], writing)]),
                    },
                    bind(
                        "twice",
                        I32,
                        call("counter_twice", vec![lend("k", vec![], writing)]),
                    ),
                    ret(add(
                        add(
                            name("twice"),
                            call("counter_get", vec![lend("k", vec![], shared)]),
                        ),
                        add(
                            call("counter_zero", vec![]),
                            call("counter_again", vec![lend("k", vec![], shared)]),
                        ),
                    )),
                ],
            ),
        ],
        types: counter_types(),
        members: vec![
            member("counter_new", "new", MemberRole::Constructor),
            member("counter_get", "get", MemberRole::Method),
            member("counter_bump", "bump", MemberRole::Method),
            member("counter_twice", "twice", MemberRole::Method),
            member("counter_zero", "zero", MemberRole::Associated),
            member("counter_again", "again", MemberRole::Method),
        ],
        ..Program::default()
    }
}

/// The functions a frontend states to belong to a record are written in
/// its `impl`, under their names there: a method takes `&self` or `&mut
/// self` and is called on a value, a constructor and an associated
/// function are called on the type. What the program computes is what it
/// computed as functions.
#[test]
fn members_are_written_with_their_type() {
    let program = with_members();
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "members");
    assert_eq!(status, 27, "{main}");
    for expected in [
        "impl counter { fn new ( mut step : i32 ) -> counter",
        "fn get ( & self ) -> i32 { return self . count ; }",
        "fn bump ( & mut self ) { self . count = self . count . wrapping_add ( self . step ) ; }",
        "fn twice ( & mut self ) -> i32 { self . bump ( ) ; self . bump ( ) ; return self . get ( ) ; }",
        "fn zero ( ) -> i32",
        "fn again ( mut c : & counter ) -> i32 { c = c ; return c . get ( ) ; }",
        "let mut k : counter = counter :: new ( 3i32 ) ;",
        "k . bump ( ) ;",
        "k . twice ( )",
        "k . get ( )",
        "counter :: zero ( )",
        "counter :: again ( & k )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    // Without the table the same program is functions.
    let mut plain = program.clone();
    plain.members.clear();
    let (status, main) = compiled(&plain, "members_plain");
    assert_eq!(status, 27, "{main}");
    assert!(!main.contains("impl "), "{main}");

    // A field of the zero of a record with members, read where a
    // condition is: the zero, written out, is in parentheses there.
    let mut zeroed = program.clone();
    let counter = ValueType::Aggregate(TypeId(0));
    let run = zeroed
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .expect("run");
    run.body.insert(
        0,
        Statement::If {
            condition: binary(
                BinaryOp::Equal,
                e(ExpressionKind::Field {
                    value: Box::new(e(ExpressionKind::Zero(counter))),
                    field: "count".into(),
                }),
                int(0, 32),
            ),
            then_body: vec![],
            else_body: vec![ret(int(1, 32))],
        },
    );
    zeroed.check().expect("checks with the zero read");
    assert_eq!(evaluated(&zeroed), 27);
    let (status, main) = compiled(&zeroed, "members_zero_read");
    assert_eq!(status, 27, "{main}");
    assert!(
        main.contains("if ( counter { count : 0i32 , step : 0i32 } ) . count == 0i32 {"),
        "{main}"
    );
}

/// A method stated to give a value its first state makes a constructor:
/// a variable bound to the record's zero and filled by the method at
/// once is bound to what `new` gives (`new_2` beside a constructor the
/// record has), which makes the zero, fills it and returns it. The
/// method stays, for a value filled where it stands. A variable the
/// call's other arguments use is left as it was.
#[test]
fn an_initializer_makes_a_constructor() {
    let counter = ValueType::Aggregate(TypeId(0));
    let writing = ValueType::Reference(TypeId(2));
    let shared = ValueType::Reference(TypeId(1));
    let mut program = with_members();
    let set = |field: &str, value: Expression| Statement::Set {
        place: Place {
            root: "c".into(),
            path: vec![Projection::Target, Projection::Field(field.into())],
        },
        value,
        span: Span::EMPTY,
    };
    program.functions.push(function(
        "counter_init",
        &[("c", writing), ("step", I32)],
        ValueType::Unit,
        vec![set("count", int(0, 32)), set("step", name("step"))],
    ));
    program
        .members
        .push(member("counter_init", "init", MemberRole::Initializer));
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .unwrap();
    let fill = |n: &str, step: Expression| Statement::Evaluate {
        value: call("counter_init", vec![lend(n, vec![], writing), step]),
    };
    run.body.splice(
        0..1,
        [
            bind("k", counter, e(ExpressionKind::Zero(counter))),
            fill("k", int(3, 32)),
            // Filled with what it held: it stays a zero that is filled.
            bind("m", counter, e(ExpressionKind::Zero(counter))),
            fill("m", call("counter_get", vec![lend("m", vec![], shared)])),
        ],
    );
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 27);
    let stated = program.clone();
    program.construct();
    program.check().expect("checks with constructors");
    assert_ne!(program, stated);
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "initializer");
    assert_eq!(status, 27, "{main}");
    for expected in [
        "fn init ( & mut self , mut step : i32 ) { self . count = 0i32 ; self . step = step ; }",
        "fn new_2 ( mut step : i32 ) -> counter { \
         let mut made : counter = counter { count : 0i32 , step : 0i32 } ; \
         made . init ( step ) ; return made ; }",
        "let mut k : counter = counter :: new_2 ( 3i32 ) ;",
        "let mut m : counter = counter { count : 0i32 , step : 0i32 } ; m . init ( m . get ( ) ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("unsafe {"), "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
    // Nothing is made of an initializer no variable is made by, nor of
    // one that takes an address, and nothing is said of either.
    let mut unused = stated.clone();
    unused.functions.push(function(
        "counter_init_at",
        &[("p", POINTER), ("step", I32)],
        ValueType::Unit,
        vec![store(name("p"), name("step"))],
    ));
    unused.members.push(member(
        "counter_init_at",
        "init_at",
        MemberRole::Initializer,
    ));
    let run = unused
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .unwrap();
    // `k` is bound to the zero and not filled.
    run.body.remove(1);
    run.body.splice(
        0..0,
        [
            bind("z", counter, e(ExpressionKind::Zero(counter))),
            Statement::Evaluate {
                value: call("counter_init_at", vec![address("z"), int(3, 32)]),
            },
        ],
    );
    unused.check().expect("checks");
    let before = unused.clone();
    assert_eq!(unused.construct(), vec![]);
    assert_eq!(unused, before);
}

/// Each initializer that fills a variable and of which no constructor
/// is made is said, with why, and the others make theirs: one that
/// gives a value, one whose record holds an owner and has no finalizer
/// (which no function gives back), and one that takes an owner (which a
/// constructor would have to hand on). A constructor is named apart
/// from every name of the program, a variable's among them.
#[test]
fn an_initializer_of_which_no_constructor_is_made_is_said_and_leaves_the_others() {
    let counter = ValueType::Aggregate(TypeId(0));
    let writing = ValueType::Reference(TypeId(2));
    let set = |root: &str, field: &str, value: Expression| Statement::Set {
        place: Place {
            root: root.into(),
            path: vec![Projection::Target, Projection::Field(field.into())],
        },
        value,
        span: Span::EMPTY,
    };
    let mut program = with_members();
    program.functions.extend([
        function(
            "counter_init",
            &[("c", writing), ("step", I32)],
            ValueType::Unit,
            vec![
                set("c", "count", int(0, 32)),
                set("c", "step", name("step")),
            ],
        ),
        // Gives a value: no constructor is made of it.
        function(
            "counter_reset",
            &[("c", writing)],
            I32,
            vec![set("c", "count", int(0, 32)), ret(int(0, 32))],
        ),
    ]);
    program.members.extend([
        member("counter_init", "init", MemberRole::Initializer),
        member("counter_reset", "reset", MemberRole::Initializer),
    ]);
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .unwrap();
    run.body.splice(
        0..1,
        [
            // The name the constructor would have, a variable's here.
            bind("counter_init_new", I32, int(1, 32)),
            bind("k", counter, e(ExpressionKind::Zero(counter))),
            Statement::Evaluate {
                value: call(
                    "counter_init",
                    vec![lend("k", vec![], writing), name("counter_init_new")],
                ),
            },
            bind("j", counter, e(ExpressionKind::Zero(counter))),
            Statement::Evaluate {
                value: call("counter_reset", vec![lend("j", vec![], writing)]),
            },
            Statement::Evaluate {
                value: call("counter_init", vec![lend("k", vec![], writing), int(3, 32)]),
            },
        ],
    );
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 27);
    let fallbacks = program.construct();
    assert_eq!(
        fallbacks
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        [
            "`reset` in `counter_reset` stays an initializer of what it fills, with no \
          constructor made of it: it does not take a borrow that writes its record first, \
          the rest by position, and give nothing"
        ],
    );
    program.check().expect("checks with a constructor");
    assert!(
        program
            .functions
            .iter()
            .any(|f| f.name == "counter_init_new_"),
        "{:?}",
        program.functions
    );
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "initializer_declined");
    assert_eq!(status, 27, "{main}");
    for expected in [
        "let mut k : counter = counter :: new_2 ( counter_init_new ) ;",
        "let mut j : counter = counter { count : 0i32 , step : 0i32 } ; let _ = j . reset ( ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }

    // A record that holds an owner, and an initializer that takes one.
    let mut program = with_held_owners();
    let holder = TypeId(2);
    let owner = ValueType::Reference(TypeId(1));
    let pair_writing = ValueType::Reference(TypeId(program.types.len() as u32));
    program.types.push(TypeDefinition::Access {
        target: PAIR,
        hold: Hold::Borrowed { mutable: true },
        nullable: false,
    });
    program.functions.extend([
        function(
            "pair_init",
            &[("p", pair_writing), ("o", owner)],
            ValueType::Unit,
            vec![set(
                "p",
                "b",
                e(ExpressionKind::Field {
                    value: Box::new(e(ExpressionKind::Target {
                        reference: Box::new(name("o")),
                    })),
                    field: "b".into(),
                }),
            )],
        ),
        function(
            "paired",
            &[],
            I32,
            vec![
                bind("x", PAIR, e(ExpressionKind::Zero(PAIR))),
                Statement::Evaluate {
                    value: call(
                        "pair_init",
                        vec![
                            lend("x", vec![], pair_writing),
                            e(ExpressionKind::Own {
                                value: Box::new(e(ExpressionKind::Record {
                                    value_type: PAIR,
                                    fields: vec![
                                        ("a".into(), int(0, 16)),
                                        ("b".into(), int(6, 64)),
                                    ],
                                })),
                                value_type: owner,
                            }),
                        ],
                    ),
                },
                ret(convert(
                    I32,
                    e(ExpressionKind::Field {
                        value: Box::new(name("x")),
                        field: "b".into(),
                    }),
                )),
            ],
        ),
    ]);
    program.members.extend([
        Member {
            of: holder,
            function: "refill".into(),
            name: "init".into(),
            role: MemberRole::Initializer,
        },
        Member {
            of: TypeId(0),
            function: "pair_init".into(),
            name: "init".into(),
            role: MemberRole::Initializer,
        },
    ]);
    program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
    let before = program.clone();
    let fallbacks = program.construct();
    assert_eq!(program, before);
    assert_eq!(
        fallbacks
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        [
            "`init` in `pair_init` stays an initializer of what it fills, with no constructor \
             made of it: it takes an owner, which a constructor would hand on",
            "`init` in `refill` stays an initializer of what it fills, with no constructor \
             made of it: its record holds an owner and has no finalizer, so none is given back",
        ],
    );
}

/// An initializer of a record that holds an owner however deep, and has
/// no finalizer, makes no constructor, and `construct` says why: here
/// the owner is a field of a record nested in the next, two deep and a
/// hundred deep.
#[test]
fn an_initializer_of_a_record_that_holds_an_owner_nested_deep_makes_no_constructor() {
    for depth in [2, 100] {
        let owner = ValueType::Reference(TypeId(0));
        let outer = ValueType::Aggregate(TypeId(depth));
        let writing = ValueType::Reference(TypeId(depth + 1));
        let record = |name: String, field: &str, value_type| TypeDefinition::Record {
            name,
            fields: vec![Field {
                name: field.into(),
                value_type,
            }],
            overlapping: false,
            span: Span::EMPTY,
        };
        let mut types = vec![
            TypeDefinition::Access {
                target: I32,
                hold: Hold::Owned,
                nullable: true,
            },
            record("d1".into(), "n", owner),
        ];
        for at in 2..=depth {
            types.push(record(
                format!("d{at}"),
                "inner",
                ValueType::Aggregate(TypeId(at - 1)),
            ));
        }
        types.push(TypeDefinition::Access {
            target: outer,
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        });
        let mut program = Program {
            types,
            functions: vec![
                function("d_init", &[("d", writing)], ValueType::Unit, vec![]),
                function(
                    "run",
                    &[],
                    I32,
                    vec![
                        bind("k", outer, e(ExpressionKind::Zero(outer))),
                        Statement::Evaluate {
                            value: call("d_init", vec![lend("k", vec![], writing)]),
                        },
                        ret(int(7, 32)),
                    ],
                ),
            ],
            members: vec![Member {
                of: TypeId(depth),
                function: "d_init".into(),
                name: "init".into(),
                role: MemberRole::Initializer,
            }],
            ..Program::default()
        };
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        let before = program.clone();
        let fallbacks = program.construct();
        assert_eq!(program, before, "{depth} deep");
        assert_eq!(
            fallbacks
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            [
                "`init` in `d_init` stays an initializer of what it fills, with no constructor \
                 made of it: its record holds an owner and has no finalizer, so none is given back",
            ],
            "{depth} deep",
        );
    }
}

/// An initializer that takes first a borrow of its record that only
/// reads, or one that may reach nothing, or that takes a parameter with
/// a default, makes no constructor, and `construct` says why of each;
/// two initializers of one record each make one, named apart from its
/// members in the order of the initializers' names.
#[test]
fn initializers_of_one_record_make_constructors_named_in_turn() {
    let counter = ValueType::Aggregate(TypeId(0));
    let shared = ValueType::Reference(TypeId(1));
    let writing = ValueType::Reference(TypeId(2));
    let maybe = ValueType::Reference(TypeId(3));
    let set = |field: &str, value: Expression| Statement::Set {
        place: Place {
            root: "c".into(),
            path: vec![Projection::Target, Projection::Field(field.into())],
        },
        value,
        span: Span::EMPTY,
    };
    let mut program = with_members();
    program.types.push(TypeDefinition::Access {
        target: counter,
        hold: Hold::Borrowed { mutable: true },
        nullable: true,
    });
    let mut by_default = function(
        "counter_by",
        &[("c", writing), ("step", I32)],
        ValueType::Unit,
        vec![set("step", name("step"))],
    );
    by_default.parameters[1].default = Some(int(1, 32));
    program.functions.extend([
        function("counter_peek", &[("c", shared)], ValueType::Unit, vec![]),
        function("counter_maybe", &[("c", maybe)], ValueType::Unit, vec![]),
        by_default,
        function(
            "counter_one",
            &[("c", writing)],
            ValueType::Unit,
            vec![set("count", int(1, 32))],
        ),
        function(
            "counter_two",
            &[("c", writing)],
            ValueType::Unit,
            vec![set("count", int(2, 32))],
        ),
    ]);
    program.members.extend([
        member("counter_peek", "peek", MemberRole::Initializer),
        member("counter_maybe", "maybe", MemberRole::Initializer),
        member("counter_by", "by", MemberRole::Initializer),
        member("counter_two", "two", MemberRole::Initializer),
        member("counter_one", "one", MemberRole::Initializer),
    ]);
    let filled = |n: &str, function: &str, borrow: ValueType, rest: Vec<Expression>| {
        let mut arguments = vec![lend(n, vec![], borrow)];
        arguments.extend(rest);
        [
            bind(n, counter, e(ExpressionKind::Zero(counter))),
            Statement::Evaluate {
                value: call(function, arguments),
            },
        ]
    };
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .unwrap();
    let mut sites = vec![];
    sites.extend(filled("p", "counter_peek", shared, vec![]));
    sites.extend(filled("q", "counter_maybe", maybe, vec![]));
    sites.extend(filled("r", "counter_by", writing, vec![int(4, 32)]));
    sites.extend(filled("y", "counter_two", writing, vec![]));
    sites.extend(filled("x", "counter_one", writing, vec![]));
    run.body.splice(0..0, sites);
    program.check().expect("checks");
    let before = evaluated(&program);
    let fallbacks = program.construct();
    let shape = "stays an initializer of what it fills, with no constructor made of it: \
                 it does not take a borrow that writes its record first, the rest by \
                 position, and give nothing";
    assert_eq!(
        fallbacks
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        [
            format!("`by` in `counter_by` {shape}"),
            format!("`maybe` in `counter_maybe` {shape}"),
            format!("`peek` in `counter_peek` {shape}"),
        ],
    );
    program.check().expect("checks with constructors");
    assert_eq!(evaluated(&program), before);
    let (status, main) = compiled(&program, "initializers_in_turn");
    assert_eq!(i128::from(status), before, "{main}");
    for expected in [
        "let mut x : counter = counter :: new_2 ( ) ;",
        "let mut y : counter = counter :: new_3 ( ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// The checker holds an initializer and a destructor to a method's first
/// parameter alone: one that gives a value checks, and `construct` and
/// `finalize` leave it as it is, `construct` saying why, where one whose
/// first parameter is a number does not check. A variable of the
/// top-level body filled by an initializer is filled where it is bound,
/// and nothing is said of it.
#[test]
fn what_the_checker_holds_an_initializer_and_a_destructor_to_is_a_method_s_first_parameter() {
    let counter = ValueType::Aggregate(TypeId(0));
    let writing = ValueType::Reference(TypeId(2));
    let set = |field: &str, value: Expression| Statement::Set {
        place: Place {
            root: "c".into(),
            path: vec![Projection::Target, Projection::Field(field.into())],
        },
        value,
        span: Span::EMPTY,
    };
    let mut program = with_members();
    program.functions.extend([
        // Each gives a value.
        function(
            "counter_reset",
            &[("c", writing)],
            I32,
            vec![set("count", int(0, 32)), ret(int(0, 32))],
        ),
        function(
            "counter_done",
            &[("c", writing)],
            I32,
            vec![ret(reached_field("c", "count"))],
        ),
    ]);
    program.members.extend([
        member("counter_reset", "reset", MemberRole::Initializer),
        member("counter_done", "done", MemberRole::Destructor),
    ]);
    let run = program
        .functions
        .iter_mut()
        .find(|f| f.name == "run")
        .unwrap();
    run.body.splice(
        0..0,
        [
            bind("j", counter, e(ExpressionKind::Zero(counter))),
            Statement::Evaluate {
                value: call("counter_reset", vec![lend("j", vec![], writing)]),
            },
            Statement::Evaluate {
                value: call("counter_done", vec![lend("j", vec![], writing)]),
            },
        ],
    );
    // A variable of the top-level body, filled by an initializer that
    // would make a constructor in a function.
    program.functions.push(function(
        "counter_init",
        &[("c", writing), ("step", I32)],
        ValueType::Unit,
        vec![set("count", int(0, 32)), set("step", name("step"))],
    ));
    program
        .members
        .push(member("counter_init", "init", MemberRole::Initializer));
    program.body.extend([
        bind("top", counter, e(ExpressionKind::Zero(counter))),
        Statement::Evaluate {
            value: call(
                "counter_init",
                vec![lend("top", vec![], writing), int(3, 32)],
            ),
        },
    ]);
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 27);
    let before = program.clone();
    program.finalize();
    assert_eq!(program, before);
    let fallbacks = program.construct();
    assert_eq!(program, before);
    assert_eq!(
        fallbacks
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        [
            "`reset` in `counter_reset` stays an initializer of what it fills, with no \
          constructor made of it: it does not take a borrow that writes its record first, \
          the rest by position, and give nothing"
        ],
    );
    // One whose first parameter is a number is no method.
    let mut numbered = before.clone();
    numbered.functions.push(function(
        "counter_from",
        &[("n", I32)],
        ValueType::Unit,
        vec![],
    ));
    numbered
        .members
        .push(member("counter_from", "from", MemberRole::Initializer));
    let errors = numbered.check().expect_err("refused");
    assert!(
        errors
            .iter()
            .any(|e| e.message == "a method's first parameter is a borrow of its record"),
        "{errors:?}"
    );
}

/// A constructor is made of an initializer only where the borrow it is
/// given of the value it fills is held for the call alone: written and
/// read through, and passed on only to a function that holds it so.
/// Where the initializer keeps the borrow, in a record the caller holds
/// or through a function it passes it to, the value stays where the
/// caller bound it, since the constructor's own variable would end when
/// the constructor returns.
#[test]
fn an_initializer_that_keeps_its_borrow_makes_no_constructor() {
    let t = ValueType::Aggregate(TypeId(0));
    let fills = ValueType::Reference(TypeId(1));
    let kept = ValueType::Reference(TypeId(2));
    let keeper = ValueType::Aggregate(TypeId(3));
    let keeps = ValueType::Reference(TypeId(4));
    let set = |root: &str, field: &str, value: Expression| Statement::Set {
        place: Place {
            root: root.into(),
            path: vec![Projection::Target, Projection::Field(field.into())],
        },
        value,
        span: Span::EMPTY,
    };
    let keep = |from: &str| set("keep", "last", convert(kept, name(from)));
    // `T_init` is the initializer; `run` gives what `x` holds, or what
    // `k` keeps a reference to.
    let program = |init: Vec<Statement>, others: Vec<Function>, read_kept: bool| {
        let read = if read_kept {
            e(ExpressionKind::Field {
                value: Box::new(e(ExpressionKind::Target {
                    reference: Box::new(e(ExpressionKind::Field {
                        value: Box::new(name("k")),
                        field: "last".into(),
                    })),
                })),
                field: "v".into(),
            })
        } else {
            e(ExpressionKind::Field {
                value: Box::new(name("x")),
                field: "v".into(),
            })
        };
        let mut functions = vec![function(
            "T_init",
            &[("t", fills), ("keep", keeps), ("v", I32)],
            ValueType::Unit,
            init,
        )];
        functions.extend(others);
        functions.push(function(
            "run",
            &[],
            I32,
            vec![
                bind("k", keeper, e(ExpressionKind::Zero(keeper))),
                bind("x", t, e(ExpressionKind::Zero(t))),
                Statement::Evaluate {
                    value: call(
                        "T_init",
                        vec![
                            lend("x", vec![], fills),
                            lend("k", vec![], keeps),
                            int(7, 32),
                        ],
                    ),
                },
                ret(read),
            ],
        ));
        let program = Program {
            functions,
            types: vec![
                TypeDefinition::Record {
                    name: "T".into(),
                    fields: vec![Field {
                        name: "v".into(),
                        value_type: I32,
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                },
                TypeDefinition::Access {
                    target: t,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: false,
                },
                TypeDefinition::Access {
                    target: t,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: true,
                },
                TypeDefinition::Record {
                    name: "Keeper".into(),
                    fields: vec![Field {
                        name: "last".into(),
                        value_type: kept,
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                },
                TypeDefinition::Access {
                    target: keeper,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: false,
                },
            ],
            members: vec![member("T_init", "init", MemberRole::Initializer)],
            ..Program::default()
        };
        program.check().unwrap_or_else(|e| panic!("checks: {e:?}"));
        program
    };
    let fill = function(
        "T_fill",
        &[("t", fills), ("v", I32)],
        ValueType::Unit,
        vec![set("t", "v", name("v"))],
    );
    let lend_on = function(
        "T_lend",
        &[("t", fills), ("keep", keeps)],
        ValueType::Unit,
        vec![keep("t")],
    );
    let kept_cases = vec![
        (
            "kept",
            program(vec![set("t", "v", name("v")), keep("t")], vec![], true),
        ),
        (
            "lent_on",
            program(
                vec![
                    set("t", "v", name("v")),
                    Statement::Evaluate {
                        value: call("T_lend", vec![name("t"), name("keep")]),
                    },
                ],
                vec![lend_on],
                true,
            ),
        ),
    ];
    for (case, mut program) in kept_cases {
        assert_eq!(evaluated(&program), 7, "{case}");
        let before = program.clone();
        let fallbacks = program.construct();
        assert_eq!(program, before, "{case}");
        assert_eq!(
            fallbacks,
            [Fallback {
                function: "T_init".into(),
                name: "init".into(),
                reason: FallbackReason::BorrowKept,
            }],
            "{case}"
        );
        assert_eq!(evaluated(&program), 7, "{case}");
    }
    // Passed on to a function that writes through it and keeps nothing.
    let mut program = program(
        vec![Statement::Evaluate {
            value: call("T_fill", vec![name("t"), name("v")]),
        }],
        vec![fill],
        false,
    );
    assert_eq!(evaluated(&program), 7);
    program.construct();
    program.check().expect("checks with a constructor");
    assert!(
        program
            .members
            .iter()
            .any(|m| m.role == MemberRole::Constructor),
        "{:?}",
        program.members
    );
    assert_eq!(evaluated(&program), 7);
}

/// What is stated of a member is checked: it is a function of the
/// program, of a record, under a name of its own there, and its
/// parameters and result are those of its role.
#[test]
fn members_are_held_to_their_roles() {
    let refused = |change: &dyn Fn(&mut Program)| {
        let mut program = with_members();
        change(&mut program);
        let errors = program.check().expect_err("refused");
        errors
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("; ")
    };
    for (change, expected) in [
        (
            (&|p: &mut Program| p.members[1].of = TypeId(1)) as &dyn Fn(&mut Program),
            "belongs to what is not a record",
        ),
        (
            &|p: &mut Program| p.members[1].name = "new".into(),
            "duplicate member name",
        ),
        (
            &|p: &mut Program| p.members[1].function = "absent".into(),
            "is no function of the program",
        ),
        (
            &|p: &mut Program| p.members[1].function = "counter_bump".into(),
            "is a member more than once",
        ),
        (
            &|p: &mut Program| p.members[4].role = MemberRole::Method,
            "a method's first parameter is a borrow of its record",
        ),
        (
            &|p: &mut Program| p.members[1].role = MemberRole::Constructor,
            "a constructor gives its record",
        ),
        (
            &|p: &mut Program| p.members[1].role = MemberRole::Finalizer,
            "a finalizer takes one borrow of its record, which reaches one",
        ),
    ] {
        let errors = refused(change);
        assert!(errors.contains(expected), "`{expected}` not in: {errors}");
    }
}

/// A program whose record `tag { id: i32 }` has a finalizer that adds
/// its `id` as a digit to the global `log`. `run` gives the log after
/// `body`, its own statements, has run and every variable it binds has
/// ended.
fn with_a_finalizer(body: Vec<Statement>) -> Program {
    let tag = ValueType::Aggregate(TypeId(0));
    let writing = ValueType::Reference(TypeId(1));
    let assign = |n: &str, value: Expression| Statement::Assign {
        name: n.into(),
        value,
        span: Span::EMPTY,
    };
    Program {
        globals: vec![Global {
            name: "log".into(),
            value_type: I32,
            value: int(0, 32),
            span: Span::EMPTY,
            constant: false,
        }],
        functions: vec![
            function(
                "tag_new",
                &[("id", I32)],
                tag,
                vec![ret(e(ExpressionKind::Record {
                    value_type: tag,
                    fields: vec![("id".into(), name("id"))],
                }))],
            ),
            function(
                "tag_end",
                &[("t", writing)],
                ValueType::Unit,
                vec![assign(
                    "log",
                    add(
                        binary(BinaryOp::Multiply, name("log"), int(10, 32)),
                        reached_field("t", "id"),
                    ),
                )],
            ),
            function("body", &[], ValueType::Unit, body),
            function(
                "run",
                &[],
                I32,
                vec![
                    Statement::Evaluate {
                        value: call("body", vec![]),
                    },
                    ret(name("log")),
                ],
            ),
        ],
        types: vec![
            TypeDefinition::Record {
                name: "tag".into(),
                fields: vec![Field {
                    name: "id".into(),
                    value_type: I32,
                }],
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: tag,
                hold: Hold::Borrowed { mutable: true },
                nullable: false,
            },
        ],
        members: vec![
            member("tag_new", "new", MemberRole::Constructor),
            member("tag_end", "end", MemberRole::Finalizer),
        ],
        ..Program::default()
    }
}

/// A variable bound to a new `tag` with the `id` given.
fn tagged(n: &str, id: i64) -> Statement {
    bind(
        n,
        ValueType::Aggregate(TypeId(0)),
        call("tag_new", vec![int(id, 32)]),
    )
}

/// The finalizer of a record runs once for each variable that holds
/// one, where the variable ends: at the end of its scope, the last bound
/// first; when a `Return` leaves, after its value is computed; and when
/// a `Break` or `Continue` leaves an iteration. The evaluator and the
/// Rust, where it is `impl Drop`, run them in the same order.
#[test]
fn a_finalizer_runs_where_its_variable_ends() {
    let unit = || e(ExpressionKind::Literal(Literal::Unit));
    let less = |left, right| binary(BinaryOp::Less, left, right);
    let equal = |left, right| binary(BinaryOp::Equal, left, right);
    let cases: Vec<(&str, Vec<Statement>, i128)> = vec![
        // The last bound ends first; an inner scope ends before the
        // rest of the outer one runs.
        (
            "scopes",
            vec![
                tagged("a", 1),
                tagged("b", 2),
                Statement::If {
                    condition: less(int(0, 32), int(1, 32)),
                    then_body: vec![tagged("c", 3), tagged("d", 4)],
                    else_body: vec![],
                },
                tagged("f", 5),
            ],
            43521,
        ),
        // A return ends every scope it leaves, innermost first.
        (
            "returns",
            vec![
                tagged("a", 1),
                Statement::If {
                    condition: less(int(0, 32), int(1, 32)),
                    then_body: vec![tagged("b", 2), ret(unit())],
                    else_body: vec![],
                },
                tagged("c", 3),
            ],
            21,
        ),
        // Each iteration's variable ends with it, however it is left.
        (
            "loops",
            vec![
                bind("i", I32, int(0, 32)),
                tagged("a", 9),
                Statement::While {
                    condition: less(name("i"), int(8, 32)),
                    body: vec![
                        Statement::Assign {
                            name: "i".into(),
                            value: add(name("i"), int(1, 32)),
                            span: Span::EMPTY,
                        },
                        bind(
                            "t",
                            ValueType::Aggregate(TypeId(0)),
                            call("tag_new", vec![name("i")]),
                        ),
                        Statement::If {
                            condition: equal(name("i"), int(2, 32)),
                            then_body: vec![tagged("u", 7), Statement::Continue { label: None }],
                            else_body: vec![],
                        },
                        Statement::If {
                            condition: equal(name("i"), int(3, 32)),
                            then_body: vec![Statement::Break { label: None }],
                            else_body: vec![],
                        },
                    ],
                    label: None,
                },
            ],
            17239,
        ),
        // A variable in a scope inside may have the name of one
        // outside: each ends once, the inner one first, when a return
        // leaves both.
        (
            "shadowed_return",
            vec![
                tagged("x", 1),
                Statement::If {
                    condition: less(int(0, 32), int(1, 32)),
                    then_body: vec![tagged("x", 2), ret(unit())],
                    else_body: vec![],
                },
            ],
            21,
        ),
        // And when a jump out of a loop by its label leaves them.
        (
            "shadowed_exit",
            vec![
                tagged("x", 1),
                Statement::While {
                    condition: less(int(0, 32), int(1, 32)),
                    body: vec![
                        tagged("x", 2),
                        Statement::While {
                            condition: less(int(0, 32), int(1, 32)),
                            body: vec![
                                tagged("x", 3),
                                bind("y", I32, int(0, 32)),
                                Statement::Break {
                                    label: Some("outer".into()),
                                },
                            ],
                            label: None,
                        },
                    ],
                    label: Some("outer".into()),
                },
                tagged("y", 4),
            ],
            3241,
        ),
        // A variable whose type is not stated holds what its value
        // gives, called by name or through an address.
        (
            "unstated",
            vec![
                Statement::Let {
                    name: "a".into(),
                    value_type: None,
                    value: call("tag_new", vec![int(1, 32)]),
                    span: Span::EMPTY,
                },
                Statement::Let {
                    name: "b".into(),
                    value_type: None,
                    value: e(ExpressionKind::CallAddress {
                        address: Box::new(e(ExpressionKind::FunctionAddress {
                            name: "tag_new".into(),
                        })),
                        arguments: vec![int(2, 32)],
                        return_type: ValueType::Aggregate(TypeId(0)),
                    }),
                    span: Span::EMPTY,
                },
            ],
            21,
        ),
    ];
    for (case, body, expected) in cases {
        let program = with_a_finalizer(body);
        // Simplifying leaves a variable that is only ended where it is.
        let mut simplified = program.clone();
        simplified.simplify();
        simplified
            .check()
            .unwrap_or_else(|e| panic!("{case} checks simplified: {e:?}"));
        assert_eq!(evaluated(&simplified), expected, "{case} simplified");
        program
            .check()
            .unwrap_or_else(|e| panic!("{case} checks: {e:?}"));
        assert_eq!(evaluated(&program), expected, "{case}");
        let (status, main) = compiled(&program, &format!("finalizer_{case}"));
        assert_eq!(
            i128::from(status),
            expected.rem_euclid(256),
            "{case}: {main}"
        );
        for expected in [
            "pub struct tag { pub id : i32 } impl tag {",
            "fn new ( mut id : i32 ) -> tag",
            "impl core :: ops :: Drop for tag { fn drop ( & mut self ) { self . end ( ) ; } }",
        ] {
            assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
        }
        assert!(!main.contains("derive"), "{main}");
    }
}

/// The destructor called on the variable `n`, as a frontend that writes
/// out where values end calls it.
fn ended(n: &str) -> Statement {
    Statement::Evaluate {
        value: call(
            "tag_end",
            vec![lend(n, vec![], ValueType::Reference(TypeId(1)))],
        ),
    }
}

/// A method the program calls on each variable of a record where the
/// variable ends, stated as its destructor, is made the record's
/// finalizer and the calls are no longer written: the program runs the
/// same, and in Rust it is `impl Drop`. A destructor called anywhere
/// else stays a method the program calls.
#[test]
fn a_destructor_called_where_values_end_is_a_finalizer() {
    let unit = || e(ExpressionKind::Literal(Literal::Unit));
    let less = |left, right| binary(BinaryOp::Less, left, right);
    let stated = |body: Vec<Statement>| {
        let mut program = with_a_finalizer(body);
        program.members[1].role = MemberRole::Destructor;
        program.check().expect("checks");
        program
    };
    let mut program = stated(vec![
        tagged("a", 1),
        Statement::If {
            condition: less(int(0, 32), int(1, 32)),
            then_body: vec![
                tagged("b", 2),
                bind("kept", I32, int(0, 32)),
                ended("b"),
                ended("a"),
                ret(unit()),
            ],
            else_body: vec![],
        },
        Statement::While {
            condition: less(int(0, 32), int(1, 32)),
            body: vec![tagged("c", 3), ended("c"), Statement::Break { label: None }],
            label: None,
        },
        ended("a"),
    ]);
    assert_eq!(evaluated(&program), 21);
    let (status, main) = compiled(&program, "destructor_called");
    assert_eq!(status, 21, "{main}");
    assert!(
        main.contains("b . end ( ) ; a . end ( ) ; return ;"),
        "{main}"
    );
    assert!(!main.contains("impl core :: ops :: Drop"), "{main}");

    program.finalize();
    program.check().expect("checks with a finalizer");
    assert_eq!(program.members[1].role, MemberRole::Finalizer);
    assert_eq!(evaluated(&program), 21);
    let (status, main) = compiled(&program, "destructor_finalizer");
    assert_eq!(status, 21, "{main}");
    assert!(
        main.contains(
            "impl core :: ops :: Drop for tag { fn drop ( & mut self ) { self . end ( ) ; } }"
        ),
        "{main}"
    );
    assert_eq!(main.matches(". end ( )").count(), 1, "{main}");

    // Ended before a later variable is bound, ended twice, not ended,
    // or not the last bound first: as stated.
    let kept: Vec<(&str, Vec<Statement>, i128)> = vec![
        (
            "early",
            vec![tagged("a", 1), ended("a"), tagged("c", 3), ended("c")],
            13,
        ),
        ("twice", vec![tagged("a", 1), ended("a"), ended("a")], 11),
        ("never", vec![tagged("a", 1)], 0),
        (
            "order",
            vec![tagged("a", 1), tagged("c", 3), ended("a"), ended("c")],
            13,
        ),
    ];
    for (case, body, expected) in kept {
        let mut program = stated(body);
        let before = program.clone();
        program.finalize();
        assert_eq!(program, before, "{case}");
        assert_eq!(evaluated(&program), expected, "{case}");
        let (status, main) = compiled(&program, &format!("destructor_{case}"));
        assert_eq!(i128::from(status), expected, "{case}: {main}");
        assert!(!main.contains("impl core :: ops :: Drop"), "{case}: {main}");
    }
}

/// A destructor stays a method the program calls, and the program is as
/// it was, where its record or its calls lack what `finalize` asks: a
/// function that holds the record binds a name twice; the destructor is
/// named where it is not called, or called in the top-level body; it
/// takes a second parameter, or a borrow that may reach nothing; a
/// `return` computes its value after the call; a variable a `return`
/// gives is borrowed.
#[test]
fn a_destructor_stays_called_where_finalize_finds_what_it_asks_for_missing() {
    let less = |left, right| binary(BinaryOp::Less, left, right);
    let stated = |body: Vec<Statement>| {
        let mut program = with_a_finalizer(body);
        program.members[1].role = MemberRole::Destructor;
        program
    };
    // `body` gives a number, which `run` gives.
    let returning = |body: Vec<Statement>| {
        let mut program = stated(body);
        program.functions[2].return_type = I32;
        program.functions[3].body = vec![ret(call("body", vec![]))];
        program
    };
    let rebound = stated(vec![
        tagged("a", 1),
        Statement::If {
            condition: less(int(0, 32), int(1, 32)),
            then_body: vec![tagged("a", 2), ended("a")],
            else_body: vec![],
        },
        ended("a"),
    ]);
    let named = stated(vec![
        tagged("a", 1),
        bind(
            "f",
            POINTER,
            e(ExpressionKind::FunctionAddress {
                name: "tag_end".into(),
            }),
        ),
        ended("a"),
    ]);
    let mut outside = stated(vec![tagged("a", 1), ended("a")]);
    outside.body = vec![tagged("t", 5), ended("t")];
    let mut second = stated(vec![
        tagged("a", 1),
        Statement::Evaluate {
            value: call(
                "tag_end",
                vec![
                    lend("a", vec![], ValueType::Reference(TypeId(1))),
                    int(0, 32),
                ],
            ),
        },
    ]);
    second.functions[1]
        .parameters
        .push(Parameter::new("k", I32, Span::EMPTY));
    let mut nullable = stated(vec![tagged("a", 1), ended("a")]);
    if let TypeDefinition::Access { nullable, .. } = &mut nullable.types[1] {
        *nullable = true;
    }
    let computed = returning(vec![
        tagged("a", 1),
        ended("a"),
        ret(add(name("log"), int(0, 32))),
    ]);
    let reads_i32 = ValueType::Reference(TypeId(2));
    let mut borrowed = returning(vec![
        bind("n", I32, int(7, 32)),
        bind("r", reads_i32, lend("n", vec![], reads_i32)),
        tagged("a", 1),
        ended("a"),
        ret(name("n")),
    ]);
    borrowed.types.push(TypeDefinition::Access {
        target: I32,
        hold: Hold::Borrowed { mutable: false },
        nullable: false,
    });
    for (case, mut program, expected) in [
        ("rebound", rebound, 21),
        ("named", named, 1),
        ("outside", outside, 51),
        ("second", second, 1),
        ("nullable", nullable, 1),
        ("computed", computed, 1),
        ("borrowed", borrowed, 7),
    ] {
        program
            .check()
            .unwrap_or_else(|e| panic!("{case} checks: {e:?}"));
        let before = program.clone();
        program.finalize();
        assert_eq!(program, before, "{case}");
        assert_eq!(evaluated(&program), expected, "{case}");
    }
}

/// A `break` to an outer loop that leaves two scopes, each variable of
/// which is ended before it, leaves them as a finalizer would: the
/// destructor is made the finalizer, and the program runs the same.
#[test]
fn a_destructor_ended_before_a_break_that_leaves_two_scopes_is_a_finalizer() {
    let less = |left, right| binary(BinaryOp::Less, left, right);
    let mut program = with_a_finalizer(vec![Statement::While {
        condition: less(int(0, 32), int(1, 32)),
        body: vec![
            tagged("a", 1),
            Statement::While {
                condition: less(int(0, 32), int(1, 32)),
                body: vec![
                    tagged("b", 2),
                    ended("b"),
                    ended("a"),
                    Statement::Break {
                        label: Some("outer".into()),
                    },
                ],
                label: None,
            },
            ended("a"),
        ],
        label: Some("outer".into()),
    }]);
    program.members[1].role = MemberRole::Destructor;
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 21);
    program.finalize();
    assert_eq!(program.members[1].role, MemberRole::Finalizer);
    program.check().expect("checks with the finalizer");
    assert_eq!(evaluated(&program), 21);
    let (status, main) = compiled(&program, "destructor_outer_break");
    assert_eq!(status, 21, "{main}");
    assert_eq!(main.matches(". end ( )").count(), 1, "{main}");
}

/// A finalizer may take a borrow of its record that only reads: the
/// checker holds it to one that always reaches a value and gives
/// nothing, and the program runs the same in Rust. One that may reach
/// nothing is refused.
#[test]
fn a_finalizer_that_only_reads_its_record_checks() {
    let mut program = with_a_finalizer(vec![tagged("a", 3)]);
    if let TypeDefinition::Access { hold, .. } = &mut program.types[1] {
        *hold = Hold::Borrowed { mutable: false };
    }
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 3);
    let (status, main) = compiled(&program, "finalizer_reads");
    assert_eq!(status, 3, "{main}");
    if let TypeDefinition::Access { nullable, .. } = &mut program.types[1] {
        *nullable = true;
    }
    let errors = program.check().expect_err("refused");
    assert!(
        errors.iter().any(|e| e.message
            == "a finalizer takes one borrow of its record, which reaches one, and gives nothing"),
        "{errors:?}"
    );
}

/// A destructor stays called where a finalizer in its place would run
/// at another time: before a `return` that gives what the destructor
/// may change, and where a variable with a finalizer already, bound
/// later, would then end first. Destructors that are finalizers' once
/// another is one become so too.
#[test]
fn a_destructor_stays_called_where_a_finalizer_would_run_later() {
    let tag = ValueType::Aggregate(TypeId(0));
    let mark = ValueType::Aggregate(TypeId(2));
    // `body` gives a number, which `run` gives.
    let returning = |body: Vec<Statement>| {
        let mut program = with_a_finalizer(body);
        program.members[1].role = MemberRole::Destructor;
        program.functions[2].return_type = I32;
        program.functions[3].body = vec![ret(call("body", vec![]))];
        program.check().expect("checks");
        program
    };
    for (case, body, expected) in [
        // The global the destructor writes.
        (
            "global",
            vec![tagged("a", 1), ended("a"), ret(name("log"))],
            1,
        ),
        // The global, where a variable of the function has its name in
        // a scope the `return` is not in: bound in a branch before it,
        // or after it.
        (
            "hidden_before",
            vec![
                tagged("a", 1),
                Statement::If {
                    condition: binary(BinaryOp::Less, int(0, 32), int(1, 32)),
                    then_body: vec![bind("log", I32, int(5, 32))],
                    else_body: vec![],
                },
                ended("a"),
                ret(name("log")),
            ],
            1,
        ),
        (
            "hidden_after",
            vec![
                tagged("a", 1),
                Statement::If {
                    condition: binary(BinaryOp::Less, int(0, 32), int(1, 32)),
                    then_body: vec![ended("a"), ret(name("log"))],
                    else_body: vec![],
                },
                bind("log", I32, int(5, 32)),
                ended("a"),
                ret(int(0, 32)),
            ],
            1,
        ),
        // A variable whose address is taken.
        (
            "addressed",
            vec![
                bind("n", I32, int(7, 32)),
                bind("p", POINTER, address("n")),
                tagged("a", 1),
                ended("a"),
                ret(name("n")),
            ],
            7,
        ),
    ] {
        let mut program = returning(body);
        let before = program.clone();
        program.finalize();
        assert_eq!(program, before, "{case}");
        assert_eq!(evaluated(&program), expected, "{case}");
        let (status, main) = compiled(&program, &format!("destructor_returns_{case}"));
        assert_eq!(i128::from(status), expected, "{case}: {main}");
    }
    // A variable of the function nothing else reaches is given as it is.
    let mut program = returning(vec![
        bind("n", I32, int(7, 32)),
        tagged("a", 1),
        ended("a"),
        ret(name("n")),
    ]);
    program.finalize();
    assert_eq!(program.members[1].role, MemberRole::Finalizer);
    assert_eq!(evaluated(&program), 7);

    // A second record, `mark`, ended as `tag` is.
    let with_marks = |body: Vec<Statement>, tag_role: MemberRole| {
        let mut program = with_a_finalizer(body);
        program.members[1].role = tag_role;
        program.types.push(TypeDefinition::Record {
            name: "mark".into(),
            fields: vec![Field {
                name: "id".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        });
        program.types.push(TypeDefinition::Access {
            target: mark,
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        });
        let mut end = program.functions[1].clone();
        end.name = "mark_end".into();
        end.parameters[0].value_type = ValueType::Reference(TypeId(3));
        program.functions.push(end);
        program.members.push(Member {
            of: TypeId(2),
            function: "mark_end".into(),
            name: "end".into(),
            role: MemberRole::Destructor,
        });
        program.check().expect("checks");
        program
    };
    let marked = |n: &str, id: i64| {
        bind(
            n,
            mark,
            e(ExpressionKind::Record {
                value_type: mark,
                fields: vec![("id".into(), int(id, 32))],
            }),
        )
    };
    let mark_ended = |n: &str| Statement::Evaluate {
        value: call(
            "mark_end",
            vec![lend(n, vec![], ValueType::Reference(TypeId(3)))],
        ),
    };
    let roles = |program: &Program| (program.members[1].role, program.members[2].role);
    use MemberRole::{Destructor, Finalizer};
    let _ = tag;
    for (case, body, tag_role, expected, after) in [
        // `b`, bound later, has a finalizer: it would end before `a`.
        (
            "later",
            vec![marked("a", 1), tagged("b", 2), mark_ended("a")],
            Finalizer,
            12,
            (Finalizer, Destructor),
        ),
        // Bound earlier, it ends after `a` either way.
        (
            "earlier",
            vec![tagged("b", 2), marked("a", 1), mark_ended("a")],
            Finalizer,
            12,
            (Finalizer, Finalizer),
        ),
        // `tag`'s is a finalizer's once `mark`'s, called after it, is.
        (
            "nested",
            vec![marked("a", 1), tagged("b", 2), ended("b"), mark_ended("a")],
            Destructor,
            21,
            (Finalizer, Finalizer),
        ),
        // Ended in the order they were bound: only the last is.
        (
            "crossed",
            vec![marked("a", 1), tagged("b", 2), mark_ended("a"), ended("b")],
            Destructor,
            12,
            (Finalizer, Destructor),
        ),
    ] {
        let mut program = with_marks(body, tag_role);
        assert_eq!(evaluated(&program), expected, "{case} as stated");
        program.finalize();
        program
            .check()
            .unwrap_or_else(|e| panic!("{case} checks: {e:?}"));
        assert_eq!(roles(&program), after, "{case}");
        assert_eq!(evaluated(&program), expected, "{case}");
        let (status, main) = compiled(&program, &format!("destructor_order_{case}"));
        assert_eq!(i128::from(status), expected, "{case}: {main}");
    }
}

/// Two destructors each called where values end, whose records'
/// variables one function binds in one order and another in the other,
/// stay called, both: each is tried while the other is still called, and
/// the other's call then ends the block, where a finalizer of the one
/// would run after it. Without the second function, both are made
/// finalizers, the one called last first. The program is as it was, and
/// runs the same.
#[test]
fn destructors_of_records_bound_in_both_orders_stay_called() {
    let mark = ValueType::Aggregate(TypeId(2));
    let mark_writing = ValueType::Reference(TypeId(3));
    let marked = |n: &str, id: i64| {
        bind(
            n,
            mark,
            e(ExpressionKind::Record {
                value_type: mark,
                fields: vec![("id".into(), int(id, 32))],
            }),
        )
    };
    let mark_ended = |n: &str| Statement::Evaluate {
        value: call("mark_end", vec![lend(n, vec![], mark_writing)]),
    };
    let stated = |both: bool| {
        let mut program = with_a_finalizer(vec![
            tagged("a", 1),
            marked("b", 2),
            mark_ended("b"),
            ended("a"),
        ]);
        program.members[1].role = MemberRole::Destructor;
        program.types.extend([
            TypeDefinition::Record {
                name: "mark".into(),
                fields: vec![Field {
                    name: "id".into(),
                    value_type: I32,
                }],
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: mark,
                hold: Hold::Borrowed { mutable: true },
                nullable: false,
            },
        ]);
        let mut end = program.functions[1].clone();
        end.name = "mark_end".into();
        end.parameters[0].value_type = mark_writing;
        program.functions.push(end);
        program.members.push(Member {
            of: TypeId(2),
            function: "mark_end".into(),
            name: "end".into(),
            role: MemberRole::Destructor,
        });
        if both {
            program.functions.push(function(
                "other",
                &[],
                ValueType::Unit,
                vec![marked("c", 3), tagged("d", 4), ended("d"), mark_ended("c")],
            ));
            program.functions[3].body.insert(
                1,
                Statement::Evaluate {
                    value: call("other", vec![]),
                },
            );
        }
        program.check().expect("checks");
        program
    };
    let mut program = stated(true);
    let before = program.clone();
    assert_eq!(evaluated(&program), 2143);
    program.finalize();
    assert_eq!(program, before);
    let mut program = stated(false);
    assert_eq!(evaluated(&program), 21);
    program.finalize();
    let roles: Vec<MemberRole> = program.members[1..].iter().map(|m| m.role).collect();
    assert_eq!(roles, [MemberRole::Finalizer, MemberRole::Finalizer]);
    program.check().expect("checks with the finalizers");
    assert_eq!(evaluated(&program), 21);
}

/// A destructor stays called where a variable bound after a variable of
/// its record, in a scope still open where that one ends, has its
/// address taken: the destructor may read it through the address, and
/// as a finalizer it would run once that variable has ended. Bound
/// before, the variable outlives the record's, and the destructor is a
/// finalizer.
#[test]
fn a_destructor_that_may_reach_a_later_variable_stays_called() {
    let set_seen = |from: &str| Statement::Set {
        place: Place {
            root: "w".into(),
            path: vec![Projection::Field("seen".into())],
        },
        value: address(from),
        span: Span::EMPTY,
    };
    let assign = |n: &str, value: Expression| Statement::Assign {
        name: n.into(),
        value,
        span: Span::EMPTY,
    };
    let watching = |body: Vec<Statement>| {
        let mut program = with_a_finalizer(body);
        program.members[1].role = MemberRole::Destructor;
        let TypeDefinition::Record { fields, .. } = &mut program.types[0] else {
            panic!("a record");
        };
        fields.push(Field {
            name: "seen".into(),
            value_type: POINTER,
        });
        // The destructor reads what the address it holds reaches.
        program.functions[1].body = vec![assign(
            "log",
            add(
                binary(BinaryOp::Multiply, name("log"), int(10, 32)),
                load(
                    I32,
                    e(ExpressionKind::Field {
                        value: Box::new(e(ExpressionKind::Target {
                            reference: Box::new(name("t")),
                        })),
                        field: "seen".into(),
                    }),
                ),
            ),
        )];
        program.check().expect("checks");
        program
    };
    let mut later = watching(vec![
        tagged("w", 1),
        bind("v", I32, int(5, 32)),
        set_seen("v"),
        assign("v", int(7, 32)),
        ended("w"),
    ]);
    assert_eq!(evaluated(&later), 7);
    let before = later.clone();
    later.finalize();
    assert_eq!(later, before);
    let (status, main) = compiled(&later, "destructor_reaches_later");
    assert_eq!(status, 7, "{main}");

    let mut earlier = watching(vec![
        bind("v", I32, int(5, 32)),
        tagged("w", 1),
        set_seen("v"),
        assign("v", int(7, 32)),
        ended("w"),
    ]);
    assert_eq!(evaluated(&earlier), 7);
    earlier.finalize();
    earlier.check().expect("checks with a finalizer");
    assert_eq!(earlier.members[1].role, MemberRole::Finalizer);
    assert_eq!(evaluated(&earlier), 7);
    let (status, main) = compiled(&earlier, "destructor_reaches_earlier");
    assert_eq!(status, 7, "{main}");
}

/// Destructors called one inside another are all finalizers', however
/// the members are ordered: here each is one only once the one called
/// after it is, and the members state them in the order that finds one
/// each time through. A destructor called somewhere else stays one.
#[test]
fn destructors_called_one_inside_another_are_all_finalizers() {
    const RECORDS: u32 = 12;
    let record = |i: u32| ValueType::Aggregate(TypeId(2 * i));
    let borrow = |i: u32| ValueType::Reference(TypeId(2 * i + 1));
    let assign = |value: Expression| Statement::Assign {
        name: "log".into(),
        value,
        span: Span::EMPTY,
    };
    let made = |i: u32| {
        bind(
            &format!("v{i}"),
            record(i),
            e(ExpressionKind::Record {
                value_type: record(i),
                fields: vec![("id".into(), int(i64::from(i % 3), 32))],
            }),
        )
    };
    let end = |i: u32| Statement::Evaluate {
        value: call(
            &format!("end_{i}"),
            vec![lend(&format!("v{i}"), vec![], borrow(i))],
        ),
    };
    let mut program = Program {
        globals: vec![Global {
            name: "log".into(),
            value_type: I32,
            value: int(0, 32),
            span: Span::EMPTY,
            constant: false,
        }],
        ..Program::default()
    };
    // One more record than is ended in order: the last is ended early.
    for i in 0..=RECORDS {
        program.types.push(TypeDefinition::Record {
            name: format!("r{i}"),
            fields: vec![Field {
                name: "id".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        });
        program.types.push(TypeDefinition::Access {
            target: record(i),
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        });
        program.functions.push(function(
            &format!("end_{i}"),
            &[("t", borrow(i))],
            ValueType::Unit,
            vec![assign(add(
                binary(BinaryOp::Multiply, name("log"), int(3, 32)),
                reached_field("t", "id"),
            ))],
        ));
    }
    let mut body: Vec<Statement> = (0..=RECORDS).map(made).collect();
    body.push(end(RECORDS));
    body.push(assign(add(name("log"), int(1, 32))));
    body.extend((0..RECORDS).rev().map(end));
    program
        .functions
        .push(function("body", &[], ValueType::Unit, body));
    program.functions.push(function(
        "run",
        &[],
        I32,
        vec![
            Statement::Evaluate {
                value: call("body", vec![]),
            },
            ret(name("log")),
        ],
    ));
    // The first ended is the first stated: the last to be a finalizer's.
    for i in (0..=RECORDS).rev() {
        program.members.push(Member {
            of: TypeId(2 * i),
            function: format!("end_{i}"),
            name: "end".into(),
            role: MemberRole::Destructor,
        });
    }
    program.check().expect("checks");
    let expected = evaluated(&program);
    program.finalize();
    program.check().expect("checks with finalizers");
    for member in &program.members {
        let expected = if member.function == format!("end_{RECORDS}") {
            MemberRole::Destructor
        } else {
            MemberRole::Finalizer
        };
        assert_eq!(member.role, expected, "{}", member.function);
    }
    let body = &program.functions[RECORDS as usize + 1].body;
    assert_eq!(body.len(), RECORDS as usize + 3, "{body:?}");
    assert_eq!(evaluated(&program), expected);
}

/// A destructor called as a finalizer runs, of a record that is also a
/// part of another, is no finalizer's: the program would not check. The
/// functions changed for it are put back as they were, and the others
/// are made finalizers' one at a time, each only if the program then
/// checks: the one called after it is, the one called before it is not.
#[test]
fn a_destructor_of_a_record_held_as_a_part_stays_one() {
    let record = |i: u32| ValueType::Aggregate(TypeId(2 * i));
    let borrow = |i: u32| ValueType::Reference(TypeId(2 * i + 1));
    let made = |i: u32| {
        bind(
            &format!("v{i}"),
            record(i),
            e(ExpressionKind::Record {
                value_type: record(i),
                fields: vec![("id".into(), int(i64::from(i) + 1, 32))],
            }),
        )
    };
    let end = |i: u32| Statement::Evaluate {
        value: call(
            &format!("end_{i}"),
            vec![lend(&format!("v{i}"), vec![], borrow(i))],
        ),
    };
    let mut program = Program {
        globals: vec![Global {
            name: "log".into(),
            value_type: I32,
            value: int(0, 32),
            span: Span::EMPTY,
            constant: false,
        }],
        ..Program::default()
    };
    for i in 0..3 {
        program.types.push(TypeDefinition::Record {
            name: format!("r{i}"),
            fields: vec![Field {
                name: "id".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        });
        program.types.push(TypeDefinition::Access {
            target: record(i),
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        });
        program.functions.push(function(
            &format!("end_{i}"),
            &[("t", borrow(i))],
            ValueType::Unit,
            vec![Statement::Assign {
                name: "log".into(),
                value: add(
                    binary(BinaryOp::Multiply, name("log"), int(10, 32)),
                    reached_field("t", "id"),
                ),
                span: Span::EMPTY,
            }],
        ));
    }
    // The second record is a part of this one.
    program.types.push(TypeDefinition::Record {
        name: "pair".into(),
        fields: vec![Field {
            name: "held".into(),
            value_type: record(1),
        }],
        overlapping: false,
        span: Span::EMPTY,
    });
    // Each ended where a finalizer would run, the last bound first.
    let mut body: Vec<Statement> = (0..3).map(made).collect();
    body.extend((0..3).rev().map(end));
    program
        .functions
        .push(function("body", &[], ValueType::Unit, body));
    // Another function that ends the second and the first.
    program.functions.push(function(
        "other",
        &[],
        ValueType::Unit,
        vec![made(0), made(1), end(1), end(0)],
    ));
    program.functions.push(function(
        "run",
        &[],
        I32,
        vec![
            Statement::Evaluate {
                value: call("body", vec![]),
            },
            Statement::Evaluate {
                value: call("other", vec![]),
            },
            ret(name("log")),
        ],
    ));
    for i in 0..3 {
        program.members.push(Member {
            of: TypeId(2 * i),
            function: format!("end_{i}"),
            name: "end".into(),
            role: MemberRole::Destructor,
        });
    }
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 32_121);

    // With every one a finalizer the program does not check, for the
    // second: what was changed for all three is put back.
    let mut all = program.clone();
    for member in &mut all.members {
        member.role = MemberRole::Finalizer;
    }
    all.functions[3].body.truncate(3);
    all.functions[4].body.truncate(2);
    assert!(all.check().is_err());

    // Only the first is one: its calls, the last of each function, are
    // gone and every other statement is as it was.
    let mut expected = program.clone();
    expected.members[0].role = MemberRole::Finalizer;
    expected.functions[3].body.pop();
    expected.functions[4].body.pop();
    program.finalize();
    assert_eq!(program, expected);
    program.check().expect("checks with the finalizer");
    assert_eq!(evaluated(&program), 32_121);
}

/// Records each with a destructor called where its variable ends, as
/// many as `count`: `end_i` adds the id of what it is given to `log`, and
/// `hold_i` binds a variable of `r_i` and ends it. `run` calls each
/// `hold_i` and gives `log`.
fn records_ended(count: u32) -> Program {
    let record = |i: u32| ValueType::Aggregate(TypeId(2 * i));
    let borrow = |i: u32| ValueType::Reference(TypeId(2 * i + 1));
    let mut program = Program {
        globals: vec![Global {
            name: "log".into(),
            value_type: I32,
            value: int(0, 32),
            span: Span::EMPTY,
            constant: false,
        }],
        ..Program::default()
    };
    let mut run = vec![];
    for i in 0..count {
        program.types.push(TypeDefinition::Record {
            name: format!("r{i}"),
            fields: vec![Field {
                name: "id".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        });
        program.types.push(TypeDefinition::Access {
            target: record(i),
            hold: Hold::Borrowed { mutable: true },
            nullable: false,
        });
        program.functions.push(function(
            &format!("end_{i}"),
            &[("t", borrow(i))],
            ValueType::Unit,
            vec![Statement::Assign {
                name: "log".into(),
                value: add(name("log"), reached_field("t", "id")),
                span: Span::EMPTY,
            }],
        ));
        program.functions.push(function(
            &format!("hold_{i}"),
            &[],
            ValueType::Unit,
            vec![
                bind(
                    "v",
                    record(i),
                    e(ExpressionKind::Record {
                        value_type: record(i),
                        fields: vec![("id".into(), int(i64::from(i) + 1, 32))],
                    }),
                ),
                Statement::Evaluate {
                    value: call(&format!("end_{i}"), vec![lend("v", vec![], borrow(i))]),
                },
            ],
        ));
        program.members.push(Member {
            of: TypeId(2 * i),
            function: format!("end_{i}"),
            name: "end".into(),
            role: MemberRole::Destructor,
        });
        run.push(Statement::Evaluate {
            value: call(&format!("hold_{i}"), vec![]),
        });
    }
    run.push(ret(name("log")));
    program.functions.push(function("run", &[], I32, run));
    program
}

/// [`records_ended`] with `count` records, of which what the check holds
/// a finalizer to that the records' types and the values made of them
/// show is to decline three: the first is a global's type, the second
/// is held where a label is, and a value of the third is made and read,
/// and not bound.
fn records_screened(count: u32) -> Program {
    let mut program = records_ended(count);
    // The first record is a global's type.
    program.globals.push(Global {
        name: "kept".into(),
        value_type: ValueType::Aggregate(TypeId(0)),
        value: e(ExpressionKind::Zero(ValueType::Aggregate(TypeId(0)))),
        span: Span::EMPTY,
        constant: false,
    });
    // The second is held where a label is.
    let hold_1 = program
        .functions
        .iter_mut()
        .find(|f| f.name == "hold_1")
        .unwrap();
    hold_1.body.insert(0, Statement::Label { name: "l".into() });
    // A value of the third is made and read, and not bound.
    let hold_2 = program
        .functions
        .iter_mut()
        .find(|f| f.name == "hold_2")
        .unwrap();
    hold_2.body.insert(
        0,
        Statement::Evaluate {
            value: e(ExpressionKind::Field {
                value: Box::new(e(ExpressionKind::Zero(ValueType::Aggregate(TypeId(4))))),
                field: "id".into(),
            }),
        },
    );
    program.check().expect("checks");
    program
}

/// What the check holds a finalizer to that the records' types and the
/// values made of them show is declined before the program is checked:
/// a record that is a global's type, one held by a function with a label,
/// and one a value of which is made and not bound. The others are made
/// finalizers with the program checked twice in all, not once for each:
/// finalizing four times as many records takes less than eight times as
/// long, where a check for each would take sixteen. Each size is timed
/// as the least of three runs, the two sizes in turn, as a pause of the
/// machine lengthens a run and never shortens one.
#[test]
fn what_the_check_refuses_of_a_finalizer_is_declined_before_it() {
    const COUNT: u32 = 400;
    let mut program = records_screened(COUNT);
    let before = evaluated(&program);
    assert_eq!(before, i128::from(COUNT * (COUNT + 1) / 2));
    program.finalize();
    let roles: Vec<MemberRole> = program.members.iter().map(|m| m.role).collect();
    assert_eq!(&roles[..3], &[MemberRole::Destructor; 3]);
    assert!(roles[3..].iter().all(|r| *r == MemberRole::Finalizer));
    program.check().expect("checks with the finalizers");
    assert_eq!(evaluated(&program), before);
    let finalizing = |program: &Program| {
        let mut program = program.clone();
        let started = std::time::Instant::now();
        program.finalize();
        started.elapsed()
    };
    let (few, many) = (records_screened(COUNT / 4), records_screened(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(finalizing(&few));
        least_many = least_many.min(finalizing(&many));
    }
    assert!(
        least_many < least_few * 8,
        "finalizing 400 records took {least_many:?}, 100 {least_few:?}"
    );
}

/// A program that does not check is left as it is: a function listed as
/// a member twice, a method of one record and the destructor of another,
/// keeps both roles.
#[test]
fn a_program_that_does_not_check_has_no_destructor_made_a_finalizer() {
    let mut program = records_ended(2);
    program.members.insert(
        0,
        Member {
            of: TypeId(0),
            function: "end_1".into(),
            name: "also".into(),
            role: MemberRole::Method,
        },
    );
    assert!(program.check().is_err());
    let before = program.clone();
    program.finalize();
    assert_eq!(program, before);
}

/// `count` records, each with an `id` and a method that reads it, and a
/// record `w` that holds one of each. `run` adds up, for each record `w`
/// holds, the `id` of that field of a zero of `w`.
fn zeroed_often(count: u32) -> Program {
    let record = |i: u32| ValueType::Aggregate(TypeId(2 * i));
    let borrow = |i: u32| ValueType::Reference(TypeId(2 * i + 1));
    let whole = ValueType::Aggregate(TypeId(2 * count));
    let mut program = Program::default();
    let mut fields = vec![];
    let mut run = vec![bind("s", I32, int(0, 32))];
    for i in 0..count {
        program.types.push(TypeDefinition::Record {
            name: format!("r{i}"),
            fields: vec![Field {
                name: "id".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        });
        program.types.push(TypeDefinition::Access {
            target: record(i),
            hold: Hold::Borrowed { mutable: false },
            nullable: false,
        });
        fields.push(Field {
            name: format!("f{i}"),
            value_type: record(i),
        });
        program.functions.push(function(
            &format!("get_{i}"),
            &[("t", borrow(i))],
            I32,
            vec![ret(reached_field("t", "id"))],
        ));
        program.members.push(Member {
            of: TypeId(2 * i),
            function: format!("get_{i}"),
            name: "get".into(),
            role: MemberRole::Method,
        });
        let field = e(ExpressionKind::Field {
            value: Box::new(e(ExpressionKind::Zero(whole))),
            field: format!("f{i}"),
        });
        run.push(Statement::Assign {
            name: "s".into(),
            value: add(
                name("s"),
                e(ExpressionKind::Field {
                    value: Box::new(field),
                    field: "id".into(),
                }),
            ),
            span: Span::EMPTY,
        });
    }
    program.types.push(TypeDefinition::Record {
        name: "w".into(),
        fields,
        overlapping: false,
        span: Span::EMPTY,
    });
    run.push(ret(name("s")));
    program.functions.push(function("run", &[], I32, run));
    program
}

/// Whether a record has members or a finalizer, and whether a value of a
/// type holds an owner, are found where the program is written in Rust
/// from what is read of its members and types once, not by a scan of
/// every member for each record written, for each zero and for each
/// record a zero holds; and a zero that is not written out field by
/// field is not written so first only to be dropped. With 100 and with
/// 400 records, each with a member, held by one record a zero of which
/// is written once for each, writing four times as many takes less than
/// eight times as long, where it took twelve, and eleven with the scans
/// gone but each zero still written out. Each size is timed as the
/// least of three runs, the two sizes in turn.
#[test]
fn records_with_members_held_by_a_zero_written_often_are_written_in_time_near_linear_in_them() {
    let program = zeroed_often(3);
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 0);
    let (status, main) = compiled(&program, "zeroed_often");
    assert_eq!(status, 0, "{main}");
    assert!(main.contains("impl r2 {"), "{main}");
    let writing = |program: &Program| {
        let started = std::time::Instant::now();
        let tree = uast_rustgen::compile_program(program, &HashSet::new(), Some("run"), "zeroed")
            .unwrap_or_else(|e| panic!("{e}"));
        let took = started.elapsed();
        std::hint::black_box(tree);
        took
    };
    let (few, many) = (zeroed_often(100), zeroed_often(400));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(writing(&few));
        least_many = least_many.min(writing(&many));
    }
    assert!(
        least_many < least_few * 8,
        "writing 400 records took {least_many:?}, 100 {least_few:?}"
    );
}

/// A constructor made of an initializer moves the variable it filled
/// out to its caller where the record has a finalizer, which runs once,
/// for the caller's variable.
#[test]
fn a_constructor_moves_out_a_value_with_a_finalizer() {
    let tag = ValueType::Aggregate(TypeId(0));
    let writing = ValueType::Reference(TypeId(1));
    let fill = |n: &str, id: i64| Statement::Evaluate {
        value: call("tag_init", vec![lend(n, vec![], writing), int(id, 32)]),
    };
    let mut program = with_a_finalizer(vec![
        bind("a", tag, e(ExpressionKind::Zero(tag))),
        fill("a", 4),
        bind("b", tag, e(ExpressionKind::Zero(tag))),
        fill("b", 2),
    ]);
    program.functions.push(function(
        "tag_init",
        &[("t", writing), ("id", I32)],
        ValueType::Unit,
        vec![Statement::Set {
            place: Place {
                root: "t".into(),
                path: vec![Projection::Target, Projection::Field("id".into())],
            },
            value: name("id"),
            span: Span::EMPTY,
        }],
    ));
    program
        .members
        .push(member("tag_init", "init", MemberRole::Initializer));
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 24);
    program.construct();
    program.check().expect("checks with constructors");
    assert_eq!(evaluated(&program), 24);
    let (status, main) = compiled(&program, "constructor_moves");
    assert_eq!(status, 24, "{main}");
    for expected in [
        "fn new_2 ( mut id : i32 ) -> tag { let mut made : tag = tag { id : 0i32 } ; \
         made . init ( id ) ; return made ; }",
        "let mut a : tag = tag :: new_2 ( 4i32 ) ; let mut b : tag = tag :: new_2 ( 2i32 ) ;",
        "impl core :: ops :: Drop for tag",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    // A value with a finalizer is moved out nowhere else.
    let mut moved = with_a_finalizer(vec![
        tagged("a", 1),
        bind(
            "b",
            tag,
            e(ExpressionKind::Move {
                place: Place {
                    root: "a".into(),
                    path: vec![],
                },
            }),
        ),
    ]);
    moved.functions[2].return_type = ValueType::Unit;
    assert!(moved.check().is_err());

    // What a `return` moves out is the innermost variable of its name:
    // an owner bound inside the scope of a variable with a finalizer of
    // the same name, which then ends as the function returns.
    let owner = ValueType::Reference(TypeId(2));
    let own = |n: i64| {
        e(ExpressionKind::Own {
            value: Box::new(int(n, 32)),
            value_type: owner,
        })
    };
    let mut shadowed = with_a_finalizer(vec![
        tagged("x", 1),
        Statement::If {
            condition: binary(BinaryOp::Less, int(0, 32), int(1, 32)),
            then_body: vec![
                bind("x", owner, own(5)),
                ret(e(ExpressionKind::Move {
                    place: Place {
                        root: "x".into(),
                        path: vec![],
                    },
                })),
            ],
            else_body: vec![],
        },
        ret(own(6)),
    ]);
    shadowed.types.push(TypeDefinition::Access {
        target: I32,
        hold: Hold::Owned,
        nullable: false,
    });
    shadowed.functions[2].return_type = owner;
    shadowed.functions[3].body = vec![bind("kept", owner, call("body", vec![])), ret(name("log"))];
    shadowed
        .check()
        .expect("checks with an owner of the same name");
    assert_eq!(evaluated(&shadowed), 1);
    let (status, main) = compiled(&shadowed, "finalizer_shadowed");
    assert_eq!(status, 1, "{main}");
}

/// A finalizer is `impl` of the trait by its whole path, so that a
/// record of the program named `Drop` does not hide it.
#[test]
fn a_record_named_drop_hides_no_finalizer() {
    let named = ValueType::Aggregate(TypeId(2));
    let mut program = with_a_finalizer(vec![
        tagged("a", 4),
        bind(
            "d",
            named,
            e(ExpressionKind::Record {
                value_type: named,
                fields: vec![("n".into(), int(0, 32))],
            }),
        ),
    ]);
    program.types.push(TypeDefinition::Record {
        name: "Drop".into(),
        fields: vec![Field {
            name: "n".into(),
            value_type: I32,
        }],
        overlapping: false,
        span: Span::EMPTY,
    });
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 4);
    let (status, main) = compiled(&program, "record_named_drop");
    assert_eq!(status, 4, "{main}");
    assert!(main.contains("pub struct Drop"), "{main}");
    assert!(main.contains("impl core :: ops :: Drop for tag"), "{main}");
}

/// A record with a finalizer written with some of its fields is one
/// value: the fields left out are written as their zeros, and no second
/// value of the record is made for them, which Rust would end. A field
/// left out may be an owner, which holds nothing.
#[test]
fn a_record_with_a_finalizer_written_in_part_is_one_value() {
    let tag = ValueType::Aggregate(TypeId(0));
    for (case, extra) in [("number", I32), ("owner", ValueType::Reference(TypeId(2)))] {
        let mut program = with_a_finalizer(vec![
            Statement::If {
                condition: binary(BinaryOp::Less, int(0, 32), int(1, 32)),
                then_body: vec![tagged("c", 3)],
                else_body: vec![],
            },
            bind(
                "b",
                tag,
                e(ExpressionKind::Record {
                    value_type: tag,
                    fields: vec![("id".into(), int(2, 32))],
                }),
            ),
        ]);
        let TypeDefinition::Record { fields, .. } = &mut program.types[0] else {
            panic!("a record");
        };
        fields.push(Field {
            name: "extra".into(),
            value_type: extra,
        });
        program.types.push(TypeDefinition::Access {
            target: I32,
            hold: Hold::Owned,
            nullable: true,
        });
        program
            .check()
            .unwrap_or_else(|e| panic!("{case} checks: {e:?}"));
        assert_eq!(evaluated(&program), 32, "{case}");
        let (status, main) = compiled(&program, &format!("finalized_in_part_{case}"));
        assert_eq!(status, 32, "{case}: {main}");
        assert!(!main.contains(".."), "{case}: {main}");
    }
}

/// A change made to a program before it is checked.
type Change = Box<dyn Fn(&mut Program)>;

/// A value with a finalizer is held by a variable of a function from
/// where it is made: it is not copied, moved, made for nothing, kept in
/// a part of another value or a global, or held where a jump to a label
/// could pass its end.
#[test]
fn a_value_with_a_finalizer_has_one_place() {
    let tag = ValueType::Aggregate(TypeId(0));
    let refused = |change: &dyn Fn(&mut Program)| {
        let mut program = with_a_finalizer(vec![tagged("a", 1)]);
        change(&mut program);
        let errors = program.check().expect_err("refused");
        errors
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("; ")
    };
    let body = |statements: Vec<Statement>| {
        move |p: &mut Program| p.functions[2].body = statements.clone()
    };
    let made = "a value with a finalizer is made where a variable";
    let part = "a record with a finalizer is held by a variable";
    let cases: Vec<(Change, &str)> = vec![
        // Made and held by nothing.
        (
            Box::new(body(vec![Statement::Evaluate {
                value: call("tag_new", vec![int(1, 32)]),
            }])),
            made,
        ),
        // Copied.
        (
            Box::new(body(vec![tagged("a", 1), bind("b", tag, name("a"))])),
            "an owner is not copied",
        ),
        // Moved.
        (
            Box::new(body(vec![
                tagged("a", 1),
                bind(
                    "b",
                    tag,
                    e(ExpressionKind::Move {
                        place: Place {
                            root: "a".into(),
                            path: vec![],
                        },
                    }),
                ),
            ])),
            made,
        ),
        // Held by the top level, which no function ends.
        (
            Box::new(|p: &mut Program| p.body = vec![tagged("a", 1)]),
            made,
        ),
        // A part of another record.
        (
            Box::new(|p: &mut Program| {
                p.types.push(TypeDefinition::Record {
                    name: "pair".into(),
                    fields: vec![Field {
                        name: "first".into(),
                        value_type: ValueType::Aggregate(TypeId(0)),
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                })
            }),
            part,
        ),
        // A parameter.
        (
            Box::new(|p: &mut Program| {
                p.functions.push(function(
                    "takes",
                    &[("t", ValueType::Aggregate(TypeId(0)))],
                    ValueType::Unit,
                    vec![],
                ))
            }),
            part,
        ),
        // Where a jump could pass its end.
        (
            Box::new(body(vec![
                tagged("a", 1),
                Statement::Label {
                    name: "again".into(),
                },
            ])),
            "a function with a jump to a label holds no value with a finalizer",
        ),
        // Two finalizers.
        (
            Box::new(|p: &mut Program| {
                let mut second = p.functions[1].clone();
                second.name = "tag_end_again".into();
                p.functions.push(second);
                p.members
                    .push(member("tag_end_again", "again", MemberRole::Finalizer));
            }),
            "a record has one finalizer",
        ),
    ];
    for (change, expected) in cases {
        let errors = refused(&*change);
        assert!(errors.contains(expected), "`{expected}` not in: {errors}");
    }
}

/// What is outside every function is written with no function's names
/// in scope: a global whose value is the address of another is that
/// global's address, though the last function written has a parameter
/// of the same name.
#[test]
fn a_global_is_not_hidden_by_the_last_function_s_parameter() {
    let global = |n: &str, value_type, value| Global {
        name: n.into(),
        value_type,
        value,
        span: Span::EMPTY,
        constant: false,
    };
    let program = Program {
        globals: vec![
            global("g", I32, int(20, 32)),
            global("at", POINTER, address("g")),
        ],
        functions: vec![
            function(
                "run",
                &[],
                I32,
                vec![ret(add(
                    load(I32, name("at")),
                    call("last", vec![int(7, 32)]),
                ))],
            ),
            function("last", &[("g", I32)], I32, vec![ret(name("g"))]),
        ],
        ..Program::default()
    };
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "global_scope");
    assert_eq!(status, 27, "{main}");
}

/// A function given another name has it wherever its address is held:
/// in a global, and in a part of one.
#[test]
fn a_renamed_function_is_renamed_where_a_global_holds_its_address() {
    let holder = ValueType::Aggregate(TypeId(0));
    let global = |n: &str, value_type, value| Global {
        name: n.into(),
        value_type,
        value,
        span: Span::EMPTY,
        constant: false,
    };
    let of = |n: &str| e(ExpressionKind::FunctionAddress { name: n.into() });
    let through = |address: Expression| {
        e(ExpressionKind::CallAddress {
            address: Box::new(address),
            arguments: vec![int(9, 32)],
            return_type: I32,
        })
    };
    let mut program = Program {
        globals: vec![
            global("direct", POINTER, of("triple")),
            global(
                "held",
                holder,
                e(ExpressionKind::Record {
                    value_type: holder,
                    fields: vec![("count".into(), int(0, 32)), ("call".into(), of("triple"))],
                }),
            ),
        ],
        functions: vec![
            function(
                "triple",
                &[("n", I32)],
                I32,
                vec![ret(binary(BinaryOp::Multiply, name("n"), int(3, 32)))],
            ),
            function(
                "run",
                &[],
                I32,
                vec![ret(binary(
                    BinaryOp::Subtract,
                    add(
                        through(name("direct")),
                        through(e(ExpressionKind::Field {
                            value: Box::new(name("held")),
                            field: "call".into(),
                        })),
                    ),
                    call("triple", vec![int(9, 32)]),
                ))],
            ),
        ],
        types: vec![TypeDefinition::Record {
            name: "holder".into(),
            fields: vec![
                Field {
                    name: "count".into(),
                    value_type: I32,
                },
                Field {
                    name: "call".into(),
                    value_type: POINTER,
                },
            ],
            overlapping: false,
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 27);
    program.rename_function("triple", "thrice");
    program
        .check()
        .unwrap_or_else(|e| panic!("checks renamed: {e:?}"));
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "renamed_in_globals");
    assert_eq!(status, 27, "{main}");
    assert!(!main.contains("triple"), "{main}");
}

/// The name an address is bound to is the name of nothing else: not of
/// a function the program defines.
#[test]
fn a_bound_address_has_no_function_s_name() {
    let (mut program, _) = with_addresses();
    program
        .functions
        .insert(0, function("at__1", &[], I32, vec![ret(int(0, 32))]));
    let run = program.functions.last_mut().unwrap();
    // `swap(pu, pv)` with the address of `u` taken where it is passed.
    for statement in &mut run.body {
        if let Statement::Evaluate { value } = statement
            && let ExpressionKind::Call {
                function,
                arguments,
            } = &mut value.kind
            && function == "swap"
        {
            arguments[0] = address("u");
        }
    }
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 27);
    program.bind_addresses();
    program
        .check()
        .unwrap_or_else(|e| panic!("checks with its addresses bound: {e:?}"));
    assert_eq!(evaluated(&program), 27);
}

/// A frontend that takes an address where it uses it (`bump(&x, 3)`,
/// `*(&u)`) has each bound to a name of its own first
/// ([`Program::bind_addresses`]): the program gives what it gave, and
/// the references are found as they are for one that binds them itself.
/// A function is given another name wherever it is named.
#[test]
fn addresses_taken_where_they_are_used_are_bound_first() {
    let (mut program, claims) = with_addresses();
    // `run`, with each pointer variable's address written where the
    // variable was used.
    let run = program.functions.last_mut().unwrap();
    let mut addresses = std::collections::HashMap::new();
    run.body.retain(|statement| match statement {
        Statement::Let { name, value, .. } if matches!(value.kind, ExpressionKind::Address(_)) => {
            addresses.insert(name.clone(), value.clone());
            false
        }
        _ => true,
    });
    fn inline(e: &mut Expression, addresses: &std::collections::HashMap<String, Expression>) {
        if let ExpressionKind::Name(n) = &e.kind
            && let Some(address) = addresses.get(n)
        {
            *e = address.clone();
            return;
        }
        match &mut e.kind {
            ExpressionKind::Call { arguments, .. } => {
                arguments.iter_mut().for_each(|a| inline(a, addresses))
            }
            ExpressionKind::Binary { left, right, .. } => {
                inline(left, addresses);
                inline(right, addresses);
            }
            ExpressionKind::Convert { value, .. } | ExpressionKind::Load { address: value, .. } => {
                inline(value, addresses)
            }
            _ => {}
        }
    }
    for statement in &mut run.body {
        match statement {
            Statement::Evaluate { value } | Statement::Return { value } => {
                inline(value, &addresses)
            }
            _ => {}
        }
    }
    assert_eq!(addresses.len(), 3);
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 27);

    // As it is, no address is followed: nothing becomes a reference.
    let mut unbound = program.clone();
    let fallbacks = infer(&mut unbound, &claims);
    assert!(!fallbacks.is_empty());
    let (_, main) = compiled(&unbound, "addresses_unbound");
    assert!(main.contains("unsafe fn bump ( mut p : * mut u8"), "{main}");

    program.bind_addresses();
    program.check().expect("checks with its addresses bound");
    assert_eq!(evaluated(&program), 27);
    program.rename_function("bump", "raise");
    let mut claims = claims;
    let targets = claims.targets.remove("bump").unwrap();
    claims.targets.insert("raise".into(), targets);
    assert_eq!(infer(&mut program, &claims), vec![]);
    program.check().expect("checks with references");
    assert_eq!(evaluated(&program), 27);
    let (status, main) = compiled(&program, "addresses_bound");
    assert_eq!(status, 27, "{main}");
    for expected in [
        "fn raise ( mut p : & mut pair , mut k : i32 )",
        "raise ( & mut x , 3i32 ) ;",
        "swap ( & mut u , & mut v ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("unsafe fn"), "{main}");
}

/// A record of `count` numbers and an owner, made in `run` with its
/// first half of numbers given and the rest left out, giving its first.
/// The fields' names are of one length and alike but at their ends, as
/// a library's often are.
fn written_in_part(count: usize) -> Program {
    let record = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    let mut fields: Vec<Field> = (0..count)
        .map(|at| Field {
            name: format!("{}{at:05}", "field_".repeat(160)),
            value_type: I32,
        })
        .collect();
    fields.push(Field {
        name: "o".into(),
        value_type: owner,
    });
    let given: Vec<(String, Expression)> = (0..count / 2)
        .map(|at| {
            (
                format!("{}{at:05}", "field_".repeat(160)),
                int(at as i64 + 1, 32),
            )
        })
        .collect();
    Program {
        types: vec![
            TypeDefinition::Record {
                name: "wide".into(),
                fields,
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: I32,
                hold: Hold::Owned,
                nullable: true,
            },
        ],
        functions: vec![function(
            "run",
            &[],
            I32,
            vec![
                bind(
                    "w",
                    record,
                    e(ExpressionKind::Record {
                        value_type: record,
                        fields: given,
                    }),
                ),
                ret(e(ExpressionKind::Field {
                    value: Box::new(name("w")),
                    field: format!("{}00000", "field_".repeat(160)),
                })),
            ],
        )],
        ..Program::default()
    }
}

/// A record that holds an owner, written with some of its fields, has
/// those left out found in a set of the names given, made once, not by a
/// scan of the fields given for each field it declares: with 2,000 and
/// with 8,000 fields, half of them given, writing four times as many
/// takes less than eight times as long, where it took ten. The program
/// gives its first number, evaluated and compiled. Each size is timed as
/// the least of three runs, the two sizes in turn.
#[test]
fn a_record_of_many_fields_written_in_part_is_written_in_time_near_linear_in_them() {
    let program = written_in_part(4);
    program.check().expect("checks");
    assert_eq!(evaluated(&program), 1);
    let (status, main) = compiled(&program, "written_in_part");
    assert_eq!(status, 1, "{main}");
    let writing = |program: &Program| {
        let started = std::time::Instant::now();
        let tree = uast_rustgen::compile_program(program, &HashSet::new(), Some("run"), "part")
            .unwrap_or_else(|e| panic!("{e}"));
        let took = started.elapsed();
        std::hint::black_box(tree);
        took
    };
    let (few, many) = (written_in_part(2000), written_in_part(8000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(writing(&few));
        least_many = least_many.min(writing(&many));
    }
    assert!(
        least_many < least_few * 8,
        "writing 8000 fields took {least_many:?}, 2000 {least_few:?}"
    );
}

/// A run an owner holds is counted, and duplicated into a second owner
/// that is written apart from the first: `len` and `clone` of a `Vec` in
/// Rust, the size of the owner's block and a copy of it in the evaluator.
#[test]
fn an_owner_counts_and_duplicates_its_run() {
    let run = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    let at = |root: &str| Place {
        root: root.into(),
        path: vec![],
    };
    let element = |root: &str, index: Expression| {
        e(ExpressionKind::Index {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(name(root)),
            })),
            index: Box::new(index),
        })
    };
    let count = |root: &str| {
        e(ExpressionKind::Count {
            place: at(root),
            value_type: I32,
        })
    };
    let body = vec![
        bind(
            "v",
            owner,
            e(ExpressionKind::Own {
                value: Box::new(e(ExpressionKind::Repeat {
                    value: Box::new(int(4, 32)),
                    count: Box::new(name("n")),
                    value_type: run,
                })),
                value_type: owner,
            }),
        ),
        bind(
            "w",
            owner,
            e(ExpressionKind::Duplicate {
                place: at("v"),
                value_type: owner,
            }),
        ),
        Statement::Set {
            place: Place {
                root: "w".into(),
                path: vec![Projection::Target, Projection::Index(int(0, 32))],
            },
            value: int(30, 32),
            span: Span::EMPTY,
        },
        Statement::Evaluate {
            value: e(ExpressionKind::Resize {
                place: at("v"),
                count: Box::new(add(name("n"), int(2, 32))),
                value: Box::new(int(1, 32)),
            }),
        },
        // 5 * 10 + 3 + (30 - 4) + 1
        ret(add(
            add(
                add(
                    binary(BinaryOp::Multiply, count("v"), int(10, 32)),
                    count("w"),
                ),
                binary(
                    BinaryOp::Subtract,
                    element("w", int(0, 32)),
                    element("v", int(0, 32)),
                ),
            ),
            element("v", int(4, 32)),
        )),
    ];
    let built = Program {
        functions: vec![
            function("counted", &[("n", I32)], I32, body),
            function(
                "run",
                &[],
                I32,
                vec![ret(call("counted", vec![int(3, 32)]))],
            ),
        ],
        types: vec![
            TypeDefinition::Run {
                element: I32,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Owned,
                nullable: false,
            },
        ],
        ..Program::default()
    };
    built.check().expect("checks");
    assert_eq!(evaluated(&built), 80);
    // Both blocks end with their owners.
    let mut running = built.clone();
    running.body.push(Statement::Evaluate {
        value: call("run", vec![]),
    });
    let before = uast_eval::Interpreter::new(uast_eval::BareHost);
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    interpreter
        .run(running)
        .unwrap_or_else(|e| panic!("{:?}", e.value));
    assert_eq!(interpreter.live_blocks(), before.live_blocks());
    let (status, main) = compiled(&built, "counted_run");
    assert_eq!(status, 80, "{main}");
    for expected in ["v . clone ( )", "v . len ( ) as i32", "w . len ( ) as i32"] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }

    // Only an owner of a run is counted or duplicated.
    let mut scalar = built.clone();
    scalar.functions[0].body.insert(
        0,
        bind(
            "k",
            I32,
            e(ExpressionKind::Count {
                place: at("n"),
                value_type: I32,
            }),
        ),
    );
    let errors = scalar.check().expect_err("a count of a scalar");
    assert!(
        errors.iter().any(|d| d.message.contains("is counted")),
        "{errors:?}"
    );

    // A count or a duplicate reads its owner: neither follows a move.
    for read in [
        count("v"),
        e(ExpressionKind::Duplicate {
            place: at("v"),
            value_type: owner,
        }),
    ] {
        let mut moved = built.clone();
        moved.functions[0].body = vec![
            moved.functions[0].body[0].clone(),
            bind("u", owner, e(ExpressionKind::Move { place: at("v") })),
            Statement::Evaluate { value: read },
            ret(int(0, 32)),
        ];
        let errors = moved.check().expect_err("a read after a move");
        assert!(
            errors.iter().any(|d| d.message.contains("not used after")),
            "{errors:?}"
        );
    }
}

/// An empty run bound before a loop first grows inside it: the run lives
/// as long as its owner, not as long as the iteration, and is read after
/// the loop. Its count, of a narrow type, wraps as Rust's cast does.
#[test]
fn an_empty_run_grows_in_a_loop() {
    let run = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    let at = |root: &str| Place {
        root: root.into(),
        path: vec![],
    };
    let body = vec![
        bind("v", owner, e(ExpressionKind::Zero(owner))),
        bind("i", I32, int(0, 32)),
        Statement::While {
            condition: binary(BinaryOp::Less, name("i"), int(1, 32)),
            body: vec![
                Statement::Evaluate {
                    value: e(ExpressionKind::Resize {
                        place: at("v"),
                        count: Box::new(int(130, 32)),
                        value: Box::new(int(7, 32)),
                    }),
                },
                Statement::Assign {
                    name: "i".into(),
                    value: add(name("i"), int(1, 32)),
                    span: Span::EMPTY,
                },
            ],
            label: None,
        },
        // 7 + (130 as i8 = -126)
        ret(add(
            e(ExpressionKind::Index {
                value: Box::new(e(ExpressionKind::Target {
                    reference: Box::new(name("v")),
                })),
                index: Box::new(int(129, 32)),
            }),
            e(ExpressionKind::Convert {
                value: Box::new(e(ExpressionKind::Count {
                    place: at("v"),
                    value_type: ValueType::Fixed {
                        bits: 8,
                        signedness: Signedness::Signed,
                    },
                })),
                to: I32,
            }),
        )),
    ];
    let built = Program {
        functions: vec![function("run", &[], I32, body)],
        types: vec![
            TypeDefinition::Run {
                element: I32,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Owned,
                nullable: false,
            },
        ],
        ..Program::default()
    };
    built.check().expect("checks");
    assert_eq!(evaluated(&built), -119);
    let (status, main) = compiled(&built, "grown_run");
    assert_eq!(status, (-119i32).rem_euclid(256), "{main}");
}

/// Empty inner runs a run of runs is filled with grow apart: one grown
/// leaves its sibling empty. An owner bound before a loop and given an
/// empty run inside it keeps that run after the loop, and grows it there.
#[test]
fn empty_runs_are_each_their_own() {
    let inner_run = ValueType::Aggregate(TypeId(0));
    let inner = ValueType::Reference(TypeId(1));
    let outer_run = ValueType::Aggregate(TypeId(2));
    let outer = ValueType::Reference(TypeId(3));
    let at = |root: &str, path: Vec<Projection>| Place {
        root: root.into(),
        path,
    };
    let slot = |i: i64| vec![Projection::Target, Projection::Index(int(i, 32))];
    let element = |value: Expression, i: i64| {
        e(ExpressionKind::Index {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(value),
            })),
            index: Box::new(int(i, 32)),
        })
    };
    let count = |place: Place| {
        e(ExpressionKind::Count {
            place,
            value_type: I32,
        })
    };
    let resize = |place: Place, n: i64, value: i64| Statement::Evaluate {
        value: e(ExpressionKind::Resize {
            place,
            count: Box::new(int(n, 32)),
            value: Box::new(int(value, 32)),
        }),
    };
    let body = vec![
        bind(
            "v",
            outer,
            e(ExpressionKind::Own {
                value: Box::new(e(ExpressionKind::Repeat {
                    value: Box::new(e(ExpressionKind::Zero(inner))),
                    count: Box::new(int(2, 32)),
                    value_type: outer_run,
                })),
                value_type: outer,
            }),
        ),
        resize(at("v", slot(0)), 1, 5),
        bind("a", I32, count(at("v", slot(1)))),
        bind("b", I32, element(element(name("v"), 0), 0)),
        bind("w", inner, e(ExpressionKind::Zero(inner))),
        resize(at("w", vec![]), 3, 2),
        bind("i", I32, int(0, 32)),
        Statement::While {
            condition: binary(BinaryOp::Less, name("i"), int(1, 32)),
            body: vec![
                Statement::Assign {
                    name: "w".into(),
                    value: e(ExpressionKind::Zero(inner)),
                    span: Span::EMPTY,
                },
                Statement::Assign {
                    name: "i".into(),
                    value: add(name("i"), int(1, 32)),
                    span: Span::EMPTY,
                },
            ],
            label: None,
        },
        bind("c", I32, count(at("w", vec![]))),
        resize(at("w", vec![]), 2, 4),
        bind("d", I32, add(count(at("w", vec![])), element(name("w"), 1))),
        // 1 * 1000 + 5 * 100 + 0 * 10 + (2 + 4) with a = 0 first
        ret(add(
            add(
                binary(BinaryOp::Multiply, name("a"), int(1000, 32)),
                binary(BinaryOp::Multiply, name("b"), int(100, 32)),
            ),
            add(
                binary(BinaryOp::Multiply, name("c"), int(10, 32)),
                name("d"),
            ),
        )),
    ];
    let built = Program {
        functions: vec![function("run", &[], I32, body)],
        types: vec![
            TypeDefinition::Run {
                element: I32,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: inner_run,
                hold: Hold::Owned,
                nullable: false,
            },
            TypeDefinition::Run {
                element: inner,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: outer_run,
                hold: Hold::Owned,
                nullable: false,
            },
        ],
        ..Program::default()
    };
    built.check().expect("checks");
    assert_eq!(evaluated(&built), 506);
    let (status, main) = compiled(&built, "empty_runs");
    assert_eq!(status, 506 % 256, "{main}");
}

/// A record holds an owner of a run in a field, which a function that
/// borrows the record grows, writes and counts: a struct with a `Vec`
/// field and `self.items.resize(..)` in Rust, a slot holding the block's
/// address in the evaluator, which moves the block and writes the slot.
#[test]
fn a_field_owns_a_run_that_grows() {
    let run = ValueType::Aggregate(TypeId(0));
    let owner = ValueType::Reference(TypeId(1));
    let bag = ValueType::Aggregate(TypeId(2));
    let lent = ValueType::Reference(TypeId(3));
    let items = |through: bool| Place {
        root: if through { "b" } else { "bag" }.into(),
        path: if through {
            vec![Projection::Target, Projection::Field("items".into())]
        } else {
            vec![Projection::Field("items".into())]
        },
    };
    let count = |through: bool| {
        e(ExpressionKind::Count {
            place: items(through),
            value_type: I32,
        })
    };
    let push = function(
        "push",
        &[("b", lent), ("v", I32)],
        ValueType::Unit,
        vec![
            bind("n", I32, count(true)),
            Statement::Evaluate {
                value: e(ExpressionKind::Resize {
                    place: items(true),
                    count: Box::new(add(name("n"), int(1, 32))),
                    value: Box::new(int(0, 32)),
                }),
            },
            Statement::Set {
                place: Place {
                    root: "b".into(),
                    path: vec![
                        Projection::Target,
                        Projection::Field("items".into()),
                        Projection::Target,
                        Projection::Index(name("n")),
                    ],
                },
                value: name("v"),
                span: Span::EMPTY,
            },
        ],
    );
    let borrow = || {
        e(ExpressionKind::Borrow {
            place: Place {
                root: "bag".into(),
                path: vec![],
            },
            value_type: lent,
        })
    };
    let filled = function(
        "filled",
        &[],
        I32,
        vec![
            bind(
                "bag",
                bag,
                e(ExpressionKind::Record {
                    value_type: bag,
                    fields: vec![(
                        "items".into(),
                        e(ExpressionKind::Own {
                            value: Box::new(e(ExpressionKind::Repeat {
                                value: Box::new(int(0, 32)),
                                count: Box::new(int(0, 32)),
                                value_type: run,
                            })),
                            value_type: owner,
                        }),
                    )],
                }),
            ),
            Statement::Evaluate {
                value: call("push", vec![borrow(), int(5, 32)]),
            },
            Statement::Evaluate {
                value: call("push", vec![borrow(), int(7, 32)]),
            },
            ret(add(
                binary(BinaryOp::Multiply, count(false), int(10, 32)),
                e(ExpressionKind::Index {
                    value: Box::new(e(ExpressionKind::Target {
                        reference: Box::new(e(ExpressionKind::Field {
                            value: Box::new(name("bag")),
                            field: "items".into(),
                        })),
                    })),
                    index: Box::new(int(1, 32)),
                }),
            )),
        ],
    );
    let built = Program {
        functions: vec![
            push,
            filled,
            function("run", &[], I32, vec![ret(call("filled", vec![]))]),
        ],
        types: vec![
            TypeDefinition::Run {
                element: I32,
                terminated: false,
                utf8: false,
            },
            TypeDefinition::Access {
                target: run,
                hold: Hold::Owned,
                nullable: false,
            },
            TypeDefinition::Record {
                name: "Bag".into(),
                fields: vec![Field {
                    name: "items".into(),
                    value_type: owner,
                }],
                overlapping: false,
                span: Span::EMPTY,
            },
            TypeDefinition::Access {
                target: bag,
                hold: Hold::Borrowed { mutable: true },
                nullable: false,
            },
        ],
        ..Program::default()
    };
    built.check().expect("checks");
    assert_eq!(evaluated(&built), 27);
    let mut running = built.clone();
    running.body.push(Statement::Evaluate {
        value: call("run", vec![]),
    });
    let before = uast_eval::Interpreter::new(uast_eval::BareHost);
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    interpreter
        .run(running)
        .unwrap_or_else(|e| panic!("{:?}", e.value));
    assert_eq!(interpreter.live_blocks(), before.live_blocks());
    let (status, main) = compiled(&built, "field_run");
    assert_eq!(status, 27, "{main}");
    assert!(main.contains("items : Vec < i32 >"), "{main}");
}
