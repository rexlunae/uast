# uast-preprocessor

The C and C++ preprocessor (C11 6.10, C++ [cpp]) as a language of its own, in
the uast workspace. It works at two levels:

- `parse` reads one file into the preprocessor's syntax tree, language
  `code:c-preprocessor`: its text lines, directives and conditionals, each
  token a leaf with its span, and the C or C++ between directives read as an
  embedded subtree with
  [uast-treesitter](https://crates.io/crates/uast-treesitter).
- `preprocess` turns a translation unit into its tree of tokens, as a
  compiler would: `#include` brings in the files it names, found in the
  configured directories; `#define` and `#undef` keep the macro table; of each
  conditional only the branch whose condition holds is taken; and macros are
  expanded with the standard's rescanning rules (hide sets, `#`, `##`,
  `__VA_ARGS__`, `__VA_OPT__`). Every token of the result remembers the file
  and byte where it was written and the outermost macro whose use made it.

Nothing outside the input decides the result. The target's predefined macros
and the answers to `__has_feature` and its kin come from the `Config` and the
`Files` host, and files are read only through `Files`. A construct the
preprocessor cannot carry out faithfully is an error rather than an
approximation. [uast-cxx](https://crates.io/crates/uast-cxx) reads its output.

## What it does

- Directives: `#include`, `#include_next`, `#import` (read once),
  `#define`, `#undef`, `#if`, `#ifdef`, `#ifndef`, `#elif`, `#elifdef`,
  `#elifndef`, `#else`, `#endif`, `#line` and GNU line markers (`# 12
  "file"`), `#error` (an error), `#pragma` and `_Pragma`. `#warning`,
  `#ident` and `#sccs` change nothing and are passed over. Any other
  directive, `#embed` included, is an error.
- Macros: object-like and function-like, variadic (`__VA_ARGS__`,
  `__VA_OPT__`, GNU `, ## __VA_ARGS__` and named `args...`), `#` and `##`
  (a paste that does not make one token is an error), `__FILE__`,
  `__FILE_NAME__`, `__LINE__` (following `#line`), `__COUNTER__` and
  `__INCLUDE_LEVEL__`. `__DATE__`, `__TIME__` and `__TIMESTAMP__` are
  defined, but using one is an error: its value depends on when the code is
  built.
- `#if` expressions with `defined`, `__has_include`, `__has_include_next`,
  and the compiler queries (`__has_feature`, `__has_extension`,
  `__has_builtin`, `__has_attribute`, `__has_cpp_attribute`,
  `__has_c_attribute`, `__has_declspec_attribute`, `__has_warning`,
  `__is_identifier`, `__building_module`). A query is answered from
  `Config::queries`, else by `Files::query`, else 0 (`__is_identifier`: 1).
  In C++, `true` and `false` are 1 and 0.
- Pragmas: `once`, `push_macro`/`pop_macro` and `GCC poison` are carried
  out; `pack` is passed on to the compiler on a line of its own; pragmas that
  only affect diagnostics, messages, symbol visibility or optimization hints
  (`GCC diagnostic`, `clang loop`, `unroll`, a `clang attribute` region
  whose attributes only change symbol names or visibility, and the like)
  are dropped. Any other pragma,
  such as `#pragma weak`, is an error.
- Search order: the including file's directory (quoted form), then
  `quote_dirs` (quoted form only), `include_dirs` and `system_dirs`, as
  `-iquote`, `-I` and `-isystem`. `-imacros` and `-include` files and
  command-line `-D` definitions are in `Config` too.
- `Config::assembler` reads `.S` assembly as `-x assembler-with-cpp` does:
  a `#` line that is no directive is an assembly comment, kept as written.
- `Config::keep_missing_includes` leaves an `#include` of a file in no
  searched directory as written instead of failing, and lists it in
  `Preprocessed::unexpanded`; conditions decided without it are listed in
  `Preprocessed::decided_without`.
- `Config::keep_constants` keeps a use of a constant macro (`O_RDONLY`,
  `#define BUFSIZE (4 * 1024)`) as its name and lists its value in
  `Preprocessed::kept`, except where C needs the value (`#`, `##`, `#if`).
- An `#include` of the header a cxx bridge would generate (`x.rs.h`), which
  no build step wrote, can stand for the `#[cxx::bridge]` module of the Rust
  file beside it (`Files::bridge_headers`), listed in
  `Preprocessed::bridged`.
- A host that preprocesses many units can keep the syntax trees of shared
  headers between them (`Files::tree` and `Files::keep_tree`).

`Preprocessed` holds the token tree (a `token_sequence` group of `TOKEN`
leaves with `syntax_kind`, `text`, `file`, `at`, `macro`, and `line` after a
line mark; the root's `language` is `code:c` or `code:c++`), the same tokens
as text for a C or C++ parser, every file read with its bytes (file 0 is
`<command line>`), each macro definition's place, and the line marks read.
`Preprocessed::locate` maps a byte of the text back to its file, line and
column.

The C library's headers preprocess to the same tokens as the system C
compiler's `-E`, given its predefined macros and include directories (checked
by a Linux-only test).

## Usage

```toml
[dependencies]
uast-preprocessor = "0.1"
uast-core = "0.1"
```

```rust
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uast_core::AttributeValue;
use uast_preprocessor::{Config, Files, preprocess};

/// Files held in memory.
struct Memory(HashMap<PathBuf, &'static str>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut files = Memory(HashMap::from([
    (PathBuf::from("main.c"), "#include \"twice.h\"\nint y = TWICE(3);\n"),
    (PathBuf::from("twice.h"), "#define TWICE(x) ((x) * 2)\n"),
]));
let unit = preprocess(Path::new("main.c"), &Config::default(), &mut files)?;
assert_eq!(unit.text, "int y = ((3) * 2);");

// Each token knows the macro use that made it, and where it was written.
let tree = &unit.tree;
let tokens = &tree.node(tree.body().expect("a body")).children;
let from_twice = tokens
    .iter()
    .filter(|&&id| tree.node(id).attribute("macro").and_then(AttributeValue::as_text) == Some("TWICE"))
    .count();
assert_eq!(from_twice, 7);
assert_eq!(unit.locate(0), Some((Path::new("main.c"), 2, 1)));

// A file the search path does not hold stops the unit, as a compiler does.
let mut files = Memory(HashMap::from([(PathBuf::from("main.c"), "#include <nope.h>\n")]));
let error = preprocess(Path::new("main.c"), &Config::default(), &mut files).unwrap_err();
assert_eq!(error.to_string(), "main.c:1:1: cannot find the included file nope.h");
# Ok(())
# }
```

`FileSystem` is the `Files` host that reads the real file system. The
preprocessor's own syntax tree of one file:

```rust
use uast_core::AttributeValue;
use uast_preprocessor::{CFamilyLanguage, LANGUAGE, parse};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let tree = parse(b"#define N 1\n#if N\nint x;\n#endif\n", CFamilyLanguage::C)?;
let root = tree.node(tree.root());
assert_eq!(root.attribute("language").and_then(AttributeValue::as_text), Some(LANGUAGE));
let kinds: Vec<_> = tree
    .node(tree.body().expect("a body"))
    .children
    .iter()
    .map(|&id| tree.node(id).attribute("syntax_kind").and_then(AttributeValue::as_text))
    .collect();
assert_eq!(kinds, [Some("directive"), Some("conditional")]);
# Ok(())
# }
```

## Through `uast-grammar`

The `preprocessor` feature of
[uast-grammar](https://crates.io/crates/uast-grammar), off by default,
re-exports this crate as `uast_grammar::preprocessor`.

## License

MIT. See [LICENSE](LICENSE).
