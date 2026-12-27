//! Pointers a C program uses as references to one value become Rust
//! references; the rest stay addresses. Either way the translation runs as
//! the C compiler's build of the same source does.
use std::{fs, path::Path, path::PathBuf, process::Command};
use uast_core::{Emitted, MappingError, NodeType, SourceLanguage, Span, Tree, structural};
use uast_rustgen::{CSource, TextEncoding, TextEncodings};
use uast_semantic::{Expression, ExpressionKind, Statement};
use uast_treesitter::{KindMapper, group, parse_with};

/// Keeps every grammar kind, as the C frontend expects.
struct Lossless;
impl KindMapper for Lossless {
    fn map(&self, node: tree_sitter::Node<'_>, _: &str) -> Result<Emitted, MappingError> {
        if node.parent().is_none() {
            structural(NodeType::MODULE, vec![])
        } else {
            group(node.kind())
        }
    }
}

// A function the source calls and does not declare is the system's, as
// the C library's are when its headers are left out.
const OPTIONS: uast_rustgen::COptions = uast_rustgen::COptions {
    externs_from_use: true,
    separate_units: false,
};

fn parsed(source: &str) -> Tree {
    let dialect: SourceLanguage = "code:c".parse().expect("dialect");
    parse_with(tree_sitter_c::LANGUAGE.into(), &dialect, &Lossless, source).expect("parses")
}

/// What `main` returns when the evaluator runs the program `source`
/// lowers to, its references and owners inferred: the program the Rust
/// is rendered from.
fn evaluated(path: &str, source: &str, text: &TextEncodings) -> i128 {
    let tree = parsed(source);
    let mut files = [CSource {
        path,
        source,
        tree: &tree,
        constants: &[],
    }];
    let (mut program, entry) =
        uast_rustgen::lower_c_set_encoded(files.as_mut_slice(), &OPTIONS, text).expect("lowers");
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: Expression::new(
            ExpressionKind::Call {
                function: entry.expect("defines main"),
                arguments: vec![],
            },
            Span::EMPTY,
        ),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    let module = interpreter
        .run(program)
        .unwrap_or_else(|e| panic!("{path} runs: {:?}", e.value));
    let uast_eval::Value::Map(map) = module else {
        panic!("a module");
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => n,
        other => panic!("main gave {other:?}"),
    }
}

