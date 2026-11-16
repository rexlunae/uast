//! A crate loaded as a library, its functions called from outside as a
//! cxx bridge's C++ calls them: Chromium's Rust logger and the crates it
//! names by their build targets.

use uast_eval::Value;
use uast_rust::{Dependency, RustHost, RustLibrary, SourceFile};

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: path.into(),
        text: text.into(),
        owns_directory: true,
    }
}

const SEVERITY: &str = r#"
pub mod root {
    pub mod logging {
        pub const LOGGING_INFO: i32 = 0;
        pub const LOGGING_WARNING: i32 = 1;
    }
}
"#;

const LOGGER: &str = r#"
chromium::import! {
    "//base/logging:log_severity_bindgen" as log_severity_bindgen;
    pub "//base/levels";
}

use log_severity_bindgen::root::logging::{LOGGING_INFO, LOGGING_WARNING};
use std::pin::Pin;
use std::sync::atomic::{AtomicI32, Ordering};

pub mod private {
    // What the standard library has that is no value is nothing here.
    pub use std::format_args;
    pub use std::sync::atomic::Ordering;
}

static LEVEL: AtomicI32 = AtomicI32::new(-1);

struct Wrapper;

impl std::fmt::Write for Pin<&mut Wrapper> {
    fn write_str(&mut self, _: &str) -> std::fmt::Result {
        Ok(())
    }
}

fn init_rust_logging() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| LEVEL.store(LOGGING_INFO, Ordering::Relaxed));
}

fn update_rust_log_level(level: i32) {
    LEVEL.store(level + LOGGING_WARNING * 100 + levels::OFFSET, private::Ordering::Relaxed);
}

pub fn level() -> i32 {
    LEVEL.load(Ordering::Relaxed)
}

fn fail(n: i32) -> i32 {
    if n > 1 {
        panic!("{n} is too many");
    }
    n
}
"#;

fn library() -> RustLibrary {
    RustLibrary::load(
        file("rust_logger/lib.rs", LOGGER),
        &[
            Dependency {
                name: "//base/logging:log_severity_bindgen".into(),
                root: file("bindgen/severity.rs", SEVERITY),
                features: vec![],
            },
            Dependency {
                name: "//base/levels".into(),
                root: file("levels/lib.rs", "pub const OFFSET: i32 = 1000;"),
                features: vec![],
            },
        ],
        RustHost::default(),
    )
    .unwrap()
}

fn call(library: &mut RustLibrary, path: &str, arguments: Vec<Value>) -> Value {
    let path: Vec<String> = path.split("::").map(String::from).collect();
    library.call(&path, arguments).unwrap()
}

#[test]
fn a_library_keeps_its_state_between_calls_and_reaches_its_build_targets() {
    let mut library = library();
    assert!(matches!(
        call(&mut library, "level", vec![]),
        Value::Int(-1)
    ));
    call(&mut library, "init_rust_logging", vec![]);
    call(&mut library, "init_rust_logging", vec![]);
    assert!(matches!(call(&mut library, "level", vec![]), Value::Int(0)));
    call(&mut library, "update_rust_log_level", vec![Value::Int(2)]);
    assert!(matches!(
        call(&mut library, "level", vec![]),
        Value::Int(1102)
    ));
}

#[test]
fn a_panic_out_of_a_library_function_is_an_error_after_its_message() {
    let mut library = library();
    assert!(matches!(
        call(&mut library, "fail", vec![Value::Int(1)]),
        Value::Int(1)
    ));
    let error = library
        .call(&["fail".to_string()], vec![Value::Int(4)])
        .unwrap_err();
    assert!(
        error.message.contains("fail panicked (`4 is too many`)"),
        "{error}"
    );
    let printed = String::from_utf8(library.take_printed().1).unwrap();
    assert!(
        printed.starts_with("thread 'main' panicked at rust_logger/lib.rs:"),
        "{printed}"
    );
    assert!(printed.ends_with("4 is too many\n"), "{printed}");
}
