# uast

An abstract syntax tree workspace that can grow language-by-language.

## Workspace crates

- `uast-core`: shared UAST document, fragment, archive, encoding, language, stream, and speaker types
- `uast-text`: plain-text tokenization into the shared UAST model
- `uast-rust`: Rust parsing built on `syn`
- `uast-javascript`: JavaScript parsing built on `swc_ecma_parser`
- `uast-typescript`: TypeScript parsing built on `swc_ecma_parser`
- `uast-natural-language`: natural-language analysis over the shared language model
- `uast-chumsky`: UAST notation parsing built on the `chumsky` combinators

The root `uast` crate re-exports `uast-core` and, by feature, the language crates.

## Encodings

A `Uast` holds already-decoded text; encodings are an outer layer. Raw bytes
convert with `From<&[u8]>` / `From<Vec<u8>>`, which decode as UTF-8 and
replace invalid sequences with U+FFFD. For strict, byte-order-mark-aware
handling, declare or detect an encoding with `Encoded` and call
`Encoded::decode` / `Encoded::parse`.

## Migrating

`Uast::from(String)` was removed in favor of byte-first input. Calls holding
already-decoded text move to `Uast::from_text(source)`; calls holding raw
bytes use `Uast::from(bytes)` directly, or `Encoded` when the encoding is
known and decoding must be strict.

## Serialization

Shared and parser types implement `serde::Serialize` and `serde::Deserialize`.
The one exception is `RustAst`: `syn` does not provide serde support for its
syntax tree.

## Chumsky notation

`ChumskyParser::parse` accepts `empty`, quoted text, streams such as
`["first", empty]`, and speaker attribution such as `@alice ["hello"]`.
Whitespace and trailing commas are allowed in these shorthand lists.

For full-fidelity values, it also accepts **externally tagged JSON objects**
using the shared types' serde representation. This covers every `Uast`
variant: `Empty`, `Document`, `Archive`, `NaturalLanguage`, `Stream`, `Tree`,
and `Spoken`, including metadata, binary file contents, speaker IDs, and all
core and dialect tree node types. Chumsky recognizes the object grammar;
serde maps its fields to the shared model, and contained trees are validated
with `Tree::check`.

For example, `[empty, {"Stream":{"parts":["Empty"]}}]` combines shorthand
with a full-form stream. Object contents use strict JSON (no shorthand or
trailing commas). Objects can also be speaker children: `@alice {"Empty":null}`.
Serializing a non-`Empty` `Uast` with `serde_json::to_string` produces this
full form. For `Uast::Empty`, use `empty` or `{"Empty":null}`: the top-level
quoted string `"Empty"` still means a text document, as before.

## Specifications

The tree ABI is specified RFC-style in [`docs/specs/`](docs/specs/). Spec 0001
(universal AST: node vocabulary, production rules, dialect inheritance,
Stream effects) is the design-freeze document; implementations and property
tests are held to its invariants.