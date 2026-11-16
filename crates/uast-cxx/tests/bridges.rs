//! C++ that includes the header a cxx bridge would have been generated
//! as, which nothing writes: the bridge's items are declared from the Rust
//! file itself.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use uast_core::Span;
use uast_preprocessor::{Config, Files, preprocess};
use uast_semantic::bridge::Bridge;
use uast_semantic::{Expression, ExpressionKind, Statement};

/// Files in memory, whose Rust files' bridges are read with uast-rust.
struct Tree {
    files: HashMap<PathBuf, String>,
    bridges: HashMap<PathBuf, Rc<[Bridge]>>,
}

impl Files for Tree {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.files.get(path).map(|s| s.as_bytes().to_vec()))
    }

    fn bridge_headers(
        &mut self,
        source: &Path,
        bytes: &[u8],
    ) -> std::io::Result<Option<Vec<String>>> {
        let text = String::from_utf8_lossy(bytes);
        let bridges =
            uast_rust::bridges(&text).map_err(|e| std::io::Error::other(e.to_string()))?;
        if bridges.is_empty() {
            return Ok(None);
        }
        let mut headers = vec!["rust/cxx.h".to_string()];
        for b in &bridges {
            headers.extend(b.includes.iter().map(|i| i.file.clone()));
        }
        self.bridges.insert(source.to_path_buf(), Rc::from(bridges));
        Ok(Some(headers))
    }
}

/// `main.cc` among `files`, read with its bridges, for no platform.
fn parse(files: &[(&str, &str)]) -> Result<uast_cxx::Unit, String> {
    parse_for(files, None)
}

/// `main.cc` among `files`, read with its bridges, for the platform whose
/// Rust `cfg` settings are `cfg` when given.
fn parse_for(
    files: &[(&str, &str)],
    cfg: Option<&[(String, Option<String>)]>,
) -> Result<uast_cxx::Unit, String> {
    let mut tree = Tree {
        files: files
            .iter()
            .map(|(p, s)| (PathBuf::from(p), s.to_string()))
            .collect(),
        bridges: HashMap::new(),
    };
    let config = Config {
        cplusplus: true,
        include_dirs: vec![PathBuf::from("")],
        ..Default::default()
    };
    let preprocessed =
        preprocess(Path::new("main.cc"), &config, &mut tree).map_err(|e| e.to_string())?;
    Ok(match cfg {
        Some(cfg) => uast_cxx::parse_bridged_for(&preprocessed, &tree.bridges, &|c| {
            uast_rust::cfg_holds(c, cfg)
        }),
        None => uast_cxx::parse_bridged(&preprocessed, &tree.bridges),
    })
}

/// What `main` of `main.cc` among `files` gives.
fn run(files: &[(&str, &str)]) -> Result<i128, String> {
    run_for(files, None)
}

/// What `main` of `main.cc` among `files` gives, read for the platform
/// whose `cfg` settings are `cfg` when given.
fn run_for(
    files: &[(&str, &str)],
    cfg: Option<&[(String, Option<String>)]>,
) -> Result<i128, String> {
    let unit = parse_for(files, cfg)?;
    if !unit.errors.is_empty() {
        return Err(format!("{:?}", unit.errors));
    }
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower(&mut sema, "main").map_err(|e| e.to_string())?;
    let mut program = lowered.program;
    program
        .check()
        .map_err(|e| format!("does not check: {e:?}"))?;
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: Expression::new(
            ExpressionKind::Call {
                function: lowered.entry,
                arguments: vec![],
            },
            Span::EMPTY,
        ),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    let module = interpreter
        .run(program)
        .map_err(|e| format!("runs: {:?}", e.value))?;
    let uast_eval::Value::Map(map) = module else {
        return Err("not a module".into());
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => Ok(n),
        other => Err(format!("main gave {other:?}")),
    }
}

const CXX_H: &str = r#"
#pragma once
namespace rust {
inline namespace cxxbridge1 {
class Str { const char *ptr; unsigned long len; public: Str() : ptr(""), len(0) {} };
template <typename T> class Box { T *ptr; };
template <typename T> class Slice { T *ptr; unsigned long len; };
}
}
"#;

const GLUE: &str = r#"
#[cxx::bridge(namespace = "base::glue")]
mod ffi {
    #[derive(Clone)]
    struct Point {
        x: i32,
        #[cxx_name = "weight"]
        y: u8,
    }
    #[repr(u8)]
    enum Shade {
        Light = 3,
        Dark = 9,
    }
    unsafe extern "C++" {
        include!("base/context.h");
        type Context;
    }
    extern "Rust" {
        type Parser;
        fn parse(text: &str, context: &Context) -> Box<Parser>;
        fn count(self: &Parser) -> usize;
        #[namespace = "base::other"]
        fn shift(p: Point, bytes: &[u8]) -> Point;
    }
}
"#;

