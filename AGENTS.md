# AGENTS.md

## Structure

- Keep the repository as a workspace with shared types in `uast-core` and language-specific logic in language crates.
- Put one `struct` or `enum` definition in each Rust source file.
- Keep the primary impls, constructors, trait impls, and tightly related support items with that definition.
- Prefer small modules with explicit `pub use` re-exports from each crate root.

## Rust practices

- Reuse mature Rust parser and AST crates for language-specific support when they are reliable and actively maintained.
- Preserve existing public behavior unless a task explicitly changes it.
- Prefer expressive types and `Result`-based APIs over panics for parsing workflows.
- Keep tests close to the crate they validate and cover public behavior changes.
- Run `cargo fmt` and `cargo test --workspace` before finishing code changes.
- Keep dependencies minimal and use workspace-managed versions when multiple crates share them.

## Types over strings

This repository models many closed sets, and they belong in the type system
rather than in `String`.

1. **A closed set with defined semantics is a type, not a `String`** — even
   when the value is externally specified. `DialectId`, `LanguageTag`,
   `WritingSystem`, `NodeType` and `CharacterCategory` are all types.
2. **Never store two representations of one fact.** A dialect name in an
   attribute beside `NodeType::dialect` is a defect even when both agree.
3. **Parse to a type at the boundary.** A `&str` may exist in a file format,
   a config, a CLI argument or leaf text. Past that boundary it becomes a
   type, via `from_name`, `FromStr`, or a constructor.
4. **Where several differently-shaped values answer the same question, use a
   trait.** `LanguageBearing` is the worked example: a `Tree`, a fragment and
   a stream segment each answer "what language is this" from different data.
5. **A newtype over an id is still a type.** `DialectId(u8)`, not `u8`.
6. **`String` is correct for open data**: leaf text, paths, messages, and
   lexicon headwords. If the set is not enumerable, a string is honest.

Newtypes derive `Debug`, `Clone`, `PartialEq`, `Eq`, `Hash` and serde, are
`Copy` when their payload is, and implement `Display` for messages. Keep
`Eq` on containing types: when a field is not `Eq` (a float confidence),
store a scaled integer rather than forfeiting the bound.
