# uast-rust

Rust as a uast language: read, lowered and run. A file is read into a
lossless spine tree (`parse`), a crate is lowered into the dynamic layer of
[uast-semantic](https://crates.io/crates/uast-semantic)'s IR (`lower_crate`
and its kin), and the lowered program runs in
[uast-eval](https://crates.io/crates/uast-eval) with a standard library
written natively here (`RustHost`, `run_source`), printing what rustc's build
of the same program prints.

Running is dynamic: nothing is type-checked or borrow-checked, and values are
the evaluator's. A construct the lowering has no translation for (an `async`
block, for one) is an `Error` that names it and its line and column, not an
approximation. For syn's AST instead of the spine, `RustParser` gives a
`syn::File`.

## What it does

- `parse` reads a file with tree-sitter-rust 0.24 through
  [uast-treesitter](https://crates.io/crates/uast-treesitter) into a `Tree`
  rooted at `Root { language: "code:rust" }` (`LANGUAGE`). Every node keeps
  its grammar kind (`syntax_kind`), field (`syntax_field`) and whether it is
  named; comments are comment tokens and whitespace is trivia, so the tree
  reconstructs the file byte for byte. A syntax error is an `Error` with its
  line and column.
- `RustParser::parse` gives a `RustAst` holding a `syn::File` (syn 3). It is
  not serializable: syn has no serde support.
- `lower_crate` lowers a crate from its root file into a
  `uast_semantic::Program`: functions, structs, enums, impls, traits,
  modules, `use`, constants and statics; statements, expressions and
  patterns; the program's own `macro_rules!` macros, expanded by their rules;
  and the standard library's macros (`println!`, `format!`, `write!`,
  `vec!`, `assert!` and its kin, `matches!`, `panic!`, `todo!`, `dbg!`,
  `env!`, `include_str!`, `concat!`, `stringify!` and others). A block,
  `if`, `match` or loop whose value is used becomes statements that assign a
  fresh name, since the IR's expressions do not hold statements.
- `mod name;` files are found where rustc finds them (`name.rs`,
  `name/mod.rs`, `#[path]`), through a callback that reads a path.
- `lower_crate_for` takes `cfg` settings and leaves out what they configure
  out before reading it, as rustc does; without settings every item is
  lowered and chosen between as the program runs. `lower_crates` adds
  dependency crates: each a module named as the crate, reached by its paths
  and by `$crate` in its macros, with its Cargo features in its own `cfg`.
- The runtime (`RustHost`): `Vec`, slices, ranges and the
  `std::collections` maps and sets; `str`, `String`, `char`, `CStr` and
  `CString`; `format!` with `Display` and `Debug`; lazy iterators;
  integer and float parsing, casts and methods; `std::env`, `std::process`,
  `std::fs`, `std::path` and `std::io`. Files and child processes go through
  a `System` (`RealSystem` by default; supply one to sandbox a program); the
  environment, arguments, working directory and `cfg` are the host's own
  fields. The parts of `core` written in Rust are read from a bundled
  prelude.
- `run_source`, `run` and `run_crates` end a program as a process would: 0,
  the status given to `process::exit`, 101 after a panic, or 1 with
  `Error: ...` on standard error when `main` returns `Err`. What it prints is
  kept in `Finished` unless the host passes it through.
- `RustLibrary` loads a crate without running `main`, for another language
  to call its functions. `bridges` reads a file's `#[cxx::bridge]` modules
  into `uast_semantic::bridge::Bridge`, and `bridged_functions` makes the
  host functions a C++ program lowered by
  [uast-cxx](https://crates.io/crates/uast-cxx) calls across those bridges.
- `cfg_holds` evaluates a `#[cfg(...)]` predicate; `default_cfg` is the host
  machine's settings, and `rustc::target_cfg` those of 35 known targets.
  `rustc::Rustc` answers what a build script asks rustc without compiling:
  `-vV`, `--print cfg`, `--print sysroot`, `--print target-libdir` and
  `-W help`.

## Usage

```toml
[dependencies]
uast-rust = "0.1"
```

Run a program:

```rust
use uast_rust::{RustHost, SourceFile, run_source};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let text = r#"
use std::collections::HashMap;

fn main() {
    let mut counts = HashMap::new();
    for word in "a b a".split(' ') {
        *counts.entry(word).or_insert(0) += 1;
    }
    println!("{:?} {:?}", counts.get("a"), counts.get("c"));
    std::process::exit(3);
}
"#;
let file = SourceFile { path: "main.rs".into(), text: text.into(), owns_directory: true };
let finished = run_source(file, RustHost::default())?;
assert_eq!(finished.status, 3);
assert_eq!(finished.stdout, b"Some(2) None\n");

let file = SourceFile {
    path: "main.rs".into(),
    text: "fn main() { panic!(\"boom\"); }".into(),
    owns_directory: true,
};
let finished = run_source(file, RustHost::default())?;
assert_eq!(finished.status, 101);
assert!(String::from_utf8(finished.stderr)?.contains("boom"));
# Ok(())
# }
```

Read a file, and lower a crate whose modules come from a callback:

```rust
use std::collections::HashMap;
use uast_core::AttributeValue;
use uast_rust::{LANGUAGE, SourceFile, lower_crate, parse};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let tree = parse("fn two() -> i32 { 2 } // two\n")?;
let root = tree.node(tree.root());
assert_eq!(root.attribute("language").and_then(AttributeValue::as_text), Some(LANGUAGE));
assert_eq!(parse("fn {").unwrap_err().line, 1);

let files = HashMap::from([("src/util.rs", "pub fn two() -> i32 { 2 }")]);
let root = SourceFile {
    path: "src/main.rs".into(),
    text: "mod util;\nfn main() { let _ = util::two(); }\n".into(),
    owns_directory: true,
};
let program = lower_crate(&root, &mut |path| files.get(path).map(|s| s.to_string()))?;
assert!(!program.functions.is_empty());

let missing = lower_crate(&root, &mut |_| None).unwrap_err();
assert!(missing.message.contains("module util"), "{missing}");
# Ok(())
# }
```

`cfg` for a target:

```rust
use uast_rust::{cfg_holds, rustc};

let windows = rustc::target_cfg("x86_64-pc-windows-msvc").expect("a known target");
assert!(cfg_holds("all(windows, target_pointer_width = \"64\")", &windows));
assert!(!cfg_holds("unix", &windows));
```

## Through `uast-grammar`

The `rust` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
off by default, re-exports only the syn reader,
`uast_grammar::{RustAst, RustParser}`. The rest of this crate (`parse`, the
lowering and the runtime) is not re-exported; depend on it directly. The
default `treesitter` feature has a separate Rust spine reader,
`uast_grammar::parse_rust`, whose mapper names nodes rather than keeping only
grammar kinds.

## License

MIT. See [LICENSE](LICENSE).
