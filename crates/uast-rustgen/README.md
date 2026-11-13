# uast-rustgen

Compiles a UAST into Rust source, or fails with the reason it cannot.

```bash
uast-rustgen program.uast                 # main.rs on standard output
uast-rustgen program.uast -o out/prog     # a new Cargo package: Cargo.toml + src/main.rs
uast-rustgen tree.json --source prog.py   # a serde-JSON Uast and the text its spans index
```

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
  `Goto`. The UAST lowering never produces these. The emitter refuses them, and
  external `declarations`, with an error. Loop labels, `break` and `continue`
  are emitted.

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
[`uast-eval` README](../uast-eval/README.md)). `if`, `while` and `for` are
Rust control flow with a Rust label for each loop, and a `break` or `continue`
that crosses one of the functions is passed out of it as a `Flow`.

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
program is rendered. `crates/uast-rendered-tests` renders programs when it
is built and runs each one both ways, among them a generated program of
thousands of lines.

## Example

`examples/fib.uast` compiles to a package that prints the same output as the
equivalent Python program:

```text
fib(100) = 354224848179261915075
odd 0.3333333333333333 -4 False
```
