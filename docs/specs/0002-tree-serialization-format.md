# UAST Specification 0002 — Tree Serialization Format (UASTF)

| | |
|---|---|
| **Number** | 0002 |
| **Title** | Tree Serialization Format (UASTF) |
| **Status** | Draft — open for review |
| **Spec version** | 1.0.0-draft.1 |
| **Requires** | [0001](0001-universal-ast-specification.md) |
| **Obsoletes** | — |
| **Obsoleted by** | — |

## 0. Summary

This specification defines **UASTF**, the canonical on-disk and on-the-wire
format for universal ASTs ([0001](0001-universal-ast-specification.md)).
Design drivers, in order:

1. **Reads dominate.** Training reads trees millions of times. Decoding a
   subtree must be possible without reading the whole file, and hot-path
   decoding must approach zero-copy.
2. **Appends are common.** Streams grow segment by segment (0001 §8.1,
   requirement S-4). Growing a serialized stream must not rewrite the bytes
   already written.
3. **No codegen.** A hand-rolled encoder/decoder stays reviewable and
   dependency-light. Cap'n Proto and FlatBuffers were considered and
   declined for v1: both pull in codegen or runtime machinery for a layout
   we can fix ourselves, and the layout below is simpler than either's
   generic pointer model.
4. **Corruption is detectable.** Ingestion pipelines must skip or quarantine
   bad blocks without scanning the whole file.

The format is a sequence of **blocks**: a fixed 64-byte file header, then
tree blocks, stream-extension blocks, container blocks, padding, and a
chained index. All integers are little-endian unless stated otherwise.

## 1. Requirements satisfied

Implements the requirements of [0001 §11](0001-universal-ast-specification.md):

- **S-1** (node types, attributes, child order, spans) — §5 tree block.
- **S-2** (dialect registry reference) — §3 file header, registry digest.
- **S-3** (holes, barriers, effect sets) — holes and barriers are ordinary
  nodes (§5); effect sets get a canonical attribute encoding (§5.5).
- **S-4** (append-friendly stream growth) — §6 extension blocks; appends
  never rewrite prior bytes.
- **S-5** (random-access subtree loads) — §5.4 pre-order subtree extents +
  §7 index.

## 2. Conventions

- Byte offsets in this document are relative to the start of the structure
  being described (file, block, or section) unless stated otherwise.
- "Reserved" fields **MUST** be written as zero and **MUST** be ignored by
  readers. Readers **MUST NOT** reject a file solely for non-zero reserved
  bits except where stated (endianness flag).
- A *reader* is any implementation that decodes UASTF; a *writer* produces
  it. Both terms cover streaming decoders/encoders.
- CRC means CRC-32 (IEEE 802.3 polynomial, reflected, init/final xor
  0xFFFFFFFF) over exactly the stated byte range.

## 3. File header

Exactly 64 bytes:

| Offset | Size | Field | Notes |
|---|---|---|---|
| 0 | 5 | magic | ASCII `UASTF` |
| 5 | 1 | format_version | = 1 |
| 6 | 2 | flags | bit 0: byte order (0 = little-endian, 1 = invalid in v1); bits 1–15 reserved |
| 8 | 4 | spec_major | semver major of spec 0001 the trees were written against |
| 12 | 2 | spec_minor | |
| 14 | 2 | spec_patch | |
| 16 | 8 | registry_digest | digest of the dialect registry (§3.1) |
| 24 | 4 | reserved | 0 |
| 28 | 4 | header_crc | CRC over bytes 0..28 |
| 32 | 8 | index_offset | file offset of the newest index block; 0 = none yet |
| 40 | 24 | reserved | 0 |

A reader **MUST** reject the file if the magic differs, if bit 0 of flags is
set, or if the header CRC fails. A reader **MAY** accept files whose spec
version differs from its own (version policy, §10).

### 3.1 Registry digest

The digest binds a file to the dialect registry it was written against
(0001 §7.3, requirement S-2): CRC-32 over the newline-joined rows of
`docs/specs/dialect-registry.md`'s assignment table, rows ordered by id,
columns id, name, status. The digest is advisory metadata: readers use it to
warn on registry drift, not to reject unknown dialects (0001 §7.4 still
applies).

