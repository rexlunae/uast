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
