# UAST Specifications

Design-freeze documents for the universal AST. These are the ABI: changes
after model training starts are expensive, so specs are versioned like RFCs
and frozen deliberately (see [0001 §13](0001-universal-ast-specification.md)).

| Number | Title | Status | Owner |
|---|---|---|---|
| [0001](0001-universal-ast-specification.md) | Universal Abstract Syntax Tree | Draft — under review | uast |
| [0002](0002-serialization.md) | Serialization (serde, standard formats) | Draft — under review | uast |
| 0003 | Coherence semantics | Draft — under review | first consumer (sllm repo, docs/specs/0003-coherence-semantics.md) |
| [0004](0004-stream-node-protocol.md) | Stream node protocol | Draft — under review | uast |
| [0005](0005-references-text-and-types-with-methods.md) | References, text and types with methods in the semantic layer | Draft — tranche 1 implemented | uast |
| [0006](0006-cxx-standard-library-as-rust-std.md) | The C++ standard library as Rust's | Draft — tranche 1 implemented | uast |
| [0007](0007-universal-programming-semantics.md) | Universal programming semantics in `uast-semantic` | Draft — implemented | uast |
| [Dialect registry](dialect-registry.md) | Assigned dialect ids | live | uast |

0001 and 0002 are uast-owned and freeze the uast ABI. 0003 is developed with
the first consumer. 0004 (Stream node protocol) is co-owned: its type-level
surface lives in 0001 §8; its runtime semantics get their own document here.
