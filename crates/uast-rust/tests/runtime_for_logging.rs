//! What Chromium's Rust logger (base/logging/rust_logger) and the `log`
//! crate use as they start up: `mem::transmute`, C strings, `..=` ranges,
//! statics inside functions, `Once` and panic hooks. Each program prints
//! what rustc's build of it prints.

use uast_rust::{RustHost, SourceFile, run_source};

fn run(path: &str, text: &str) -> (i32, String, String) {
    let file = SourceFile {
        path: path.into(),
        text: text.into(),
        owns_directory: true,
    };
    let finished = run_source(file, RustHost::default()).unwrap();
    (
        finished.status,
        String::from_utf8(finished.stdout).unwrap(),
        String::from_utf8(finished.stderr).unwrap(),
    )
}

#[test]
fn transmute_makes_enum_variants_and_float_bits() {
    let (status, out, _) = run(
        "main.rs",
        r#"
#[repr(usize)]
#[derive(Debug, Clone, Copy, PartialEq)]
enum Level { Off = 0, Error = 1, Warn = 2 }
fn level(n: usize) -> Level {
    unsafe { std::mem::transmute(n) }
}
fn main() {
    println!("{:?} {:?}", level(0), level(2));
    println!("{:?}", unsafe { std::mem::transmute::<usize, Level>(1) });
    let l: Level = unsafe { std::mem::transmute(2usize) };
    println!("{:?}", l);
    let bits: u64 = unsafe { std::mem::transmute(1.5f64) };
    println!("{bits:#x}");
    let back: f64 = unsafe { std::mem::transmute(bits) };
    println!("{back}");
}
"#,
    );
    assert_eq!(status, 0);
    assert_eq!(out, "Off Warn\nError\nWarn\n0x3ff8000000000000\n1.5\n");
}

#[test]
fn c_strings_hold_bytes_and_show_as_rustc_shows_them() {
    let (status, out, _) = run(
        "main.rs",
        r#"
use std::ffi::{CStr, CString};
fn main() {
    let c = c"a\tb\x01é";
    println!("{:?} {:?} {}", c, c.to_bytes(), c.to_bytes_with_nul().len());
    println!("{:?}", CString::new("x\0y").is_err());
    println!("{:?}", CStr::from_bytes_with_nul(b"hi\0").map(|s| s.to_str().unwrap().to_string()));
    println!("{:?}", CStr::from_bytes_with_nul(b"h\0i\0").is_err());
    let owned = CString::new("abc").unwrap();
    println!("{:?} {}", owned.as_c_str().to_string_lossy(), owned.as_bytes().len());
}
"#,
    );
    assert_eq!(status, 0);
    assert_eq!(
        out,
        "\"a\\tb\\x01é\" [97, 9, 98, 1, 195, 169] 7\ntrue\nOk(\"hi\")\ntrue\n\"abc\" 3\n"
    );
}

#[test]
fn inclusive_ranges_from_the_start_slice() {
    let (status, out, _) = run(
        "main.rs",
        "fn main() {\n    let v = [1, 2, 3, 4];\n    println!(\"{:?} {:?}\", &v[..=1], &v[1..=2]);\n}\n",
    );
    assert_eq!(status, 0);
    assert_eq!(out, "[1, 2] [2, 3]\n");
}

#[test]
fn a_static_in_a_function_is_made_once() {
    let (status, out, _) = run(
        "main.rs",
        r#"
use std::sync::atomic::{AtomicUsize, Ordering};
fn count() -> usize {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    CALLS.fetch_add(1, Ordering::Relaxed) + 1
}
fn init() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| println!("ran"));
}
fn main() {
    count();
    count();
    println!("{}", count());
    init();
    init();
}
"#,
    );
    assert_eq!(status, 0);
    assert_eq!(out, "3\nran\n");
}

