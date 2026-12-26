//! A closure whose array capture was lifted to a leading parameter is
//! generated as a wrapper that calls the target. That call must resolve
//! the target's module path and run inside `unsafe` when the target is
//! unsafe, as an ordinary call does.
use std::collections::{BTreeMap, HashSet};
use std::{fs, path::Path, process::Command};
use uast_core::Span;
use uast_semantic::*;

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const FN_TYPE: ValueType = ValueType::Aggregate(TypeId(0));
const ARRAY: ValueType = ValueType::Aggregate(TypeId(1));

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn int(value: i32) -> Expression {
    e(ExpressionKind::Literal(Literal::Fixed {
        value: value.to_string(),
        bits: 32,
        signedness: Signedness::Signed,
    }))
}

fn name(n: &str) -> Expression {
    e(ExpressionKind::Name(n.into()))
}

fn run() -> Function {
    Function {
        name: "run".into(),
        parameters: Vec::new(),
        return_type: I32,
        body: vec![
            Statement::Let {
                name: "samples".into(),
                value_type: Some(ARRAY),
                value: e(ExpressionKind::Array {
                    value_type: ARRAY,
                    elements: vec![(0, int(3)), (1, int(4))],
                }),
                span: Span::EMPTY,
            },
            Statement::Let {
                name: "clos".into(),
                value_type: Some(FN_TYPE),
                value: e(ExpressionKind::Closure {
                    function: "first_sample".into(),
                    value_type: FN_TYPE,
                    captures: vec![Capture {
                        name: "samples".into(),
                        mode: CaptureMode::ByValue,
                    }],
                }),
                span: Span::EMPTY,
            },
            Statement::Return {
                value: e(ExpressionKind::CallValue {
                    callee: Box::new(name("clos")),
                    arguments: Vec::new(),
                }),
            },
        ],
        span: Span::EMPTY,
    }
}

fn function_type() -> TypeDefinition {
    TypeDefinition::Function {
        parameters: Vec::new(),
        return_type: I32,
        capture: CaptureKind::Immutable,
        calling_convention: CallingConvention::Default,
        variadic: false,
    }
}

fn array_type() -> TypeDefinition {
    TypeDefinition::Array {
        element: I32,
        length: 2,
    }
}

fn build_and_run(program: &Program, name: &str) -> (i32, String) {
    let tree = uast_rustgen::compile_program(program, &HashSet::new(), Some("run"), name)
        .expect("compiles");
    let files = uast_rustgen::render_crate(&tree).expect("renders");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("uast-rustgen-{name}"));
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
    let main = files
        .iter()
        .find(|(path, _)| path == "src/main.rs")
        .map(|(_, contents)| contents.clone())
        .expect("src/main.rs emitted");
    let output = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("error[") && !stderr.contains("error:"),
        "generated crate failed to build:\n{stderr}\n{main}"
    );
    (output.status.code().unwrap_or(-1), main)
}

