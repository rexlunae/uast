# What the checkpoints carry that UAST cannot yet say

A survey of `/tank/share/models`, written after the GGUF reader landed. The
question is not "do we parse it" but "can the tree *say* what the file says" —
every gap below is a fact in a real file that no node, attribute or value type in
this repository can currently hold.

## Status

| Gap | State |
|---|---|
| 1. A number has no kind | **closed** — every metadata entry carries its `GgufValueType` as a `type` attribute |
| 2. The token kind lies about signed numbers | **closed** — the kind comes from the declared type, not from the rendering |
| 3. Closed-set codes as bare integers | **closed** — `GgufTensorType`, `GgufValueType`, `GgufFileType` and `GgufTokenType`, and the tree says `MOSTLY_Q4_K_M` rather than `15` |
| 4. Packed storage invisible | **closed** — GGUF answers a byte extent from the block layout; safetensors answers a bits-per-value rate, so `F4_E2M1` is sized rather than unknown |
| 5. A checkpoint is not one file | **closed** — `GgufSet` reads a numbered sequence as one tree, and `SafetensorsSet` does the same for a release of shards joined by `model.safetensors.index.json`. Both are a `Set` node over one body per file, so a tensor's shard is the node it sits under; a `NodeRef` was never needed, because containment says it |
| 6. `safetensors` is recognized and unreadable | **closed** — dialect 12 |
| 7. The JSON half has no dialect | **closed** — dialect 4 |
| 8. One fact, two representations | **closed** — `TokenizerAgreement::compare` in `uast-tokenizer` reads both and reports each id, rank or special flag where they part; it is a check, not a node, because agreement is a property of two trees |
| — two readers that needed the file in memory | **closed** — both read a stream, so the 271 GB containers are parsed rather than surveyed |

## What was read

| File | Container |
|---|---|
| `DSV41-REAP272E-balanced.gguf`, `…-fp4fix.gguf` (271 GB each) | GGUF v3, 62 metadata keys, 1046 tensors |
| `DeepSeek-V2-Lite.Q4_K_M.gguf` (38 MB) | GGUF v3, 45 keys, 377 tensors |
| `Qwen3-0.6B-Q4_K_M.gguf` (376 MB) | GGUF v3, 32 keys, 310 tensors |
| `Qwen3-30B-A3B-Q4_K_M.gguf` (265 MB) | GGUF v3, 37 keys, 579 tensors |
| `Qwen3-235B-A22B-Q2_K-merged.gguf` | GGUF v3, 45 keys, 1131 tensors |
| `Qwen3-235B-A22B-Q2_K/shards/*-0000{1,2}.gguf` (80 GB) | GGUF v3, split in two |
| `Qwen3.8-27B-Q3_K_M.gguf`, `mmproj-BF16.gguf` | GGUF v3, 866 and 334 tensors |
| `qwen3-dense/*.gguf` (6.4 GB) | GGUF v3, Q8_0 and Q4_K_M |
| `DS41-mini/model-0000{1..35}-of-00035.safetensors` (249 GiB) | safetensors, 35 shards |
| `DeepSeek-V4.1-Flash-REAP-272E/model-0000{1..48}-of-00048.safetensors` (397 GiB) | safetensors, 48 shards |
| `config.json`, `tokenizer.json`, `ds41-mini.manifest.json`, `model.safetensors.index.json`, `shards.txt` | JSON / text |

Observed in the GGUF metadata tables: `uint16`, `uint32`, `int32`, `float32`,
`bool`, `string` scalars, and arrays of `int32`, `float32`, `uint64`, `bool` and
`string` (up to 248,320 elements). Observed tensor type codes: `0` F32, `1` F16,
`6` Q5_0, `8` Q8_0, `10` Q2_K, `11` Q3_K, `12` Q4_K, `13` Q5_K, `14` Q6_K, `30`
BF16; ranks 1–4. Observed safetensors dtypes: `BF16`, `F32`, `F8_E4M3`,
`F8_E8M0`, `I8`.

## The gaps

### 1. A number has no kind — `float`, `int`, `bool` and `string` collapse into text

`value_tokens` renders each value with `Display` and gives the token a `kind`
chosen by `TokenKind::of_text`. So in the tree:

