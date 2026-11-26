# uast-rustgen

Compiles a UAST into Rust source, or fails with the reason it cannot.

This is the code-generation end of the uast workspace. A language is read into
a lossless syntax tree, lowered into the checked IR of
[uast-semantic](https://crates.io/crates/uast-semantic), and that program is
either run by [uast-eval](https://crates.io/crates/uast-eval) or compiled to
Rust here:

```text
source -> lossless tree -> uast-semantic Program -+-> uast-eval: run it
                                                  +-> uast-rustgen: Rust source
```

It takes three kinds of input, and anything it cannot translate exactly is an
`Error`, never an approximation:

- a tree whose root body is a code `Module` in the core vocabulary, compiled
  to a freestanding `main.rs` (`compile`, `compile_tree`, `compile_notation`,
  `compile_json`, and the `uast-rustgen` command);
- C translation units, and the C-like part of C++, compiled to a Cargo crate
  (`compile_c` and its variants), and any frontend's checked `Program`,
  machine layer included (`compile_program`);
- a program of the IR's dynamic layer (what
  [uast-python](https://crates.io/crates/uast-python) lowers to), rendered as
  Rust that runs on uast-eval's runtime (`dynamic`).

## Usage

```toml
[dependencies]
uast-rustgen = "0.1"
```

```rust
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use uast_rustgen::{Error, compile_notation};

let program = compile_notation(
    r#"(Root language="code:python" (Module
         (FunctionDef name="square" (Parameter name="x")
           (Block (Return (Group role="binop:*" (Name identifier="x") (Name identifier="x")))))
         (ExpressionStatement (Call (Name identifier="print")
           (Argument (Call (Name identifier="square")
             (Argument (Literal kind="number" text="12"))))))))"#,
)?;
// `x` is an unbounded integer, inferred from the call.
assert!(program.main_rs.contains("pub fn square(mut x: ::num_bigint::BigInt)"));
assert!(program.cargo_toml("square").contains("num-bigint"));

// A type error is reported, never translated.
let mixed = r#"(Root language="code:python" (Module (ExpressionStatement
    (Group role="binop:+" (Literal kind="number" text="1") (Literal kind="string" text="'a'")))))"#;
assert!(matches!(compile_notation(mixed), Err(Error::Semantic(_))));

// So is a construct without an exact translation.
let class = r#"(Root language="code:python" (Module (ClassDef name="C" (Block))))"#;
assert!(matches!(compile_notation(class), Err(Error::Unsupported { .. })));
# Ok(())
# }
```

The command-line tool reads notation or a serde-JSON `Uast`:

```sh
uast-rustgen program.uast                 # main.rs on standard output
uast-rustgen program.uast -o out/prog     # a new Cargo package: Cargo.toml + src/main.rs
uast-rustgen tree.json --source prog.py   # a serde-JSON Uast and the text its spans index
```

`--name NAME` names the package `--output` creates. The tool exits 1, writing
nothing, when the UAST cannot be translated exactly.

The library has the same entry points: `compile`, `compile_tree`,
`compile_notation`, `compile_json`. Each returns a `RustProgram` or an `Error`.

## What it accepts

The input is a `Uast::Tree` whose root body is a `Module` written in the core
code vocabulary (spec 0001 §5.2). The tree must be well-formed and finished,
with no holes.

| UAST | Rust |
|---|---|
| `FunctionDef name=…` with positional `Parameter`s and a `Block` (module level only) | `pub fn` |
| `Assignment` to one or more `Name`s | `let mut` the first time a name is bound in a scope, `=` after that |
| `If` with `Block` and optional `Block` / `If` else (`elif`) | `if … else` |
| `Loop kind="while"` | `while` |
| `Return` with an optional expression | `return` |
| `ExpressionStatement` calling the built-in `print` | `println!`, with Python's formatting |
| `ExpressionStatement` with any other expression | `let _ = …;` |
| `Call` of a named function with positional `Argument`s | a call |
| `Name`, `Literal kind=number\|string\|boolean\|none` | variables and literals |
| `Group role="binop:OP"`: `+ - * / // % == != < <= > >= and or` | operators (`//` and `%` round toward negative infinity) |
| `Group role="unop:-"`, `"unop:not"`, `role="paren"` | negation, `!`, parentheses |

Every other node is an error: classes, imports, decorators, `for` loops,
default/keyword/variadic parameters, keyword arguments, `Error` regions,
dialect nodes, and unknown `Group` roles. Identifiers Rust cannot spell are
also errors; Rust keywords become raw identifiers (`r#match`).

## Semantics

The tree is lowered into `uast-semantic`'s `Program`, and that program has to
pass `Program::check` before any Rust is written. So type errors such as
`1 + "a"`, integer `/`, or reading a name after the block that bound it closed
are reported, never translated.

- **Types.** The scalars are `Integer` (`num_bigint::BigInt`, unbounded),
  `Float` (`f64`), `Boolean` (`bool`), `String` and `Unit` (`()`). Parameter
  and return types are inferred from literals, operators, calls and returns.
  A tree can also state them with a `type` attribute on a `Parameter` or a
  `returns` attribute on a `FunctionDef` (`int`, `float`, `bool`, `str`,
  `None`). If no constraint fixes a type, for example a parameter of a
  function that is never called, that is an error.
- **Scopes.** Every `Block` is a lexical scope. A function cannot read
  top-level variables.
- **Literal text.** A tree does not store token text (spec 0001 §5.4). A
  literal's spelling comes from its `text` attribute if it has one. Otherwise
  it comes from the source text its span indexes. Notation input has to use
  `text`, because a notation literal's span covers the notation itself.
  Spellings are Python's: `1_000`, `0xff`, `2.5e3`, `'a\n'`, `r'raw'`,
  `True`.
- **Output.** `main.rs` holds `mod uast_program` (the functions), `fn main`
  (the top-level code) and `mod uast_runtime` (helpers), so program names
  cannot collide with generated ones. The package depends on `num-bigint`
  only when the program uses integers. Integer floor division or modulo by
  zero panics at run time. Float arithmetic follows IEEE-754.
- **Machine-level IR.** `uast-semantic` also models lifted machine code:
  `Fixed` and `Pointer` types, `Load`/`Store`, `Convert`, bit operators and
  `Goto`. The UAST lowering never produces these. This emitter refuses them, and
  external `declarations`, with an error; the crate lowering below takes all
  but `Goto`. Loop labels, `break` and `continue` are emitted.

## C, and programs as crates

`compile_c` takes C source files with their syntax trees (from the
tree-sitter C grammar, every grammar kind kept) as `CSource`s; `CSourceSet`
hands them over one at a time so that only one syntax tree need be held. The
files are lowered to one checked `uast-semantic` program, its pointers are
made references where the evidence allows (`Program::infer_references`), and
the program is lowered to a Rust crate held as a UAST: a `crate` node whose
`file` children are Rust syntax trees. `render_crate` (and `compile_c_files`)
render it to `(path, contents)` pairs, and each rendered file is parsed again
and must give back the tree it was rendered from. The crate includes a
`MIGRATION.md` stating these rules:

- The target data model is LP64 and little-endian: `int` is 32 bits; `long`,
  `long long`, `size_t` and pointers are 64 bits; plain `char` is signed.
- Integer arithmetic wraps. Division by zero, shifts by the operand width or
  more, and other undefined behavior panic instead of continuing.
- A pointer the whole program uses to read or write one value is `&T`,
  `&mut T`, or an `Option` of one; one that holds a single `malloc`ed value
  used only that way is a `Box<T>`. Any other pointer is `*mut u8`, and
  functions that take or use one are `unsafe fn`.
- Structs and unions are `#[repr(C)]` with the same layout, arrays are
  `[T; N]`, and globals and `static` locals are `static mut`.
- A program with `main` becomes a binary whose exit status is `main`'s
  result; otherwise the crate is a library and every non-`static` function
  is `pub`.

Any construct outside the supported subset is an `Error::Located` naming the
file, line, column and construct. `COptions` can take a function or value the
input uses but never declares as the system's (`extern "C"`), for a codebase
read with only the files it holds. `TextEncodings` says where text is UTF-8
(`&str`) and where bytes (`&CStr`). `lower_c_set` gives the program the files
lower to without compiling it, for an evaluator to run. `CrateMerge` merges the
crates of one program's translations for several platforms into one: an item
every platform writes the same way is kept once, and one written differently is
kept in each form under a `#[cfg(...)]` naming its platforms.

`compile_program` lowers a checked `Program` from any frontend to such a
crate, with `entry` naming the function a binary's `main` runs, or none for a
library exposing `exported`. Vector types go through the `wide` or
`fearless_simd` crate (`SimdBackend`). `Goto` (which
`uast_semantic::structure_jumps` can remove first), `Print`, `Assert` and the
dynamic layer's statements have no Rust form there and are errors.

## Dynamic programs

A program of the semantic IR's dynamic layer (maps, closures, classes,
exceptions: what Python lowers to) does not become freestanding Rust. It is
rendered as Rust that runs on the evaluator's runtime instead:
`dynamic::module` gives the module as a syntax tree and `dynamic::source` as
text. The Rust does, statement by statement, what `uast_eval::Interpreter`
does with the same program, by calling the same operations on the same scopes
and values, so the program prints, binds and fails compiled as it does
evaluated, and compiled and evaluated code call each other.

The module has one function for each body: `body` for the top level,
`function_N` for each function, `default_N_M` for each parameter default, and
`block_N` and `handle_N` for the parts of a `try` and for class bodies, which
must be able to leave on their own. Its `code()` gives them to the runtime as
a `uast_eval::Code` (see "Compiled programs" in the
[`uast-eval` README](https://github.com/rexlunae/uast/blob/main/crates/uast-eval/README.md)).
`if`, `while` and `for` are Rust control flow with a Rust label for each loop,
and a `break` or `continue` that crosses one of the functions is passed out of
it as a `Flow`.

No function grows with the program. Built without optimization, a Rust
function keeps on the stack what every statement in it needs at once, so a
body rendered as one function would want megabytes of stack for a script of a
few thousand lines. A body, or a block in it, that is more than a function has
room for is divided into runs of statements that each get a function of their
own (`block_N`), called in turn; the runs of a very long body are divided the
same way again. An expression of many parts gets a function for its value
(`value_N`), a literal or a call of many elements is filled by functions that
each add a run of them (`part_N`), a `try` of many handlers asks them in more
than one function, and `code()` hands the functions of a program with many of
them to the runtime through `functions_N`. Each function then has a frame of
tens of kilobytes at most, and the runtime takes more stack where a part is
called with little left.

What the evaluator refuses when it reaches it (`Goto`, `Store`) is rendered
as the same error at the same point. A conversion to a `Fixed`, aggregate or
reference type, which the evaluator does not do either, is an error when the
program is rendered.
[`crates/uast-rendered-tests`](https://github.com/rexlunae/uast/tree/main/crates/uast-rendered-tests)
renders programs when it is built and runs each one both ways, among them a
generated program of thousands of lines.

## Example

[`examples/fib.uast`](https://github.com/rexlunae/uast/blob/main/crates/uast-rustgen/examples/fib.uast)
compiles to a package that prints the same output as the equivalent Python
program:

```text
fib(100) = 354224848179261915075
odd 0.3333333333333333 -4 False
```

## Through `uast-grammar`

Enable the `rustgen` feature of
[uast-grammar](https://crates.io/crates/uast-grammar) (off by default) and use
the crate as `uast_grammar::rustgen`, or depend on this crate directly.

## License

MIT. See [LICENSE](LICENSE).