## 4. Blocks

Every block starts 8-byte aligned (insert Padding blocks as needed) and has
a fixed 24-byte header:

| Offset | Size | Field | Notes |
|---|---|---|---|
| 0 | 1 | block_type | §4.1 |
| 1 | 1 | reserved | 0 |
| 2 | 2 | block_flags | reserved, 0 (future: per-block codec) |
| 4 | 8 | payload_len | |
| 12 | 4 | payload_crc | CRC over the payload |
| 16 | 4 | reserved | 0 |
| 20 | 4 | reserved | 0 |

Payload immediately follows the header, then padding restores 8-byte
alignment for the next block.

### 4.1 Block types

| Type | Name | Payload |
|---|---|---|
| 1 | Tree | §5 |
| 2 | TreeExtension | §6 |
| 3 | Container | §8 |
| 4 | Index | §7 |
| 5 | Padding | zero bytes |
| 6 | Journal | stream-execution journal [0004 §8.1](0004-stream-node-protocol.md) |
| 7–255 | reserved | unassigned |

**B-1 (forward compatibility).** A reader **MUST** skip blocks whose type it
does not know, using payload_len, and continue (0001 §7.4 analog for the
container layer). A writer **MUST NOT** emit types 6–255 until this registry
assigns them.

## 5. Tree block (type 1)

A tree in DFS pre-order: node 0 is the root (0001 PR-1), and every node's
descendants form the contiguous id range `[i, i + subtree_size[i])`. That
single invariant is what makes random subtree access free (S-5).

### 5.1 Tree header

| Offset | Size | Field | Notes |
|---|---|---|---|
| 0 | 4 | node_count | |
| 4 | 4 | attr_pool_len | bytes |
| 8 | 8 | source_len | bytes; 0 = source external |
| 16 | 4 | flags | bit 0: source embedded inline; bit 1: attribute pool contains node refs; others reserved |
| 20 | 4 | root_index | = 0 in v1; readers **MUST** validate |
| 24 | 8 | tree_id | unique within the file; referenced by extension blocks and the index |
| 32 | 4 | reserved | 0 |
| 36 | 4 | reserved | 0 |

### 5.2 Sections

Immediately after the header, in order, each section starting at its natural
alignment (2-byte for u16 arrays, 8-byte for u64 arrays; zero padding in
between):

| Section | Size | Content |
|---|---|---|
| types | 2 · node_count | u16 per node: (dialect « 8) \| type_id — 0001 §4.2 |
| spans | 16 · node_count | (u64 start, u64 end) per node — half-open byte spans (0001 §4.1) |
| subtree | 4 · node_count | u32 subtree extent (≥ 1) |
| child_count | 4 · node_count | u32 direct child count |
| attr_refs | 8 · node_count | (u32 offset, u32 length) into the attribute pool |
| attr_pool | attr_pool_len | §5.3 |
| source | source_len | the decoded source text the spans address (UTF-8) |

Children of node *i* are recovered as: first child = i+1 when
child_count[i] > 0; next sibling of child *c* = c + subtree_size[c]. This
enumerates children in order with two array lookups per step.

Token text is **not** stored per node; text comes from spans over the source
(0001 §5.4). Synthesized nodes (holes, barriers not in the source) carry
empty spans.

### 5.3 Attribute pool encoding

Per node's (offset, length) window, a sequence of entries, each:

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | key_len |
| 2 | key_len | key bytes (UTF-8) |
| next | 1 | value_tag |
| next | n | value bytes (per tag) |

| Tag | Value | Meaning |
|---|---|---|
| 0 | length-prefixed UTF-8 (u32 len) | string |
| 1 | 1 byte | boolean (0/1) |
| 2 | 8 bytes | signed 64-bit integer |
| 3 | 8 bytes | node reference (u64 node id; same tree only in v1) |
| 4–255 | reserved | reader **MUST** preserve raw (tag, bytes) opaquely (§9) |

Entries within a node **MUST** be sorted by key; duplicate keys are
ill-formed (0001 §5.3). Keys are case-sensitive UTF-8.

### 5.4 Subtree access (S-5)

