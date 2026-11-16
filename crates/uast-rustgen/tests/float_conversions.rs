//! Integers and floats convert both ways with `as`: an integer rounded to
//! the nearest float, read as its own signedness (an unsigned 128-bit
//! one above the signed range stays positive), a float truncated.
use std::collections::HashSet;
use std::{fs, path::Path, process::Command};
use uast_core::Span;
use uast_semantic::*;

/// `name(a: from) -> to { return a as to }`.
fn convert(name: &str, from: ValueType, to: ValueType) -> Function {
    Function {
        name: name.into(),
        parameters: vec![Parameter::new("a", from, Span::EMPTY)],
        return_type: to,
        body: vec![Statement::Return {
            value: Expression::new(
                ExpressionKind::Convert {
                    to,
                    value: Box::new(Expression::new(
                        ExpressionKind::Name("a".into()),
                        Span::EMPTY,
                    )),
                },
                Span::EMPTY,
            ),
        }],
        span: Span::EMPTY,
    }
}

#[test]
fn integers_and_floats_convert_both_ways() {
    let u128_ = ValueType::Fixed {
        bits: 128,
        signedness: Signedness::Unsigned,
    };
    let i32_ = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let program = Program {
        functions: vec![
            convert("wide_to_float", u128_, ValueType::Float),
            convert("int_to_float", i32_, ValueType::Float),
            convert("flag_to_float", ValueType::Boolean, ValueType::Float),
            convert("float_to_int", ValueType::Float, i32_),
            convert("float_to_wide", ValueType::Float, u128_),
        ],
        ..Default::default()
    };
    program.check().expect("checks");
    let exported: HashSet<String> = program.functions.iter().map(|f| f.name.clone()).collect();
    let tree = uast_rustgen::compile_program(&program, &exported, None, "float_conversions")
        .expect("compiles");
    let files = uast_rustgen::render_crate(&tree).expect("renders");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uast-rustgen-float-conversions");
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
use float_conversions::*;
#[test]
fn runs() {
    assert_eq!(wide_to_float(1u128 << 127), 2f64.powi(127));
    assert_eq!(wide_to_float(u128::MAX), 2f64.powi(128));
    assert_eq!(int_to_float(-3), -3.0);
    assert_eq!(flag_to_float(true), 1.0);
    assert_eq!(float_to_int(-2.7), -2);
    assert_eq!(float_to_wide(2f64.powi(127)), 1u128 << 127);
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
