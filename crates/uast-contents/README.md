# uast-contents

Reads the languages inside string literals, docstrings and comments, so the
[uast](https://github.com/rexlunae/uast) tree goes on below a string the way
it goes on below a file.

The tree-sitter bridge in
[uast-treesitter](https://crates.io/crates/uast-treesitter) finds each run of
literal text in a program, decodes its escapes or sets aside its comment
markers, and hands it to a `ContentReader`. This crate's `ContentParser` is
that reader: it recognises the language a run is written in and returns its
tree, whose root names the language (`code:sql`, `code:regex`, `en`, ...). The
bridge grafts that tree in place of the run as an embedded language, mapping
offsets in the decoded text back to the literal as written.

Every reader here is lossless: the leaves of the tree it returns cover the
text byte for byte, so the host tree still reassembles the source exactly. A
tree that does not is discarded by the bridge, and the run stays as the
grammar gave it.

## What is recognised

In order, for a string literal:

- a regular expression, when the string is passed directly to a regex
  constructor (`re.compile`, `re.match` and the other `re` functions,
  `Regex::new`, `RegExp`, `regexp.MustCompile`, `Pattern.compile`, ...), read
  with `regex-syntax` into `code:regex` groups and tokens;
- a JSON document (text that starts with `{` or `[` and ends to match), read
  with [uast-json](https://crates.io/crates/uast-json);
- an XML or HTML fragment (`<...>`), read with
  [uast-xml](https://crates.io/crates/uast-xml);
- an SQL statement that opens with an SQL keyword and passes a full parse by
  `sqlparser`'s generic dialect, as `code:sql` tokens;
- prose with format placeholders, when the host language uses them: `printf`
  placeholders (`%d`, `%-5.2f`, `%(name)s`) as `code:printf` and `{}`
  placeholders (`{}`, `{0:>8}`, `{name!r}`) as `code:brace-format`, each one
  an embedded part of its sentence;
- prose, when the text reads as words rather than an identifier, a path, a
  key or a mode string.

Comments, doc comments and docstrings are read as prose always. Prose is read
by [uast-natural-language](https://crates.io/crates/uast-natural-language)'s
`DiscourseParser`, in the language its `NaturalLanguageParser` decides on, or
`und`. An interpolated string (an f-string, a template literal) is not read as
JSON, XML or SQL, since each literal part is only a piece of it.

Recognition is deterministic: a structured language is accepted only when its
own parser reads the whole text. A run that matches nothing (`"rb"`,
`"foo_bar"`, `"/usr/lib"`) is left alone.

`FormatEmbedder` is public on its own: it implements
`uast_natural_language::Embedder`, so it can be passed to
`DiscourseParser::parse_embedding` directly.

## Usage

```toml
[dependencies]
uast-contents = "0.1"
uast-treesitter = "0.1"
```

Through the bridge, on a whole program:

```rust
use uast_contents::ContentParser;
use uast_core::SourceLanguage;
use uast_treesitter::{RustKindMapper, leaf_text, parse_with_contents, rust_language};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = concat!(
    "/// Adds two numbers together.\n",
    "fn add(a: i32, b: i32) -> i32 {\n",
    "    println!(\"{} + {} = {}\", a, b, a + b);\n",
    "    a + b\n",
    "}\n",
);
let rust = SourceLanguage::RUST;
let tree = parse_with_contents(rust_language(), &rust, &RustKindMapper, &ContentParser, source)?;
assert_eq!(leaf_text(&tree, source), source); // still lossless

let opened: Vec<&str> = (tree.pre_order_ids().into_iter())
    .filter(|&id| id != tree.root())
    .filter_map(|id| tree.node(id).attribute("language")?.as_text())
    .collect();
assert!(opened.contains(&"code:brace-format"));
# Ok(()) }
```

One run at a time, as the bridge calls it:

```rust
use uast_contents::ContentParser;
use uast_core::{LanguageBearing, SourceLanguage};
use uast_treesitter::{Content, ContentReader, ContentRole};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let host = SourceLanguage::PYTHON;
let read = |text: &str, callee: Option<&str>| {
    let role = ContentRole::String;
    ContentParser.read(&Content { role, text, host: &host, callee, interpolated: false })
};

let sql = read("SELECT id FROM users WHERE name = ?", None).expect("SQL");
assert_eq!(sql.source_language()?, Some("code:sql".parse()?));
let regex = read(r"^(\d+)-([a-z]+)$", Some("re.compile")).expect("a regex");
assert_eq!(regex.source_language()?, Some("code:regex".parse()?));
assert!(read("rb", None).is_none()); // a mode string stays as written
# Ok(()) }
```

## Through `uast-grammar`

The `treesitter` feature of
[uast-grammar](https://crates.io/crates/uast-grammar), on by default, brings
this crate in with the bridge and re-exports `uast_grammar::ContentParser`,
so any caller of `uast_grammar::parse_with_contents` has a reader to pass it.
The `contents` feature is kept as an alias of `treesitter`. `FormatEmbedder`
is not re-exported.

## License

MIT. See [LICENSE](LICENSE).