The subtree of node *i* is nodes `[i, i + subtree[i])` — one range check,
no pointer chasing. A reader with memory-mapped sections materializes only
that id range and its attribute-pool windows. §7 gives block offsets so a
multi-tree file never requires a scan.

### 5.5 Stream effects (S-3)

0001 §5.3 admits only scalar attributes, and the `effects` set is a
closed vocabulary (0001 §8.2). Normative encoding: the `effects`
attribute is a **string** holding the sorted, comma-joined vocabulary terms
(e.g. `call,read`). Because the vocabulary is closed, this is lossless
and unambiguous; empty set = attribute absent. The parser-level set type
this implies is tracked as an additive change to 0001 §5.3 for its next
minor revision.

## 6. TreeExtension block (type 2) — S-4

Appends segments to a `Stream` node that already lives in a Tree block,
without rewriting any prior byte.

Payload: the tree header fields `tree_id` (the target), then a
standalone pre-order **forest** with the same section layout as §5.2:

| Offset | Size | Field |
|---|---|---|
| 0 | 8 | tree_id |
| 8 | 4 | node_count |
| 12 | 4 | reserved (0) |
| 16 | … | sections as in §5.2 (types, spans, subtree, child_count, attr_refs, attr_pool, source) |

Semantics: the forest's trees, in order, become **additional direct
children** of the target stream node, appended after its existing children.
Subtree extents and attribute windows inside the extension are
self-contained; readers compose base + extensions logically and **MUST NOT**
assume extension node ids continue the base numbering in memory. Every
extension block is self-checksummed, so a stream can be replayed up to any
prefix — the basis for commitment-barrier recovery (0004).

An extension **MUST** target a stream node; targeting anything else is
ill-formed. A writer **MUST** append extension blocks in segment order; the
index (§7) records the chain.

## 7. Index block (type 4)

Maps tree_id → base block and extension chain, enabling S-5 at file scale.
Index blocks form a chain so that appends never rewrite an existing index:

Payload:

| Offset | Size | Field |
|---|---|---|
| 0 | 8 | prev_index_offset (0 = first index) |
| 8 | 4 | entry_count |
| 12 | 4 | reserved (0) |
| 16 | … | entries |

Entry:

| Size | Field |
|---|---|
| 8 | tree_id |
| 8 | base_block_offset |
| 8 | extension_count |
| 8 · extension_count | extension block offsets, in append order |

A newer index block **MUST** be a superset of the previous chain state (same
base offsets for unchanged trees; extended trees gain extension offsets).
The file header's `index_offset` points at the newest. Readers **MAY**
walk the chain to see historical states; the newest view is authoritative.

## 8. Container block (type 3) — envelope payloads

Spec 0001 §3 layers trees inside envelope types. UASTF keeps the **tree
spine** flat and normative (§5–§6) and treats envelope metadata as a cold
path: a container block declares the envelope variant and carries its
metadata as an opaque, checksummed payload.

Payload:

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | envelope_variant |
| 2 | 2 | metadata_format |
| 4 | 4 | reserved (0) |
| 8 | 8 | metadata_len |
| 16 | … | metadata bytes |

| Variant | Meaning | Trees that follow |
|---|---|---|
| 0 | Empty | 0 |
| 1 | Document | 1 |
| 2 | Archive | one per file entry, in the metadata's entry order |
| 3 | NaturalLanguage | 1 (analysis attaches by span) |
| 4 | Stream envelope | 1 base tree (+ extensions) |
| 5 | Spoken | 1 per attributed child, in order |
| 6 | Tree (bare spine) | 1 |
| 7–255 | reserved | registry-assigned additively |

| metadata_format | Encoding |
|---|---|
| 1 | bincode (serde, standard configuration, u64 varint off) — the cold path (plan: serde + bincode) |
| 2–255 | reserved |

Metadata contents are owned by the envelope types (archive ACLs, speaker
identities, …) and are **not** part of this ABI beyond the variant registry
above; consumers that do not understand a variant's metadata **MUST**
preserve it opaquely (same rule as §9).

A file holds at most one container context: a Container block, then its
associated Tree/TreeExtension blocks in association order. A bare-tree file
(Parquet cell, socket message) omits the container and is variant 6 by
implication.