#[test]
fn a_panic_hook_runs_with_the_panics_message_and_place() {
    let (status, out, err) = run(
        "src/main.rs",
        r#"
fn fail(n: i32) {
    panic!("boom {}", n);
}
fn main() {
    std::panic::set_hook(Box::new(|info| {
        let l = info.location().unwrap();
        println!("hook: {} at {}:{}:{}", info.payload_as_str().unwrap_or("?"), l.file(), l.line(), l.column());
    }));
    let hook = std::panic::take_hook();
    std::panic::set_hook(hook);
    fail(7);
}
"#,
    );
    assert_eq!(status, 101);
    assert_eq!(out, "hook: boom 7 at src/main.rs:3:5\n");
    assert_eq!(err, "");
}

#[test]
fn without_a_hook_a_panic_names_its_place() {
    let (status, out, err) = run(
        "src/main.rs",
        r#"
fn main() {
    let _ = std::panic::take_hook();
    let v = 4;
    if v > 3 { panic!("v is {}", v); }
}
"#,
    );
    assert_eq!(status, 101);
    assert_eq!(out, "");
    assert_eq!(err, "thread 'main' panicked at src/main.rs:5:16:\nv is 4\n");
}

#[test]
fn a_static_in_a_function_names_the_functions_items_and_keeps_writes() {
    let (status, out, _) = run(
        "main.rs",
        r#"
static mut G: u32 = 0;
fn value() -> usize { const INITIAL: usize = 7; static VALUE: usize = INITIAL; VALUE }
fn next() -> u32 { static mut COUNT: u32 = 0; unsafe { COUNT += 1; COUNT } }
fn bump() -> u32 { unsafe { G += 1; G } }
fn outer() -> usize { static VALUE: usize = 7; fn inner() -> usize { VALUE } inner() }
fn by_reference() -> u32 { static mut N: u32 = 0; unsafe { let r = &mut N; *r += 5; N } }
mod inline {
    pub fn count() -> u32 {
        const START: u32 = 10;
        static mut C: u32 = START;
        unsafe { C = C + 1; C }
    }
}
fn main() {
    println!("{} {} {} {} {}", value(), next(), next(), bump(), bump());
    println!("{} {} {}", outer(), by_reference(), by_reference());
    println!("{} {}", inline::count(), inline::count());
}
"#,
    );
    assert_eq!(status, 0);
    assert_eq!(out, "7 1 2 1 2\n7 5 10\n11 12\n");
}

#[test]
fn c_strings_compare_order_and_hash_by_their_bytes() {
    let (status, out, _) = run(
        "main.rs",
        r#"
use std::collections::{BTreeSet, HashMap};
use std::ffi::{CStr, CString};
fn main() {
    let a = CString::new("abc").unwrap();
    let b = CString::new("abc").unwrap();
    println!("{} {} {} {}", a == b, c"a" < c"b", c"b" < c"a", a.as_c_str() == c"abc");
    let mut m = HashMap::new();
    m.insert(a.clone(), 1);
    println!("{:?}", m.get(&b));
    let s: BTreeSet<&CStr> = [c"b", c"a", c"b"].into_iter().collect();
    println!("{:?}", s);
}
"#,
    );
    assert_eq!(status, 0);
    assert_eq!(out, "true true false true\nSome(1)\n{\"a\", \"b\"}\n");
}

#[test]
fn statics_from_nested_macro_expansions_stay_apart() {
    let (status, out, _) = run(
        "main.rs",
        r#"
macro_rules! inner { () => {{ static Y: usize = 2; Y }}; }
macro_rules! outer { () => {{ static X: usize = 1; fn nested() -> usize { inner!() } X + 10 * nested() }}; }
fn main() {
    println!("{}", outer!());
    let z = { static A: usize = { static B: usize = 4; B } + 1; A };
    println!("{}", z);
}
"#,
    );
    assert_eq!(status, 0);
    assert_eq!(out, "21\n5\n");
}
