//! Renders every Python file under `programs/` as a Rust module, the way a
//! build that compiles its scripts in does: each file as the module it is
//! imported as, and each file at the top of `programs/` also as the script
//! it is when run. Files under `programs/evaluated/` are left as they are,
//! for the tests of running beside what was not compiled.
//!
//! The programs under `semantic/`, which are built as semantic IR because
//! no Python lowers to them, are rendered too, and so is the long program
//! that `long.rs` writes.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[path = "semantic/jumping.rs"]
mod jumping;
#[path = "semantic/labelled.rs"]
mod labelled;
mod long;

fn main() {
    let programs = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("programs");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo::rerun-if-changed=programs");
    println!("cargo::rerun-if-changed=semantic");
    println!("cargo::rerun-if-changed=long.rs");
    let mut files = vec![];
    collect(&programs, &mut files);
    files.sort();
    let mut modules = String::new();
    let mut listed = String::new();
    let mut count = 0;
    for file in &files {
        let relative = file.strip_prefix(&programs).unwrap().to_string_lossy();
        if relative.starts_with("evaluated/") {
            continue;
        }
        let dotted = relative.trim_end_matches(".py").replace('/', ".");
        let (name, package) = match dotted.strip_suffix(".__init__") {
            Some(package) => (package.to_string(), true),
            None => (dotted, false),
        };
        let mut names = vec![(name, package)];
        if !relative.contains('/') {
            names.push(("__main__".to_string(), false));
        }
        let path = file.to_string_lossy();
        let source = std::fs::read_to_string(file).unwrap();
        let digest = *uast_python::SourceDigest::of(source.as_bytes()).bytes();
        for (name, package) in names {
            let program = uast_python::compile(&source, &path, &name, package)
                .unwrap_or_else(|e| panic!("{path} does not lower: {e}"));
            let rust = uast_rustgen::dynamic::source(&program)
                .unwrap_or_else(|e| panic!("{path} does not render: {e}"));
            let module = out.join(format!("module_{count}.rs"));
            std::fs::write(&module, rust).unwrap();
            writeln!(
                modules,
                "#[allow(unused, clippy::all)]\n#[path = {:?}]\nmod module_{count};",
                module.to_string_lossy()
            )
            .unwrap();
            writeln!(
                listed,
                "        RenderedModule {{ path: {path:?}, name: {name:?}, source: {digest:?}, \
                 code: module_{count}::code }},"
            )
            .unwrap();
            count += 1;
        }
    }
    // The long program is written here, and is the script it is run as.
    let long = out.join("long.py");
    let source = long::source();
    std::fs::write(&long, &source).unwrap();
    let path = long.to_string_lossy();
    let program = uast_python::compile(&source, &path, "__main__", false)
        .unwrap_or_else(|e| panic!("the long program does not lower: {e}"));
    let rust = uast_rustgen::dynamic::source(&program)
        .unwrap_or_else(|e| panic!("the long program does not render: {e}"));
    let module = out.join("long.rs");
    std::fs::write(&module, rust).unwrap();
    writeln!(
        modules,
        "#[allow(unused, clippy::all)]\n#[path = {:?}]\nmod long;\n\n\
         /// Where the long program of `long.rs` was written.\n\
         pub const LONG: &str = {path:?};\n\n\
         /// Where the Rust it was rendered to was written.\n\
         pub const LONG_RENDERED: &str = {:?};\n",
        module.to_string_lossy(),
        module.to_string_lossy()
    )
    .unwrap();
    let digest = *uast_python::SourceDigest::of(source.as_bytes()).bytes();
    writeln!(
        listed,
        "        RenderedModule {{ path: LONG, name: \"__main__\", source: {digest:?}, \
         code: long::code }},"
    )
    .unwrap();
    let mut semantic = String::new();
    for (name, program) in [
        ("jumping", jumping::program()),
        ("labelled", labelled::program()),
    ] {
        let rust = uast_rustgen::dynamic::source(&program)
            .unwrap_or_else(|e| panic!("semantic/{name}.rs does not render: {e}"));
        let module = out.join(format!("{name}.rs"));
        std::fs::write(&module, rust).unwrap();
        writeln!(
            semantic,
            "#[allow(unused, clippy::all)]\n#[path = {:?}]\nmod semantic_{name};\n\n\
             /// The program of `semantic/{name}.rs`, rendered.\n\
             pub fn {name}() -> uast_eval::Code {{\n    semantic_{name}::code()\n}}\n",
            module.to_string_lossy()
        )
        .unwrap();
    }
    let rendered = format!(
        "{modules}\n/// Each module under `programs/` that was rendered.\n\
         pub fn modules() -> Vec<RenderedModule> {{\n    \
         vec![\n{listed}    ]\n}}\n\n{semantic}"
    );
    std::fs::write(out.join("rendered.rs"), rendered).unwrap();
}

fn collect(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|e| e == "py") {
            files.push(path);
        }
    }
}
