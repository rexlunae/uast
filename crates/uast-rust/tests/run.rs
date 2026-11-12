//! Rust programs run by the evaluator print what the compiled programs
//! print.

use uast_rust::{RustHost, SourceFile, run_source};

fn run(text: &str) -> (i32, String) {
    run_with(text, RustHost::default())
}

fn run_with(text: &str, host: RustHost) -> (i32, String) {
    let file = SourceFile {
        path: "main.rs".into(),
        text: text.into(),
        owns_directory: true,
    };
    let finished = run_source(file, host).unwrap();
    (finished.status, String::from_utf8(finished.stdout).unwrap())
}

#[test]
fn structs_enums_collections_and_formatting() {
    let (status, out) = run(r#"
use std::collections::HashMap;
#[derive(Debug, Clone, PartialEq)]
struct P { x: i32, y: i32 }
enum Shape { Circle(f64), Rect { w: f64, h: f64 }, Empty }
fn area(s: &Shape) -> f64 {
    match s {
        Shape::Circle(r) => 3.0 * r * r,
        Shape::Rect { w, h } => w * h,
        Shape::Empty => 0.0,
    }
}
fn parse(s: &str) -> Option<u32> {
    let n: u32 = s.trim().parse().ok()?;
    Some(n * 2)
}
fn main() {
    let mut v = vec![3, 1, 2];
    v.sort();
    println!("{:?} {}", v, v.len());
    let mut m = HashMap::new();
    for w in "a b a c b a".split(' ') {
        *m.entry(w).or_insert(0) += 1;
    }
    let mut keys: Vec<_> = m.iter().collect();
    keys.sort();
    println!("{:?}", keys);
    let p = P { x: 1, y: 2 };
    println!("{:?} {}", p.clone(), p == P { x: 1, y: 2 });
    for s in [Shape::Circle(1.0), Shape::Rect { w: 2.0, h: 3.0 }, Shape::Empty] {
        println!("{}", area(&s));
    }
    println!("{:?} {:?}", parse(" 21 "), parse("x"));
    let total: i32 = v.iter().map(|x| x * 10).sum();
    println!("{total} {:>5}|", "ab");
    let mut o = Some(3);
    let t = o.take();
    println!("{:?} {:?}", o, t);
}
"#);
    assert_eq!(status, 0);
    assert_eq!(
        out,
        "[1, 2, 3] 3\n[(\"a\", 3), (\"b\", 2), (\"c\", 1)]\nP { x: 1, y: 2 } true\n3\n6\n0\nSome(42) None\n60    ab|\nNone Some(3)\n"
    );
}

#[test]
fn macro_rules_expand_by_their_rules() {
    let (_, out) = run(r#"
macro_rules! pairs {
    ($($k:ident = $v:expr),* $(,)?) => { vec![$((stringify!($k), $v)),*] };
}
fn main() {
    macro_rules! otry {
        ($e:expr) => { match $e { Some(e) => e, None => panic!("none") } };
    }
    let n: u32 = otry!("7".parse().ok());
    println!("{} {:?}", n, pairs!(a = 1, b = 2 + 3,));
}
"#);
    assert_eq!(out, "7 [(\"a\", 1), (\"b\", 5)]\n");
}

#[test]
fn cfg_attributes_on_statements_follow_the_hosts_cfg() {
    let mut host = RustHost::default();
    host.cfg = vec![("feature".into(), Some("std".into()))];
    let (_, out) = run_with(
        r#"
fn main() {
    #[cfg(feature = "std")]
    println!("std");
    #[cfg(not(feature = "std"))]
    println!("no std");
    #[cfg(feature = "std")]
    let x = 1;
    #[cfg(not(feature = "std"))]
    let x = 2;
    println!("{x}");
}
"#,
        host,
    );
    assert_eq!(out, "std\n1\n");
}

#[test]
fn a_path_through_a_module_is_not_a_variable_of_its_name() {
    let (_, out) = run(r#"
mod rustc {
    pub fn parse(s: &str) -> usize { helper(s) }
    fn helper(s: &str) -> usize { s.len() }
    pub const LATEST: Version = Version::new(97);
    pub struct Version { pub minor: u32 }
    impl Version { pub const fn new(minor: u32) -> Self { Version { minor } } }
}
fn main() {
    let rustc = "rustc";
    println!("{} {}", rustc::parse(rustc), rustc::LATEST.minor);
}
"#);
    assert_eq!(out, "5 97\n");
}

#[test]
fn a_panic_ends_with_101_and_exit_with_its_status() {
    assert_eq!(run("fn main() { let v: Vec<u8> = vec![]; v[1]; }").0, 101);
    assert_eq!(run("fn main() { std::process::exit(3); }").0, 3);
    let (status, _) = run(r#"fn main() -> Result<(), String> { Err("no".to_string()) }"#);
    assert_eq!(status, 1);
}

#[test]
fn environment_and_files_are_the_hosts() {
    let dir = std::env::temp_dir().join(format!("uast-rust-run-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut host = RustHost::default();
    host.env = vec![("OUT_DIR".into(), dir.to_string_lossy().into_owned())];
    let (status, out) = run_with(
        r#"
use std::{env, fs, path::PathBuf};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("x.rs"), "pub const X: u8 = 1;").unwrap();
    println!("{}", env::var("MISSING").unwrap_or_default().is_empty());
    println!("{}", fs::read_to_string(out.join("x.rs")).unwrap());
}
"#,
        host,
    );
    assert_eq!(status, 0);
    assert_eq!(out, "true\npub const X: u8 = 1;\n");
    std::fs::remove_dir_all(&dir).unwrap();
}
