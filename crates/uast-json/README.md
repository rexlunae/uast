# uast-json

JSON (RFC 8259) read into a lossless UAST tree. `JsonParser` turns one document
into a spine tree under a `Root` whose `language` is `code:json`, with a body of
the core data node types: `Object`, `Member`, `Array`, `String`, `Number`,
`Boolean` and `Null`. JSON has no dialect vocabulary of its own; the dialect
registry reserves id 4 for this body of core types.

Every node carries the byte span it was read from, so a leaf's value is read
from the source rather than copied into an attribute. A string's span holds the
literal as written, quotes included: escape sequences are checked against the
grammar but not decoded, so `"a"` and `"\u0061"` are one key written two ways
and a caller comparing keys decodes both. A number keeps its literal (`-2.5e3`,
`1e-20`) rather than a float. The one leaf with a `value` attribute is
`Boolean`, because `true` and `"true"` have different meanings and the same
text.

It reads a model checkpoint's `config.json`, tokenizer and index files, and
it is the JSON reader the rest of the workspace builds on: glTF documents in
[uast-mesh](https://crates.io/crates/uast-mesh), GeoJSON and TopoJSON in
[uast-geo](https://crates.io/crates/uast-geo), and JSON found inside string
literals in [uast-contents](https://crates.io/crates/uast-contents). The tree
types come from [uast-core](https://crates.io/crates/uast-core).

## What it reads and refuses

- One JSON value with optional whitespace around it; anything after it is
  `TrailingContent`.
- Objects, arrays, strings, numbers, `true`, `false` and `null`. A `Member`
  has two children, its key and its value, and spans from the key through the
  value.
- Strings: the escapes `\" \\ \/ \b \f \n \r \t` and `\uXXXX` are checked;
  any other escape is `InvalidEscape`, and a raw control character below
  U+0020 is `ControlInString`.
- Numbers follow the grammar exactly: `-`, `1.` and `1e` are
  `InvalidNumber`, and `01` is the number `0` followed by `TrailingContent`.
- A trailing comma in an object or array is `TrailingComma`.
- Containers may nest 128 deep; deeper input is `DepthLimit` rather than a
  stack overflow.
- Errors name the byte offset where reading stopped, except `UnexpectedEnd`
  and `DepthLimit`.

## Usage

```toml
[dependencies]
uast-json = "0.1"
uast-core = "0.1"
```

```rust
use uast_core::{AttributeValue, NodeType, Uast};
use uast_json::{JsonError, JsonParser};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = r#"{"hidden_size": 5120, "tie_embeddings": true}"#;
let Uast::Tree(tree) = JsonParser::parse(source)? else {
    unreachable!("the reader builds a spine tree");
};

let object = tree.body().expect("a root holds one value");
assert_eq!(tree.node(object).node_type, NodeType::OBJECT);

// A member spans its key through its value; the value is read through its span.
let member = tree.node(object).children[0];
let span = tree.node(member).span;
assert_eq!(&source[span.start as usize..span.end as usize], r#""hidden_size": 5120"#);

let flag = tree.node(tree.node(object).children[1]).children[1];
assert_eq!(tree.node(flag).attribute("value"), Some(&AttributeValue::Flag(true)));

assert_eq!(JsonParser::parse("[1,]"), Err(JsonError::TrailingComma { offset: 3 }));
# Ok(())
# }
```

## Through `uast-grammar`

The `json` feature of [uast-grammar](https://crates.io/crates/uast-grammar) is
on by default and re-exports `JsonParser` and `JsonError` as
`uast_grammar::JsonParser` and `uast_grammar::JsonError`.

## License

MIT. See [LICENSE](LICENSE).
