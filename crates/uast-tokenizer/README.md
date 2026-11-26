# uast-tokenizer

A checkpoint's `tokenizer.json` (the format of the Hugging Face `tokenizers`
library) read as a grammar for the [uast](https://github.com/rexlunae/uast)
workspace. [uast-json](https://crates.io/crates/uast-json) already reads the
file as JSON data. This crate reads what the document states as a tokenizer:
which algorithm the vocabulary is for, which id addresses each token, which
pairs the merge table ranks, which strings are added on top with which flags,
and which stages normalize, split, post-process and decode. Those are closed
sets that the document stores as strings and positions, and `TokenizerFile`
holds them as types.

`TokenizerFile::to_uast` writes the tokenizer as a spine tree in the
`tokenizer` dialect (registry id 19): a `Tokenizer` node holding the `Model`,
one `Token` node per vocabulary entry, one `Merge` per merge rule in rank
order, one `AddedToken` per added token, and the four pipeline `Component`s
with a sequence's stages beneath it. The tree is a statement of facts, not a
lossless rendering of the JSON text: its nodes carry empty spans, and the
root names no language, so `LanguageBearing::grammar` reads the dialect from
the body.

`TokenizerAgreement::compare` checks a `tokenizer.json` against the
`tokenizer.ggml.*` keys of a GGUF container read by
[uast-gguf](https://crates.io/crates/uast-gguf), and says where the two part.

## What it reads

- The model kind: `BPE`, `Unigram`, `WordPiece` or `WordLevel`. Any other
  name is refused with `TokenizerError::UnknownModel`.
- The vocabulary in all three spellings the format uses: a map of token to
  id, a list whose positions are ids, and a Unigram list of `[piece, score]`
  pairs. Scores are kept as integer millionths so the types stay `Eq`. Two
  tokens at one id are refused (`DuplicateId`).
- The merge table in both spellings, `["a", "b"]` and `"a b"`, in rank order.
- Added tokens with their id, content and the `single_word`, `lstrip`,
  `rstrip`, `normalized` and `special` flags.
- The model's other settings (`unk_token`, `byte_fallback`,
  `continuing_subword_prefix`, ...) and each component's parameters, as the
  document's own JSON text, since which parameters a kind takes is that
  kind's business.
- The `normalizer`, `pre_tokenizer`, `post_processor` and `decoder` stages,
  each a `TokenizerComponent` whose kind is a `TokenizerComponentKind`
  (`Sequence`, `ByteLevel`, `Metaspace`, `Replace`, `Nfkc`,
  `TemplateProcessing`, ...). A component the reader does not know is kept as
  `Other(name)`. A stage that is present but has no `type`, at any depth, is
  refused (`TokenizerError::Pipeline`) rather than dropped.
- Truncation and padding limits (`TokenizerLimits`).

No text is tokenized; this crate reads the configuration, it does not run it.

## Agreement with a GGUF

Every checkpoint ships its tokenizer twice, and the comparison reports each
`TokenizerDifference` with the id, rank or key where the two disagree: the
algorithm, the vocabulary size, the token at each id, whether a token is
special in both, Unigram scores, and the merge table. Two things a converter
legitimately changes are not differences: unused entries padding the GGUF
vocabulary out to the embedding width, and a user-defined token whose `▁` was
written back as a space. The first sixteen differences of each kind are
listed and the rest counted.

## Usage

```toml
[dependencies]
uast-tokenizer = "0.1"
```

```rust
use uast_core::{DialectId, LanguageBearing, Uast};
use uast_tokenizer::{TokenizerComponentKind, TokenizerError, TokenizerFile, TokenizerModelKind};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let tokenizer = TokenizerFile::parse(r#"{
  "added_tokens": [{"id": 3, "content": "<|end|>", "special": true}],
  "pre_tokenizer": {"type": "ByteLevel", "add_prefix_space": false},
  "model": {"type": "BPE", "vocab": {"a": 0, "b": 1, "ab": 2}, "merges": [["a", "b"]]}
}"#)?;
assert_eq!(tokenizer.model, TokenizerModelKind::Bpe);
assert_eq!(tokenizer.id_of("ab"), Some(2));
assert_eq!(tokenizer.merges[0].joined(), "a b");
assert!(tokenizer.added_tokens[0].special);
let split = tokenizer.pre_tokenizer.as_ref().expect("a pre-tokenizer");
assert_eq!(split.kind, TokenizerComponentKind::ByteLevel);
assert_eq!(split.parameter("add_prefix_space"), Some("false"));

let Uast::Tree(tree) = tokenizer.to_uast()? else { panic!("a tree") };
assert_eq!(tree.grammar()?, Some(DialectId::TOKENIZER));

let unknown = TokenizerFile::parse(r#"{"model": {"type": "BPE-dropout", "vocab": {}}}"#);
assert!(matches!(unknown, Err(TokenizerError::UnknownModel { .. })));
# Ok(()) }
```

Comparing the two copies of a checkpoint's tokenizer (needs the files, so
this example is compiled but not run):

```rust,no_run
use std::{fs, io::BufReader};
use uast_gguf::GgufParser;
use uast_tokenizer::{TokenizerAgreement, TokenizerFile};
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let json = TokenizerFile::parse(&fs::read_to_string("tokenizer.json")?)?;
let gguf = GgufParser::read(BufReader::new(fs::File::open("model.gguf")?))?;
let agreement = TokenizerAgreement::compare(&json, &gguf);
for difference in &agreement.differences {
    println!("{difference}");
}
assert!(agreement.agrees(), "{} more not listed", agreement.unlisted);
# Ok(()) }
```

## Through `uast-grammar`

The `tokenizer` feature of
[uast-grammar](https://crates.io/crates/uast-grammar), on by default,
re-exports `TokenizerFile`, `TokenizerAgreement`, `TokenizerDifference`,
`TokenizerError`, `TokenizerModelKind`, `TokenizerToken`, `TokenizerMerge`,
`TokenizerAddedToken`, `TokenizerComponent`, `TokenizerComponentKind` and
`TokenizerLimits` at the facade root (`uast_grammar::TokenizerFile`, ...).
`TokenizerStageRole` and the `TokenizerNode` dialect enum are not re-exported;
depend on this crate and [uast-core](https://crates.io/crates/uast-core) for
them.

## License

MIT. See [LICENSE](LICENSE).
