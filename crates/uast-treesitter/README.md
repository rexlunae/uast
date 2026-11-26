# uast-treesitter

The bridge from a [tree-sitter](https://tree-sitter.github.io/) concrete
syntax tree to the uast spine, the shared lossless tree of
[uast-core](https://crates.io/crates/uast-core). A dialect supplies only a
`KindMapper`, which turns one tree-sitter node into a spine node type and its
attributes. Walking the tree, turning the bytes tree-sitter leaves between
nodes into trivia tokens, and keeping spans byte-exact are done once, here, so
every dialect shapes its spine the same way and every tree reconstructs its
source byte for byte (spec 0001 §6 INV-2).

The crate ships mappers for Rust, TypeScript, TSX, JavaScript and YAML; tells
C from C++ by trying both grammars; and, on request, reads the language inside
string literals, docstrings and comments through a `ContentReader`. Other
workspace crates build on it: [uast-rust](https://crates.io/crates/uast-rust)
reads Rust through it,
[uast-preprocessor](https://crates.io/crates/uast-preprocessor) reads the C
and C++ between directives with it, and
[uast-contents](https://crates.io/crates/uast-contents) supplies the
`ContentReader` for strings and comments.

## What it reads

- Grammars: tree-sitter 0.27 with tree-sitter-rust 0.24,
  tree-sitter-typescript 0.23 (TypeScript and TSX), tree-sitter-javascript
  0.25, tree-sitter-yaml 0.7, tree-sitter-c 0.24 and tree-sitter-cpp 0.23.
- `parse_rust`, `parse_typescript`, `parse_tsx`, `parse_javascript` and
  `parse_yaml` give a `Uast::Tree` rooted at `Root { language }`
  (`code:rust`, `code:typescript`, `code:tsx`, `code:javascript`,
  `code:yaml`), whose body is a `Module`. `.tsx` has its own grammar because
  JSX is not TypeScript; the caller picks it.
- The bundled mappers share one vocabulary: identifiers are `Name` leaves
  holding their text; number, string and boolean literals, and `null` and
  `undefined`, are `Literal`s (in YAML: integers, floats, booleans, `null` and
  block scalars); comments are comment `Token`s; keywords and punctuation are
  `Token`s of kind `word` or `symbol` with their spelling in `role`;
  everything else is a `Group` whose `role` is the grammar's node kind.
  JavaScript and TypeScript map the same construct the same way.
- YAML is read as the whole block-structured language (block mappings and
  sequences, block scalars, anchors and aliases, several documents), not only
  flow style. Node kinds stay the grammar's; nothing is coerced into a data
  model.
- `CFamilyLanguage::grammar()` gives the C and C++ grammars to a caller with a
  mapper of its own.

## Usage

```toml
[dependencies]
uast-treesitter = "0.1"
uast-core = "0.1"
```

A bundled dialect, read losslessly:

```rust
use uast_core::{NodeType, Uast};
use uast_treesitter::{leaf_text, parse_rust};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = "fn add(a: i32, b: i32) -> i32 { a + b }\n";
let Uast::Tree(tree) = parse_rust(source)? else {
    unreachable!("a spine tree");
};
tree.check()?;
assert_eq!(leaf_text(&tree, source), source);
let body = tree.body().expect("a body");
assert_eq!(tree.node(body).node_type, NodeType::MODULE);

// The grammar's field names survive as `syntax_field`.
let name = tree
    .pre_order_ids()
    .into_iter()
    .map(|id| tree.node(id))
    .find(|n| n.attribute("syntax_field").and_then(|v| v.as_text()) == Some("name"))
    .expect("the function's name");
assert_eq!(&source[name.span.start as usize..name.span.end as usize], "add");

let error = parse_rust("fn main( {").unwrap_err();
assert!(error.starts_with("code:rust syntax error at line 1"), "{error}");
# Ok(())
# }
```

A dialect of your own is a `KindMapper` (this one also needs
`tree-sitter = "0.27"`):

```rust
use uast_core::{Emitted, LiteralKind, MappingError, NodeType};
use uast_treesitter::{
    CFamilyLanguage, KindMapper, comment, group, leaf_text, literal, name, parse_with,
    token_attributes,
};

struct CMapper;

impl KindMapper for CMapper {
    fn map(&self, node: tree_sitter::Node<'_>, source: &str) -> Result<Emitted, MappingError> {
        match node.kind() {
            "identifier" | "primitive_type" => {
                name(node.utf8_text(source.as_bytes()).unwrap_or("").into())
            }
            "number_literal" => literal(LiteralKind::Number),
            "comment" => comment(),
            kind if !node.is_named() && node.child_count() == 0 => token_attributes(kind),
            kind => group(kind),
        }
    }
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let c = CFamilyLanguage::C;
let source = "int x = 42; /* answer */\n";
let tree = parse_with(c.grammar(), &c.source_language(), &CMapper, source)?;
assert_eq!(leaf_text(&tree, source), source);
let literals = tree
    .pre_order_ids()
    .into_iter()
    .filter(|&id| tree.node(id).node_type == NodeType::LITERAL)
    .count();
assert_eq!(literals, 1);
# Ok(())
# }
```

## The bridge's contract

- Every node made from the CST carries `syntax_kind` (the grammar's node
  kind), `syntax_named`, and, when the grammar gives one, `syntax_field`.
  These are grammar facts, independent of the mapper's `role`, so a consumer
  can lower syntax without rebuilding tree-sitter's field edges from child
  positions. The bridge owns them and overwrites them if a mapper supplies
  them; generated trivia has none.
- The bytes between a node's children become trivia `Token`s, of kind
  `whitespace` when they are all whitespace and `other` otherwise.
  `leaf_text` concatenates the leaves in pre-order, inverting a spine back to
  its source.
- A mapper that names a leaf-only type (`Literal`, `Name`, `Token`) for a node
  that has children, as tree-sitter gives a quoted string its quotes and
  contents, gets a `Group` that records the requested type as `leaf_type`,
  rather than a tree `Tree::check` rejects.
- A CST with an `ERROR` or `MISSING` node is refused, so arbitrary text is
  never taken for source. The error, a `String`, names the dialect, the line,
  column and byte of the first such node, and whether a token was unexpected
  or missing.
- `spine_from_cst` converts a CST the caller already parsed. A source that
  does not match it (shorter, or with different UTF-8 boundaries) is an
  error, not a panic.

## Strings and comments in their own language

`parse_with_contents` parses as `parse_with` does and also hands every run of
string-literal text, docstring and comment to a `ContentReader` (spec 0001
§4.3). The reader sees a `Content`: the text with escape sequences decoded
and comment markers (and a block comment's `*` margin) set aside, its
`ContentRole` (`string`, `docstring`, `comment`, `doc_comment`), the host
language, the callee when the string is a direct call argument (`re.compile`,
`Regex::new`), and whether the string interpolates code. A tree it returns is
grafted over the text as written, with `language` and `content_role` on the
grafted node, so the result still reconstructs the source. A tree whose
leaves do not cover the text exactly once is discarded, and a run the reader
declines stays as the grammar gave it. Reading is opt-in because it
multiplies the nodes of a comment-heavy file.
[uast-contents](https://crates.io/crates/uast-contents)'s `ContentParser` is
the workspace's reader (SQL, regular expressions, JSON, XML, prose).

## C or C++

`infer_c_family(source, Some("api.h"))` tries both the C and C++ grammars and
returns independent `SyntaxSupport` evidence for each, plus the filename's
hint. `CFamilyInference::preferred()` uses the filename only to break a tie:
C++ syntax overrides `.c`, and C-only syntax (a K&R definition) overrides
`.hpp`. The shared `.h` suffix gives no vote, so syntax both grammars accept
stays ambiguous, and so does a header with a `#if`/`#ifdef` on
`__cplusplus`, pending preprocessing. This is syntax evidence: no
preprocessor is run, no header is opened, nothing is type-checked.

```rust
use uast_treesitter::{CFamilyLanguage, infer_c_family};

let cpp = infer_c_family("namespace n { template <class T> T id(T t); }", Some("api.h"));
assert_eq!(cpp.preferred(), Some(CFamilyLanguage::Cpp));

let shared = "int add(int a, int b) { return a + b; }";
assert_eq!(infer_c_family(shared, Some("api.h")).preferred(), None);
assert_eq!(
    infer_c_family(shared, Some("api.c")).preferred(),
    Some(CFamilyLanguage::C)
);
```

## Limits

`parse_with_limits`, `spine_from_cst_with_limits` and
`infer_c_family_with_limits` take `ParseLimits { max_nodes, max_depth }`; the
default sets neither. An iterative preflight checks the limits and every
node's UTF-8 boundaries before the spine is built, and building grows the
stack as needed, so deeply nested source is read rather than refused. Limits
bound conversion, not tree-sitter's own parse time or memory.

```rust
use uast_core::SourceLanguage;
use uast_treesitter::{ParseLimits, RustKindMapper, parse_with_limits, rust_language};

let limits = ParseLimits { max_nodes: 2, max_depth: 64 };
let error = parse_with_limits(
    rust_language(),
    &SourceLanguage::RUST,
    &RustKindMapper,
    "fn main() {}",
    limits,
)
.unwrap_err();
assert!(error.contains("node limit"));
```

## Through `uast-grammar`

The `treesitter` feature of
[uast-grammar](https://crates.io/crates/uast-grammar), on by default, exposes
this crate at the facade's root: `uast_grammar::{KindMapper, ParseLimits,
parse_with, parse_with_contents, parse_with_limits, spine_from_cst,
spine_from_cst_with_limits, leaf_text, comment, token_attributes, Content,
ContentReader, ContentRole, CFamilyInference, CFamilyLanguage, SyntaxSupport,
infer_c_family, infer_c_family_with_limits}`, each bundled dialect's mapper,
`parse_*` function and `*_language` grammar, and uast-contents'
`ContentParser`. `as_uast` and this crate's `group`, `literal` and `name`
helpers are not re-exported (the facade's `group`, `literal` and `name` are
uast-core's).

## License

MIT. See [LICENSE](LICENSE).
