//! A function's address and a call through it, as a C or C++ frontend
//! gives them for a function pointer, compiled to a Rust crate that is
//! then built and run.
use std::collections::HashSet;
use std::{fs, path::Path, process::Command};
use uast_core::{ByteOrder, Span};
use uast_semantic::*;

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
fn address(f: &str) -> Expression {
    e(ExpressionKind::FunctionAddress { name: f.into() })
}
fn bind(n: &str, ty: ValueType, value: Expression) -> Statement {
    Statement::Let {
        name: n.into(),
        value_type: Some(ty),
        value,
        span: Span::EMPTY,
    }
}

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};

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

/// `twice` called through a pointer kept in a variable; `store`, which
/// writes through its pointer argument, called through its address
/// directly; and C's `abs`, defined elsewhere, through its address.
fn program() -> Program {
    let twice = function(
        "twice",
        &[("x", I32)],
        I32,
        vec![Statement::Return {
            value: e(ExpressionKind::Binary {
                op: BinaryOp::Multiply,
                left: Box::new(name("x")),
                right: Box::new(int(2)),
            }),
        }],
    );
    let store = function(
        "store",
        &[("p", ValueType::Pointer), ("v", I32)],
        ValueType::Unit,
        vec![Statement::Store {
            address: name("p"),
            value: name("v"),
            order: Some(ByteOrder::Little),
        }],
    );
    let run = function(
        "run",
        &[],
        I32,
        vec![
            bind("slot", I32, int(0)),
            bind("f", ValueType::Pointer, address("twice")),
            Statement::Evaluate {
                value: e(ExpressionKind::CallAddress {
                    address: Box::new(address("store")),
                    arguments: vec![
                        e(ExpressionKind::Address(Place {
                            root: "slot".into(),
                            path: vec![],
                        })),
                        int(5),
                    ],
                    return_type: ValueType::Unit,
                }),
            },
            Statement::Return {
                value: e(ExpressionKind::Binary {
                    op: BinaryOp::Add,
                    left: Box::new(e(ExpressionKind::CallAddress {
                        address: Box::new(name("f")),
                        arguments: vec![int(21)],
                        return_type: I32,
                    })),
                    right: Box::new(e(ExpressionKind::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(name("slot")),
                        right: Box::new(e(ExpressionKind::CallAddress {
                            address: Box::new(address("abs")),
                            arguments: vec![int(-4)],
                            return_type: I32,
                        })),
                    })),
                }),
            },
        ],
    );
    Program {
        functions: vec![twice, store, run],
        declarations: vec![declaration("abs", DeclarationKind::Function)],
        ..Default::default()
    }
}

fn declaration(n: &str, kind: DeclarationKind) -> Declaration {
    Declaration {
        name: n.into(),
        parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
        return_type: I32,
        span: Span::EMPTY,
        kind,
    }
}

#[test]
fn functions_called_through_their_addresses_run() {
    let tree = uast_rustgen::compile_program(&program(), &HashSet::new(), Some("run"), "addresses")
        .expect("compiles");
    let files = uast_rustgen::render_crate(&tree).expect("renders");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uast-rustgen-function-addresses");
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
    assert!(main.contains("transmute"), "{main}");
    // A function whose address is taken is `extern "C"`, as the system's
    // are, and the system's address is its own: no Rust function stands
    // between, so a pointer the system hands back compares equal.
    assert!(main.contains("extern \"C\" fn twice"), "{main}");
    assert!(main.contains("sys :: abs as"), "{main}");
    assert!(!main.contains("__by_address"), "{main}");
    let output = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(51),
        "{}\n{main}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_variadic_function_defined_elsewhere_has_no_address() {
    let mut p = program();
    p.declarations = vec![declaration("abs", DeclarationKind::VariadicFunction)];
    let error = uast_rustgen::compile_program(&p, &HashSet::new(), Some("run"), "addresses")
        .unwrap_err()
        .to_string();
    assert!(error.contains("variadic"), "{error}");
}
