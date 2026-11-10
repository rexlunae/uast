//! Integers narrower than, or between, Rust's primitives (a 1-bit flag, a 4-bit
//! field, a 24-bit word) are held in the next wider primitive and wrap at their
//! own width.
use std::collections::HashSet;
use std::{fs, path::Path, process::Command};
use uast_core::Span;
use uast_semantic::*;

fn e(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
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
fn fixed(bits: u16, signedness: Signedness) -> ValueType {
    ValueType::Fixed { bits, signedness }
}
/// `name(a, b) -> ty { return a op b }` over `ty`.
fn function(name_: &str, ty: ValueType, op: BinaryOp) -> Function {
    let parameter = |n: &str| Parameter {
        name: n.into(),
        value_type: ty,
        span: Span::EMPTY,
    };
    Function {
        name: name_.into(),
        parameters: vec![parameter("a"), parameter("b")],
        return_type: ty,
        body: vec![Statement::Return {
            value: binary(op, name("a"), name("b")),
        }],
        span: Span::EMPTY,
    }
}

#[test]
fn narrow_integers_wrap_at_their_width() {
    let program = Program {
        functions: vec![
            function("flag_add", fixed(1, Signedness::Unsigned), BinaryOp::Add),
            function("nibble_add", fixed(4, Signedness::Signed), BinaryOp::Add),
            function(
                "nibble_shift",
                fixed(4, Signedness::Signed),
                BinaryOp::ShiftLeft,
            ),
            function(
                "word_mul",
                fixed(24, Signedness::Unsigned),
                BinaryOp::Multiply,
            ),
        ],
        ..Default::default()
    };
    let exported: HashSet<String> = program.functions.iter().map(|f| f.name.clone()).collect();
    let tree =
        uast_rustgen::compile_program(&program, &exported, None, "narrow").expect("compiles");
    let files = uast_rustgen::render_crate(&tree).expect("renders");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uast-rustgen-narrow");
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
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/run.rs"),
        r#"
use narrow::*;
#[test]
fn runs() {
    assert_eq!(flag_add(1, 1), 0);
    assert_eq!(flag_add(1, 0), 1);
    assert_eq!(nibble_add(7, 1), -8);
    assert_eq!(nibble_add(-8, -1), 7);
    assert_eq!(nibble_shift(3, 2), -4);
    assert_eq!(word_mul(0x1000, 0x1001), 0x1000);
}
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO"))
        .args(["test", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    let lib = &files.iter().find(|(p, _)| p == "src/lib.rs").unwrap().1;
    assert!(
        output.status.success(),
        "{}\n{}\n{lib}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
