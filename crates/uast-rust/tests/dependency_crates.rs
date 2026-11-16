//! A crate run with the crates it depends on, as Chromium's Rust logger
//! runs with the `log` crate: each dependency's items under its name, its
//! macros' `$crate` naming it, its features in its own `cfg`, and
//! `#[track_caller]` functions given their caller's place.

use std::path::{Path, PathBuf};
use uast_rust::{RustHost, run_crates};

/// Writes `files` under a directory of this test's own and gives it.
fn written(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "uast-rust-dependency-crates-{test}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let at = dir.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    dir
}

fn run(dir: &Path, dependencies: &[(&str, &str, &[&str])]) -> (i32, String) {
    run_featured(dir, dependencies, &[])
}

/// As [`run`], with the crate itself built with `features`.
fn run_featured(
    dir: &Path,
    dependencies: &[(&str, &str, &[&str])],
    features: &[&str],
) -> (i32, String) {
    let dependencies: Vec<(String, PathBuf, Vec<String>)> = dependencies
        .iter()
        .map(|(name, root, features)| {
            (
                name.to_string(),
                dir.join(root),
                features.iter().map(|f| f.to_string()).collect(),
            )
        })
        .collect();
    let mut host = RustHost::default();
    host.cfg.extend(
        features
            .iter()
            .map(|f| ("feature".to_string(), Some(f.to_string()))),
    );
    let finished = run_crates(&dir.join("main.rs"), &dependencies, host).unwrap();
    (finished.status, String::from_utf8(finished.stdout).unwrap())
}

const LIB: &str = r#"
pub mod imp;
pub use imp::Level;

#[macro_export]
macro_rules! say {
    ($level:expr, $($arg:tt)+) => {
        $crate::imp::say($level, format_args!($($arg)+), $crate::imp::loc())
    };
}

pub struct Record {
    level: Level,
    #[cfg(feature = "extra")]
    extra: u32,
}

impl Record {
    pub fn new(level: Level) -> Record {
        Record {
            level,
            #[cfg(feature = "extra")]
            extra: 7,
        }
    }
    // A method named as a field: called as the method.
    pub fn level(&self) -> Level {
        self.level
    }
    pub fn extra(&self) -> u32 {
        #[cfg(feature = "extra")]
        return self.extra;
        #[cfg(not(feature = "extra"))]
        return 0;
    }
}

pub trait Pairs {
    fn count(self) -> usize;
}

impl Pairs for () {
    fn count(self) -> usize {
        0
    }
}
"#;

const IMP: &str = r#"
use std::panic::Location;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level { Error, Warn }

#[track_caller]
pub fn loc() -> &'static Location<'static> {
    Location::caller()
}

pub fn say(level: Level, args: std::fmt::Arguments, at: &Location) {
    let record = crate::Record::new(level);
    println!("{:?} {} at line {} col {} ({})", record.level(), args, at.line(), at.column(), record.extra());
}
"#;

const MAIN: &str = r#"
use mylog::{Level, Pairs};

#[track_caller]
fn here() -> u32 {
    std::panic::Location::caller().line()
}

fn main() {
    mylog::say!(Level::Warn, "warned {}", 3);
    mylog::say!(Level::Error, "failed {x}", x = "now");
    println!("{} {}", here(), ().count());
}
"#;

