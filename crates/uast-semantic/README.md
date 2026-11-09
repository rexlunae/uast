# uast-semantic

A small, target-independent semantic layer above UAST syntax. Enable the root
`semantic` feature and use `uast::semantic`, or depend on this crate directly.
It does not change the spine ABI or claim to represent every language.

`Program` holds typed function signatures and a top-level statement block.
`Program::check()` returns `Analysis` (typed symbols and resolved variable uses),
or span-bearing diagnostics. It checks lexical scopes, infers local initializer
types, checks assignments, recursive calls and argument counts, operators,
boolean conditions/assertions, and required return paths. Functions cannot
implicitly capture the top-level block. Function names cannot be shadowed by
local bindings. All `If` and `While` bodies introduce lexical scopes; frontends
must explicitly lower source languages with function-wide scope or reject the
unsupported cases. Source spans are byte offsets in one compilation unit.

The scalar types are mathematical unbounded integers, IEEE-754 binary64 floats,
booleans, decoded Unicode strings, and unit. Mixed numeric operations require
explicit lowering (there is no implicit coercion). Integer `FloorDivide` and
`Modulo` use floor semantics, not truncation; `Divide` is defined only for floats.
`And`/`Or` require booleans and short-circuit. String ordering is Unicode scalar
lexicographic order. Binary64 equality/ordering must retain IEEE NaN behavior at
runtime. Float literal strings must parse as finite binary64 values; decimal
integer strings may have one leading minus. Division by zero is a runtime error
for integer floor division/remainder; float division uses IEEE semantics.

This is **not** a source parser, optimizer, interpreter, borrow checker, Rust
emitter, whole-project module resolver, or proof of source/target equivalence.
Frontends and code generators own those concerns. The initial consumer is
`rexlunae/uast-to-rust`, whose Python frontend lowers a checked subset and whose
Rust emitter uses `num-bigint` to retain unbounded integer arithmetic.

All public IR/analysis types implement serde and `Eq`; numeric literal spellings
are stored as strings rather than embedding non-`Eq` floating point values.
`SymbolId` values identify declarations within one analysis result. Functions
are resolved by declared signatures; the variable reference table covers reads
and assignment targets. Incomplete/unreachable source can still yield errors;
return analysis is conservative, not a general control-flow solver.
