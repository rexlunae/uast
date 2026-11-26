# uast-safetensors

A reader for safetensors, the checkpoint container Hugging Face models are
released in. It reads the 8-byte header length and the JSON header into a
`SafetensorsFile` (the `__metadata__` map and one `SafetensorsTensor`
descriptor per tensor), and projects it into a tree of the `safetensors`
dialect of [uast-core](https://crates.io/crates/uast-core): a `Checkpoint`
node holding a `Header`, one `Metadata` node per entry and one `Tensor` node
per descriptor.

The reader takes a `Read + Seek` stream and never reads the payload: it seeks
to the end once to learn the payload's length, then checks every descriptor
against it. Tensor ranges are reported as absolute file offsets (`begin`,
`end`), so a caller holding the file can slice a tensor's bytes from the tree
alone. A release split into shards is joined with its
`model.safetensors.index.json` into a `SafetensorsSet`, and the index and the
shards are checked against each other. The container is binary, so every node
carries an empty span; values are carried in attributes.

This crate is part of the [uast](https://github.com/rexlunae/uast) workspace,
which reads many languages and formats into one lossless tree model.

## What it reads

- The header, in file order: the tensors and the `__metadata__` entries keep
  the order the file writes them in. Metadata values must be strings.
- Every dtype the format defines, as `SafetensorsDtype`: the integer and
  float types, `BF16`, the 8-bit floats `F8_E5M2`, `F8_E4M3` and `F8_E8M0`,
  the 6-bit `F6_E2M3` and `F6_E3M2`, and the packed 4-bit `F4_E2M1`. A name
  this crate does not know is kept as `Other(name)` rather than refused.
- A container embedded in a larger file: the header is found from the
  stream's current position, and offsets stay absolute.
- `model.safetensors.index.json` (`SafetensorsIndex::parse`): the
  `weight_map` in file order, and `metadata.total_size`.

## What it checks

- The header fits in the stream and is at most 64 MiB, valid UTF-8, and JSON
  of the format's shape, with one `__metadata__` map at most.
- Every tensor's range: it ends after it begins and inside the payload; no
  two tensors share a name; and the ranges tile the payload exactly, with no
  overlap (`SafetensorsError::Overlap`) and no unclaimed bytes
  (`SafetensorsError::Gap`).
- `SafetensorsTensor::is_size_consistent` compares the shape against the byte
  range at the dtype's width, packed dtypes included. It is a verdict for the
  caller, not a refusal.
- `SafetensorsSet::new` refuses an empty set, two shards of one name, a
  tensor declared in two shards, and an index entry that names a missing
  shard or a tensor its shard does not declare. A repeated index entry is
  refused by `SafetensorsIndex::parse`. Tensors the index leaves out
  (`unindexed`), shards it never mentions, and whether `total_size` matches
  the shards (`indexed_bytes_ok`) are reported rather than refused.

## Usage

```toml
[dependencies]
uast-safetensors = "0.1"
```

```rust
use std::io::Cursor;
use uast_safetensors::{SafetensorsDtype, SafetensorsError, SafetensorsParser};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let header = r#"{"__metadata__":{"format":"pt"},
  "w":{"dtype":"BF16","shape":[2,4],"data_offsets":[0,16]}}"#;
let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
bytes.extend(header.as_bytes());
bytes.extend([0u8; 16]);

let file = SafetensorsParser::read(Cursor::new(&bytes))?;
assert_eq!(file.metadata_value("format"), Some("pt"));
let w = file.tensor("w").unwrap();
assert_eq!(w.dtype, SafetensorsDtype::Bf16);
assert_eq!((w.begin, w.end), (file.data_offset, file.data_offset + 16));
assert_eq!(w.is_size_consistent(), Some(true));

// Four more bytes that no descriptor claims.
bytes.extend([0u8; 4]);
let error = SafetensorsParser::read(Cursor::new(&bytes)).unwrap_err();
assert!(matches!(error, SafetensorsError::Gap { .. }));
# Ok(())
# }
```

A sharded release, read through its index:

```rust,no_run
use std::{fs, fs::File};
use uast_safetensors::{SafetensorsIndex, SafetensorsParser, SafetensorsSet, SafetensorsShard};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let index = SafetensorsIndex::parse(&fs::read_to_string("model.safetensors.index.json")?)?;
let mut shards = Vec::new();
for name in index.shards() {
    let file = SafetensorsParser::read(File::open(name)?)?;
    shards.push(SafetensorsShard { name: name.to_string(), file });
}
let set = SafetensorsSet::new(shards, Some(index))?;
println!("{} tensors, total_size agrees: {:?}", set.tensor_count(), set.indexed_bytes_ok());
let tree = set.to_uast()?;
# let _ = tree;
# Ok(())
# }
```

## The tree

`SafetensorsFile::to_uast` gives a root over one `Checkpoint`;
`SafetensorsSet::to_uast` gives a root over a `Set` with one `Checkpoint` per
shard.

- `Checkpoint` carries `data_offset` and, in a set, `shard` (the file name
  the index uses).
- `Header` carries `header_bytes`, `data_offset` and `tensors`.
- `Metadata` carries `key` and `value`.
- `Tensor` carries `name`, `dtype` (the header's spelling), `begin` and `end`;
  its children are one `number` token per dimension.
- `Set` carries `shards` and `tensors` and, with an index, `indexed`,
  `unindexed`, and when the index declares a size, `indexed_bytes` and
  `bytes_agree`.

## Through `uast-grammar`

The `safetensors` feature of
[uast-grammar](https://crates.io/crates/uast-grammar), on by default,
re-exports `SafetensorsDtype`, `SafetensorsError`, `SafetensorsFile`,
`SafetensorsIndex`, `SafetensorsParser`, `SafetensorsSet`, `SafetensorsShard`
and `SafetensorsTensor` at the crate root
(`uast_grammar::SafetensorsParser`).

## License

MIT. See [LICENSE](LICENSE).