#[test]
fn a_dependency_runs_under_its_name_with_its_macros_and_features() {
    let dir = written(
        "features",
        &[
            ("main.rs", MAIN),
            ("mylog/src/lib.rs", LIB),
            ("mylog/src/imp.rs", IMP),
        ],
    );
    let (status, out) = run(&dir, &[("mylog", "mylog/src/lib.rs", &["extra"])]);
    assert_eq!(status, 0);
    assert_eq!(
        out,
        "Warn warned 3 at line 10 col 5 (7)\nError failed now at line 11 col 5 (7)\n12 0\n"
    );
    let (status, out) = run(&dir, &[("mylog", "mylog/src/lib.rs", &[])]);
    assert_eq!(status, 0);
    assert_eq!(
        out,
        "Warn warned 3 at line 10 col 5 (0)\nError failed now at line 11 col 5 (0)\n12 0\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_method_on_a_slice_of_a_container_changes_the_container() {
    let dir = written(
        "slices",
        &[(
            "main.rs",
            r#"
fn main() {
    let mut buf = [0u8; 6];
    buf[..2].copy_from_slice(&[9, 8]);
    buf[4..].fill(5);
    println!("{:?}", buf);
    let mut v = vec![5, 4, 3, 2, 1];
    v[1..4].sort();
    println!("{:?}", v);
    v[..3].reverse();
    v[3..].swap(0, 1);
    println!("{:?}", v);
}
"#,
        )],
    );
    let (status, out) = run(&dir, &[]);
    assert_eq!(status, 0);
    assert_eq!(
        out,
        "[9, 8, 0, 0, 5, 5]\n[5, 2, 3, 4, 1]\n[3, 2, 5, 1, 4]\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn each_crate_has_its_own_macros_features_and_paths() {
    let dir = written(
        "own",
        &[
            (
                "a/src/lib.rs",
                r#"
#[macro_export]
macro_rules! m { () => { 1 } }
pub enum E { X, Y }
pub mod inner {
    use crate::E::*;
    pub fn y() -> u32 { match super::pick() { X => 10, Y => 20 } }
}
pub fn pick() -> E { E::Y }
#[cfg(feature = "rootonly")]
pub fn leaked() -> u32 { 1 }
#[cfg(not(feature = "rootonly"))]
pub fn leaked() -> u32 { 0 }
#[track_caller]
pub fn loc() -> u32 { std::panic::Location::caller().line() }
"#,
            ),
            (
                "b/src/lib.rs",
                "#[macro_export]\nmacro_rules! m { () => { 2 } }\n",
            ),
            (
                "main.rs",
                r#"use a::loc;
fn main() {
    println!("{} {}", a::m!(), b::m!());
    println!("{} {}", a::inner::y(), a::leaked());
    println!("{}", loc());
}
"#,
            ),
        ],
    );
    // The crate's own feature is not its dependency's.
    let (status, out) = run_featured(
        &dir,
        &[("a", "a/src/lib.rs", &[]), ("b", "b/src/lib.rs", &[])],
        &["rootonly"],
    );
    assert_eq!(status, 0);
    assert_eq!(out, "1 2\n20 0\n5\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn macros_fields_and_copies_mean_what_rustc_reads() {
    let dir = written(
        "meanings",
        &[(
            "main.rs",
            r#"
mod api {
    macro_rules! m { () => { 1 }; }
    pub(crate) use m;
}
mod own {
    pub struct Location;
    impl Location {
        pub fn caller(x: &mut u32) -> u32 { *x += 1; 5 }
    }
}
struct R { level: fn() -> u32 }
impl R { fn level(&self) -> u32 { 2 } }
fn one() -> u32 { 1 }
#[derive(Copy, Debug)]
struct P(u8);
impl Clone for P { fn clone(&self) -> P { panic!("cloned") } }
#[track_caller]
fn outer() -> (u32, u32) {
    let f = || std::panic::Location::caller().line();
    (f(), std::panic::Location::caller().line())
}
fn main() {
    println!("{}", api::m!());
    let mut n = 0;
    println!("{} {}", own::Location::caller(&mut n), n);
    let r = R { level: one };
    println!("{} {}", r.level(), (r.level)());
    let mut d = [P(0), P(0)];
    d.copy_from_slice(&[P(1), P(2)]);
    println!("{:?}", d);
    let (inner, at) = outer();
    println!("{} {}", inner, at);
}
"#,
        )],
    );
    let (status, out) = run(&dir, &[]);
    assert_eq!(status, 0);
    // A closure's caller is its own place; the function's is main's call.
    assert_eq!(out, "1\n5 1\n2 1\n[P(1), P(2)]\n20 32\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn operands_run_in_order_and_paths_follow_aliases_reexports_and_globs() {
    let dir = written(
        "followed",
        &[(
            "main.rs",
            r#"
mod m {
    use std as rust_std;
    pub use rust_std::string::String as Text;
}
mod facade {
    pub use std::panic::Location;
}
mod inner {
    pub mod deeper {
        pub use super::super::facade::Location as Place;
    }
}
struct S { f: fn() -> u32 }
fn left() -> u32 { print!("L"); 1 }
fn right() -> S { print!("R"); S { f: two } }
fn two() -> u32 { 2 }
fn take(a: u32, b: u32) -> u32 { a * 10 + b }
fn globbed() -> u32 {
    use std::panic::*;
    Location::caller().line()
}
fn main() {
    println!(" {}", left() + (right().f)());
    println!(" {}", take(left(), (right().f)()));
    println!("{}", m::Text::from("text").len());
    println!("{}", facade::Location::caller().line());
    println!("{}", inner::deeper::Place::caller().line());
    println!("{}", globbed());
}
"#,
        )],
    );
    let (status, out) = run(&dir, &[]);
    assert_eq!(status, 0);
    // What rustc's build prints.
    assert_eq!(out, "LR 3\nLR 12\n4\n27\n28\n21\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_reexport_is_followed_only_where_it_is_and_where_the_path_goes() {
    let dir = written(
        "shadowed",
        &[(
            "main.rs",
            r#"
mod a {
    #[cfg(any())]
    pub use std::panic::Location;
    pub struct Location;
    impl Location { pub fn caller() -> u32 { 7 } }
    pub fn go() -> u32 { Location::caller() }
}
pub use std::panic::Location;
fn main() {
    println!("{}", a::go());
    println!("{}", a::Location::caller());
    {
        struct Location;
        impl Location { fn caller() -> u32 { 8 } }
        println!("{}", Location::caller());
    }
    println!("{}", crate::Location::caller().line());
    println!("{}", Location::caller().line());
}
"#,
        )],
    );
    let (status, out) = run(&dir, &[]);
    assert_eq!(status, 0);
    // What rustc's build prints: the configured-out re-export and the
    // block's own item hide nothing.
    assert_eq!(out, "7\n7\n8\n18\n19\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_use_or_reexport_that_names_itself_is_an_error_not_a_walk_without_end() {
    // Each is refused by rustc (E0432); the first of each pair grows the
    // path on every step, the second goes round at one length.
    let cases = [
        (
            "mod a { pub use crate::a::X::Y as X; }\nfn main() { a::X::caller(); }\n",
            "the `pub use` of `a::X` names itself",
        ),
        (
            "mod a { pub use crate::b::X; }\nmod b { pub use crate::a::X; }\nfn main() { a::X::caller(); }\n",
            "the `pub use` of `a::X` names itself",
        ),
        (
            "use b::q as a;\nuse a::q as b;\nfn main() { a::z(); }\n",
            "the `use` of `a` names itself",
        ),
        (
            "use b as a;\nuse a as b;\nfn main() { a::z(); }\n",
            "the `use` of `a` names itself",
        ),
    ];
    for (n, (source, message)) in cases.iter().enumerate() {
        let dir = written(&format!("cycle{n}"), &[("main.rs", source)]);
        let error = run_crates(&dir.join("main.rs"), &[], RustHost::default())
            .err()
            .unwrap_or_else(|| panic!("case {n} ran"));
        assert!(error.to_string().contains(message), "case {n}: {error}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
