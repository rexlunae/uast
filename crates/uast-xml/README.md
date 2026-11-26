# uast-xml

XML 1.0 with namespaces, read into a lossless UAST tree in the `xml` dialect
(dialect id 29, node kinds `uast_core::XmlNode`). Every byte of the document
lies in exactly one `Token`, so the tokens in order are the document again, and
every tag, attribute, text run, reference, comment, CDATA section and
processing instruction is a node with the byte span it was read from. The root
is a `Root` whose `language` is `code:xml`.

Names and literal text stay in the source and are read through spans. The two
facts the text does not state directly are attributes: the `namespace` an
element's or attribute's prefix resolves to, and the decoded `value` of text
whose source differs from it (references, line ends, attribute-value
normalization). Well-formedness is checked, and a document that fails is
refused with the byte offset where it fails.

XML is the syntax under MathML, SVG and many model and map formats, so this
crate is the substrate other readers map from:
[uast-math](https://crates.io/crates/uast-math) (Presentation and Content
MathML, OpenMath), [uast-geo](https://crates.io/crates/uast-geo) (KML, GPX,
GML), [uast-mesh](https://crates.io/crates/uast-mesh) (3MF, COLLADA, X3D) and
[uast-model](https://crates.io/crates/uast-model) (FMI, SBML, CellML, URDF,
SDFormat, MJCF). `XmlDocument` is the view they read names, attributes and text
through.

## What it reads

- The prolog: a byte order mark, the XML declaration (`version` 1.0, then
  optional `encoding` and `standalone`, in that order, with their values
  checked), comments, processing instructions and one document type
  declaration before the root.
- One root element, then only comments, processing instructions and
  whitespace.
- Elements as `StartTag`, content and `EndTag`, or a lone `EmptyTag`; end tags
  must match their start tags.
- Attributes, unique per element by local name and namespace; values must be
  quoted and may not hold `<`.
- Namespaces: `xmlns` and `xmlns:p` declarations are resolved per scope,
  `xmlns=""` undeclares the default, an undeclared prefix is an error, and the
  `xml` and `xmlns` prefixes and namespaces cannot be rebound. Element and
  attribute names must be qualified names (at most one colon). An unprefixed
  attribute is in no namespace.
- Character data, with `]]>` refused; character references checked against
  XML's legal characters; the five predefined entities; CDATA sections;
  comments (no `--` inside).
- Line ends are kept in the tokens and normalized to `\n` in decoded values;
  attribute values are normalized as XML 1.0 §3.3.3 says.

## Limits

- A DTD is not validated. Its internal subset is read only for the general
  entities it declares with literal values, so references to them decode;
  parameter entities and external entities are not loaded. A reference to an
  entity declared elsewhere (an external DTD, or an HTML or MathML entity set)
  stays in the tree undecoded, and its `Text` carries `complete = false` so a
  reader that knows the entity set can finish it.
- Entity expansion is bounded: replacement text may expand to at most 1 MiB
  and nest 16 references deep, so a "billion laughs" document is refused as
  `EntityExpansion`.
- Elements may nest 256 deep; deeper input is `DepthLimit`.
- XML 1.1 is refused. Input is a `&str`, so decoding from another encoding is
  the caller's step.

## Usage

```toml
[dependencies]
uast-xml = "0.1"
uast-core = "0.1"
```

```rust
use uast_core::NodeType;
use uast_xml::{XmlError, XmlParser};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
const MATHML: &str = "http://www.w3.org/1998/Math/MathML";
let source = concat!(
    r#"<math xmlns="http://www.w3.org/1998/Math/MathML" display="block">"#,
    "<mi>x</mi><mo>&lt;</mo><mn>2</mn></math>",
);
let document = XmlParser::read(source)?;

let math = document.root_element();
assert!(document.is(math, Some(MATHML), "math"));
assert_eq!(document.attribute_value(math, "display").as_deref(), Some("block"));

let mo = document.child_elements(math)[1];
assert_eq!(document.text(mo), "<"); // decoded
assert_eq!(document.slice(mo), "<mo>&lt;</mo>"); // as written

// Lossless: the tokens, in order, are the document.
let tree = document.tree();
let tokens: String = tree
    .pre_order_ids()
    .into_iter()
    .filter(|&id| tree.node(id).node_type == NodeType::TOKEN)
    .map(|id| document.slice(id))
    .collect();
assert_eq!(tokens, source);

assert_eq!(XmlParser::parse_tree("<a></b>"), Err(XmlError::MismatchedTag { offset: 5 }));
# Ok(())
# }
```

`XmlParser::parse` returns the tree in the `Uast` envelope, `parse_tree` the
bare `Tree`, and `read` an `XmlDocument` that pairs the tree with its source.

## Through `uast-grammar`

The `xml` feature of [uast-grammar](https://crates.io/crates/uast-grammar) is
on by default and re-exports `XmlParser`, `XmlDocument` and `XmlError` as
`uast_grammar::XmlParser`, `uast_grammar::XmlDocument` and
`uast_grammar::XmlError`; `uast_grammar::XmlNode` is the node vocabulary from
`uast-core`.

## License

MIT. See [LICENSE](LICENSE).
