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
