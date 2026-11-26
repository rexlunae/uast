# uast-typescript

TypeScript read with [swc](https://swc.rs/)'s parser into swc's own module
AST. `TypeScriptParser::parse` reads the source as a TypeScript module with
TSX enabled and returns a `TypeScriptAst` holding the
`swc_ecma_ast::Module`, or every error the parser reported. The AST is the
language's own shape, not the uast spine: it keeps swc's spans and the type
annotations, but not comments or whitespace, so it does not reconstruct the
source.

For TypeScript in the spine (a lossless `Tree`), use `parse_typescript` or
`parse_tsx` from [uast-treesitter](https://crates.io/crates/uast-treesitter).
The JavaScript counterpart of this crate is
[uast-javascript](https://crates.io/crates/uast-javascript).

## What it reads

- swc_ecma_parser 45 with `TsSyntax { tsx: true }` and the parser's other
  defaults.
- Every input is read as TSX, so JSX is accepted and the angle-bracket type
  assertion (`<number>x`), which TSX does not have, is not; write
  `x as number`.
- Always a module (`parse_module`), so `import` and `export` are accepted.
- Any error is an `Err(String)`: a fatal one alone, or the recoverable
  errors swc collected, one per line, each in its `Debug` form.
- `TypeScriptAst` implements serde's `Serialize` and `Deserialize` (swc's
  `serde-impl`), and round-trips through JSON.

## Usage

```toml
[dependencies]
uast-typescript = "0.1"
```

```rust
use uast_typescript::TypeScriptParser;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = "\
export interface Point { x: number; y: number }
export function norm(p: Point): number { return Math.hypot(p.x, p.y); }
export const label = (p: Point) => <b>{p.x as number}</b>;
";
let ast = TypeScriptParser::parse(source)?;
assert_eq!(ast.module.body.len(), 3);

assert!(TypeScriptParser::parse("const n = <number>x;").is_err());
# Ok(())
# }
```

To match on the AST, depend on the same `swc_ecma_ast` (29) the crate does.

## Through `uast-grammar`

The `typescript` feature of
[uast-grammar](https://crates.io/crates/uast-grammar), off by default,
re-exports `uast_grammar::{TypeScriptAst, TypeScriptParser}`. The default
`treesitter` feature gives the spine readers, `uast_grammar::parse_typescript`
and `uast_grammar::parse_tsx`.

## License

MIT. See [LICENSE](LICENSE).