/// The records and enumerations a bridge shares are declared as C++
/// reads them, in their namespaces, with the names C++ gives their
/// members; its functions and opaque types are declared, with cxx's
/// types, for the calls that name them.
#[test]
fn a_bridge_header_is_declared_from_its_rust_file() {
    let main = r#"
#include "base/glue.rs.h"
int main() {
    base::glue::Point p{4, 200};
    static_assert(sizeof(base::glue::Shade) == 1);
    using Parsed = decltype(base::glue::parse(::rust::Str(), *(const base::glue::Context *)nullptr));
    using Counted = decltype(((const base::glue::Parser *)nullptr)->count());
    using Shifted = decltype(base::other::shift(base::glue::Point{}, ::rust::Slice<const unsigned char>()));
    Shifted q = p;
    return q.x + q.weight + static_cast<int>(base::glue::Shade::Dark) + sizeof(Parsed) + sizeof(Counted) * 2 + sizeof(Shifted) * 4;
}
"#;
    let got = run(&[
        ("main.cc", main),
        ("base/glue.rs", GLUE),
        (
            "base/context.h",
            "#pragma once\nnamespace base::glue { struct Context; }\n",
        ),
        ("rust/cxx.h", CXX_H),
    ]);
    // 4 + 200 + 9, rust::Box 8, size_t 8, Point 8.
    assert_eq!(got, Ok(4 + 200 + 9 + 8 + 16 + 32));
}

const NUMBERS: &str = r#"
#[cxx::bridge]
mod ffi {
    #[repr(align(16))]
    struct Aligned {
        value: u8,
    }
    struct Holder {
        a: Aligned,
        b: u8,
    }
    #[repr(i64)]
    enum Wide {
        Low = -9223372036854775808,
        High = 9223372036854775807,
    }
    #[repr(u64)]
    enum Unsigned {
        Top = 18446744073709551615,
    }
}
"#;

/// A record's `repr(align(N))` is its alignment in C++ too, and an
/// enumeration's values reach the ends of its 64-bit representation.
#[test]
fn a_bridge_keeps_alignments_and_extreme_values() {
    let main = r#"
#include "numbers.rs.h"
int main() {
    Holder h{};
    long offset = (const char *)&h.b - (const char *)&h;
    long long low = static_cast<long long>(Wide::Low);
    long long high = static_cast<long long>(Wide::High);
    unsigned long long top = static_cast<unsigned long long>(Unsigned::Top);
    int ends = (low == -9223372036854775807LL - 1) + 2 * (high == 9223372036854775807LL)
        + 4 * (top == 18446744073709551615ULL);
    return ends * 1000 + offset * 100 + sizeof(Holder) + alignof(Aligned) * 3;
}
"#;
    let got = run(&[
        ("main.cc", main),
        ("numbers.rs", NUMBERS),
        ("rust/cxx.h", CXX_H),
    ]);
    // All three ends, `b` after the 16 bytes of `a`, Holder 32, Aligned 16.
    assert_eq!(got, Ok(7 * 1000 + 16 * 100 + 32 + 16 * 3));
}

const GATED: &str = r#"
#[cxx::bridge]
mod ffi {
    #[cfg(target_os = "linux")]
    struct Pair {
        x: i32,
    }
    #[cfg(not(target_os = "linux"))]
    struct Pair {
        x: i64,
    }
    struct Fields {
        always: u8,
        #[cfg(any())]
        never: u64,
    }
    struct Plain {
        x: i32,
    }
    enum Shade {
        Light = 1,
        #[cfg(target_os = "linux")]
        Penguin = 7,
        Dark = 9,
    }
    extern "Rust" {
        type Engine;
        #[cfg(target_os = "linux")]
        fn on_linux(self: &Engine) -> u8;
        #[cfg(not(target_os = "linux"))]
        fn elsewhere(self: &Engine) -> u16;
    }
}

#[cfg(windows)]
#[cxx::bridge]
mod windows {
    struct Only {
        x: i32,
    }
}
"#;

/// Read for no platform, what Rust declares under a condition is not
/// declared at all: each such item, and each bridge under one, is an
/// error, and what is unconditional is still declared.
#[test]
fn a_bridge_item_under_a_condition_is_an_error_not_a_declaration() {
    let main = r#"
#include "gated.rs.h"
int main() { return Plain{5}.x; }
"#;
    let unit = parse(&[
        ("main.cc", main),
        ("gated.rs", GATED),
        ("rust/cxx.h", CXX_H),
    ])
    .unwrap();
    let messages: Vec<&str> = unit.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "Pair in the cxx bridge ffi is declared under cfg(target_os = \"linux\"), and the unit is read for no platform",
            "Pair in the cxx bridge ffi is declared under cfg(not(target_os = \"linux\")), and the unit is read for no platform",
            "Fields in the cxx bridge ffi is declared under cfg(any()), and the unit is read for no platform",
            "Shade in the cxx bridge ffi is declared under cfg(target_os = \"linux\"), and the unit is read for no platform",
            "on_linux in the cxx bridge ffi is declared under cfg(target_os = \"linux\"), and the unit is read for no platform",
            "elsewhere in the cxx bridge ffi is declared under cfg(not(target_os = \"linux\")), and the unit is read for no platform",
            "the cxx bridge windows is declared under cfg(windows), and the unit is read for no platform",
        ]
    );
    let mut sema = uast_cxx::sema::Sema::new(unit);
    assert!(uast_cxx::lower::lower(&mut sema, "main").is_ok());
}

