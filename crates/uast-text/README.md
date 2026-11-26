# uast-text

Plain text read into the [uast](https://github.com/rexlunae/uast) envelope.
`TextParser::parse` returns a `Uast::Document`: the source as given, split
into lines, and each line split into word, number, whitespace and symbol
fragments. Empty input is `Uast::Empty`.

This is the flat, line-level text layer. It produces no spine tree and does
not find sentences or paragraphs; for that, use
[uast-natural-language](https://crates.io/crates/uast-natural-language)'s
`DiscourseParser`, which reads text into a lossless
`Discourse › Paragraph › Sentence › Token` tree.

## What it does

- Lines split on `\n`. A `\r` before the `\n` is dropped from the line's
  fragments, and each `Line` records whether it ended with a newline. Text
  ending in `\n` has a final empty line.
- Fragments are runs of grapheme clusters of one class, so a base letter and
  its combining marks stay in one fragment. The class of a cluster is its
  first scalar's: white space, then alphabetic (`Word`), then numeric
  (`Number`), and everything else (`Symbol`).
- `Document::source` keeps the text exactly as given.

The work is done by `uast_core::Uast::from_text`; `TextParser` is the
reader-shaped entry point to it. Input must already be decoded; see
`uast_core::Encoded` for bytes in a declared or detected encoding.

## Usage

```toml
[dependencies]
uast-text = "0.1"
```

```rust
use uast_core::{Fragment, Uast};
use uast_text::TextParser;

let Uast::Document(document) = TextParser::parse("Pay 42€\r\nnow") else {
    panic!("non-empty text is a document");
};
assert_eq!(document.lines.len(), 2);
assert!(document.lines[0].ends_with_newline);
assert_eq!(
    document.lines[0].fragments,
    [
        Fragment::Word("Pay".into()),
        Fragment::Whitespace(" ".into()),
        Fragment::Number("42".into()),
        Fragment::Symbol("€".into()),
    ]
);
assert_eq!(document.source, "Pay 42€\r\nnow");
assert_eq!(TextParser::parse(""), Uast::Empty);
```

## Through `uast-grammar`

The `text` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default, re-exports this crate's parser as `uast_grammar::TextParser`.

## License

MIT. See [LICENSE](LICENSE).
