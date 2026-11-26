# uast-grammar

One lossless tree for every language, natural or artificial.

`uast-grammar` reads source code, data and document formats, model
checkpoints, machine code and object files, disk images, network captures,
scientific and engineering models, and human-language text into a single tree
model, the *spine*. On top of that tree it provides a typed semantic IR, an
evaluator, and a compiler to Rust. Tools that work across many kinds of
structure (compilers and translators, analysis tools, editors, tree-native
language models) can share one representation instead of keeping one ad hoc
AST per input format.

This crate is the facade of the [uast](https://github.com/rexlunae/uast)
workspace. It re-exports [`uast-core`](https://crates.io/crates/uast-core) and,
by Cargo feature, the readers and compiler stages described below. Each of them
is also published as its own crate.

## The tree

Every reader produces the same kind of tree, defined in `uast-core` and
specified in [spec 0001](https://github.com/rexlunae/uast/blob/main/docs/specs/0001-universal-ast-specification.md):

- **One vocabulary, extended by dialects.** A `NodeType` is a `(DialectId, id)`
  pair. Dialect 0 is a core vocabulary of 42 types shared by every language:
  structural (`Root`, `Group`, `Token`, `Hole`, `Error`), discourse
  (`Discourse`, `Paragraph`, `Sentence`), data (`Object`, `Member`, `Array`,
  `String`, `Number`), code (`Module`, `FunctionDef`, `Call`, `If`, `Loop`) and
  `Stream`/`Barrier`. Registered dialects (`rust`, `xml`, `machine`, `wire`,
  `math`, `geo`, `mesh`, `model`, `pickle` and others) add the types a language
  needs beyond those. A consumer that does not know a dialect can still carry
  its subtrees.
- **Lossless.** A node stores a byte span, not text. Readers of text put every
  byte of the source in exactly one leaf, so the leaves read in order give the
  source back, whitespace, comments and error regions included. Readers of
  binary formats keep byte spans and record each checksum or redundant field
  beside their verdict on it.
- **Checked.** Production rules (how many children a `Member`, `If` or `Root`
  takes, which types an `Object` holds) are checked when a tree is finished,
  and `Arity` and `Tree::production` report a node's rule as soon as it opens,
  which is what constrained generation needs.
- **Typed identity.** A tree's language is a `SourceLanguage`: a grammar
  (`code:rust`, `code:json`, `code:ucum`) or a BCP 47 language tag (`en`,
  `pt-BR`). `LanguageBearing` answers "what language is this" for a tree, a
  fragment or a stream segment alike.
- **Editable without mutation.** `Hole` nodes mark what is still to be
  produced. `fill_hole`, `close_hole` and `replace_subtree` return a new
  checked tree.

A reader returns a `Uast` envelope: a spine `Tree`, a plain-text `Document`, a
`Stream` of segments in different languages, an `Archive`, or a speaker's
turn. Trees and envelopes implement `serde::Serialize` and `Deserialize`.

The [`uast-core` README](https://crates.io/crates/uast-core) describes the
model in detail.

## Quick start

```toml
[dependencies]
uast-grammar = "0.1"
```

```rust
use uast_grammar::{JsonParser, LanguageBearing, NodeType, SourceLanguage, Uast};
use uast_grammar::{leaf_text, parse_rust};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
// Source code, through tree-sitter. Every byte is in exactly one leaf.
let source = "fn add(a: i32, b: i32) -> i32 { a + b }\n";
let Uast::Tree(tree) = parse_rust(source)? else {
    unreachable!("a spine tree");
};
tree.check()?;
assert_eq!(leaf_text(&tree, source), source);
assert_eq!(tree.source_language()?, Some("code:rust".parse::<SourceLanguage>()?));
assert_eq!(tree.node(tree.body().unwrap()).node_type, NodeType::MODULE);

// A data format, into the same core vocabulary.
let Uast::Tree(config) = JsonParser::parse(r#"{"hidden_size": 5120}"#)? else {
    unreachable!("a spine tree");
};
let object = config.body().unwrap();
assert_eq!(config.node(object).node_type, NodeType::OBJECT);
assert_eq!(config.node(config.node(object).children[0]).node_type, NodeType::MEMBER);
# Ok(())
# }
```

## The crates

Each crate is published on its own and can be used directly. The table lists
the `uast-grammar` feature that re-exports it. **Bold** features are on by
default.

### Foundation

| Crate | Feature | What it does |
|---|---|---|
| [uast-core](https://crates.io/crates/uast-core) | always | The spine tree, node types and dialects, production rules, language identity, the `Uast` envelope and `Stream`, encodings, and shared value types (units and quantities, Simple Features geometry, instruction sets, file formats). |
| [uast-chumsky](https://crates.io/crates/uast-chumsky) | **chumsky** | A textual notation for trees and envelopes, such as `(Root (Group "hi"))`, with holes, speakers and streams. |

### Human language and text

| Crate | Feature | What it does |
|---|---|---|
| [uast-natural-language](https://crates.io/crates/uast-natural-language) | **natural-language** | A lossless `Discourse › Paragraph › Sentence › Token` tree for text in any human language (Unicode segmentation with ICU4X dictionaries), and language identification ranked from family down to dialect. |
| [uast-text](https://crates.io/crates/uast-text) | **text** | Plain text as lines of word, number, whitespace and symbol fragments. |
| [uast-contents](https://crates.io/crates/uast-contents) | **treesitter** | Reads the languages inside string literals, docstrings and comments: regular expressions, JSON, XML, SQL, format strings and prose. |

### Source code

| Crate | Feature | What it does |
|---|---|---|
| [uast-treesitter](https://crates.io/crates/uast-treesitter) | **treesitter** | Converts tree-sitter syntax trees into the spine through a `KindMapper`. Ships Rust, TypeScript, TSX, JavaScript and YAML dialects, C-versus-C++ inference, parse limits, and `parse_with_contents`. |
| [uast-preprocessor](https://crates.io/crates/uast-preprocessor) | preprocessor | The C and C++ preprocessor: includes, macros and conditionals, with the expanded unit kept as a tree. |
| [uast-cxx](https://crates.io/crates/uast-cxx) | not re-exported | C++ read the way a compiler front end reads it: declarations with name lookup, templates, constant evaluation, class layout, lowering to `uast-semantic`, and a libclang-style view. |
| [uast-python](https://crates.io/crates/uast-python) | not re-exported | Python read into a lossless tree, lowered into `uast-semantic`'s dynamic layer, and run by `uast-eval` with built-ins, a standard library and `ctypes`. |
| [uast-rust](https://crates.io/crates/uast-rust) | rust | Rust lowered into `uast-semantic`'s dynamic layer and run by `uast-eval`, with `cfg` evaluation, module files and dependency crates. The facade re-exports only its `syn`-based `RustParser`. |
| [uast-javascript](https://crates.io/crates/uast-javascript) | javascript | JavaScript and JSX parsed with swc into swc's module AST. |
| [uast-typescript](https://crates.io/crates/uast-typescript) | typescript | TypeScript and TSX parsed with swc into swc's module AST. |

### Semantics and code generation

| Crate | Feature | What it does |
|---|---|---|
| [uast-semantic](https://crates.io/crates/uast-semantic) | semantic | A typed, target-independent IR between a syntax tree and what runs it or is generated from it: name resolution, type checking, dynamic and machine layers, and lifting of machine code. |
| [uast-eval](https://crates.io/crates/uast-eval) | eval | A generic interpreter for `uast-semantic` programs from any source language, with a `Host` for what the language and the outside world supply. |
| [uast-rustgen](https://crates.io/crates/uast-rustgen) | rustgen | Compiles a code tree, C sources or a checked `uast-semantic` program into a Rust crate, or fails with the reason. It never emits an approximate translation. |

### Build systems

| Crate | Feature | What it does |
|---|---|---|
| [uast-build](https://crates.io/crates/uast-build) | build | Build graphs independent of the build system that describes them (targets, sources, flags, dependencies, actions, toolchains, platforms), and discovery of the build files of 18 build systems. |
| [uast-gn](https://crates.io/crates/uast-gn) | gn | GN, Chromium's build language: lossless syntax and in-process evaluation into a `uast-build` graph. |
| [uast-deps](https://crates.io/crates/uast-deps) | deps | depot_tools `DEPS` files, parsed losslessly and evaluated the way gclient does, without running Python, hooks or downloads. |

### Data, documents and notation

| Crate | Feature | What it does |
|---|---|---|
| [uast-json](https://crates.io/crates/uast-json) | **json** | JSON in the core data vocabulary, with byte spans and literals kept as written. |
| [uast-xml](https://crates.io/crates/uast-xml) | **xml** | XML 1.0 with namespaces as a lossless tree, and `XmlDocument` for reading names, attributes and text back out. |
| [uast-math](https://crates.io/crates/uast-math) | **math** | LaTeX, AsciiMath, UnicodeMath and MathML read into one layout tree, interpreted into an OpenMath-shaped meaning, analysed, and evaluated exactly. |

### Machine learning artifacts

| Crate | Feature | What it does |
|---|---|---|
| [uast-gguf](https://crates.io/crates/uast-gguf) | **gguf** | GGUF checkpoints as a header, typed metadata and tensor descriptors, without reading the payload. Split checkpoints are joined and checked. |
| [uast-safetensors](https://crates.io/crates/uast-safetensors) | **safetensors** | Safetensors checkpoints and sharded releases, with every byte range checked against the payload. |
| [uast-pickle](https://crates.io/crates/uast-pickle) | **pickle** | Python pickles (protocols 0 to 5) read into their object graph without running them, and written back byte for byte. |
| [uast-tokenizer](https://crates.io/crates/uast-tokenizer) | **tokenizer** | A `tokenizer.json` read as a grammar (model, vocabulary, merges, added tokens, pipeline), and checked against a GGUF's tokenizer. |

### Machine code and binaries

| Crate | Feature | What it does |
|---|---|---|
| [uast-asm](https://crates.io/crates/uast-asm) | **asm** | Assembly text in the `machine` dialect: GNU syntax for any instruction set, Intel, NASM and MASM for x86, and WAT, SPIR-V and fxc. |
| [uast-machine](https://crates.io/crates/uast-machine) | **machine** | Machine code decoded into the same dialect: CPUs through Capstone and yaxpeax, plus WebAssembly, SPIR-V, DXBC, LLVM bitcode, SASS and AMDGPU. |
| [uast-object](https://crates.io/crates/uast-object) | **object** | ELF, PE/COFF, Mach-O, XCOFF, static libraries, cubins and CUDA fat binaries, with code sections decoded and labelled from the symbol table. |

### Systems

| Crate | Feature | What it does |
|---|---|---|
| [uast-disk](https://crates.io/crates/uast-disk) | **disk** | GPT and MBR partition tables; ISO 9660, squashfs, ext2/3/4 and FAT filesystems; and qcow2, VHD, VHDX, VDI and VMDK images. |
| [uast-net](https://crates.io/crates/uast-net) | **net** | Network protocols in the `wire` dialect: pcap, pcapng and snoop captures, each protocol nested inside the one that carries it from link layer to application layer, TCP reassembly, and ABNF. |

### Science and engineering

| Crate | Feature | What it does |
|---|---|---|
| [uast-geo](https://crates.io/crates/uast-geo) | **geo** | GeoJSON, WKT, WKB, shapefiles, KML, GPX, GML, WKT CRS and GeoTIFF, plus FlatGeobuf, PMTiles, MBTiles, GeoParquet and TopoJSON headers, all mapped onto the Simple Features geometry model. |
| [uast-mesh](https://crates.io/crates/uast-mesh) | **mesh** | STL, OBJ, PLY, OFF, glTF and GLB, 3MF, COLLADA and X3D, with vertices, faces, references and counts checked. |
| [uast-model](https://crates.io/crates/uast-model) | **model** | Equation-based models (FMI, SBML, CellML, Modelica) and rigid-body models (URDF, SDFormat, MJCF), with units, references, inertia and joint trees checked. |
| [uast-cad](https://crates.io/crates/uast-cad) | **cad** | STEP (AP203, AP214, AP242, IFC) with every `#n` reference resolved, and IGES at the depth of its fixed-format sections. |

## Features

The default features cover every reader of data, documents, binaries and
human language. The compiler stages and source-language frontends are opt-in:

```toml
[dependencies]
# Readers only (the defaults).
uast-grammar = "0.1"

# A source-to-source compiler: syntax trees, the C preprocessor, the semantic
# IR, its evaluator and Rust generation, without the format readers.
uast-grammar = { version = "0.1", default-features = false, features = [
    "treesitter", "preprocessor", "semantic", "eval", "rustgen",
] }
```

| Feature | Default | Enables |
|---|---|---|
| `asm`, `machine`, `object` | yes | assembly, machine code, object files (`machine` implies `asm`, `object` implies `machine`) |
| `text`, `natural-language` | yes | plain text, human-language discourse and identification |
| `treesitter` | yes | the tree-sitter bridge and `ContentParser` (`contents` is an alias) |
| `chumsky` | yes | the textual tree notation |
| `json`, `xml`, `math` | yes | data, markup and mathematical notation |
| `gguf`, `safetensors`, `pickle`, `tokenizer` | yes | model checkpoints and tokenizers |
| `disk`, `net` | yes | disk images, network captures |
| `geo`, `mesh`, `model`, `cad` | yes | geospatial, 3D, simulation and CAD formats |
| `semantic` | no | `uast_grammar::semantic` |
| `eval` | no | `uast_grammar::eval` (implies `semantic`) |
| `rustgen` | no | `uast_grammar::rustgen` |
| `preprocessor` | no | `uast_grammar::preprocessor` |
| `build`, `gn`, `deps` | no | `uast_grammar::build`, `::gn` (implies `build`), `::deps` |
| `rust`, `javascript`, `typescript` | no | the `syn` and swc ASTs (`RustParser`, `JavaScriptParser`, `TypeScriptParser`) |

`uast-cxx` and `uast-python` are not re-exported. Depend on them directly.

## Compilers and translators

The workspace is built to carry a program from source text to a target without
losing anything on the way, and to refuse rather than guess when it cannot.
A migration tool built on these crates moves Python, C, C++ and
Chromium-style GN builds to Rust and Cargo, using these stages:

1. **Parse.** `parse_with` reads any tree-sitter grammar through a
   `KindMapper`. The grammar's own kinds and field names are kept as the
   `syntax_kind`, `syntax_field` and `syntax_named` attributes, so a later stage
   can lower syntax without the grammar's API. `infer_c_family` decides between
   the C and C++ grammars from the source itself. `parse_with_contents` also
   reads the SQL, regular expressions and JSON inside string literals. Every
   tree is checked with `Tree::check` and round-tripped with `leaf_text` before
   it is used.
2. **Preprocess.** `uast_grammar::preprocessor` expands a C or C++ unit with
   the defines and include directories its build target uses. A `Files` host
   decides what may be read, answers `__has_builtin`-style queries, and caches
   header trees. Constant macros can be kept by name so they become Rust
   `const`s.
3. **Check.** Frontends lower into `uast_grammar::semantic`, a typed IR whose
   `Program::check` resolves names and infers and checks types. An error comes
   with a source span rather than a guess.
4. **Generate.** `uast_grammar::rustgen` compiles C sets or checked programs
   into a Rust crate tree. `CrateMerge` joins the crates compiled for several
   targets under `cfg`, and `render_crate` writes the files, parsing each one
   back and requiring the same tree.
5. **Run what the build runs.** `uast_grammar::eval` interprets lowered
   programs, such as C++ host tools or Python build scripts, through a `Host`
   that supplies the outside world. `uast_grammar::gn` and
   `uast_grammar::deps` evaluate build and checkout descriptions in-process
   into a `uast_grammar::build` graph.

Because every stage speaks the same tree, a model-assisted backend can be
handed the same serialized trees the deterministic compiler uses.

```rust
# #[cfg(feature = "rustgen")]
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use uast_grammar::rustgen::{Error, compile_notation};

// def square(x): return x * x
// print(square(12))
let program = compile_notation(
    r#"(Root language="code:python" (Module
         (FunctionDef name="square" (Parameter name="x")
           (Block (Return (Group role="binop:*" (Name identifier="x") (Name identifier="x")))))
         (ExpressionStatement (Call (Name identifier="print")
           (Argument (Call (Name identifier="square")
             (Argument (Literal kind="number" text="12"))))))))"#,
)?;
// `x` is inferred to be an unbounded integer from the call.
assert!(program.main_rs.contains("pub fn square(mut x: ::num_bigint::BigInt)"));

// A type error is reported, never translated.
let mixed = r#"(Root language="code:python" (Module (ExpressionStatement
    (Group role="binop:+" (Literal kind="number" text="1") (Literal kind="string" text="'a'")))))"#;
assert!(matches!(compile_notation(mixed), Err(Error::Semantic(_))));
# Ok(())
# }
# #[cfg(not(feature = "rustgen"))]
# fn main() {}
```

## AI research

The tree is also a training and interchange format for tree-native language
models. A research workspace built on these crates uses it at every step:

- **Corpora of checked trees.** Code, data, markup, mathematics, meshes, CAD
  and simulation models, model checkpoints and human-language text all arrive
  as the same tree type. A sample is admitted only if it passes `check`, has
  no holes or `Error` nodes, carries its `SourceLanguage`, and (for lossless
  readers) reconstructs its source byte for byte. Trees are stored with serde.
- **Linearization and constrained decoding.** A tree is linearized pre-order
  into open, leaf and close actions. While decoding, `Arity` and
  `Tree::production` give each open node's rule, so a sampler can mask every
  action that would close a node too early or overfill it. A finished sample
  passes the same `check` as a parsed one.
- **Editing by holes.** Revision operators (resample, splice, prune and
  regrow) replace a subtree with a `Hole` and fill it with a proposal. The
  hole's `expect` attribute and the tree check reject a proposal of the wrong
  shape.
- **Language identity.** `NaturalLanguageParser` ranks language hypotheses
  from family to dialect, and the script of the text decides where the words
  cannot. Code and data carry their grammar as a typed `SourceLanguage`, never
  as a string.
- **Models as data.** GGUF, safetensors, pickle and `tokenizer.json` readers
  expose a checkpoint's metadata, tensor table and tokenizer as trees, checked
  for internal consistency without loading the weights.

```rust
use uast_grammar::{
    Arity, AttributeValue, JsonParser, NaturalLanguageParser, Node, NodeType, Span, TreeBuilder,
    Uast,
};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
// A decoder asks what an open node still admits: a `Member` is a key and a value.
let member = Arity::of(&Node::leaf(NodeType::MEMBER, Span::EMPTY, vec![])).unwrap();
assert!(!member.may_close(1));
assert!(member.may_close(2) && !member.admits_more(2));
assert_eq!(member.describe(), "exactly 2 children");

// A draft whose body is still to be generated: a hole that expects an `Object`.
let mut builder = TreeBuilder::new();
let expect = vec![("expect".to_owned(), AttributeValue::Text("Object".to_owned()))];
let hole = builder.push_leaf(NodeType::HOLE, Span::EMPTY, expect)?;
let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[hole])?;
let draft = builder.finish(root)?;
assert!(!draft.is_finished());

// A proposal of the wrong shape is refused; one of the right shape fills it.
let Uast::Tree(array) = JsonParser::parse("[1, 2]")? else { unreachable!() };
assert!(draft.fill_hole(hole, &array).is_err());
let Uast::Tree(object) = JsonParser::parse(r#"{"ok": true}"#)? else { unreachable!() };
let done = draft.fill_hole(hole, &object)?;
assert!(done.is_finished());

// Language identification goes down to the dialect when the words decide it.
let analysis = NaturalLanguageParser::parse("The colour was learnt quickly.");
let path = analysis.path.as_ref().expect("a language");
assert_eq!(path.dialect.as_ref().map(|d| d.name.as_str()), Some("British English"));
# Ok(())
# }
```

## Notes

**Input is bytes first.** `Uast::from(bytes)` decodes UTF-8 and replaces
invalid sequences with U+FFFD. `Uast::from_text` takes already-decoded text.
For strict, byte-order-mark-aware decoding, declare or detect an encoding with
`Encoded` and call `Encoded::decode` or `Encoded::parse`.

**Serialization.** Shared and reader types implement serde's `Serialize` and
`Deserialize`. The exception is `RustAst`, because `syn` has no serde support
for its syntax tree. A deserialized tree is not checked until you call
`Tree::check`.

**Physical quantities.** `uast-core` holds numbers with units as types. A
`Unit` is what was written. Its `Dimension` and its exact `Factor` (a
`Rational` × 10ᵏ × πʲ) are derived from it. Units are read from UCUM
(`kg.m/s2`) and the SI Brochure's notation (`kg·m/s²`). A `Quantity` keeps
its stated precision and uncertainty, as in
`"1.67262192(5)e-27 kg".parse::<Quantity>()`. Conversion is exact where the
factors are rational and is refused between different dimensions.

**C and C++ inference.** `infer_c_family(source, Some("api.h"))` tests both
grammars and returns independent evidence. The filename only breaks a tie.
This is syntax evidence, not type checking. See
[`uast-treesitter`](https://crates.io/crates/uast-treesitter) for the details
and for `ParseLimits`.

## Specifications

The tree ABI is specified RFC-style in
[`docs/specs/`](https://github.com/rexlunae/uast/tree/main/docs/specs):

- [0001](https://github.com/rexlunae/uast/blob/main/docs/specs/0001-universal-ast-specification.md):
  the universal AST (node vocabulary, production rules, dialect inheritance,
  Stream effects). This is the design-freeze document; implementations and
  property tests are held to its invariants.
- [0002](https://github.com/rexlunae/uast/blob/main/docs/specs/0002-serialization.md):
  tree serialization.
- [0004](https://github.com/rexlunae/uast/blob/main/docs/specs/0004-stream-node-protocol.md):
  the Stream node protocol.
- [0005](https://github.com/rexlunae/uast/blob/main/docs/specs/0005-references-text-and-types-with-methods.md):
  references, text and types with methods in the semantic layer.
- [The dialect registry](https://github.com/rexlunae/uast/blob/main/docs/specs/dialect-registry.md).

The specification is a 1.0 draft and the crates are at 0.1. Expect breaking
changes before 1.0.

## Development

```sh
cargo fmt --all -- --check
cargo test --workspace
```

The examples in every crate's README run as doctests. Workspace conventions
are in [`AGENTS.md`](https://github.com/rexlunae/uast/blob/main/AGENTS.md).

## License

MIT. See [LICENSE](LICENSE). `uast-python` also ships modules copied from
CPython under the Python Software Foundation License.
