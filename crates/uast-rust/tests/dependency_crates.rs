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
    let finished = run_crates(&dir.join("main.rs"), &dependencies, RustHost::default()).unwrap();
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
