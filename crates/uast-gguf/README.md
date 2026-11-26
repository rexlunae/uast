# uast-gguf

A reader for GGUF, the container llama.cpp and its relatives write model
checkpoints in. It reads the header, the metadata table and the tensor
descriptors into a `GgufFile`, and projects them into a tree of the `gguf`
dialect of [uast-core](https://crates.io/crates/uast-core): a `Model` node
holding a `Header`, one `Metadata` node per key and one `Tensor` node per
descriptor.

The reader takes any `std::io::Read` and stops where the data section begins:
the tensor payload is never read. A checkpoint of hundreds of gigabytes is
parsed from its tables alone, and the tree records where each tensor's bytes
are (`data_offset` on the model, `offset` and `bytes` on each tensor) so a
caller holding the file can find them without the parser. The container is
binary, so every node carries an empty span; values are carried in
attributes.

This crate is part of the [uast](https://github.com/rexlunae/uast) workspace,
which reads many languages and formats into one lossless tree model.

## What it reads

- GGUF versions 2 and 3. Version 1 is refused with
  `GgufError::UnsupportedVersion`.
- Metadata values of all thirteen GGUF value types, with each entry keeping
  the type the file declared (`GgufValueType`). An array's element type is
  kept too, and must be a scalar: an array of arrays is refused
  (`GgufError::NestedArray`).
- Tensor descriptors: name, shape, `GgufTensorType` (unknown codes are kept
  as `Other(code)`) and offset. `GgufTensor::values()` counts values from the
  shape and `GgufTensor::bytes()` gives the on-disk extent from the type's
  block layout. Layouts are known for the float and integer types, the
  `Q4_0`..`Q8_1` family, the k-quants and `MXFP4`; the i-quant and ternary
  layouts are not, and give `None` rather than a guess.
- The two keys whose integers name a closed set the format owns:
  `general.file_type` (`GgufFileType`, written `MOSTLY_Q4_K_M` in the tree)
  and `tokenizer.ggml.token_type` (`GgufTokenType`, written `normal`,
  `control`, ...).
- The data section's start, from `general.alignment` (32 when absent).
- Split checkpoints: `GgufFile::split()` reads `split.no`, `split.count` and
  `split.tensors.count`, and `GgufSet` joins the files of one checkpoint into
  one tree.

## What it checks

- The `GGUF` magic, and a known version.
- A metadata key appearing twice is refused (`GgufError::DuplicateKey`).
- Every declared length and count is checked against `GgufLimits` before it
  becomes an allocation, since a stream has no end to check against. The
  defaults (64 MiB strings, 2^27 array elements, 2^20 table entries) admit
  real checkpoints; `GgufParser::read_with_limits` takes other bounds.
- `GgufSet::new` refuses a set that does not tile its checkpoint: files
  without a split number, conflicting counts, duplicate, missing or
  out-of-range numbers, a tensor count that does not add up, and a tensor
  name declared in two files. Metadata the files answer differently is
  reported by `GgufSet::disagreements` rather than refused.

## Usage

```toml
[dependencies]
uast-gguf = "0.1"
```

A container built in memory: one metadata entry and one 4x8 `F32` tensor.

```rust
use uast_gguf::{GgufParser, GgufTensorType, GgufValue};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
fn text(out: &mut Vec<u8>, value: &str) {
    out.extend((value.len() as u64).to_le_bytes());
    out.extend(value.as_bytes());
}

let mut bytes = b"GGUF".to_vec();
bytes.extend(3u32.to_le_bytes()); // version
bytes.extend(1u64.to_le_bytes()); // tensors
bytes.extend(1u64.to_le_bytes()); // metadata entries
text(&mut bytes, "general.architecture");
bytes.extend(8u32.to_le_bytes()); // a string
text(&mut bytes, "llama");
text(&mut bytes, "token_embd.weight");
bytes.extend(2u32.to_le_bytes()); // two dimensions
bytes.extend(4u64.to_le_bytes());
bytes.extend(8u64.to_le_bytes());
bytes.extend(0u32.to_le_bytes()); // F32
bytes.extend(0u64.to_le_bytes()); // offset into the data section

let file = GgufParser::read(&bytes[..])?;
let architecture = file.metadata_value("general.architecture");
assert_eq!(architecture.and_then(GgufValue::as_str), Some("llama"));

let tensor = file.tensor("token_embd.weight").unwrap();
assert_eq!(tensor.value_type, GgufTensorType::F32);
assert_eq!(tensor.bytes(), Some(128));
assert_eq!(file.data_offset % file.alignment, 0);
# Ok(())
# }
```

A file on disk is read the same way; a `BufReader` saves a system call per
field. A split checkpoint is read file by file and joined:

```rust,no_run
use std::{fs::File, io::BufReader};
use uast_gguf::{GgufParser, GgufSet};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut files = Vec::new();
for path in ["model-00001-of-00002.gguf", "model-00002-of-00002.gguf"] {
    files.push(GgufParser::read(BufReader::new(File::open(path)?))?);
}
let set = GgufSet::new(files)?;
println!("{} tensors in {} files", set.tensor_count(), set.len());
println!("output.weight is in file {:?}", set.file_of("output.weight"));
let tree = set.to_uast()?;
# let _ = tree;
# Ok(())
# }
```

## The tree

`GgufFile::to_uast` gives a root over one `Model`; `GgufSet::to_uast` gives a
root over a `Set` with one `Model` per file, so a tensor's file is the model
it sits under.

- `Model` carries `alignment` and `data_offset`, and holds the rest.
- `Header` carries `version`, `tensors` and `metadata` (the two counts).
- `Metadata` carries `key`, `type` (the declared value type's name) and, for
  an array, `element`. Its children are `Token` leaves, one per value or array
  element, whose `kind` follows the declared type (a negative number is still
  a `number`, a boolean a `word`) and whose `text` is the value.
- `Tensor` carries `name`, `type` (`F32`, `Q4_K`, ...), `offset` and, when
  the layout is known, `bytes`. Its children are one `number` token per
  dimension.
- `Set` carries `files`, `tensors` and `disagreements`.

## Through `uast-grammar`

The `gguf` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default, re-exports `GgufBlock`, `GgufError`, `GgufFile`,
`GgufFileType`, `GgufLimits`, `GgufParser`, `GgufSet`, `GgufSplit`,
`GgufTensor`, `GgufTensorType`, `GgufTokenType`, `GgufValue` and
`GgufValueType` at the crate root (`uast_grammar::GgufParser`).

## License

MIT. See [LICENSE](LICENSE).
