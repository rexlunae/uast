# uast-semantic

A small, target-independent semantic layer above UAST syntax. It does not
change the spine ABI or claim to represent every language.

In the uast workspace a language is first read into a lossless syntax tree
(the spine of [uast-core](https://crates.io/crates/uast-core)). A frontend
then lowers that tree into this crate's `Program`, a typed IR with explicit
scopes, and `Program::check` resolves its names and checks its types. Checked
programs are what the rest of the pipeline consumes:

```text
source -> lossless tree -> Program -> check -+-> uast-eval: run it
          (uast-core)      (this crate)      +-> uast-rustgen: Rust source
```

[uast-eval](https://crates.io/crates/uast-eval) interprets a `Program`, and
[uast-rustgen](https://crates.io/crates/uast-rustgen) compiles one to Rust.
[uast-python](https://crates.io/crates/uast-python) is a full language on
top: Python lowered into this IR's dynamic layer and run by uast-eval. The
C frontend in uast-rustgen, [uast-cxx](https://crates.io/crates/uast-cxx)
and [uast-rust](https://crates.io/crates/uast-rust) lower into it too, and
the `machine` module lifts machine code into it.

## Usage

```toml
[dependencies]
uast-semantic = "0.1"
uast-core = "0.1"
```

```rust
use uast_core::Span;
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Function, Literal, Parameter, Program,
    Statement, ValueType,
};

let e = |kind| Expression::new(kind, Span::EMPTY);
let int = |text: &str| e(K::Literal(Literal::Integer(text.into())));
let binary = |op, left, right| {
    e(K::Binary { op, left: Box::new(left), right: Box::new(right) })
};

// def double(x: int) -> int: return x + x
// print(double(21))
let double = Function {
    name: "double".into(),
    parameters: vec![Parameter::new("x", ValueType::Integer, Span::EMPTY)],
    return_type: ValueType::Integer,
    body: vec![Statement::Return {
        value: binary(BinaryOp::Add, e(K::Name("x".into())), e(K::Name("x".into()))),
    }],
    span: Span::EMPTY,
};
let call = e(K::Call { function: "double".into(), arguments: vec![int("21")] });
let mut program = Program {
    functions: vec![double],
    body: vec![Statement::Print { values: vec![call] }],
    ..Program::default()
};
let analysis = program.check().expect("the program checks");
let x = analysis.symbols.iter().find(|s| s.name == "x").expect("x is declared");
assert_eq!(x.value_type, ValueType::Integer);

// `/` is defined only for floats: integer division is refused, not guessed.
let divide = binary(BinaryOp::Divide, int("1"), int("2"));
program.body.push(Statement::Evaluate { value: divide });
assert_eq!(program.check().unwrap_err().len(), 1);
```

## Checking

`Program` holds typed function signatures and a top-level statement block.
`Program::check()` returns `Analysis` (typed symbols and resolved variable
uses), or span-bearing diagnostics. It checks lexical scopes, infers local
initializer types, checks assignments, recursive calls and argument counts,
operators, boolean conditions/assertions, and required return paths. Functions
cannot implicitly capture the top-level block. Function names cannot be shadowed
by local bindings. All `If` and `While` bodies introduce lexical scopes;
frontends must explicitly lower source languages with function-wide scope or
reject the unsupported cases. Source spans are byte offsets in one compilation
unit.

The scalar types are mathematical unbounded integers, IEEE-754 binary64 floats,
booleans, decoded Unicode strings, and unit. Mixed numeric operations require
explicit lowering (there is no implicit coercion). Integer `FloorDivide` and
`Modulo` use floor semantics, not truncation; `Divide` is defined only for
floats. `And`/`Or` require booleans and short-circuit. String ordering is
Unicode scalar lexicographic order. Binary64 equality/ordering must retain IEEE
NaN behavior at runtime. Float literal strings must parse as finite binary64
values; decimal integer strings may have one leading minus. Division by zero is
a runtime error for integer floor division/remainder; float division uses IEEE
semantics.

## Beyond the scalars

The IR has layers above the scalar core, each used by some frontend:

- **Dynamic.** `ValueType::Dynamic` is a value whose kind is known only when
  the program runs: maps, tuples, closures (`Function`), classes and their
  objects, namespaces and modules (`Import`), with keyword and spread
  arguments (`Argument`), `ForEach`, `Try`/`Raise` with `Handler`s, `Remove`,
  `Spread` and `Unbind`. This is what Python lowers to.
- **Machine.** `Fixed { bits, signedness }` integers that wrap modulo
  2^bits, `Float32`, `Vector` lanes, `Pointer` addresses read and written by
  `Load` and `Store` in a stated `ByteOrder`, `Convert`, bit operators, and
  `Goto`/`Label`. Records and arrays (`ValueType::Aggregate`) are defined in
  `Program::types`; `Program::layout` and `field_offset` give the C layout of
  the LP64 targets (Rust's `#[repr(C)]`). `Global`s live for the whole run,
  and `Declaration`s name functions defined elsewhere.
- **References and members.** `TypeDefinition::Access`, reached through
  `ValueType::Reference`, is a reference to one value, borrowed or owned
  (`Hold`); `Member`s are a record's methods, constructors and finalizer.
  [Spec 0005](https://github.com/rexlunae/uast/blob/main/docs/specs/0005-references-text-and-types-with-methods.md)
  describes these intents and the evidence each needs.

Transformations on a checked program:

- `Program::simplify` folds each body into fewer, larger statements while
  keeping what they compute.
- `Program::infer_types` gives variables and parameters the types their uses
  show (a 64-bit `Fixed` read only as the base of an address becomes a
  `Pointer`).
- `Program::infer_references` turns pointers used as references to one value
  into references, and returns a `Fallback` with its `FallbackReason` for
  each pointer it left as an address. The program passes `check` before and
  after, or nothing is changed.
- `structure_jumps` rewrites a body's `Goto`s and `Label`s into loops,
  conditionals and one integer variable, for a consumer without jumps.

Two modules sit beside the IR:

- `machine` lifts a `machine` dialect tree (from assembly text or from
  bytes) into register transfers (`MachineLifter`), basic blocks and
  functions (`ControlFlowGraph`), SSA data flow (`DataFlow`), nested regions
  (`Structure`) and finally a `Program` (`MachineTranslation`). Hand-written
  tables cover the common integer subset of x86 and x86-64 (AT&T and Intel
  syntax), AArch64, Arm and Thumb, RISC-V and MIPS; any other instruction is
  lifted as an `OpaqueEffect`.
- `bridge` declares a bridge between two languages (a `#[cxx::bridge]`
  module for Rust and C++): what each side defines that the other calls, and
  the types both know, so both sides lower into one program with no glue.

## Scope

This is **not** a source parser, optimizer, interpreter, borrow checker, Rust
emitter, whole-project module resolver, or proof of source/target equivalence.
Frontends and code generators own those concerns. The initial consumer was
`rexlunae/uast-to-rust`, whose Python frontend lowers a checked subset and whose
Rust emitter uses `num-bigint` to retain unbounded integer arithmetic. In this
workspace, uast-eval and uast-rustgen are its consumers.

All public IR/analysis types implement serde and `Eq`; numeric literal spellings
are stored as strings rather than embedding non-`Eq` floating point values.
`SymbolId` values identify declarations within one analysis result. Functions
are resolved by declared signatures; the variable reference table covers reads
and assignment targets. Incomplete/unreachable source can still yield errors;
return analysis is conservative, not a general control-flow solver.

## Through `uast-grammar`

Enable the `semantic` feature of
[uast-grammar](https://crates.io/crates/uast-grammar) (off by default; the
`eval` feature turns it on too) and use the crate as
`uast_grammar::semantic`, or depend on this crate directly.

## License

MIT. See [LICENSE](LICENSE).