fn unread_owned_finalizer_program() -> Program {
    let tag = ValueType::Aggregate(TypeId(1));
    let writing = ValueType::Reference(TypeId(2));
    let record = Expression::new(
        ExpressionKind::Record {
            value_type: tag,
            fields: vec![("id".to_string(), name("id"))],
        },
        Span::EMPTY,
    );
    let reached = Expression::new(
        ExpressionKind::Field {
            value: Box::new(e(ExpressionKind::Target {
                reference: Box::new(name("t")),
            })),
            field: "id".into(),
        },
        Span::EMPTY,
    );
    let log_and_id = Expression::new(
        ExpressionKind::Binary {
            op: BinaryOp::Add,
            left: Box::new(Expression::new(
                ExpressionKind::Binary {
                    op: BinaryOp::Multiply,
                    left: Box::new(name("log")),
                    right: Box::new(int(10)),
                },
                Span::EMPTY,
            )),
            right: Box::new(reached),
        },
        Span::EMPTY,
    );
    Program {
        types: vec![
            TypeDefinition::Function {
                parameters: Vec::new(),
                return_type: I32,
                capture: CaptureKind::Once,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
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
        globals: vec![Global {
            name: "log".into(),
            value_type: I32,
            value: int(0),
            span: Span::EMPTY,
            constant: false,
        }],
        members: vec![Member {
            of: TypeId(1),
            name: "end".into(),
            function: "tag_end".into(),
            role: MemberRole::Finalizer,
        }],
        functions: vec![
            Function {
                name: "tag_new".into(),
                parameters: vec![Parameter::new("id", I32, Span::EMPTY)],
                return_type: tag,
                body: vec![Statement::Return { value: record }],
                span: Span::EMPTY,
            },
            Function {
                name: "tag_end".into(),
                parameters: vec![Parameter::new("t", writing, Span::EMPTY)],
                return_type: ValueType::Unit,
                body: vec![Statement::Assign {
                    name: "log".into(),
                    value: log_and_id,
                    span: Span::EMPTY,
                }],
                span: Span::EMPTY,
            },
            Function {
                name: "total".into(),
                parameters: Vec::new(),
                return_type: I32,
                body: vec![Statement::Return { value: int(0) }],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: Vec::new(),
                return_type: I32,
                body: vec![
                    Statement::Let {
                        name: "tag".into(),
                        value_type: Some(tag),
                        value: e(ExpressionKind::Call {
                            function: "tag_new".into(),
                            arguments: vec![int(1)],
                        }),
                        span: Span::EMPTY,
                    },
                    Statement::Let {
                        name: "clos".into(),
                        value_type: Some(FN_TYPE),
                        value: e(ExpressionKind::Closure {
                            function: "total".into(),
                            value_type: FN_TYPE,
                            captures: vec![Capture {
                                name: "tag".into(),
                                mode: CaptureMode::ByValue,
                            }],
                        }),
                        span: Span::EMPTY,
                    },
                    Statement::Evaluate {
                        value: e(ExpressionKind::CallValue {
                            callee: Box::new(name("clos")),
                            arguments: Vec::new(),
                        }),
                    },
                    Statement::Return { value: name("log") },
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    }
}

#[test]
fn unread_owned_capture_runs_finalizer_when_the_closure_is_dropped() {
    let program = unread_owned_finalizer_program();
    let (status, main) = build_and_run(&program, "unread_finalizer");
    assert_eq!(
        status, 1,
        "the unread owned capture must run its finalizer when the closure drops, before `return log`:\n{main}"
    );
}

#[test]
fn lifted_closure_calls_an_unsafe_target_inside_unsafe() {
    let target = Function {
        name: "first_sample".into(),
        parameters: vec![Parameter::new("samples", ARRAY, Span::EMPTY)],
        return_type: I32,
        body: vec![Statement::Return {
            value: e(ExpressionKind::Call {
                function: "abs".into(),
                arguments: vec![e(ExpressionKind::Index {
                    value: Box::new(name("samples")),
                    index: Box::new(int(0)),
                })],
            }),
        }],
        span: Span::EMPTY,
    };
    let program = Program {
        types: vec![function_type(), array_type()],
        declarations: vec![Declaration {
            name: "abs".into(),
            parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
            return_type: I32,
            span: Span::EMPTY,
            kind: DeclarationKind::Function,
        }],
        functions: vec![target, run()],
        ..Program::default()
    };
    let (status, main) = build_and_run(&program, "lifted_unsafe");
    assert_eq!(
        status, 3,
        "the target `abs` must be called inside unsafe:\n{main}"
    );
}

fn generator_closure_capture_program() -> Program {
    let generator = ValueType::Aggregate(TypeId(0));
    let callable = ValueType::Aggregate(TypeId(1));
    let capture = Capture {
        name: "x".into(),
        mode: CaptureMode::ByValue,
    };
    let closure = |function: &str| {
        e(ExpressionKind::Closure {
            function: function.into(),
            value_type: callable,
            captures: vec![capture.clone()],
        })
    };
    let call_value = |callee: &str| {
        e(ExpressionKind::CallValue {
            callee: Box::new(name(callee)),
            arguments: Vec::new(),
        })
    };
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen".into(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    Program {
        types: vec![
            TypeDefinition::Generator {
                yielded: I32,
                returned: ValueType::Unit,
            },
            TypeDefinition::Function {
                parameters: Vec::new(),
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
        ],
        function_meta,
        functions: vec![
            Function {
                name: "unread".into(),
                parameters: Vec::new(),
                return_type: I32,
                body: vec![Statement::Return { value: int(5) }],
                span: Span::EMPTY,
            },
            Function {
                name: "reads_capture".into(),
                parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![Statement::Return { value: name("x") }],
                span: Span::EMPTY,
            },
            Function {
                name: "gen".into(),
                parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
                return_type: generator,
                body: vec![
                    Statement::Let {
                        name: "unread_call".into(),
                        value_type: Some(callable),
                        value: closure("unread"),
                        span: Span::EMPTY,
                    },
                    Statement::Let {
                        name: "read_call".into(),
                        value_type: Some(callable),
                        value: closure("reads_capture"),
                        span: Span::EMPTY,
                    },
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(e(ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(call_value("unread_call")),
                                right: Box::new(call_value("read_call")),
                            })),
                        }),
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: Vec::new(),
                return_type: I32,
                body: vec![
                    Statement::Let {
                        name: "got".into(),
                        value_type: Some(I32),
                        value: int(0),
                        span: Span::EMPTY,
                    },
                    Statement::ForEach {
                        name: "v".into(),
                        iterable: e(ExpressionKind::Call {
                            function: "gen".into(),
                            arguments: vec![int(7)],
                        }),
                        body: vec![
                            Statement::Assign {
                                name: "got".into(),
                                value: name("v"),
                                span: Span::EMPTY,
                            },
                            Statement::Break { label: None },
                        ],
                        label: None,
                    },
                    Statement::Return { value: name("got") },
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    }
}

#[test]
fn generator_closure_captures_parameter_by_value() {
    let program = generator_closure_capture_program();
    let (status, main) = build_and_run(&program, "generator_closure_capture");
    assert_eq!(
        status, 12,
        "a generator's closure must capture its parameter by value:\n{main}"
    );
}

fn generator_fn_pointer_capture_program() -> Program {
    let generator = ValueType::Aggregate(TypeId(0));
    let callback = ValueType::Aggregate(TypeId(1));
    let closure_type = ValueType::Aggregate(TypeId(2));
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "gen".into(),
        FunctionMeta {
            effects: FunctionEffects {
                is_generator: true,
                yield_type: Some(I32),
                ..FunctionEffects::default()
            },
            ..FunctionMeta::default()
        },
    );
    Program {
        types: vec![
            TypeDefinition::Generator {
                yielded: I32,
                returned: ValueType::Unit,
            },
            TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::None,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
            TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            },
        ],
        function_meta,
        functions: vec![
            Function {
                name: "add_one".into(),
                parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![Statement::Return {
                    value: e(ExpressionKind::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(name("x")),
                        right: Box::new(int(1)),
                    }),
                }],
                span: Span::EMPTY,
            },
            Function {
                name: "call_cb".into(),
                parameters: vec![
                    Parameter::new("cb", callback, Span::EMPTY),
                    Parameter::new("arg", I32, Span::EMPTY),
                ],
                return_type: I32,
                body: vec![Statement::Return {
                    value: e(ExpressionKind::CallValue {
                        callee: Box::new(name("cb")),
                        arguments: vec![name("arg")],
                    }),
                }],
                span: Span::EMPTY,
            },
            Function {
                name: "gen".into(),
                parameters: vec![Parameter::new("cb", callback, Span::EMPTY)],
                return_type: generator,
                body: vec![
                    Statement::Let {
                        name: "clos".into(),
                        value_type: Some(closure_type),
                        value: e(ExpressionKind::Closure {
                            function: "call_cb".into(),
                            value_type: closure_type,
                            captures: vec![Capture {
                                name: "cb".into(),
                                mode: CaptureMode::ByValue,
                            }],
                        }),
                        span: Span::EMPTY,
                    },
                    Statement::Evaluate {
                        value: e(ExpressionKind::CallValue {
                            callee: Box::new(name("clos")),
                            arguments: vec![int(5)],
                        }),
                    },
                    Statement::Let {
                        name: "direct".into(),
                        value_type: Some(I32),
                        value: e(ExpressionKind::CallValue {
                            callee: Box::new(name("cb")),
                            arguments: vec![int(5)],
                        }),
                        span: Span::EMPTY,
                    },
                    Statement::Evaluate {
                        value: e(ExpressionKind::Yield {
                            value: Box::new(name("direct")),
                        }),
                    },
                ],
                span: Span::EMPTY,
            },
            Function {
                name: "run".into(),
                parameters: Vec::new(),
                return_type: I32,
                body: vec![
                    Statement::Let {
                        name: "got".into(),
                        value_type: Some(I32),
                        value: int(0),
                        span: Span::EMPTY,
                    },
                    Statement::ForEach {
                        name: "v".into(),
                        iterable: e(ExpressionKind::Call {
                            function: "gen".into(),
                            arguments: vec![e(ExpressionKind::Closure {
                                function: "add_one".into(),
                                value_type: callback,
                                captures: Vec::new(),
                            })],
                        }),
                        body: vec![
                            Statement::Assign {
                                name: "got".into(),
                                value: name("v"),
                                span: Span::EMPTY,
                            },
                            Statement::Break { label: None },
                        ],
                        label: None,
                    },
                    Statement::Return { value: name("got") },
                ],
                span: Span::EMPTY,
            },
        ],
        ..Program::default()
    }
}

#[test]
fn generator_closure_copies_fn_pointer_capture() {
    let program = generator_fn_pointer_capture_program();
    let (status, main) = build_and_run(&program, "generator_fn_pointer_capture");
    assert_eq!(
        status, 6,
        "a plain fn pointer captured by a generator closure is Copy and must stay callable:\n{main}"
    );
    assert!(
        !main.contains("self.cb.take()"),
        "a Copy fn pointer capture must not be taken out of its Option field:\n{main}"
    );
}

#[test]
fn lifted_closure_qualifies_a_target_in_another_module() {
    let target = Function {
        name: "first_sample".into(),
        parameters: vec![Parameter::new("samples", ARRAY, Span::EMPTY)],
        return_type: I32,
        body: vec![Statement::Return {
            value: e(ExpressionKind::Index {
                value: Box::new(name("samples")),
                index: Box::new(int(0)),
            }),
        }],
        span: Span::EMPTY,
    };
    let mut function_meta = BTreeMap::new();
    function_meta.insert(
        "first_sample".to_string(),
        FunctionMeta {
            module: Some(ModuleId(0)),
            visibility: Visibility::Public,
            ..FunctionMeta::default()
        },
    );
    let program = Program {
        types: vec![function_type(), array_type()],
        modules: vec![Module {
            name: "child".into(),
            parent: None,
            visibility: Visibility::Public,
            imports: Vec::new(),
        }],
        function_meta,
        functions: vec![target, run()],
        ..Program::default()
    };
    let (status, main) = build_and_run(&program, "lifted_module");
    assert_eq!(
        status, 3,
        "the lifted wrapper must call `crate::child::first_sample`:\n{main}"
    );
}
