//! Module files are found where rustc finds them: a crate root's and a
//! `mod.rs`'s modules beside it, a `name.rs`'s in `name/`.

use std::collections::HashMap;
use uast_rust::{SourceFile, lower_crate};

#[test]
fn a_non_mod_rs_file_holds_its_modules_in_a_directory_of_its_name() {
    let files: HashMap<&str, &str> = HashMap::from([
        ("src/a.rs", "pub mod b;"),
        ("src/a/b.rs", "pub fn f() -> i32 { 1 }"),
        ("src/x/mod.rs", "pub mod y;"),
        ("src/x/y.rs", "pub fn g() -> i32 { 2 }"),
        // Where a `name.rs`'s module is not: beside it.
        ("src/b.rs", "this is not Rust"),
    ]);
    let root = SourceFile {
        path: "src/main.rs".into(),
        text: "mod a;\nmod x;\nfn main() { let _ = a::b::f() + x::y::g(); }\n".into(),
        owns_directory: true,
    };
    let mut read = |path: &str| files.get(path).map(|s| s.to_string());
    lower_crate(&root, &mut read).expect("lowers");
}