/// Read for a platform, a bridge declares what Rust declares there: the
/// item, field, variant, method and bridge whose condition holds, and
/// nothing whose condition does not.
#[test]
fn a_bridge_read_for_a_platform_declares_what_its_conditions_keep() {
    let setting = |pairs: &[(&str, Option<&str>)]| -> Vec<(String, Option<String>)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.map(str::to_string)))
            .collect()
    };
    let linux = setting(&[("target_os", Some("linux")), ("unix", None)]);
    let windows = setting(&[("target_os", Some("windows")), ("windows", None)]);
    let on_linux = r#"
#include "gated.rs.h"
int main() {
    using On = decltype(((const Engine *)nullptr)->on_linux());
    return sizeof(Pair) * 1000 + sizeof(Fields) * 100 + static_cast<int>(Shade::Penguin) * 10 + sizeof(On);
}
"#;
    let on_windows = r#"
#include "gated.rs.h"
int main() {
    using Else = decltype(((const Engine *)nullptr)->elsewhere());
    return Only{3}.x * 10000 + sizeof(Pair) * 1000 + sizeof(Fields) * 100 + static_cast<int>(Shade::Dark) * 10 + sizeof(Else);
}
"#;
    let files = |main| {
        [
            ("main.cc", main),
            ("gated.rs", GATED),
            ("rust/cxx.h", CXX_H),
        ]
    };
    // Pair's i32, Fields without `never`, Penguin, a u8.
    assert_eq!(run_for(&files(on_linux), Some(&linux)), Ok(4171));
    // The windows bridge's Only, Pair's i64, Dark, a u16.
    assert_eq!(run_for(&files(on_windows), Some(&windows)), Ok(38192));
    // What another platform declares is not there.
    let unit = parse_for(&files(on_windows), Some(&linux)).unwrap();
    let mut sema = uast_cxx::sema::Sema::new(unit);
    assert!(uast_cxx::lower::lower(&mut sema, "main").is_err());
}

const EXCLUSIVE: &str = r#"
#[cxx::bridge]
mod ffi {
    #[cfg(unix)]
    #[cxx_name = "LinuxPair"]
    struct Pair {
        x: i32,
    }
    #[cfg(windows)]
    #[namespace = "win"]
    struct Pair {
        x: i64,
    }
    struct Holder {
        p: Pair,
        #[cfg(not(unix,))]
        extra: u8,
    }
    extern "Rust" {
        fn make() -> Pair;
        fn take(p: Pair) -> u8;
    }
}
"#;

/// Where two items under exclusive conditions share a Rust name, a type
/// that names it is the one declared for the platform, in a signature
/// and in a field alike; and `not(unix,)` is read as rustc reads it.
#[test]
fn a_bridge_names_the_item_its_platform_declares() {
    let setting = |key: &str| vec![(key.to_string(), None)];
    let on_unix = r#"
#include "exclusive.rs.h"
int main() {
    using Made = decltype(make());
    using Took = decltype(take(LinuxPair{}));
    Holder h{};
    return sizeof(Made) * 1000 + sizeof(Holder) * 10 + sizeof(Took) + h.p.x;
}
"#;
    let on_windows = r#"
#include "exclusive.rs.h"
int main() {
    using Made = decltype(make());
    using Took = decltype(take(win::Pair{}));
    Holder h{};
    return sizeof(Made) * 1000 + sizeof(Holder) * 10 + sizeof(Took) + h.p.x + h.extra;
}
"#;
    let files = |main| {
        [
            ("main.cc", main),
            ("exclusive.rs", EXCLUSIVE),
            ("rust/cxx.h", CXX_H),
        ]
    };
    // LinuxPair's i32; Holder without `extra`; a u8.
    assert_eq!(run_for(&files(on_unix), Some(&setting("unix"))), Ok(4041));
    // win::Pair's i64; Holder with `extra`, padded to 16; a u8.
    assert_eq!(
        run_for(&files(on_windows), Some(&setting("windows"))),
        Ok(8161)
    );
}

/// A host whose globals are the functions Rust defines for the program's
/// bridges.
struct Bridged {
    globals: HashMap<String, uast_eval::Value>,
}

