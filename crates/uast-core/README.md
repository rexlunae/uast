# uast-core

The shared types of the [uast](https://github.com/rexlunae/uast) workspace.
Every reader in the workspace (source code, data formats, binary containers,
disk images, network captures, human text) returns the types defined here,
most of them as the same spine tree, and the analysis and code-generation
crates read that tree back.
This crate parses no particular language. It holds the tree, the vocabulary
for saying what language a tree is written in, the envelope readers return,
and value types that several readers share (units, geometry, instruction sets,
file formats).

The tree, called the spine, is specified in
[spec 0001](https://github.com/rexlunae/uast/blob/main/docs/specs/0001-universal-ast-specification.md):
one arena-allocated tree per input, one node-type vocabulary extended by
registered dialects, a byte span on every node, and production rules checked
when a tree is finished. Readers of text are held to losslessness: every byte
of the source lies in exactly one leaf, so the leaves read in order give the
source back (INV-2). This crate cannot see the source, so it does not check
that property itself; it checks span order and containment, and each reader's
tests check reconstruction.

## The tree

- `Tree`: an arena of `Node`s addressed by `NodeId`. A tree has exactly one
  `Root`, and the root has exactly one body (PR-1); tokens beside the body are
  allowed. A tree is not mutated in place: `fill_hole`, `close_hole` and
  `replace_subtree` return a new tree and leave the receiver as it was.
  Revisions currently clone and compact the whole arena; cloning only the
  revised path is a recorded follow-up.
- `TreeBuilder`: builds a tree bottom-up. Children are pushed before their
  parent, and `push` returns the new `NodeId`. Each push checks span order,
  that a parent with a non-empty span contains its children's spans (INV-4),
  that no node has two parents, and that attribute keys are unique (they are
  sorted by key). `finish(root)` runs the full `Tree::check`, so a built tree
  is well-formed; a deserialized one is not checked until you call `check`.
  `graft` copies a subtree of another tree in at a byte offset (how an
  embedded language is placed), and `truncate` rolls back a failed attempt.
- `Node`: a `node_type`, a `span`, attributes
  (`Vec<(String, AttributeValue)>`, sorted, unique keys), ordered `children`
  and `subtree_size`. A node stores no text; its text is `source[span]`.
- `Span`: a half-open byte range `[start, end)` into the decoded source. The
  empty span marks a synthesized node (a hole, a barrier, a node of a binary
  container with no text of its own) and is exempt from containment.
- `NodeType`: a `(DialectId, u8)` pair. Dialect 0 is the core vocabulary of
  42 types: structural (`Root`, `Group`, `Token`, `Hole`, `Error`), discourse
  (`Discourse`, `Paragraph`, `Sentence`, `List`, ...), data (`Object`,
  `Member`, `Array`, `String`, `Number`, `Boolean`, `Null`), code (`Module`,
  `FunctionDef`, `Call`, `Name`, `If`, `Loop`, ...) and `Stream`/`Barrier`.
  Each is a constant (`NodeType::SENTENCE`) and has a name
  (`NodeType::from_name("Sentence")`).
- `DialectId`: a registry id (`u16`) naming a node vocabulary beyond core,
  from `rust` (1) to `pickle` (34) at present, as listed in the
  [dialect registry](https://github.com/rexlunae/uast/blob/main/docs/specs/dialect-registry.md).
  A dialect's type ids are private to it. Enums such as `XmlNode`, `GeoNode`,
  `MachineNode`, `MathNode`, `MarkupNode`, `GgufNode` and `TokenizerNode` name
  them and convert with `node_type()` and `from_type()`.
- `AttributeValue`: `Text`, `Flag`, `Integer` or `NodeRef`. Attributes never
  carry structure; anything structural is a child.
- `Token` leaves carry a `kind` (`TokenKind`: `word`, `number`, `symbol`,
  `whitespace`, `comment`, `other`). Whitespace and comments are trivia;
  punctuation and keywords are syntax tokens. Any interior node may interleave
  tokens with its structural children, and tokens never count against a
  production rule.
- The other closed `kind` vocabularies of spec 0001 §5.2 are types too:
  `LiteralKind` (`string`, `number`, `boolean`, `none`), `LoopKind` (`for`,
  `while`) and `ParameterKind` (`positional`, `keyword`, `vararg`, `kwarg`),
  each with `as_str` and `parse`. The attribute stays text in the tree; read
  it through `Node::token_kind`, `Node::literal_kind` and `Node::loop_kind`
  (or the type's `parse`) rather than comparing strings.
- A `Group`'s `role` is a free tag, but its operator roles are a closed
  vocabulary: `GroupRole` reads `binop:+`, `unop:not` and `paren` into
  `Binary(BinaryOperator)`, `Unary(UnaryOperator)` and `Paren`, and keeps any
  other tag as `Other`. Read it with `Node::group_role`; write it with
  `role_group`, or write a dialect's own tag as given with `group`.

### Rules

`Tree::check` (run by `TreeBuilder::finish` and by every revision) enforces:

- one root with one body whose type matches the root's language (`Object` or
  `Array` for `code:json`, `Module` for `code:python`);
- every arena entry reachable exactly once, with consistent subtree sizes and
  span containment;
- `Error` never nested in `Error`, and `Barrier` only directly under `Stream`;
- no children on leaf types, and the fixed arities (`Member` 2, `ListItem` 1,
  `If` 2 to 3, `Return` 0 to 1, ...), a `Member` keyed by a `String`, `Object`
  holding only `Member`s, `List` only `ListItem`s, and `FunctionDef` and
  `ClassDef` ending in a `Block`;
- the math dialect's arities and child kinds;
- embedded-language bodies (PR-6): a nested `language` that opens a grammar
  must have the body that grammar requires at a root.

`Tree::production(id)` returns a node's arity rule as an `Arity` before the
node is closed, so a producer that builds a tree one action at a time can ask
what a node may still accept (spec 0001 §6.1).

`Hole` leaves mark unfinished positions, with an optional `expect` type.
`Tree::holes`, `is_finished`, `fill_hole` and `close_hole` work with them.

### Language identity

What a subtree is written in is its `language` attribute, read as a
`SourceLanguage`:

- `SourceLanguage::Grammar(Grammar)`: an artificial language, written
  `code:<name>[@<version>]` (`code:lua`, `code:python@3.12`, `code:c++@23`).
  `GrammarName` is a closed set: the 34 registry dialects plus 380 listed
  languages that reach the spine through core types and `Group` roles.
  `Grammar::dialect()` gives the `DialectId` that types a grammar's nodes, when
  it has one. A version never changes the dialect.
- `SourceLanguage::Natural(LanguageTag)`: a human language, as a canonical
  BCP 47 tag (`en-GB`, `ja-Hira`, `und`).

So `lua` is Luba-Lulua and `code:lua` is Lua. Eleven grammar names that trees
wrote bare before the prefix existed (`rust`, `json`, `python`, ...) still read
as grammars; a human tag spelled like one is written `natural:ada`.

The language is inherited: `Tree::language_of(id)` is the node's own
`language`, else its nearest ancestor's, else `und`. A node whose `language`
differs from the one it inherits opens an embedded language (SQL in a string
literal, a formula in a sentence). `byte_order` (`little` or `big`) is
inherited the same way and read with `Tree::byte_order_of`. The
`LanguageBearing` trait answers "what language is this" for a `Node` or a
`Tree`; for a binary container whose root names no language,
`Tree::grammar()` falls back to the body's dialect.

`Dialect` is a different thing: a regional or social variety of a human
language (`en-GB`, "British English"), not a node vocabulary.

### Other views of a tree

- `CompactTree` is a smaller, read-only, lossy projection for consumers that
  read structure only. Under `CompactOptions` it drops whitespace and
  anonymous grammar tokens, writes each node kind once, and serializes to a
  versioned JSON form. `check_projection` verifies it against the tree.
- `Emitted` and the `structural`, `leaf`, `token`, `literal`, `group` and
  `name` constructors are for bridges that map another parser's nodes onto the
  spine. They refuse a mapping the spine cannot represent with a
  `MappingError` at the mapping, rather than later in `check`.

## The envelope

`Uast` is the enum a reader returns:

| Variant | Holds |
|---|---|
| `Empty` | nothing (empty input) |
| `Document` | text split into `Line`s of `Fragment`s (word, number, whitespace, symbol) |
| `Archive` | a directory tree of files, links and special entries, with metadata (size, permissions and ACLs, ownership, timestamps, extended attributes) |
| `NaturalLanguage` | a `NaturalLanguageAnalysis`: words, lexeme matches, ranked language hypotheses |
| `Stream` | an ordered `Vec<Uast>`, in production order |
| `Tree` | a spine `Tree` |
| `Spoken` | parts attributed to a `Speaker` |

The envelope's `Stream` is the prototype of the spine's `Stream` node, which
declares type-level effects (`StreamEffect`: `pure`, `read`, `write`, `call`,
`external`) and holds `Barrier` segments;
[spec 0004](https://github.com/rexlunae/uast/blob/main/docs/specs/0004-stream-node-protocol.md)
covers the runtime protocol.

The tree and envelope types implement serde's `Serialize` and `Deserialize`
([spec 0002](https://github.com/rexlunae/uast/blob/main/docs/specs/0002-serialization.md)),
and a `Tree` round-trips through serde with dialect subtrees intact.

## Usage

```toml
[dependencies]
uast-core = "0.1"
```

Building `{"a": 1}` as a JSON tree by hand, the way a reader does:

```rust
use uast_core::{
    Arity, AttributeValue, DialectId, LanguageBearing, NodeType, SourceLanguage, Span,
    TreeBuilder,
};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = r#"{"a": 1}"#;
let span = |start, end| Span::new(start, end).ok_or("inverted span");
let kind = |kind: &str| vec![("kind".to_string(), AttributeValue::Text(kind.into()))];
let mut b = TreeBuilder::new();
let open = b.push_leaf(NodeType::TOKEN, span(0, 1)?, kind("symbol"))?;
let key = b.push_leaf(NodeType::STRING, span(1, 4)?, vec![])?;
let colon = b.push_leaf(NodeType::TOKEN, span(4, 5)?, kind("symbol"))?;
let space = b.push_leaf(NodeType::TOKEN, span(5, 6)?, kind("whitespace"))?;
let value = b.push_leaf(NodeType::NUMBER, span(6, 7)?, vec![])?;
let member = b.push(NodeType::MEMBER, span(1, 7)?, vec![], &[key, colon, space, value])?;
let close = b.push_leaf(NodeType::TOKEN, span(7, 8)?, kind("symbol"))?;
let object = b.push(NodeType::OBJECT, span(0, 8)?, vec![], &[open, member, close])?;
let json = vec![("language".to_string(), AttributeValue::Text("code:json".into()))];
let root = b.push(NodeType::ROOT, span(0, 8)?, json, &[object])?;
let tree = b.finish(root)?; // runs Tree::check

// Lossless: the leaves, in pre-order, are the source.
let text: String = (tree.pre_order_ids().into_iter())
    .map(|id| tree.node(id))
    .filter(|node| node.is_leaf())
    .map(|node| &source[node.span.start as usize..node.span.end as usize])
    .collect();
assert_eq!(text, source);
// The number inherits the root's language, whose grammar has a dialect.
assert_eq!(tree.language_of(value)?, SourceLanguage::JSON);
assert_eq!(tree.grammar()?, Some(DialectId::JSON));
// A Member is a key and a value; the tokens between them do not count.
assert_eq!(tree.production(member)?, Some(Arity::exactly(2)));
# Ok(()) }
```

Language identity is parsed at the boundary:

```rust
use uast_core::{DialectId, SourceLanguage};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let python: SourceLanguage = "code:python@3.12".parse()?;
assert_eq!(python.grammar(), Some(DialectId::PYTHON));
assert_eq!(python.to_string(), "code:python@3.12");

let lua: SourceLanguage = "code:lua".parse()?;
assert!(lua.as_grammar().is_some() && lua.grammar().is_none()); // listed, no dialect id
let luba: SourceLanguage = "lua".parse()?;
assert!(luba.natural_language().is_some()); // Luba-Lulua
# Ok(()) }
```

## Encodings

A `Uast` holds decoded text; encodings are an outer layer. `Encoded` pairs raw
bytes with an `Encoding` (UTF-8, UTF-16 and UTF-32 in either byte order,
ISO 8859-1, Windows-1252, ASCII). `Encoded::detect` reads a byte order mark and
falls back to UTF-8; `decode` is strict and reports the byte offset of an
invalid sequence. `Uast::from(&[u8])` is the lenient path: UTF-8 with invalid
sequences replaced by U+FFFD.

```rust
use uast_core::{Encoded, Encoding};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let encoded = Encoded::detect(vec![0xFF, 0xFE, b'h', 0, b'i', 0]);
assert_eq!(encoded.encoding, Encoding::Utf16LittleEndian);
assert_eq!(encoded.decode()?, "hi");
assert!(Encoded::new(vec![0xC3], Encoding::Utf8).decode().is_err());
# Ok(()) }
```

## Shared value types

- `quantity`: numbers with units as types. A `Unit` is what was written
  (prefixed catalog atoms to integer powers); its `Dimension` and exact
  `Factor` are derived from it. Units read from UCUM (`kg.m/s2`, the grammar
  `code:ucum`) and from the SI Brochure's print notation (`kg·m/s²`), which
  refuses the ambiguous `J/kg·K`. A `Quantity` keeps its value as the `Decimal`
  that was written, with an optional uncertainty. Conversion is exact where
  the factors are rational, affine for °C and °F, and refused between
  dimensions. See the
  [physical model coverage notes](https://github.com/rexlunae/uast/blob/main/docs/notes/2026-11-09-physical-model-coverage.md).
- `geo`: the OGC Simple Features geometry model (`Geometry`, with the SQL/MM
  curves), `Envelope`, coordinate reference system identities (`CrsId`,
  `CrsKind`, `AxisOrder`), structural checks (`GeometryIssue`: unclosed rings,
  too few positions, mixed dimensions, parts of the wrong kind), and cell
  references: `Geohash`, `PlusCode`, `Mgrs`, `Utm`, `H3Index`, `S2CellId`.
- `language`: `LanguageTag`, `Language`, `LanguageFamily`, `Glottocode`,
  `Dialect`, writing systems (`WritingSystem` with ISO 15924 `ScriptCode`,
  `Script`, `Character`, `Component`), lexicon types (`Lexeme`, `Spelling`,
  `Inflection`, `GrammaticalCategory`, `Valency` -- what a verb governs, which
  a reader needs and a writer does not), a Universal Dependencies annotation
  layer (`DependencyAnalysis`, `SyntacticWord`, `UPos`, `UniversalRelation`,
  `Feature`) with the way back out of it (`Lexeme::form` selects a form by
  features, `Agreement` projects a head's features onto its dependents, and
  `Linearization` orders a tree by relation), and the catalog of network
  protocols as grammars (`Protocol`).
- `machine`: `InstructionSet` and its `IsaRecord`, `Processor`,
  `AssemblySyntax`, `RiscvIsaString`.
- `archive`: `Archive`, `Directory`, `FileEntry`, `FileFormat` (extensions and
  signatures), `FileSystemKind`, Unix permissions, ACLs and extended
  attributes.
- `math` and `model`: the node kinds of the math and model dialects
  (`MathNode`, `ModelNode`) and their closed attribute vocabularies.
- `Decimal`, `Rational`, `ByteOrder`, and `VocabularyCensus` (the writing
  systems a tokenizer vocabulary covers).

```rust
use uast_core::{Quantity, Unit};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let speed: Quantity = "36 km/h".parse()?;
let metres_per_second: Unit = "m/s".parse()?;
assert!((speed.value_in(&metres_per_second)? - 10.0).abs() < 1e-12);
assert!("J/kg·K".parse::<Unit>().is_err()); // is K divided or multiplied?
assert!(speed.value_in(&"kg".parse()?).is_err()); // different dimensions
# Ok(()) }
```

## Through `uast-grammar`

`uast-core` is a required dependency of
[uast-grammar](https://crates.io/crates/uast-grammar), whatever features are
enabled. Its main types are re-exported at the facade's root:
`uast_grammar::Tree`, `uast_grammar::TreeBuilder`, `uast_grammar::NodeType`,
`uast_grammar::Uast`, `uast_grammar::SourceLanguage`,
`uast_grammar::Quantity`, and so on. The modules (`quantity`, `geo`, ...) are
not re-exported as modules, and some names are not re-exported at all,
including `CompactTree`, `CompactOptions`, `MathNode`, `ModelNode`,
`TokenizerNode`, `WireNode`, `Protocol`, `Processor` and
`LanguageHypothesis`. Depend on `uast-core` directly for those.

## License

MIT. See [LICENSE](LICENSE).
