# uast

An abstract syntax tree workspace that can grow language-by-language.

## Workspace crates

- `uast-core`: shared UAST document and fragment types
- `uast-text`: plain-text tokenization into the shared UAST model
- `uast-rust`: Rust parsing built on `syn`
- `uast-javascript`: JavaScript parsing built on `swc_ecma_parser`
- `uast-typescript`: TypeScript parsing built on `swc_ecma_parser`

The root `uast` crate re-exports `uast-core` and, by feature, the language crates.