impl uast_eval::Host for Bridged {
    fn global(&mut self, name: &str) -> Option<uast_eval::Value> {
        self.globals.get(name).cloned()
    }
}

/// What `main` of `main.cc` among `files` gives, its calls across bridges
/// into Rust run in the Rust interpreter: each bridge's file is the root
/// of its crate.
fn run_bridged(files: &[(&str, &str)]) -> Result<i128, String> {
    let unit = parse(files)?;
    if !unit.errors.is_empty() {
        return Err(format!("{:?}", unit.errors));
    }
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower(&mut sema, "main").map_err(|e| e.to_string())?;
    let mut program = lowered.program;
    program
        .check()
        .map_err(|e| format!("does not check: {e:?}"))?;
    let texts: HashMap<String, String> = files
        .iter()
        .map(|(p, s)| (p.to_string(), s.to_string()))
        .collect();
    let globals = uast_rust::bridged_functions(
        &program,
        &mut |file| {
            texts.get(file).map(|text| uast_rust::BridgeCrate {
                root: uast_rust::SourceFile {
                    path: file.to_string(),
                    text: text.clone(),
                    owns_directory: true,
                },
                module: vec![],
                dependencies: vec![],
            })
        },
        Rc::new(uast_rust::RustHost::default),
    )
    .map_err(|e| e.to_string())?;
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: Expression::new(
            ExpressionKind::Call {
                function: lowered.entry,
                arguments: vec![],
            },
            Span::EMPTY,
        ),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(Bridged { globals });
    let module = interpreter.run(program).map_err(|e| match &e.value {
        uast_eval::Value::Str(s) => format!("runs: {s}"),
        other => format!("runs: {other:?}"),
    })?;
    let uast_eval::Value::Map(map) = module else {
        return Err("not a module".into());
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => Ok(n),
        other => Err(format!("main gave {other:?}")),
    }
}

const LOGGER: &str = r#"
use std::sync::atomic::{AtomicI32, Ordering};

#[cxx::bridge(namespace = "logging::internal")]
mod ffi {
    extern "Rust" {
        fn init_rust_logging();
        fn update_rust_log_level(min_log_level: i32);
        fn rust_log_level() -> i32;
        fn initialized() -> i32;
    }
}

static LEVEL: AtomicI32 = AtomicI32::new(-1);
static INITIALIZED: AtomicI32 = AtomicI32::new(0);

fn init_rust_logging() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        INITIALIZED.fetch_add(1, Ordering::Relaxed);
        LEVEL.store(0, Ordering::Relaxed);
    });
}

fn update_rust_log_level(min_log_level: i32) {
    LEVEL.store(min_log_level * 10 + 2, Ordering::Relaxed);
}

fn rust_log_level() -> i32 {
    LEVEL.load(Ordering::Relaxed)
}

fn initialized() -> i32 {
    INITIALIZED.load(Ordering::Relaxed)
}
"#;

/// A call of a function Rust defines for a bridge runs that function, in
/// the crate lowered from the bridge's file, which keeps its state from
/// one call to the next.
#[test]
fn a_call_across_a_bridge_runs_the_rust_function() {
    let main = r#"
#include "base/logging/rust_logger/lib.rs.h"
int main() {
    int before = logging::internal::rust_log_level();
    logging::internal::init_rust_logging();
    logging::internal::init_rust_logging();
    int after_init = logging::internal::rust_log_level();
    logging::internal::update_rust_log_level(3);
    return (before + 1) * 1000 + after_init * 100 + logging::internal::rust_log_level()
        + logging::internal::initialized() * 10000;
}
"#;
    let got = run_bridged(&[
        ("main.cc", main),
        ("base/logging/rust_logger/lib.rs", LOGGER),
        ("rust/cxx.h", CXX_H),
    ]);
    // Initialized once, -1 before, 0 after, then 3 * 10 + 2.
    assert_eq!(got, Ok(10032));
}

/// A panic cannot unwind out of a function a bridge calls: the program
/// stops there, with the panic's message.
#[test]
fn a_panic_across_a_bridge_stops_the_program() {
    let rust = r#"
#[cxx::bridge]
mod ffi {
    extern "Rust" {
        fn check(n: i32) -> i32;
    }
}

fn check(n: i32) -> i32 {
    if n > 2 {
        panic!("{n} is too many");
    }
    n
}
"#;
    let main = r#"
#include "check.rs.h"
int main() { return check(1) + check(5); }
"#;
    let got = run_bridged(&[("main.cc", main), ("check.rs", rust), ("rust/cxx.h", CXX_H)]);
    let error = got.expect_err("the panic stops the program");
    assert!(
        error.contains("check panicked (`5 is too many`)") && error.contains("aborts"),
        "{error}"
    );
}
