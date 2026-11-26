# uast-cxx

C++ read with its meaning, as a compiler's front end reads it. A translation
unit preprocessed by
[uast-preprocessor](https://crates.io/crates/uast-preprocessor) is parsed
into its declarations with name lookup as it goes, since C++ cannot be parsed
without it: whether `a<b>(c)` calls a template or compares twice, and whether
`T(x);` declares `x` or converts it, depend on what `a` and `T` were declared
as. On top of the parse, `sema` answers what each declaration declares, what
each name names, types and their canonical forms, template specializations,
constant expressions' values and class layouts; `lower` turns the functions a
program runs into [uast-semantic](https://crates.io/crates/uast-semantic)'s
IR, which [uast-eval](https://crates.io/crates/uast-eval) runs and
[uast-rustgen](https://crates.io/crates/uast-rustgen) can emit as Rust; and
`cindex` shows a unit as libclang's C API does, for tools written against
`clang.cindex`.

The parse keeps bodies, initializers and other expressions as the ranges of
tokens they span; `sema` and `lower` read them from there. Every token keeps
the file and byte it was written at, and a construct `lower` has no exact
translation for is a `LowerError` naming the token it starts at: nothing is
approximated.

## What it reads

- `parse`: namespaces (inline and anonymous), `extern "C"` blocks,
  templates with their parameters and `requires` clauses, explicit
  specializations and instantiations, classes, structs and unions with bases,
  members, access specifiers and friends, enums (scoped, with an underlying
  type), alias declarations and typedefs, `using` declarations and
  directives, `using enum`, namespace aliases, variables, functions and
  fields, `static_assert`, concepts, deduction guides, attributes, and
  `#pragma pack`. Names are looked up in the scopes the declarations so far
  made, so a type is told from a value and a template's `<` from less-than.
  What cannot be read is listed in `Unit::errors`, and reading resumes
  after it.
- `sema::Sema`: entities and scopes, qualified and member lookup, type
  resolution and canonical types, class template specialization with
  partial specializations chosen by their constraints, overload resolution,
  template argument deduction and class template argument deduction,
  constant evaluation of `constexpr` code, type traits, and record layout as
  the Itanium C++ ABI lays records out on x86-64.
- `lower::lower` starts at an entry function and follows calls, lowering
  each function template once per set of template arguments it is called
  with. Class objects and arrays are blocks of bytes with the class's own
  layout, so `sizeof`, `memcpy` and pointer arithmetic see what a compiler's
  build sees. It covers constructors, destructors and temporaries, virtual
  functions and virtual bases, operators and conversion functions, lambdas
  and captures, range `for`, parameter packs, placement and ordinary `new` and
  `delete`, bit-fields, `throw` (an uncaught exception ends the program),
  `goto`, statement expressions, the source-location builtins, and calls to
  the C library through the evaluator's host. `try` blocks, inline `asm`,
  coroutines, computed `goto`, a `goto` out of a scope with objects to
  destroy, and C-style variadic function definitions are errors.
- `lower::lower_units` links several translation units, a function or
  variable declared in one and defined in another being the other's.
  `lower::lower_classes` keeps each class whose layout is a record of its
  fields (no bases, virtual functions or bit-fields) as that record, with its
  member functions, for uast-rustgen to emit as a `struct` with an `impl`.
- `parse_bridged` and `parse_bridged_for` read an `#include` of a cxx
  bridge's generated header (which nothing wrote) as the bridge's
  declarations, read from the Rust file with
  [uast-rust](https://crates.io/crates/uast-rust)'s `bridges`.
- `cindex::TranslationUnit` reads a clang command line (`-x`, `-std=`, `-I`,
  `-iquote`, `-isystem`, `-idirafter`, `-D`, `-U`, `-include`, `-imacros`,
  `--sysroot`, `-nostdinc` and the code-generation flags that change
  predefined macros) as clang's driver does, predefines what clang 24
  predefines for x86-64 Linux, and answers `__has_*` queries as it does. It
  then gives cursors numbered with libclang's `CXCursorKind`, types with
  their spellings, canonical types, sizes, alignments, fields, bases and
  template arguments, source locations, and diagnostics.

The crate's tests run each lowered program in the evaluator and compare its
exit status (and output) with the system C++ compiler's build of the same
source, and check the `cindex` view against libclang 24.

## Usage

```toml
[dependencies]
uast-cxx = "0.1"
uast-preprocessor = "0.1"
```

Read a unit's declarations:

```rust
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uast_cxx::syntax::DeclarationKind;
use uast_preprocessor::{Config, Files, preprocess};

/// Files held in memory.
struct Memory(HashMap<PathBuf, &'static str>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = "namespace geo {
template <class T> struct Point { T x, y; };
using P = Point<int>;
bool less = 1 < 2;
}
";
let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), source)]));
let config = Config { cplusplus: true, ..Config::default() };
let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files)?);
assert!(unit.errors.is_empty());
let DeclarationKind::Namespace { name, body, .. } = &unit.declarations[0].kind else {
    panic!("a namespace");
};
assert_eq!(name.as_deref(), Some("geo"));
assert!(matches!(body[0].kind, DeclarationKind::Template { .. }));
assert!(matches!(body[1].kind, DeclarationKind::Alias { .. }));
# Ok(())
# }
```

Lower a program and run it in uast-eval (this also needs
`uast-eval = "0.1"`):

```rust
# use std::collections::HashMap;
# use std::path::{Path, PathBuf};
# use uast_preprocessor::{Config, Files, preprocess};
# struct Memory(HashMap<PathBuf, &'static str>);
# impl Files for Memory {
#     fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
#         Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
#     }
# }
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = "
struct Counter {
    int n = 0;
    void add(int k) { n += k; }
};
template <class T> T twice(T t) { return t + t; }
int main() {
    Counter c;
    int ks[] = {1, 2, 3};
    for (int k : ks) c.add(k);
    return twice(c.n) + 30;
}
";
let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), source)]));
let config = Config { cplusplus: true, ..Config::default() };
let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files)?);
let mut sema = uast_cxx::sema::Sema::new(unit);
let lowered = uast_cxx::lower::lower(&mut sema, "main")?;
assert!(lowered.program.check().is_ok());

let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
let status = interpreter
    .run_main(lowered.program, &lowered.entry, &[b"main".to_vec()])
    .map_err(|e| e.message)?;
assert_eq!(status, 42);
# Ok(())
# }
```

The libclang-shaped view, with a class laid out as on x86-64:

```rust
# use std::collections::HashMap;
# use std::path::{Path, PathBuf};
# use uast_preprocessor::Files;
# struct Memory(HashMap<PathBuf, &'static str>);
# impl Files for Memory {
#     fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
#         Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
#     }
# }
use uast_cxx::cindex::{Cursor, CursorKind, TranslationUnit};

let source = "struct S { char c; double d; };";
let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), source)]));
let args: Vec<String> = ["-x", "c++", "-std=c++20"].map(String::from).to_vec();
let mut tu = TranslationUnit::parse(Path::new("main.cc"), &args, &mut files);
assert!(tu.diagnostics.is_empty());

let s = tu
    .children(Cursor::Unit)
    .into_iter()
    .find(|&c| tu.kind(c) == CursorKind::StructDecl)
    .expect("the struct");
assert_eq!(tu.spelling(s), "S");
let ty = tu.cursor_type(s).expect("a type");
assert_eq!((tu.type_size(ty), tu.type_align(ty)), (16, 8));
```

## Through `uast-grammar`

[uast-grammar](https://crates.io/crates/uast-grammar) does not re-export
this crate; depend on it directly. Its `preprocessor` feature re-exports the
preprocessor this crate reads from, as `uast_grammar::preprocessor`.

## License

MIT. See [LICENSE](LICENSE).