fn compile(path: &str, source: &str, name: &str, text: &TextEncodings) -> Vec<(String, String)> {
    let tree = parsed(source);
    let mut files = [CSource {
        path,
        source,
        tree: &tree,
        constants: &[],
    }];
    let options = OPTIONS;
    uast_rustgen::compile_c_set_crate_encoded(files.as_mut_slice(), name, &options, text)
        .and_then(|krate| krate.tree())
        .and_then(|tree| uast_rustgen::render_crate(&tree))
        .unwrap_or_else(|e| panic!("{e}"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-rustgen-c-references")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes a rendered crate under `dir`, detached from this workspace.
fn write_crate(dir: &Path, files: &[(String, String)]) {
    for (path, contents) in files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        fs::write(target, contents).unwrap();
    }
}

fn cargo_run(manifest: &Path) -> std::process::Output {
    Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(manifest)
        .output()
        .unwrap()
}

/// The rendered file at `path`, its tokens separated by single spaces.
fn rendered(files: &[(String, String)], path: &str) -> String {
    let (_, contents) = files.iter().find(|(p, _)| p == path).expect("the file");
    contents.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Compiles a C program and its translation, compares their exit statuses
/// with each other and with what the evaluator's run of the inferred
/// program gives, and gives the translation's `main.rs`.
fn same_exit_status(name: &str, source: &str) -> String {
    same_exit_status_encoded(name, name, source, &TextEncodings::default())
}

/// [`same_exit_status`] of the program `name` with its text taken as
/// `text` says, built under `scratch`.
fn same_exit_status_encoded(
    scratch_name: &str,
    name: &str,
    source: &str,
    text: &TextEncodings,
) -> String {
    let dir = scratch(scratch_name);
    let files = compile(&format!("{name}.c"), source, name, text);
    let rs = dir.join("rs");
    write_crate(&rs, &files);
    let c_source = dir.join(format!("{name}.c"));
    fs::write(&c_source, source).unwrap();
    let c = dir.join("c-program");
    assert!(
        Command::new("cc")
            // The C library's memory functions, whose header the
            // translation does not read.
            .args(["-O1", "-include", "stdlib.h", "-include", "string.h", "-o"])
            .arg(&c)
            .arg(&c_source)
            .status()
            .unwrap()
            .success()
    );
    let expected = Command::new(&c).output().unwrap().status.code().unwrap();
    let output = cargo_run(&rs.join("Cargo.toml"));
    assert_eq!(
        output.status.code(),
        Some(expected),
        "exit status differs for {name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // An exit status keeps the low eight bits of what `main` returns.
    assert_eq!(
        evaluated(&format!("{name}.c"), source, text).rem_euclid(256),
        i128::from(expected),
        "the evaluator differs for {name}"
    );
    rendered(&files, "src/main.rs")
}

/// Each pointer parameter of `references.c` reaches one value of its
/// caller, so each is a reference: shared where it only reads, mutable
/// where it writes, optional where it may be null. The callers' variables
/// are used in place, with no address taken and no `unsafe`.
#[test]
fn pointers_to_one_value_are_references() {
    let main = same_exit_status("references", include_str!("c/references.c"));
    for expected in [
        "fn total ( mut p : & pair ) -> i64",
        "fn bump ( mut p : & mut pair , mut k : i32 )",
        "fn maybe ( mut p : Option < & mut pair > , mut k : i32 )",
        "fn clear ( mut c : & mut crate_ )",
        "fn first ( mut xs : Option < & i32 > ) -> i32",
        "fn b_or ( mut p : Option < & pair > , mut otherwise : i64 ) -> i64",
        // Null stops the program, naming the place in the source that
        // reads through it.
        "p . expect ( \"references.c:41:75: a null pointer is used to reach a value\" ) . b",
        "fn swap ( mut a : & mut i32 , mut b : & mut i32 )",
        "fn reset ( mut p : & mut pair , mut from : & pair )",
        "fn twice ( mut p : & mut pair ) -> i64",
        // A null check proves the reference reaches a value where it is
        // passed on, so the callee's stays a plain `&mut`.
        "bump ( & mut * p . as_deref_mut ( ) . expect ( \"",
        "bump ( & mut c . inner , 2i32 )",
        // A field of what a reference reaches is read as Rust reads it.
        "return ( p . a as i64 ) . wrapping_add ( p . b ) ;",
        "p . b = p . b . wrapping_add ( k as i64 ) ;",
        "maybe ( Some ( & mut x ) , 4i32 )",
        "maybe ( None , 4i32 )",
        "swap ( & mut n , & mut m )",
        "swap ( & mut c . cells [ 0u64 as usize ] , & mut n )",
        "reset ( & mut y , & x )",
        "first ( Some ( & m ) )",
        // The reference reaches an address, which stays one.
        "fn advance ( mut cursor : & mut * mut u8 )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    // Nothing takes a raw address of a local variable any more.
    assert!(!main.contains("& raw mut x"), "{main}");
    assert!(!main.contains("unsafe fn total"), "{main}");
    assert!(!main.contains("unsafe fn swap"), "{main}");
}

/// Where the evidence is missing the pointer stays `*mut u8`, as before:
/// moved along an array, kept, returned, read as other bytes, or given one
/// variable twice.
#[test]
fn other_pointers_stay_addresses() {
    let main = same_exit_status(
        "reference_fallbacks",
        include_str!("c/reference_fallbacks.c"),
    );
    for expected in [
        "unsafe fn sum ( mut p : * mut u8 , mut n : i32 ) -> i32",
        "unsafe fn keep ( mut p : * mut u8 )",
        "unsafe fn same ( mut p : * mut u8 ) -> * mut u8",
        "unsafe fn low_byte ( mut p : * mut u8 ) -> i32",
        "unsafe fn both ( mut a : * mut u8 , mut b : * mut u8 )",
        // `x` is given to `keep`, which keeps its address, so `x` stays in
        // memory and `set` is handed an address for it; `w` is not, and
        // is lent to the same `set` as an address for the call only.
        "unsafe fn set ( mut p : * mut u8 , mut v : i32 )",
        "set ( ( & raw mut w ) . cast :: < u8 > ( ) , 41i32 )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("& mut i32"), "{main}");
}

/// A library's exported functions take references too. One that reads or
/// writes through its pointer on every path, before anything else, takes
/// `&T` or `&mut T`: a null there had no meaning in C. One a caller may
/// pass null to takes an `Option`. The translated library and the C
/// library, linked into one harness, agree, on inputs bounded so that the
/// C runs only what it defines: the C library is built to stop at a
/// signed sum that overflows, which it did on the inputs of the whole
/// range, as `2v + 1` of a full-range `v` in `bump_watched` and `note`.
#[test]
fn exported_functions_take_references() {
    let dir = scratch("reference_library");
    let source = include_str!("c/reference_library.c");
    let files = compile("bank.c", source, "bank", &TextEncodings::default());
    write_crate(&dir.join("bank"), &files);
    let lib = rendered(&files, "src/lib.rs");
    for expected in [
        "pub fn deposit ( mut a : & mut account , mut amount : i64 )",
        "pub fn balance ( mut a : & account ) -> i64",
        "pub fn peek ( mut p : Option < & i32 > , mut fallback : i32 ) -> i32",
        "pub fn store_if ( mut p : Option < & mut i32 > , mut flag : i32 , mut v : i32 )",
        "pub fn credit ( mut a : & mut account , mut amount : i64 )",
        // Callers this file does not show may pass one account twice, or
        // an account and its own `id`: a pair one of which is written
        // stays a pair of addresses.
        "pub unsafe fn transfer ( mut from : * mut u8 , mut to : * mut u8 , mut amount : i64 ) -> i64",
        "pub unsafe fn rename_to ( mut a : * mut u8 , mut id : * mut u8 )",
        // Two that only read may share a value, and two whose values
        // cannot share bytes are apart.
        "pub fn total ( mut a : & account , mut b : & account ) -> i64",
        "pub fn add_small ( mut a : & mut account , mut n : & i16 )",
        // What the call writes by an address it is not given as a
        // reference, one that stays an address beside it, one a global
        // or a field holds, or a global's own, a caller may have pointed
        // at what it passes too: what may reach it stays an address.
        "pub unsafe fn stamp ( mut bytes : * mut u8 , mut n : i32 , mut q : * mut u8 ) -> i32",
        "pub unsafe fn bump_watched ( mut q : * mut u8 ) -> i32",
        "pub unsafe fn note ( mut l : & ledger , mut q : * mut u8 ) -> i32",
        "pub unsafe fn bump_tally ( mut q : * mut u8 ) -> i32",
        // What it reaches so cannot share bytes with this one.
        "pub unsafe fn sum_into ( mut xs : * mut u8 , mut n : i32 , mut out : Option < & mut i16 > )",
    ] {
        assert!(lib.contains(expected), "missing `{expected}` in:\n{lib}");
    }
    assert_eq!(lib.matches("unsafe fn").count(), 8, "{lib}");
    let c_source = dir.join("bank.c");
    fs::write(&c_source, source).unwrap();
    let object = dir.join("bank.o");
    assert!(
        Command::new("cc")
            // A signed sum that overflows, which C leaves undefined,
            // stops the program: the inputs are bounded to keep clear
            // of one.
            .args([
                "-O1",
                "-fPIC",
                "-fsanitize=signed-integer-overflow",
                "-fsanitize-undefined-trap-on-error",
                "-c",
                "-o",
            ])
            .arg(&object)
            .arg(&c_source)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("ar")
            .arg("rcs")
            .arg(dir.join("libcbank.a"))
            .arg(&object)
            .status()
            .unwrap()
            .success()
    );
    let harness = dir.join("harness");
    fs::create_dir_all(harness.join("src")).unwrap();
    fs::write(
        harness.join("Cargo.toml"),
        "[package]\nname = \"harness\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\nbank = { path = \"../bank\" }\n\n[workspace]\n",
    )
    .unwrap();
    fs::write(
        harness.join("build.rs"),
        format!(
            "fn main() {{ println!(\"cargo:rustc-link-search=native={}\"); println!(\"cargo:rustc-link-lib=static=cbank\"); }}",
            dir.display()
        ),
    )
    .unwrap();
    fs::write(harness.join("src/main.rs"), HARNESS).unwrap();
    let output = cargo_run(&harness.join("Cargo.toml"));
    assert!(
        output.status.success(),
        "{:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

const HARNESS: &str = r#"
mod c {
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Account { pub id: i32, pub balance: i64 }
    unsafe extern "C" {
        pub fn deposit(a: *mut Account, amount: i64);
        pub fn balance(a: *const Account) -> i64;
        pub fn peek(p: *const i32, fallback: i32) -> i32;
        pub fn store_if(p: *mut i32, flag: i32, v: i32);
        pub fn transfer(from: *mut Account, to: *mut Account, amount: i64) -> i64;
        pub fn credit(a: *mut Account, amount: i64);
        pub fn total(a: *const Account, b: *const Account) -> i64;
        pub fn add_small(a: *mut Account, n: *const i16);
        pub fn rename_to(a: *mut Account, id: *const i32);
        pub fn stamp(bytes: *mut u8, n: i32, q: *const i32) -> i32;
        pub fn sum_into(xs: *const i64, n: i32, out: *mut i16);
        pub fn watch(p: *mut i32);
        pub fn bump_watched(q: *const i32) -> i32;
        pub fn note(l: *const Ledger, q: *const i32) -> i32;
        pub fn tally_at() -> *mut i32;
        pub fn bump_tally(q: *const i32) -> i32;
    }
    #[repr(C)]
    pub struct Ledger { pub total: i64, pub seen: *mut i32 }
}
fn main() {
    let mut state = 0x9e3779b97f4a7c15u64;
    let mut next = || { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state };
    // Each input is bounded so that no sum the C computes overflows,
    // which C leaves undefined: balances and amounts within 2^39 of zero,
    // a number within 2^23, whose double and one more fits in 32 bits.
    for round in 0..2000 {
        let (id, start, amount) = (next() as i32, (next() as i64) >> 24, (next() as i64) >> 24);
        let mut rust = (bank::account { id, balance: start }, bank::account { id: 1, balance: amount });
        let mut c = (c::Account { id, balance: start }, c::Account { id: 1, balance: amount });
        bank::deposit(&mut rust.0, amount);
        unsafe { c::deposit(&mut c.0, amount) };
        assert_eq!(bank::balance(&rust.0), unsafe { c::balance(&c.0) }, "round {round}");
        let (from, to) = ((&raw mut rust.0).cast::<u8>(), (&raw mut rust.1).cast::<u8>());
        let moved = unsafe { bank::transfer(from, to, amount) };
        assert_eq!(moved, unsafe { c::transfer(&mut c.0, &mut c.1, amount) }, "round {round}");
        assert_eq!((rust.0.balance, rust.1.balance), (c.0.balance, c.1.balance));
        // One account as both: defined in C, and the same here.
        let again = unsafe { bank::transfer(from, from, amount) };
        let own: *mut c::Account = &mut c.0;
        assert_eq!(again, unsafe { c::transfer(own, own, amount) }, "round {round}");
        assert_eq!(rust.0.balance, c.0.balance);
        // An account renamed to its own id.
        unsafe { bank::rename_to(to, (&raw mut rust.1.id).cast::<u8>()) };
        unsafe { c::rename_to(&mut c.1, &raw const c.1.id) };
        assert_eq!(rust.1.id, c.1.id);
        bank::credit(&mut rust.1, amount);
        unsafe { c::credit(&mut c.1, amount) };
        assert_eq!(bank::total(&rust.1, &rust.1), unsafe { c::total(&c.1, &c.1) });
        let small = next() as i16;
        bank::add_small(&mut rust.0, &small);
        unsafe { c::add_small(&mut c.0, &small) };
        assert_eq!(rust.0.balance, c.0.balance);
        let v = (next() as i32) >> 8;
        assert_eq!(bank::peek(Some(&v), 3), unsafe { c::peek(&v, 3) });
        assert_eq!(bank::peek(None, v), unsafe { c::peek(std::ptr::null(), v) });
        let flag = (next() & 1) as i32;
        let (mut a, mut b) = (0i32, 0i32);
        bank::store_if(Some(&mut a), flag, v);
        unsafe { c::store_if(&mut b, flag, v) };
        assert_eq!(a, b);
        bank::store_if(None, 0, v);
        unsafe { c::store_if(std::ptr::null_mut(), 0, v) };
        // Each given what another address of the call reaches.
        let (mut rust_x, mut c_x) = (v, v);
        let rust_at = &raw mut rust_x;
        let c_at = &raw mut c_x;
        let stamped = unsafe { bank::stamp(rust_at.cast(), 4, rust_at.cast()) };
        assert_eq!(stamped, unsafe { c::stamp(c_at.cast(), 4, c_at) }, "round {round}");
        assert_eq!(rust_x, c_x);
        let (mut rust_x, mut c_x) = (v, v);
        let rust_at = &raw mut rust_x;
        let c_at = &raw mut c_x;
        unsafe { bank::watch(rust_at.cast()) };
        unsafe { c::watch(c_at) };
        let bumped = unsafe { bank::bump_watched(rust_at.cast()) };
        assert_eq!(bumped, unsafe { c::bump_watched(c_at) }, "round {round}");
        assert_eq!(rust_x, c_x);
        let (mut rust_x, mut c_x) = (v, v);
        let rust_at = &raw mut rust_x;
        let c_at = &raw mut c_x;
        let ledger = bank::ledger { total: 0, seen: rust_at.cast() };
        let noted = unsafe { bank::note(&ledger, rust_at.cast()) };
        let c_ledger = c::Ledger { total: 0, seen: c_at };
        assert_eq!(noted, unsafe { c::note(&c_ledger, c_at) }, "round {round}");
        assert_eq!(rust_x, c_x);
        let tallied = unsafe { bank::bump_tally(bank::tally_at()) };
        assert_eq!(tallied, unsafe { c::bump_tally(c::tally_at()) }, "round {round}");
        let xs = [next() as i64, next() as i64, next() as i64];
        let (mut rust_sum, mut c_sum) = (small, small);
        unsafe { bank::sum_into(xs.as_ptr().cast_mut().cast(), 3, Some(&mut rust_sum)) };
        unsafe { c::sum_into(xs.as_ptr(), 3, &mut c_sum) };
        assert_eq!(rust_sum, c_sum);
    }
}
"#;

/// A pointer that holds what one allocation of one value returned, is used
/// to read, write and lend that value, and is released, owns it: a `Box`,
/// with no `unsafe`, whose value ends where the owner's scope does. Memory
/// for several values is an owner of a run of them.
#[test]
fn an_allocation_of_one_value_is_owned() {
    let main = same_exit_status("owners", include_str!("c/owners.c"));
    for expected in [
        "fn boxed ( mut x : i32 ) -> i64",
        "let mut p : Box < point > = Box :: new ( point { x : 0i32 , y : 0i64 } ) ;",
        // The value ends where the source released it.
        "let mut result : i64 = area ( & * p ) ; core :: mem :: drop ( p ) ; return result ;",
        "let mut early : i32 = ( * n ) . wrapping_add ( 1i32 ) ; core :: mem :: drop ( n ) ; return early ;",
        "p . x = x ;",
        "move_by ( & mut * p , 2i32 ) ;",
        "area ( & * p )",
        "fn counted ( mut flag : i32 ) -> i32",
        "let mut n : Box < i32 > = Box :: new ( 0i32 ) ;",
        "* n = ( * n ) . wrapping_add ( 5i32 ) ;",
        // A function that returns the owner it made gives it, and its
        // caller owns what it was given.
        "fn make ( mut x : i32 ) -> Box < point >",
        "p . y = 1i64 ; return p ; }",
        "let mut made : Box < point > = make ( 4i32 ) ;",
        "core :: mem :: drop ( made ) ;",
        "fn make_moved ( mut x : i32 , mut dx : i32 ) -> Box < point > { let mut p : Box < point > = make ( x ) ;",
        "kept = kept . wrapping_add ( area ( & * moved ) ) ; core :: mem :: drop ( moved ) ;",
        // A function that ends what it is given takes the owner, and so
        // does one that hands it on to such a function.
        "fn finish ( mut p : Box < point > ) -> i64 { let mut a : i64 = area ( & * p ) ; core :: mem :: drop ( p ) ; return a ; }",
        "fn finish_moved ( mut p : Box < point > , mut dx : i32 ) -> i64 { move_by ( & mut * p , dx ) ; return finish ( p ) ; }",
        "let mut last : Box < point > = make ( 2i32 ) ; kept = kept . wrapping_add ( finish_moved ( last , 1i32 ) ) ;",
        // Ended on one path only: its caller may hold it after.
        "unsafe fn release_if ( mut p : * mut u8 , mut flag : i32 ) -> i32",
        "release_if ( held , 0i32 )",
        // Not one value: an owner of four.
        "fn several ( ) -> i32 { let mut xs : Vec < i32 > = Vec :: from_iter ( core :: iter :: repeat_n ( 0i32 , ( 4u64 . wrapping_mul ( 4u64 ) / 4u64 ) as usize ) ) ;",
        // A function that returns null on a path gives an owner or none,
        // and the owner it made is wrapped where it is given.
        "fn maybe_make ( mut x : i32 ) -> Option < Box < point > > { if x < 0i32 { return None ; }",
        "p . y = 2i64 ; return Some ( p ) ; }",
        "let mut perhaps : Option < Box < point > > = maybe_make ( 3i32 ) ; if perhaps . is_some ( ) {",
        "core :: mem :: drop ( perhaps ) ;",
        // A function that ends what it is given when there is something
        // there takes an owner that may hold nothing.
        "fn discard ( mut p : Option < Box < point > > ) { if ! p . is_some ( ) { return ; } core :: mem :: drop ( p ) ; }",
        "discard ( None ) ;",
        "discard ( Some ( whole ) ) ;",
        // What may hold nothing is lent as a reference that may be null
        // where no test has found it there, and as one that is not after.
        "fn area_or ( mut p : Option < & point > , mut otherwise : i64 ) -> i64",
        "let mut seen : i64 = area_or ( p . as_deref ( ) , - 7i64 ) ; if ! p . is_some ( ) { return seen ; }",
        "owners.c:115:18: a null pointer is used to reach a value\" ) ) ) ;",
        "discard ( p ) ; return seen ; }",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    // What an owner holds is there, so the test of it for null is settled
    // and the branch for a failed allocation is gone.
    assert!(!main.contains("return - 1i64"), "{main}");
    assert_eq!(main.matches("sys :: free (").count(), 2, "{main}");
    assert_eq!(main.matches("drop (").count(), 9, "{main}");
    assert!(!main.contains("zeroed"), "{main}");
    assert!(!main.contains("unsafe fn boxed"), "{main}");
    assert!(!main.contains("unsafe fn counted"), "{main}");
}

/// A field that is given memory for one value or an owner, reached
/// through, lent and released holds an owner or nothing: `Option<Box<T>>`
/// in a record that is no longer `Copy`, emptied with `take`. A record
/// the program copies whole keeps its field an address, and so does one
/// reached only through addresses.
#[test]
fn a_field_that_holds_one_allocation_owns_it() {
    let main = same_exit_status("owner_fields", include_str!("c/owner_fields.c"));
    for expected in [
        "# [ repr ( C ) ] pub struct holder { pub inner : Option < Box < point > > , pub tag : i32 }",
        // Given a new value of its own, and written through.
        "fn fill ( mut h : & mut holder , mut x : i32 ) { h . inner = Some ( Box :: new ( point { x : 0i32 , y : 0i64 } ) ) ;",
        "owner_fields.c:19:5: a null pointer is used to reach a value\" ) . x = x ;",
        // An owner moved in.
        "p . y = 3i64 ; h . inner = Some ( p ) ; }",
        // Tested, lent as a reference that may be null, and read.
        "fn total ( mut h : & holder ) -> i64 { if h . inner . is_none ( ) { return - 1i64 ; } return area ( h . inner . as_deref ( ) )",
        "fn area ( mut p : Option < & point > ) -> i64",
        // Released: taken out and ended, which leaves it holding nothing.
        "fn empty ( mut h : & mut holder ) { core :: mem :: drop ( h . inner . take ( ) ) ; h . inner = None ; }",
        "let mut h : holder = holder { inner : None ,",
        "core :: mem :: drop ( h . inner . take ( ) ) ; return",
        // Copied whole: the field is an address and the record is `Copy`.
        "# [ derive ( Clone , Copy ) ] pub struct kept { pub inner : * mut u8 }",
        "let mut b : kept = a ;",
        "sys :: free ( a . inner )",
        // Reached only through addresses: as it was.
        "pub struct node { pub value : i32 , pub next : * mut u8 }",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    for safe in ["fill", "adopt", "total", "empty", "area"] {
        assert!(!main.contains(&format!("unsafe fn {safe}")), "{main}");
    }
}

/// A pointer that is indexed reaches a run of values, as many as what it
/// was given has: a slice, lent the caller's array whole or one value as
/// a run of one. No count is inferred: the index is checked where it is
/// used. Given the middle of an array, or moved along, it stays an
/// address.
#[test]
fn indexed_pointers_are_slices() {
    let main = same_exit_status("views", include_str!("c/views.c"));
    for expected in [
        "fn sum ( mut xs : & [ i32 ] , mut n : u64 ) -> i64",
        "total = total . wrapping_add ( xs [ ( i as i64 ) as usize ] as i64 ) ;",
        // A compound assignment computes the element's address once: the
        // variable that held it holds the index.
        "fn scale ( mut xs : & mut [ i32 ] , mut n : i32 , mut by : i32 )",
        "let mut __a1 : i64 = i as i64 ; xs [ __a1 as usize ] = xs [ __a1 as usize ] . wrapping_mul ( by ) ;",
        // Handed on as it is, and lent again to read.
        "fn scaled_sum ( mut xs : & mut [ i32 ] , mut n : i32 , mut by : i32 ) -> i64 { scale ( xs , n , by ) ; return sum ( & * xs , n as u64 ) ; }",
        // Records, by their fields.
        "fn area ( mut ps : & mut [ point ] , mut n : i32 ) -> i64",
        "ps [ __a1 as usize ] . x = ps [ __a1 as usize ] . x . wrapping_add ( 1i32 ) ;",
        // Bytes, where the index is not scaled.
        "fn checksum ( mut bytes : & [ u8 ] , mut n : u64 ) -> u32",
        "bytes [ ( i as i64 ) as usize ]",
        // Constant indices.
        "fn first_two ( mut xs : & [ i32 ] ) -> i32 { return xs [ 0u64 as usize ] . wrapping_add ( xs [ 1u64 as usize ] ) ; }",
        // One that may be null.
        "fn sum_or ( mut xs : Option < & [ i32 ] > , mut n : u64 , mut otherwise : i64 ) -> i64 { if ! xs . is_some ( ) { return otherwise ; }",
        // The array of the function itself, used in place.
        "cells [ __a1 as usize ] = cells [ __a1 as usize ] . wrapping_add ( i ) ;",
        // The callers: an array whole (named, or by its first element),
        // one value, and null.
        "scaled_sum ( & mut a [ .. ] , 4i32 , 3i32 )",
        "sum ( core :: slice :: from_ref ( & one ) , 1u64 )",
        "sum ( & a [ .. ] , 2u64 )",
        "area ( & mut ps [ .. ] , 2i32 )",
        "sum_or ( None , 0u64 , 2i64 )",
        "sum_or ( Some ( & a [ .. ] ) , 1u64 , 0i64 )",
        // Addresses still.
        "unsafe fn tail ( mut xs : * mut u8 , mut n : u64 ) -> i64",
        "unsafe fn walk ( mut xs : * mut u8 , mut end : * mut u8 ) -> i64",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    for safe in [
        "sum",
        "scale",
        "scaled_sum",
        "area",
        "checksum",
        "first_two",
        "sum_or",
        "local",
    ] {
        assert!(!main.contains(&format!("unsafe fn {safe} ")), "{main}");
    }
}

/// An allocation of a count of values is an owner of a run: a `Vec` with
/// as many elements as the bytes asked for hold, computed as the source
/// computed them, each zero. It is indexed, lent as a slice, returned,
/// taken by a parameter and dropped where the source freed it. Where the
/// source has the allocator resize what it holds, it is resized.
#[test]
fn an_allocation_of_a_count_of_values_is_a_vec() {
    let main = same_exit_status("owned_runs", include_str!("c/owned_runs.c"));
    for expected in [
        "let mut v : Vec < i32 > = Vec :: from_iter ( core :: iter :: repeat_n ( 0i32 , ( ( n as u64 ) . wrapping_mul ( 4u64 ) / 4u64 ) as usize ) ) ;",
        "v [ ( i as i64 ) as usize ] = i . wrapping_mul ( i ) ;",
        "sum ( & * v , n as u64 )",
        "core :: mem :: drop ( v ) ; return total ; }",
        // The zeroing allocator, and records.
        "let mut ps : Vec < point > = Vec :: from_iter ( core :: iter :: repeat_n ( point { x : 0i32 , y : 0i64 } , ( n . wrapping_mul ( 16u64 ) / 16u64 ) as usize ) ) ;",
        "ps [ 1u64 as usize ] . x = 3i32 ;",
        // Given and taken.
        "fn iota ( mut n : i32 ) -> Vec < i32 >",
        "return v ; }",
        "fn consume ( mut v : Vec < i32 > , mut n : i32 ) -> i64",
        "let mut given : Vec < i32 > = iota ( 4i32 ) ;",
        "consume ( given , 4i32 )",
        // A constant number of bytes.
        "let mut bytes : Vec < u8 > = Vec :: from_iter ( core :: iter :: repeat_n ( 0u8 , 16u64 as usize ) ) ;",
        // Not freed once on every path: as it was.
        "unsafe fn twice ( mut n : i32 , mut flag : i32 ) -> i64",
        "sys :: malloc ( ( n as u64 ) . wrapping_mul ( 4u64 ) )",
        // Given back its own memory with another size, it is resized
        // where it is: what it held stays, and each new element is zero.
        "v . resize ( ( ( n as u64 ) . wrapping_mul ( 4u64 ) / 4u64 ) as usize , 0i32 ) ;",
        "room = room . wrapping_mul ( 2u64 ) ; bytes . resize ( room as usize , 0u8 ) ;",
        "bytes . resize ( used as usize , 0u8 ) ;",
        "fn stretch ( mut v : Vec < i32 > , mut n : i32 ) -> i64",
        "v . resize ( ( ( n . wrapping_add ( 1i32 ) as u64 ) . wrapping_mul ( 4u64 ) / 4u64 ) as usize , 0i32 ) ;",
        "stretch ( three , 3i32 )",
        // Resized into another variable: as it was.
        "unsafe fn renamed ( mut n : i32 ) -> i64",
        "let mut w : * mut u8 = unsafe { sys :: realloc ( v , ( n as u64 ) . wrapping_mul ( 4u64 ) ) } ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    for safe in [
        "squares", "zeroed", "iota", "consume", "fixed", "grown", "doubling", "stretch",
    ] {
        assert!(!main.contains(&format!("unsafe fn {safe} ")), "{main}");
    }
}

/// A string literal is constant text. A parameter given nothing but
/// literals with no zero inside, which only reads, is a reference to
/// text that ends at its first zero (`&str`, the literal a string); one
/// that is also given an array of its caller's is a reference to bytes,
/// and a literal given to it is its bytes. What the library measures is
/// measured in place, and a literal's length is a number.
#[test]
fn string_literals_are_text() {
    let main = same_exit_status("text", include_str!("c/text.c"));
    for expected in [
        "fn length ( mut s : & str ) -> u64",
        "while ( text_element ( s , ( n as i64 ) as usize ) as i8 ) != 0i8",
        "fn count ( mut s : & str , mut c : i8 ) -> i32",
        // Handed on as it is, and measured by its own length.
        "let mut n : u64 = length ( s ) ;",
        "s . len ( ) as u64",
        "length ( \"hello, world\" )",
        "count ( \"banana\" , 97i8 )",
        // A character that is not ASCII, a quote and a line end.
        "count ( \"caf\\u{e9} \\\"au lait\\\"\\x0a\" , 97i8 )",
        // Given an array too: bytes, measured to their first zero.
        "fn total ( mut s : & [ i8 ] ) -> i32",
        "s . iter ( ) . position ( | each | ( * each ) == 0i8 ) . expect ( \"text.c:28:28: no zero ends what is measured\" ) as u64",
        "total ( & [ 97i8 , 98i8 , 99i8 , 0i8 ] )",
        "total ( & local [ .. ] )",
        // A zero inside: bytes, all of them.
        "fn first ( mut s : & [ i8 ] ) -> i32 { return s [ 0u64 as usize ] as i32 ; }",
        "first ( & [ 122i8 , 101i8 , 114i8 , 111i8 , 0i8 , 105i8 , 110i8 , 115i8 , 105i8 , 100i8 , 101i8 , 0i8 ] )",
        // An array measured in place, and a literal's length.
        "local . iter ( ) . position ( | each | ( * each ) == 0i8 )",
        "seen . wrapping_add ( 4u64 as i32 )",
        // What writes is not given a literal, and a pointer a global
        // holds is not followed: addresses, as they were.
        "unsafe fn stamp ( mut s : * mut u8 )",
        "unsafe fn initial ( mut s : * mut u8 ) -> i32",
        "initial ( unsafe { greeting } )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    for safe in ["length", "count", "total", "first"] {
        assert!(!main.contains(&format!("unsafe fn {safe} ")), "{main}");
    }
    // The literals that are written where they are used have no array
    // left behind; the two still reached by an address have.
    assert_eq!(main.matches("static mut __s").count(), 2, "{main}");
    assert!(!main.contains("sys :: strlen ("), "{main}");
}

/// Text is UTF-8 unless it is stated to be bytes: a parameter given only
/// literals that are well-formed is `&str`, its literals strings, its
/// length `len()`, and a byte of it read as the source read it, the zero
/// after the last among them. One given a literal that is not UTF-8
/// stays `&CStr`. The program, a function or a parameter may be stated
/// to hold bytes instead, and each choice runs as the C does.
#[test]
fn text_is_utf8_unless_stated_to_be_bytes() {
    let source = include_str!("c/encodings.c");
    let translated = |scratch: &str, text: &TextEncodings| {
        same_exit_status_encoded(scratch, "encodings", source, text)
    };
    let helper = "fn text_element ( text : & str , index : usize ) -> u8 { if index == text . len ( ) { 0 } else { text . as_bytes ( ) [ index ] } }";

    let main = translated("encodings-default", &TextEncodings::default());
    for expected in [
        "fn length ( mut s : & str ) -> u64",
        "while ( text_element ( s , ( n as i64 ) as usize ) as i8 ) != 0i8",
        "fn vowels ( mut s : & str ) -> i32",
        "while i < ( s . len ( ) as u64 )",
        "fn raw ( mut s : & str ) -> i32",
        "fn pick ( mut name : & str , mut alt : & str ) -> i32",
        "fn maybe ( mut s : Option < & str > ) -> i32",
        // Characters outside ASCII, a quote and a line end.
        "length ( \"na\\u{ef}ve \\\"quoted\\\"\\x0a\" )",
        "raw ( \"\\u{65e5}\\u{672c}\" )",
        "pick ( \"left\" , \"right\" )",
        "maybe ( None ) . wrapping_add ( maybe ( Some ( \"m\" ) ) )",
        // Bytes that are no UTF-8: what they are given to holds bytes.
        "fn weigh ( mut s : & core :: ffi :: CStr ) -> i32",
        "weigh ( c\"\\xff\\xfe!\" )",
        helper,
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert_eq!(main.matches("fn text_element (").count(), 1, "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");

    // The whole program holds bytes.
    let main = translated(
        "encodings-bytes",
        &TextEncodings {
            program: TextEncoding::Bytes,
            ..TextEncodings::default()
        },
    );
    for expected in [
        "fn length ( mut s : & core :: ffi :: CStr ) -> u64",
        "fn pick ( mut name : & core :: ffi :: CStr , mut alt : & core :: ffi :: CStr ) -> i32",
        "fn maybe ( mut s : Option < & core :: ffi :: CStr > ) -> i32",
        "length ( c\"na\\xc3\\xafve \\\"quoted\\\"\\x0a\" )",
        "raw ( c\"\\xe6\\x97\\xa5\\xe6\\x9c\\xac\" )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("& str"), "{main}");
    assert!(!main.contains("text_element"), "{main}");

    // One function holds bytes.
    let main = translated(
        "encodings-function",
        &TextEncodings {
            functions: [("raw".to_string(), TextEncoding::Bytes)].into(),
            ..TextEncodings::default()
        },
    );
    for expected in [
        "fn raw ( mut s : & core :: ffi :: CStr ) -> i32",
        "raw ( c\"\\xe6\\x97\\xa5\\xe6\\x9c\\xac\" )",
        "raw ( c\"plain\" )",
        "fn length ( mut s : & str ) -> u64",
        "fn vowels ( mut s : & str ) -> i32",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }

    // One parameter holds bytes; and one is text in a program of bytes.
    let main = translated(
        "encodings-parameter",
        &TextEncodings {
            parameters: [(
                "pick".to_string(),
                [("alt".to_string(), TextEncoding::Bytes)].into(),
            )]
            .into(),
            ..TextEncodings::default()
        },
    );
    for expected in [
        "fn pick ( mut name : & str , mut alt : & core :: ffi :: CStr ) -> i32",
        "pick ( \"left\" , c\"right\" )",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    let main = translated(
        "encodings-one-text",
        &TextEncodings {
            program: TextEncoding::Bytes,
            parameters: [(
                "vowels".to_string(),
                [("s".to_string(), TextEncoding::Utf8)].into(),
            )]
            .into(),
            ..TextEncodings::default()
        },
    );
    for expected in [
        "fn vowels ( mut s : & str ) -> i32",
        "vowels ( \"recitative\" )",
        "fn length ( mut s : & core :: ffi :: CStr ) -> u64",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// A field that owns a run its record grows, indexes and frees: a `Vec`
/// field of the struct.
#[test]
fn a_field_owns_a_run() {
    let main = same_exit_status("owned_run_fields", include_str!("c/owned_run_fields.c"));
    for expected in [
        "pub struct bag { pub items : Vec < i32 > , pub len : u64 }",
        "fn push ( mut b : & mut bag , mut v : i32 ) { b . items . resize (",
        "b . items [ ( b . len as i64 ) as usize ] = v ;",
        "fn at ( mut b : & bag , mut i : u64 ) -> i32 { return b . items [ ( i as i64 ) as usize ] ; }",
        "let mut b : bag = bag { items : std :: vec :: Vec :: new ( ) , len : 0u64 } ;",
        // Freed, the field holds the empty run.
        "b . items = std :: vec :: Vec :: new ( ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    for safe in ["push", "at", "c_main"] {
        assert!(!main.contains(&format!("unsafe fn {safe}")), "{main}");
    }
    // Zeroed whole, the record is still built field by field, its run
    // empty: never zeroed bytewise, which no `Vec` may be.
    let whole = include_str!("c/owned_run_fields.c").replace("{NULL, 0}", "{}");
    let main = same_exit_status("owned_run_fields_zeroed", &whole);
    assert!(
        main.contains("bag { items : std :: vec :: Vec :: new ( ) , len : 0u64 }"),
        "{main}"
    );
    assert!(!main.contains("zeroed"), "{main}");
}
