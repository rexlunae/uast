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

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("uast-rust-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
#[test]
fn files_are_replaced_whole_and_created_only_when_new() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("files");
    std::fs::write(dir.join("old.txt"), "old").unwrap();
    std::fs::set_permissions(dir.join("old.txt"), std::fs::Permissions::from_mode(0o640)).unwrap();
    std::fs::write(dir.join("bad.txt"), [0xffu8, 0xfe]).unwrap();
    let mut host = RustHost::default();
    host.env = vec![("DIR".into(), dir.to_string_lossy().into_owned())];
    let (status, out) = run_with(
        r#"
use std::{env, fs, io::Read, path::PathBuf};
fn main() {
    let dir = PathBuf::from(env::var("DIR").unwrap());
    fs::write(dir.join("old.txt"), "new").unwrap();
    println!("{}", fs::read_to_string(dir.join("old.txt")).unwrap());
    let again = fs::File::create_new(dir.join("old.txt"));
    println!("{:?}", again.err().map(|e| e.kind()));
    println!("{}", fs::File::create_new(dir.join("fresh.txt")).is_ok());
    let mut s = String::new();
    let read = fs::File::open(dir.join("bad.txt")).unwrap().read_to_string(&mut s);
    println!("{:?} {:?}", read.err().map(|e| e.kind()), s);
}
"#,
        host,
    );
    let mode = std::fs::metadata(dir.join("old.txt"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status, 0);
    assert_eq!(
        out,
        "new\nSome(AlreadyExists)\ntrue\nSome(InvalidData) \"\"\n"
    );
    assert_eq!(mode, 0o640);
}

#[test]
fn modules_and_tails_configured_out_are_not_read() {
    let mut host = RustHost::default();
    host.cfg = vec![("unix".into(), None)];
    let (status, out) = run_with(
        r#"
#[cfg(windows)]
mod windows;
fn value() -> i32 {
    #[cfg(windows)]
    panic!("not here");
    #[cfg(unix)]
    7
}
fn main() {
    println!("{}", value());
}
"#,
        host,
    );
    assert_eq!((status, out.as_str()), (0, "7\n"));
}

#[cfg(unix)]
#[test]
fn a_spawned_child_runs_once_from_when_it_is_spawned() {
    let dir = temp_dir("spawn");
    let mut host = RustHost::default();
    host.env = vec![
        ("DIR".into(), dir.to_string_lossy().into_owned()),
        ("PATH".into(), std::env::var("PATH").unwrap_or_default()),
    ];
    let (status, out) = run_with(
        r#"
use std::{env, io::Write, path::PathBuf, process::{Command, Stdio}};
fn main() {
    let dir = PathBuf::from(env::var("DIR").unwrap());
    let marker = dir.join("ready.txt");
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(format!("echo x >> {}; cat", marker.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"hello").unwrap();
    let mut seen = false;
    for _ in 0..200 {
        if marker.exists() {
            seen = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let out = child.wait_with_output().unwrap();
    println!("{} {}", seen, String::from_utf8_lossy(&out.stdout));
}
"#,
        host,
    );
    let marker = std::fs::read_to_string(dir.join("ready.txt")).unwrap_or_default();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((status, out.as_str()), (0, "true hello\n"));
    assert_eq!(marker, "x\n");
}

#[test]
fn errors_keep_their_kind_and_imports_configured_out_are_not_bound() {
    let mut host = RustHost::default();
    host.cfg = vec![("unix".into(), None)];
    host.env = vec![("X".into(), "x".into())];
    let (status, out) = run_with(
        r#"
use std::io;
#[cfg(unix)]
use std::env;
#[cfg(windows)]
use std::fs as env;
fn main() {
    let e = io::Error::new(io::ErrorKind::NotFound, "missing");
    println!("{} {:?} {}", e.kind() == io::ErrorKind::NotFound, e.kind(), e);
    println!("{}", e.kind() == io::ErrorKind::Other);
    println!("{}", env::var("X").unwrap());
}
"#,
        host,
    );
    assert_eq!(
        (status, out.as_str()),
        (0, "true NotFound missing\nfalse\nx\n")
    );
}

#[test]
fn a_write_leaves_files_beside_its_target_alone() {
    let dir = temp_dir("beside");
    std::fs::write(dir.join("old.txt"), "old").unwrap();
    let beside = format!(".old.txt.{}.0.tmp", std::process::id());
    std::fs::write(dir.join(&beside), "keep").unwrap();
    let mut host = RustHost::default();
    host.env = vec![("DIR".into(), dir.to_string_lossy().into_owned())];
    let (status, _) = run_with(
        r#"
fn main() {
    let dir = std::path::PathBuf::from(std::env::var("DIR").unwrap());
    std::fs::write(dir.join("old.txt"), "new").unwrap();
}
"#,
        host,
    );
    let kept = std::fs::read_to_string(dir.join(&beside)).unwrap();
    let new = std::fs::read_to_string(dir.join("old.txt")).unwrap();
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status, 0);
    assert_eq!(
        (kept.as_str(), new.as_str(), left.len()),
        ("keep", "new", 2)
    );
}

/// `tests/programs/from_str.out` is what the program prints compiled by
/// rustc.
#[test]
fn from_str_by_a_types_path_is_what_parse_gives() {
    let (status, out) = run(include_str!("programs/from_str.rs"));
    let rustc = include_str!("programs/from_str.out");
    assert_eq!(status, 0);
    for (line, (ours, rustc)) in out.lines().zip(rustc.lines()).enumerate() {
        assert_eq!(ours, rustc, "line {}", line + 1);
    }
    assert_eq!(out.lines().count(), rustc.lines().count());
}