| In the file | In the tree (measured on `DeepSeek-V2-Lite`) |
|---|---|
| `deepseek2.rope.freq_base = 10000.0` (f32) | `Token(kind="number", text="10000")` |
| `deepseek2.block_count = 27` (u32) | `Token(kind="number", text="27")` |
| `deepseek2.attention.layer_norm_rms_epsilon = 1e-6` (f32) | `Token(kind="number", text="0.000001")` |
| `tokenizer.ggml.add_bos_token = true` (bool) | `Token(kind="word", text="true")` |
| the *string* `"27"` | `Token(kind="number", text="27")` |

Spec 0001 §5.3 allows string, boolean, integer and node references — there is no
float attribute, so a float cannot be carried exactly in its own type. The float
*value* does survive (`Display` for `f32` prints the shortest decimal that
round-trips, so `text` maps back to the same bits), but a reader cannot tell
`10000.0` from the integer `10000`, nor `false` from the string `"false"`.
Under `AGENTS.md`'s own rule — a closed set with defined semantics is a type —
the GGUF value type is exactly such a set (13 ids) and it is not in the tree at
all.

### 2. The token kind lies about signed numbers

`TokenKind::of_text` looks at the first character: `-1`, `-1000.0` and `-.5`
begin with `-`, are not whitespace, alphabetic or numeric, and are classified
`symbol` — measured, not inferred: `of_text("-1")` returns `Symbol` and
`of_text("true")` returns `Word`. `tokenizer.ggml.scores` and every negative
metadata value therefore produce symbol tokens. This is a defect in the mapping,
not a missing feature: the kind should come from the value's type, not from the
shape of its rendering.

### 3. Closed-set codes are stored as bare integers

Three vocabularies appear in every one of these files and none of them is a type
in this repository:

* `general.file_type` — `15` in the Q4_K_M files, `12` in the Q3_K_M one, and
  **absent** from both V4.1 files: a quantization enum stored as `u32`, or not
  stored at all, and either way a closed set with no type in our tree.
* `tokenizer.ggml.token_type` — an array of 151,936 int32 values drawn from
  `{1, 3, 4, 5}`: normal, control, user-defined, unused. The semantics live in
  llama.cpp's source, not in our tree.
* per-tensor type codes — `12` is `Q4_K`, `30` is `BF16`.

A consumer holding only the tree has to ship llama.cpp's lookup tables to say
anything about them, which is the failure mode `AGENTS.md` names: the value is
externally specified, and it is still a type.

### 4. Packed storage is invisible, and `GgufTensor::len` promises otherwise

The Engram tables in `DS41-mini` are two tensors in the same shard:

```json
"layers.1.engram.embed.weight": {"dtype": "I8",      "shape": [384006168, 128],
                                 "data_offsets": [0, 49152789504]}
"layers.1.engram.embed.scale":  {"dtype": "F8_E8M0", "shape": [384006168, 8],
                                 "data_offsets": [49152789504, 52224838848]}
```

Each row is 128 **bytes** holding 256 MXFP4 values, with one E8M0 exponent per 32
values — that is why 128 bytes pair with 8 scales. The shape in the file is the
*packed* shape, and the number of values is twice the product of the shape. The
same holds for the GGUF quantized types: `Q4_K` stores 256 values in 144 bytes.

`GgufTensor::len` is documented as "the number of values the tensor holds, from
its shape" and returns `shape.iter().product()`. For every quantized tensor in
this zoo that is wrong, and nothing in the tree says *how* the data is packed —
no bits per weight, no block shape, no link from `…weight` to `…scale`. A
consumer cannot compute a tensor's value count, its byte extent, or which tensor
holds its exponents.

### 5. A checkpoint is not one file, and the tree cannot say so

Two of these models are split: `Qwen3-235B-A22B-Q2_K` is two GGUF files carrying
`split.no`, `split.count = 2` and `split.tensors.count`, and both safetensors
models are 35 and 48 shards plus a `model.safetensors.index.json` whose
`weight_map` says which shard holds which weight and whose `metadata.total_size`
is 267,511,478,360. The safetensors directory additionally carries `shards.txt`,
and `Qwen3.8-27B` pairs a language model with `mmproj-BF16.gguf`, a vision tower
in a second file.

Our tree describes one file at a time. There is no node that says "these N files
are one checkpoint", and no way to say "tensor `layers.3.ffn.w1` begins at byte
10240 of shard 7". `AttributeValue::NodeRef` exists, and spec 0001 §5.3 calls it
"reserved — not populated in v1", so the mechanism is designed and unused.

### 6. `safetensors` is recognized and unreadable