## 9. Opaque-preservation rule

For every extensibility point — unknown block types (§4.1), unknown value
tags (§5.3), unknown envelope variants and metadata formats (§8) — a
reader/rewriter **MUST** preserve the unknown item byte-for-byte on rewrite.
This is the container-level twin of 0001 §7.4 dialect opacity, and INV-7 of
0001 depends on it.

## 10. Versioning

- **format_version** (header byte): v1 = 1. Additive evolution — new block
  types, new envelope variants, new attribute tags, new index entry
  fields appended — is **still v1** when old readers can skip or preserve
  it under §9. Anything that reinterprets existing bytes (section order,
  field widths, pre-order semantics) is v2.
- **Spec version fields** (0001 semver) are advisory correlation: writers
  stamp the spec they targeted; readers warn on mismatch, reject only
  unknown *major* spec versions when the difference would change
  interpretation (deferred detail: none known in v1).
- The `block_flags`/`flags` reserved bits are the registry for
  additive flags; each adopted flag gets a row in this document at its next
  minor revision.

## 11. Implementation notes (non-normative)

- **Hot path.** Encode/decode by hand in a new `uast-core` module
  (`flat`); no proc-macros, no serde in the hot path. Serde derives on
  existing types remain the cold/config path (matches the plan's rkyv-hot /
  serde-cold split; rkyv may later back an in-memory cache behind a feature
  flag without touching this format).
- **Throughput budget.** The corpus plan needs 10–100k docs/min/worker. At
  10k/min that is 6 ms/doc end-to-end; decode of a subtree must stay well
  under it. Benchmarks (criterion) track: full-tree decode, subtree
  materialization, stream append, and re-serialization.
- **Parquet mapping (corpus).** The tree-block byte range is one binary
  column; parse-quality metadata are sibling columns; source text lives in
  the tree block (flag bit 0) or a sibling column with `source_len` = 0.
- **Wire use.** The block framing is the wire framing: a socket or pipe
  reader parses blocks incrementally; no separate wire format.

## 12. Format invariants (test requirements)

- **F-1 (round-trip identity).** decode(encode(tree)) is structurally equal
  to the tree, including attributes, spans, holes, barriers, effect sets,
  and unknown-dialect subtrees (0001 INV-3).
- **F-2 (append prefix stability).** Appending an extension block never
  modifies any previously written byte; readers that saw only a prefix
  observe a consistent (shorter) stream.
- **F-3 (subtree equivalence).** A subtree loaded via §5.4 ranges equals the
  same subtree decoded from a full load.
- **F-4 (corruption detection).** Any single-bit flip inside a payload or
  the header is detected by the corresponding CRC.
- **F-5 (skip-forward).** Files with unknown block types decode identically
  (for the known parts) to files without them.
- **F-6 (opaque rewrite).** Re-serializing a file with a reader ignorant of
  one dialect reproduces that dialect's subtrees bit-for-bit (0001 INV-7).
- **F-7 (index chain).** Walking header→index→(chain) yields a superset
  history; the newest index resolves every tree_id exactly once.

## 13. Open questions

- **Q1.** Source embedding: default is inline (flag bit 0) with Parquet
  files expected to externalize. Confirm during corpus-pipeline prototyping
  (B2) before freeze.
- **Q2.** CRC-32 vs xxHash64 for block payloads: CRC chosen for hardware
  acceleration and universality; revisit only if benchmarks show checksum
  cost above ~2% of decode.
- **Q3.** Compression: none in v1. If added, a per-block codec lives in
  `block_flags` and must preserve prefix stability (F-2) — likely
  whole-block codecs only.
- **Q4.** Index strategy: chained indexes grow one block per append batch.
  Acceptable for corpus writes (batched); may want a compacted final index
  for published datasets. Decide at freeze with B2 evidence.
- **Q5.** Node references (value tag 3) are same-tree in v1; cross-tree
  references (alignment links, 0001 §14.5) will need a file-level scope —
  deferred until that feature lands.

## References

- [0001 — Universal Abstract Syntax Tree](0001-universal-ast-specification.md)
- [Dialect registry](dialect-registry.md)
- Project development plan — corpus throughput targets, rkyv/serde split
