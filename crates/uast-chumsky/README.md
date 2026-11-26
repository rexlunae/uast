# uast-chumsky

A textual notation for [uast](https://github.com/rexlunae/uast) values,
parsed with the [chumsky](https://crates.io/crates/chumsky) parser
combinators. `ChumskyParser::parse` reads the notation into a
`uast_core::Uast`, or returns the parse errors as a string.

The notation has two grammars. The envelope grammar writes documents,
streams and speaker attribution. The spine grammar writes spec 0001's tree
as parenthesized nodes, so a test or a fixture can state a tree in one line
instead of a sequence of `TreeBuilder` calls. Every finished tree is checked
against spec 0001 §6 before it is returned, so an ill-formed tree is a parse
error rather than a value.

## The notation

```text
uast      := spoken | stream | tree | atom
spoken    := '@' ident ( stream | atom )       child nodes attributed to a speaker
stream    := '[' (uast (',' uast)* ','?)? ']'  parts produced in order
atom      := 'empty' | string                 `""` and `empty` both parse to Uast::Empty
string    := '"' (escape | none_of('"', '\\'))* '"', with \n \t \r \" \\ escapes

tree      := node                             the outermost node must be a Root (PR-1)
node      := '(' type attribute* element* ')'
type      := ident [ ':' integer ]            a core name, a markup kind, or a dialect id
attribute := ident '=' value
value     := string | integer | 'true' | 'false' | '@' integer
element   := node | string | '_' [ ':' ident ]
```

- A string atom is a `Uast::Document` of its decoded text.
- A node's `type` is a core type name (`Root`, `Group`, `Sentence`, ...), a
  kind of the chat markup dialect (`Turn`, ...), or `dialect:type_id` for a
  registered dialect (`rust:3`, `chat:1`).
- Attribute values are the four shapes of spec 0001 §5.3: text, integer,
  boolean, and `@n` for a reference to arena entry `n`.
- A quoted string inside a node becomes `Token` children: grapheme clusters
  of one class (word, number, whitespace, symbol) form one token, as in the
  text layer.
- `_` is a `Hole`, and `_ : Name` gives the hole an `expect` attribute.
- Spans are byte offsets into the notation itself, so a token's text is the
  slice of the notation that produced it. A token built from an escape spans
  the escape as written, not the character it stands for.
- A spine node cannot be a stream part, since only the outermost node can
  supply the `Root`.

## Usage

```toml
[dependencies]
uast-chumsky = "0.1"
```

```rust
use uast_chumsky::ChumskyParser;
use uast_core::{AttributeValue, NodeType, Uast};
# fn main() -> Result<(), String> {
let Uast::Tree(tree) = ChumskyParser::parse(r#"(Root (Group role="greeting" "hi 42"))"#)? else {
    panic!("a parenthesized node is a tree");
};
let group = tree.node(tree.body().expect("one body"));
assert_eq!(group.node_type, NodeType::GROUP);
assert_eq!(group.attribute("role"), Some(&AttributeValue::Text("greeting".into())));
let kinds: Vec<_> = (group.children.iter())
    .filter_map(|&id| tree.node(id).attribute("kind")?.as_text())
    .collect();
assert_eq!(kinds, ["word", "whitespace", "number"]);

let Uast::Tree(unfinished) = ChumskyParser::parse("(Root (Group _ : Sentence))")? else {
    panic!("a tree");
};
assert!(!unfinished.is_finished());

let Uast::Spoken(spoken) = ChumskyParser::parse(r#"@alice ["hello", empty]"#)? else {
    panic!("a speaker's turn");
};
assert_eq!(spoken.speaker.name, "alice");

assert!(ChumskyParser::parse(r#"(Group "no root")"#).is_err()); // PR-1
assert!(ChumskyParser::parse("(Root (Nonsense))").is_err()); // unknown type
# Ok(()) }
```

## Through `uast-grammar`

The `chumsky` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default, re-exports the parser as `uast_grammar::ChumskyParser`.

## License

MIT. See [LICENSE](LICENSE).