`FileFormat::Safetensors` detects the container (the little-endian header length
at byte 0) and `FormatFamily::Weights` groups it with GGUF — but there is no
parser, no dialect id, and no node type. 646 GiB of the model zoo is in this
format. What its header carries that a tree would need to represent: a
`__metadata__` map (`{"format": "pt"}`), a dtype from a closed set that includes
*8-bit floats* (`F8_E4M3`, `F8_E8M0`), a shape, and a `[begin, end)` byte pair
per tensor — 1,329 tensors in one 146 KB header.

### 7. The JSON half of every model has no dialect

`config.json` is where the architecture is actually stated, and it is everything
our tree is not yet able to hold: floats (`1e-20`, `1.5`, `0.02`), booleans, a
`null` (`"max_wh_ratio": null`), objects nested five deep (`ds41_mini.ds41_mini`),
and 43-element integer arrays (`compress_ratios`). `tokenizer.json` is 2.8 MB: a
BPE vocabulary of 128,000 entries, 127,741 merges, 1,283 added tokens with five
flags each, regex pre-tokenizers, a `ByteLevel` decoder.
`ds41-mini.manifest.json` carries 60 KB of measurement floats.

Dialect `4` is *reserved* for JSON, and core already defines `Object`, `Member`,
`Array`, `String`, `Number`, `Boolean` and `Null`, so the vocabulary exists.
There is no parser, so all of this is bytes rather than tree.

### 8. One fact, two representations

Every one of these directories ships the tokenizer twice: `tokenizer.json` and
the `tokenizer.ggml.*` keys inside the GGUF. Nothing in the tree records that
they are the same fact. `AGENTS.md` calls a second representation of one fact a
defect even when both agree; here there is not even a place to record the
agreement.

## What we can already represent

Worth stating, because most of the container does fit: tensor names, arbitrary
ranks (1–4 observed), each dimension as a token, relative offsets, alignment and
the data-section base, metadata keys of any dotted depth
(`general.base_model.0.name`, `quantize.imatrix.chunks_count`), arrays of up to
248,320 scalars, chat templates as text, and every numeric dtype as *a number*.

Two scale notes rather than gaps. A vocabulary array becomes one token per
element: `DeepSeek-V2-Lite` (38 MB) parses and becomes a tree of **305,774 nodes
in 284 ms**, of which 45 are metadata entries — affordable after the `HashSet`
change, and the reason that change mattered; the V4.1 files carry roughly twice
the vocabulary. And the readers take a **stream**, not a slice: the 271 GB
checkpoint parses in 7.5 s having read under 64 MiB of it, because the payload is
never touched. `data_offset + payload_end()` lands on the file length to within a
short unclaimed tail, so the tables describe the container the reader refused to
load.

The survey itself was done by hand — a Python header reader, because this library
could not read those files at the time. That is no longer true: the numbers above
are now assertions in `a_two_hundred_gigabyte_checkpoint_is_read_without_its_payload`
and `a_real_shard_is_one_tree`, which open the files and read them.

## What it took

Ordered by cost, each item independent:

1. **Derive `kind` from the value's type, not from its text.** — **done**:
   `kind_of(GgufValueType)` in `uast-gguf`.
2. **Add a `type` attribute** carrying the GGUF value type as a newtype on each
   `Metadata` node, and the element type on each array value. Floats stay text: a
   declared `f32` plus a round-tripping decimal is exact without a float
   attribute, and every node stays `Eq`. — **done**.
3. **Add `GgufTensorType`** with a block layout, replace the integer `type`
   attribute with its name, and reconcile the value count with packing —
   `values()` and `bytes()` instead of one wrong number. — **done**, and the
   block table is checked against real bytes: every tensor's extent added up must
   land exactly on the end of the file.
4. **Add the split/shard relation**: `split.no`/`split.count` on `Model`, and a
   `NodeRef` from a `Tensor` to the `FileEntry` holding its bytes, so a directory
   of shards is one tree. — **half done**: the split is in the tree, the
   `NodeRef` is not (spec 0001 §5.3 calls it reserved).
5. **A `safetensors` dialect**: `Checkpoint` / `Header` / `Metadata` /
   `Tensor(dtype, shape, begin, end)`. — **done**, dialect 12.
6. **A JSON dialect** (id 4, already reserved): unlocks `config.json`,
   `tokenizer.json`, both manifests and the index. — **done**, dialect 4.

Gaps 4–6 are the expensive ones, and none is a redesign: each is a dialect with a
node enum, a parser and a round-trip test, following the shape `uast-gguf`
already has.
