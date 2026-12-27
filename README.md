# uast-grammar

**One lossless tree for every language, natural or artificial.**

`uast-grammar` reads source code, data and document formats, model checkpoints,
machine code and object files, disk images and network captures, geometry and
3D models, engineering models and human-language text into a single tree model,
the *spine*. On top of that tree the workspace provides a typed semantic IR, an
interpreter, and a compiler to Rust. Tools that work across many kinds of
structure (compilers and translators, analysers and editors, tree-native
language models) can share one representation instead of keeping one ad hoc
AST per input format.

This crate is the facade of the [uast](https://github.com/rexlunae/uast)
workspace: it re-exports [`uast-core`](https://crates.io/crates/uast-core) and,
by Cargo feature, the readers and compiler stages described below. Each of them
is also published as its own crate.

## Why a universal abstract syntax tree

Every tool that understands structure has an abstract syntax tree, and every
AST is a contract with one language, drawn around what that tool needs. A
compiler drops comments and whitespace; a formatter keeps every byte; a linter
keeps positions; a model wants a linear sequence of tokens. So each tool writes
its own parser for each input it accepts, and the work is quadratic: M
languages times N tools, producing M times N trees that agree on nothing.

A universal AST turns that into M readers and N tools over *one* tree. The
difficulty is that a universal model is easy to make useless in two opposite
ways:

- **Flatten it.** `struct Node { kind: String, children: Vec<Node> }` accepts
  anything and tells you nothing: no closed vocabulary to match on, no rules to
  check, no way to know what a `kind` means without the reader's private notes.
- **Enumerate everything.** One enum with a variant for every construct of
  every language is precise but not extensible: a new language is a breaking
  change, and a consumer that does not know a language cannot even carry its
  tree.

The spine takes a third way. A `NodeType` is a pair, `(DialectId, u8)`: a small
core vocabulary of 42 types that every language shares, extended by *dialects*
that own the rest. Dialect 0 is the core -- `Root`, `Group`, `Token`, `Module`,
`FunctionDef`, `Object`, `Member`, `Array`, `Sentence`, `Stream` -- and the 34
registered dialects (`rust`, `xml`, `machine`, `wire`, `math`, `geo`, `mesh`,
`model`, `pickle`, and so on) add the types their language needs. A dialect's
ids are private to it, and its nodes keep their identity as a name plus a
dialect id, never a bare string. A consumer that has never heard of a dialect
can carry its subtree through unchanged, which is what keeps the model open
without making it untyped.

Three further decisions make a tree usable rather than merely representable:

- **It is lossless.** A node stores a byte span, not text. A reader of text
  puts every byte of the source in exactly one leaf, so the leaves in order
  give the source back: whitespace, comments and error regions included. The
  tree is not a lossy summary of a file; it is the file, indexed.
- **It is checked.** Production rules -- arity, allowed child types, the body
  a grammar's root must have -- are enforced when a tree closes. A producer
  that builds a tree one action at a time is not left guessing: `Tree::production`
  and `Arity` report what a node may still accept *before* it closes.
- **It is editable without mutation.** `Hole` nodes mark what is still to be
  produced, and `fill_hole`, `close_hole` and `replace_subtree` return a new,
  checked tree, leaving the old one as it was.

## The tree in detail

Every reader produces the same kind of tree, defined in `uast-core` and
specified in [spec 0001](https://github.com/rexlunae/uast/blob/main/docs/specs/0001-universal-ast-specification.md):
an arena of `Node`s addressed by `NodeId`, exactly one `Root` with one body, a
byte span on every node, and attributes that carry values but never structure.

- **Dialects are opaque, not untyped.** A `NodeType` is a `(DialectId, u8)`
  pair: 42 core types, and 34 dialects whose ids are private to them. A
  reader exposes its kinds as an enum (`XmlNode`, `GgufNode`, `GeoNode`,
  `MachineNode`, `MathNode`, ...) that converts to and from a `NodeType`, so
  code that knows the dialect can match exhaustively, and code that does not
  can match on the dialect and carry the subtree unchanged.
- **Identity is typed.** A tree's language is a `SourceLanguage`: a grammar
  (`code:rust`, `code:json`, `code:python@3.12`) or a BCP 47 tag (`en`,
  `pt-BR`, `und`). `LanguageBearing` answers "what language is this" for a
  tree, a node or a stream segment alike. A node whose `language` differs from
  its parent's opens an embedded language -- SQL in a string literal, a
  formula in a sentence -- and its body is checked against that grammar.
- **One envelope, many shapes.** A reader returns a `Uast`: a spine `Tree`, a
  plain-text `Document`, a `Stream` of segments in different languages, an
  `Archive`, or a speaker's turn. All are `serde` types, so a tree is also an
  interchange format between processes, tools and runs.
- **Failure is a value.** Every reader returns `Result<_, SpecificError>`
  (40 error types across the workspace), naming the byte offset where reading
  stopped: a malformed file is an error value, not a panic. Where a format can
  record an
  unreadable region instead of stopping, the tree holds an `Error` node there
  (never nested in another `Error`), so the rest of the file is still read.

## Quick start

```toml
[dependencies]
uast-grammar = "0.1"
```

Rust source and a JSON document come out as the same kind of tree:

```rust
use uast_grammar::{
    leaf_text, parse_rust, JsonParser, LanguageBearing, NodeType, SourceLanguage, Uast,
};

// Rust, through tree-sitter: every byte of the source is in exactly one leaf.
let source = "fn add(a: i32, b: i32) -> i32 { a + b }\n";
let Uast::Tree(tree) = parse_rust(source).expect("Rust parses") else {
    unreachable!("a reader returns a spine tree");
};
tree.check().expect("well formed");
assert_eq!(leaf_text(&tree, source), source);
assert_eq!(
    tree.source_language().expect("a language"),
    Some("code:rust".parse::<SourceLanguage>().expect("a grammar name"))
);
assert_eq!(tree.node(tree.body().expect("a body")).node_type, NodeType::MODULE);

// JSON, into the same core vocabulary: an object of members, key and value.
let Uast::Tree(config) = JsonParser::parse(r#"{"hidden_size": 5120}"#).expect("JSON parses") else {
    unreachable!("a reader returns a spine tree");
};
let object = config.body().expect("a body");
assert_eq!(config.node(object).node_type, NodeType::OBJECT);
assert_eq!(
    config.node(config.node(object).children[0]).node_type,
    NodeType::MEMBER
);
```

A node stores a span rather than text, so the source remains the only copy:
`&source[node.span.start as usize..node.span.end as usize]` is any node's text,
and `leaf_text` gives the whole document back. That is what lets a tool rewrite
a document it does not fully understand without disturbing the parts it does
not touch -- and it is why a reader never has to invent a value the source did
not write.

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
| [uast-natural-language](https://crates.io/crates/uast-natural-language) | **natural-language** | A lossless `Discourse › Paragraph › Sentence › Token` tree for text in any human language (Unicode segmentation with ICU4X dictionaries); language identification ranked from family down to dialect; a shallow chunker that reads a clause into a dependency analysis; and a realizer that writes one back as text, with word order, agreement, inflection, fusions and a lexicon learned from a treebank. |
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
| `text`, `natural-language` | yes | plain text, human-language discourse, identification and realization |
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

## Compilers and source-to-source translation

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

## Translating human language

The same tree holds human text. `DiscourseParser` reads text in any language
into `Root { language } > Discourse > Paragraph > Sentence > Token`, using
Unicode rules only: UAX #29 sentence boundaries, and ICU4X word boundaries, so
Thai, Lao, Khmer, Burmese, Chinese and Japanese are segmented with dictionaries
instead of being split at every character. Nothing is dropped -- whitespace and
punctuation are `Token`s like the words are.

A translator works in sentences, and each sentence's word tokens are what it
matches on. The whole program is
[`examples/translate.rs`](https://github.com/rexlunae/uast/blob/main/examples/translate.rs),
run in CI so the sentence below is produced rather than pasted:

```text
$ cargo run --example translate
source:      The cat sat on the mat.
translation: El gato se sentó en la alfombra.
```

It is a small deterministic translator built out of the tree. A phrase table
stands in for a translation model -- "the cat" is one unit and "on the mat"
another, so the target may order the words differently -- and the decoder runs
over the sentence's own tokens: the words are what the table matches, and
punctuation is a token like any other, which is how the full stop survives.
The result is then parsed back as Spanish, checked, and segmented into the
sentences the source had. That is the point, whatever does the translating: a
translation is a tree in the target language, and it is read the way an
original is. Swapping the table for a model changes one function.

Which language the text is in is a question answered with evidence rather than
a guess. Candidates are ranked from family down to dialect, a lexicon match
outweighs any amount of script evidence, and the analysis reports ambiguity
instead of pretending to be sure:

```rust
use uast_grammar::NaturalLanguageParser;

let analysis = NaturalLanguageParser::parse("The colour was learnt quickly.");
assert!(analysis.is_decided());
let path = analysis.path.as_ref().expect("a language");
assert_eq!(path.language.name, "English");
assert_eq!(
    path.dialect.as_ref().map(|d| d.name.as_str()),
    Some("British English")
);

// Latin script alone cannot tell English from Spanish, and it says so.
assert!(!NaturalLanguageParser::parse("Hello world.").is_decided());
```

That analysis is what `parse_detected` uses when there is no tag to give:

```rust
use uast_grammar::{DiscourseParser, LanguageBearing};

// No tag given: the analysis decides, and its decision is the root's language.
let tree = DiscourseParser::parse_detected("The colour is grey.").expect("text reads");
assert_eq!(
    tree.natural_language().expect("a language"),
    Some("en".parse().expect("a tag"))
);

// When the evidence is not enough, the tree says `und` rather than guessing.
let tree = DiscourseParser::parse_detected("Hello world.").expect("text reads");
assert!(
    tree.natural_language()
        .expect("a language")
        .expect("a tag")
        .is_undetermined()
);
```

Those two decisions are the built-in catalog's, and only as good as it is:
*colour* is one of its thirteen headwords, and nothing in "Hello world." is.
For text of your own, `parse_detected_with` takes a `Catalog` you build, and
`parse_detected_embedding` (or `parse_detected_with_embedding`) also reads the
parts written in another language.

A part of a sentence written in another language is a subtree of its own: a
formula, a `printf` format string, a quoted identifier, each read by its own
reader and grafted in with its own `language` (`DiscourseParser::parse_embedding`,
with `FormulaEmbedder` from `uast-math` or `FormatEmbedder` from `uast-contents`).
That is the same mechanism a translation uses to place a fragment the target
language does not spell the source way.

What this is not: no clause, phrase or part-of-speech layer is produced. The
built-in language catalog is a small worked example (eight languages, thirteen
headwords) rather than a language pack; `NaturalLanguageParser::parse_with`
takes your own catalog and lexicon.

## From tree to text: order and morphology

`DiscourseParser` goes from text to a tree. Going back is three separable
steps, and each is a type rather than a habit:

1. **Order.** `Linearization` names all thirty-six relations that can hang from
a head -- a shared table, with each language's exceptions written first. A
`Rule` can be narrowed by the word's features or by its head's, which is how
focus, clitic placement and German's verb-second are all said: *Me lo da.*
against *Dámelo.*, and *Heute sieht der Hund den Mann* rather than *Heute der
Hund sieht*.
2. **Morphology.** `Lexeme::form` selects a form from a paradigm; `Agreement`
moves features both ways (a determiner takes its noun's gender, a predicate
adjective its subject's); `case` assigns a case from the relation; `SuffixRule`s
write words no lexicon lists, including replacing endings (*city* → *cities*,
*luz* → *luces*). Three genders and four cases are data: see
`LanguageProfile::german()`. An entry can also say what it governs: `Valency`
is how *comprar* and *cantar* differ, which is what a reader needs to tell
*la casa que compró* from *el hombre que canta*.
3. **Spelling.** `Realizer` orders, inflects, fuses (*de el* is *del*, *da me
lo* is *dámelo*), spaces, capitalizes, and records the span of every word and
the token of every word run.

`Chunker` is the way back in. It reads a subject, a copula or verb, an object,
prepositional phrases, coordination, reported clauses, relative clauses (with
their own subject, as in *la casa que yo compré*, or without one when the verb
says who the subject is not), and the particle a separable verb leaves at the
end (*Der Hund steht auf.*). It splits a fused token into the words it holds,
reads a run of clitics after the verb, and **drops the subject where the
language marks it on the verb** -- `Vengo del centro.` -- while still refusing
`Sat on the mat.` in English, whose profile allows a missing subject only in
the imperative. A verb-second clause it reads as one: *Heute sieht der Hund den
Mann.* opens with an adverb, takes its subject from the nominative case after
the verb. What it cannot place, it refuses with the word it stopped at.

```text
$ cargo run --example realize
es       La casa blanca es grande.
en       The white house is big.
en -> es La casa blanca es grande.
read ->  La casa blanca es grande.
```

A lexicon ships with the crate (`Catalog::seed_english()`, `seed_spanish()`):
the words the examples use, written for this repository, so the documentation
runs without a download. A real lexicon is a build step --
`cargo run --example build_lexicon -- train.conllu es lexicon.json` writes
33,754 lemmas from Spanish-GSD's training split, under that treebank's licence.
Measured on held-out dev with it:

| | English-EWT | Spanish-GSD |
|---|---|---|
| held-out sentences written | 883 / 2001 | 290 / 1400 |
| order as the treebank wrote it | 24.1% | 4.7% |
| forms right, where it writes | 97.8% | 95.8% |

Morphology is nearly solved: where the lexicon has the word, the form is right
98 times in 100. Order is where the work is: the hand-written table names every
relation but ranks them by judgement, and English stays six times Spanish
because SVO is what the shared table already is.

So the table can be learned instead of guessed. `Linearization::learned` reads
annotated sentences and works out, for every relation, which side of its head
it stands on, where among its siblings, and -- where a minority of the cases
go the other way -- which feature of the word or its head says so. That last
part is how Spanish enclisis and English relative pronouns are found: a verb's
mood made a rule out of data. Measured on the same held-out dev, with the
order and its exceptions learned from the train split:

| order as the treebank wrote it | hand table | learned table |
|---|---|---|
| English-EWT | 24.1% | **36.2%** |
| Spanish-GSD | 4.7% | **12.1%** |

```text
$ cargo run --example measure_treebank -- en_ewt-ud-dev.conllu en en_ewt-ud-train.conllu learn
```

A few hundred sentences of evidence beat the hand-written guess, and Spanish
more than doubles. A shipped profile keeps its hand table -- it must work with
no treebank at all -- and a caller with data and a licence to use it replaces
one field. A lexicon is data in the same way: the seed is written here and
ships with the crate; one built from a treebank is a JSON file the caller
ships instead, under whatever its source allows.

## Parsing anything with one walker

Because every reader returns the same tree, a walker written once works on
all of them. The workspace has 60 reader types across 21 crates: JSON, XML and
YAML; Rust, TypeScript, TSX, JavaScript, Python, C and C++; the C preprocessor;
GN and depot_tools `DEPS`; LaTeX, AsciiMath, Unicode math, MathML and OpenMath;
GGUF, safetensors, pickle and `tokenizer.json`; ELF, PE, Mach-O and instruction
sets; ext4, FAT, qcow2, VHD, VDI, VMDK, squashfs, ISO 9660 and GPT/MBR disk
images; network captures dissected by protocol; GeoJSON, WKT/WKB, shapefiles,
KML, GPX, GML, GeoTIFF, FlatGeobuf, PMTiles, MBTiles, GeoParquet and TopoJSON;
STL, OBJ, PLY, OFF, 3MF, COLLADA, X3D and glTF; STEP and IGES; FMI, SBML, CellML,
Modelica, URDF, SDFormat and MJCF.

A binary format keeps the same contract: spans and attributes instead of text,
and a writer that has to reproduce the bytes it read.

```rust
use uast_grammar::{PickleNode, PickleParser, PickleWriter, Uast};

// pickle.dumps([1, "a"], protocol=2), as CPython writes it.
let data = b"\x80\x02]q\x00(K\x01X\x01\x00\x00\x00aq\x01e.";
let Uast::Tree(tree) = PickleParser::parse(data).expect("a pickle") else {
    unreachable!("a reader returns a spine tree");
};
let pickle = tree.body().expect("a body");
assert_eq!(
    PickleNode::from_type(tree.node(pickle).node_type),
    Some(PickleNode::Pickle)
);
// Written back, the bytes are CPython's: nothing was lost on the way through.
assert_eq!(PickleWriter::write(&tree, None).expect("it writes"), data);
```

For a tool, the practical effect is that a single analysis pass -- "find every
`Name`, count every `String`, check every span nests" -- can run across a
repository's source, its config files, its build scripts, its container images
and its documentation, and then serialize the results as one kind of tree.

## Trees for language models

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
    Arity, AttributeValue, JsonParser, Node, NodeType, Span, TreeBuilder, Uast,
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

# Ok(())
# }
```

## How complete is it, and how does it compare?

### What is here

| | |
|---|---|
| Crates | 35: the facade and 34 published beside it |
| Node vocabulary | 42 core types shared by every language, and 34 dialects (ids 1-34) with their own |
| Languages that can be named | 414: the 34 dialects and 380 listed names |
| Readers | 60 reader types in 21 crates |
| Above the tree | a typed IR (`uast-semantic`), an interpreter (`uast-eval`), a Rust generator (`uast-rustgen`), a C/C++ front end (`uast-cxx`) and Python (`uast-python`) |

### Against the alternatives

| | tree-sitter | ANTLR | a language's own front end (Clang, rustc, Roslyn) | Babelfish `uast` | this workspace |
|---|---|---|---|---|---|
| Output | one CST per grammar | one parse tree per grammar | a typed AST for one language | a shared AST across a fixed set of source languages | one tree model for every input |
| Vocabulary | per grammar, numeric kinds | per grammar | the language's own | shared | 42 core types, plus 34 dialects that extend them |
| Lossless | every token, within that grammar | tokens, with trivia on a side channel | no | no | every byte of the source in exactly one leaf |
| Production rules | in the grammar, not queryable at run time | in the grammar | in the compiler | no | in the tree, queryable before a node closes |
| Semantics | none | none | the deepest available | none | typed IR, interpreted or compiled to Rust |
| Beyond source code | no | no | no | no | binaries, disk images, protocols, geometry, meshes, CAD, human text |
| Human language | syntax only, community grammars | grammar only | no | no | discourse segmentation, ranked identification, and realization from a dependency tree |

This is a comparison of kinds, not a scoreboard. If you need the deepest
possible model of one language, use that language's compiler: Clang, rustc and
Roslyn know more about C++, Rust and C# than any universal model will. What the
spine offers instead is one representation to write a tool against once, which
loses nothing, and which a consumer can extend by carrying a dialect it does
not know rather than by waiting for a new release.

### Where the coverage stops

- **Named is not parsed.** 380 language names are listed so that a tree can
  carry them, but a name is not a reader. Dedicated readers exist for the 34
  dialects; a listed language reaches the spine through tree-sitter groups or
  as text, and is named faithfully, not parsed into a typed dialect.
- **C++ declarations, not bodies.** `uast-cxx` types namespaces, classes,
  templates, functions and variables with name lookup. Function bodies and
  initializers are kept as the tokens they span.
- **Python is not CPython.** `uast-python` runs a large part of the standard
  library, natively or in Python, and reaches C through `ctypes`. It is not a
  CPython-compatible runtime for arbitrary C extensions.
- **Revisions are not incremental.** An edit clones and compacts the arena; a
  path-copying revision is a recorded follow-up, so editing a very large tree
  costs what the tree costs.
- **Human language: sentences automatically, clauses shallowly.** Segmentation,
  language identity and embedded fragments are produced; a clause is read by a
  shallow chunker that knows a subject (or its absence, where the language
  marks one on the verb), a copula or verb, objects, prepositional phrases,
  coordination, reported clauses, a relative clause with or without its own
  subject, clitic runs, fused tokens and separable particles, and a
  verb-second clause with its subject after the verb. Two limits show in the
  numbers above: the shipped order table ranks relations by judgement (a
  learned one does better), and a relative clause whose subject is dropped is
  read with the marker as subject unless the lexicon says the verb takes an
  object (*la casa que compró*) or its person rules the marker out
  (*la casa que compré*), and a verb whose valency nobody recorded is taken at
  its word rather than guessed at.
- **Analysis is per program, not a code index.** `uast-semantic` checks the
  program it is given. There is no persistent, queryable database of a whole
  repository.
- **Pre-1.0.** The tree ABI is a 1.0 draft and the crates are 0.1: expect
  breaking changes.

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

Run the local quality gate before pushing:

```sh
just check            # or: scripts/pre-push-check.sh
just check-fast       # fmt + clippy only (skips workspace tests)
```

`check` runs, in order with a labelled PASS/SKIP/FAIL line for every step:

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace` (steps 3-7 are skipped by `--fast` / `PRE_PUSH_FAST=1`)
4. `cargo audit` when `cargo-audit` is on `PATH`, otherwise a non-fatal SKIP
5. `gitleaks detect` for committed secrets when `gitleaks` is on `PATH`,
   otherwise a non-fatal SKIP
6. a web/UI accessibility scan, which SKIPs because this repository has no
   web/UI surface (see [Accessibility](#accessibility))
7. `git diff --check` for whitespace errors in the working tree, the index,
   and the commits on the current branch since its base branch

It exits non-zero if any step fails and prints a concise summary with the
reason for every SKIP. Missing external tools (`cargo-audit`, `gitleaks`)
never fail the gate and are never installed automatically. On a warm build
the fast gate takes roughly one to two minutes; the full gate adds the
workspace tests (typically several minutes).

Enable the pre-push hook with:

```sh
git config core.hooksPath .githooks
```

The hook runs the fast gate by default (`PRE_PUSH_FULL=1` runs the full gate)
and chains any configured spec-follow pre-push guard. Individual steps are
also available as `just fmt`, `just clippy`, and `just test`.

### Accessibility

This repository has no web or UI surface to scan: it contains Rust crates,
CLI/library examples, specifications, and notes, with no tracked HTML, JS, TS,
JSX, TSX, Vue, or Svelte assets and no `package.json` or served UI. (The
`uast-javascript` and `uast-typescript` crates are language frontends, not UI
code.) The pre-push gate therefore prints an explicit SKIP for accessibility
instead of running a scanner against nothing. If a web/UI surface is added
later, add an accessibility scanner (for example `@axe-core/playwright`,
`pa11y`, or `eslint-plugin-jsx-a11y`) and replace the skip in
`scripts/pre-push-check.sh`; the script already fails if it finds UI assets
with no scanner configured.

The examples in every crate's README run as doctests. Workspace conventions
are in [`AGENTS.md`](https://github.com/rexlunae/uast/blob/main/AGENTS.md).

## License

MIT. See [LICENSE](LICENSE). `uast-python` also ships modules copied from
CPython under the Python Software Foundation License.
