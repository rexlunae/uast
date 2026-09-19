# UAST Specification 0002 — Tree Serialization Requirements

| | |
|---|---|
| **Number** | 0002 |
| **Title** | Tree Serialization Requirements |
| **Status** | Draft — open for review |
| **Spec version** | 1.0.0-draft.1 |
| **Requires** | [0001](0001-universal-ast-specification.md) |
| **Obsoletes** | — |
| **Obsoleted by** | — |

## 0. Summary

This specification defines what it means to serialize universal ASTs
([0001](0001-universal-ast-specification.md)): which properties every
serialization must have, which two serialization paths the library
maintains, and a reference design for the scale path.

It deliberately does **not** fix bytes. The library's established
serialization is serde on derived implementations — every existing type
(`Uast`, `Document`, `Archive`, `Stream`, `Spoken`, the
language model) serializes this way, and the tree spine follows it. Serde
remains the default interchange for tooling, configs, tests, and small
corpora. What serde cannot give — training reads trees millions of times,
streams grow segment by segment, subtrees load without whole-file scans —
is the job of a purpose-built **scale format**. This spec fixes the
properties that format must have and sketches a reference design; the
exact layout (field widths, offsets, checksum algorithm) is pinned by the
reference implementation and its conformance tests, not by this document.

Design drivers for the scale path, in order:

1. **Reads dominate.** Decoding a subtree must be possible without reading
   the whole file; hot-path decoding approaches zero-copy.
2. **Appends are common.** Growing a serialized stream must not rewrite
   the bytes already written.
3. **No codegen.** A hand-rolled encoder/decoder stays reviewable and
   dependency-light; Cap'n Proto and FlatBuffers were considered and
   declined for v1 — their generic pointer machinery buys nothing for a
   layout we own.
4. **Corruption is detectable.** Ingestion must quarantine bad blocks
   without scanning the whole file.

## 1. The two paths

| | Serde (derived) | Scale format |
|---|---|---|
| Role | Default interchange: tooling, configs, tests, snapshots | Corpus storage, training input, wire streaming |
| Definition | Each type's `Serialize`/`Deserialize` impls | This specification + reference implementation |
| Properties | Structural fidelity to the Rust types | §3 properties |
| Evolution | Rust-semver (additive fields are breaking for bincode-style formats — documented per type) | §5 |

Both paths serialize the same semantic tree: converting between them must
be lossless (§3, F-1). Existing envelope types keep their serde behavior
unchanged; the spine types derive serde like everything else in this
crate.

## 2. Requirements carried over

Implements [0001 §11](0001-universal-ast-specification.md):

- **S-1** node types, attributes, child order, and spans are preserved
  exactly.
- **S-2** the dialect registry a tree was written against is referenced, so
  unknown-dialect handling (0001 §7.4) is decodable.
- **S-3** holes, barriers, and effect sets are preserved exactly.
- **S-4** appending a segment to a serialized stream does not rewrite the
  whole serialized tree.
- **S-5** a subtree can be loaded without loading the whole tree.

## 3. Scale-format properties (normative)

A serialization qualifies as the scale format when it satisfies:

- **P-1 (preservation).** A decode/encode round trip is the identity on
  trees: node types, attributes, child order, spans, holes, barriers, and
  effect sets survive exactly (0001 INV-1..INV-3 apply).
- **P-2 (append-only growth).** Writing a stream extension never modifies
  previously written bytes; a reader that saw only a prefix observes a
  consistent, shorter stream (0002 F-2 analog).
- **P-3 (subtree access).** A reader can load the subtree at a node without
  materializing sibling subtrees; subtree boundaries are computable from
  local data (the pre-order-extent property of 0001's layout).
- **P-4 (framing).** The format decomposes into self-delimiting,
  independently checksummed units, so corruption is localized and unknown
  units are skippable (forward compatibility, 0001 §7.4 at the container
  level).
- **P-5 (opaque preservation).** A reader/rewriter that does not understand
  a unit — unknown block kind, unknown attribute tag, unknown envelope
  variant — preserves it byte-for-byte on rewrite.
- **P-6 (streamability).** The framing works unchanged on a byte stream
  (file, socket, pipe): no format feature requires random access to write.
- **P-7 (versioning).** Files record the spec version they were written
  against (0001 §13) and the format's own version; additive evolution is
  possible without a major version (via P-4/P-5).

## 4. Reference design (informative)

The reference implementation in `uast-core` (a dedicated module, no
proc-macros, no serde in its hot path) is expected to take this shape —
the sketch fixes the *architecture*, the implementation pins the bytes:

---
```
file  = header, block*
header = magic, format version, spec version, registry reference
block = kind, length, checksum, payload
kind  = tree | stream-extension | container | index | padding | journal…

tree block     = pre-order node table (types, spans, subtree extents,
                 children, attribute references), attribute pool, source text
extension      = the same section shape, holding the appended segment
                 subtrees of one stream node
container      = envelope variant tag + opaque, checksummed envelope
                 metadata (archive entries, speakers — serde/serde-binary
                 is acceptable here; it is the cold path)
index          = tree id -> base block + extension chain, chained so
                 appends never rewrite an index
```
---

Key structural choices the sketch commits to (they are what make §3's
properties achievable):

- **Pre-order layout.** Nodes appear depth-first; each node records its
  subtree extent, so the subtree at node *i* is a contiguous node range
  (P-3 without pointer chasing).
- **Token text from spans.** Text is never stored per node; reconstruction
  concatenates spans over the embedded source text (0001 §5.4, INV-2).
- **Extension blocks.** Stream appends are new blocks referencing the
  target stream, replayed in order (P-2); the journal of 0004 §8 rides the
  same mechanism.
- **Per-block checksums.** Corruption is localized (P-4); the checksum
  choice is an implementation pin.
- **Chained index.** Multi-tree files resolve a tree id in one hop without
  scanning (S-5 at file scale).

Conformance tests in the implementation assert §3's properties directly
(F-1..F-7 below); the layout itself may evolve within a major version as
long as the tests hold.

## 5. Invariants (test requirements)

- **F-1 (round-trip identity).** decode(encode(tree)) is structurally
  equal to the tree, including attributes, spans, holes, barriers, effect
  sets, and unknown-dialect subtrees (0001 INV-3).
- **F-2 (append prefix stability).** Appending never modifies previously
  written bytes; prefix readers see a consistent shorter stream.
- **F-3 (subtree equivalence).** A subtree loaded in isolation equals the
  same subtree from a full load.
- **F-4 (corruption detection).** Corruption inside one framed unit is
  detected by that unit's checksum.
- **F-5 (skip-forward).** Files containing unknown units decode, for the
  known parts, identically to files without them.
- **F-6 (opaque rewrite).** Re-serializing with a reader ignorant of one
  dialect reproduces that dialect's subtrees bit-for-bit (0001 INV-7).
- **F-7 (index history).** The index resolves every tree id exactly once;
  walking the chain yields a superset history.
- **F-8 (serde correspondence).** The serde path and the scale path agree:
  a tree serialized through either and converted is structurally equal.

## 6. Implementation notes (non-normative)

- **Hot path.** Hand-rolled codec in a dedicated `uast-core` module;
  serde remains on every type for the cold path (the plan's rkyv-hot /
  serde-cold split; rkyv may back an in-memory cache behind a feature
  later, without touching this spec).
- **Parquet mapping (corpus).** A tree's serialized bytes are one binary
  column; parse-quality metadata are sibling columns; source text may ride
  inline or in a sibling column.
- **Throughput budget.** The corpus plan needs 10–100k docs/min/worker;
  criterion benches track full-tree decode, subtree materialization, stream
  append, and re-serialization against that budget.
- **Wire use.** The framing is the wire framing (P-6); no separate wire
  format.

## 7. Open questions

- **Q1.** Source text embedding: inline vs. external by default — decide
  during corpus-pipeline prototyping (B2) before freeze.
- **Q2.** Checksum choice (CRC-32 vs. xxHash-family): pin at
  implementation with bench evidence.
- **Q3.** Compression: none in v1; if added, per-unit codec selection must
  preserve P-2 (likely whole-unit codecs only).
- **Q4.** Index compaction for published datasets: decide with B2 evidence.
- **Q5.** Cross-tree references (alignment links, 0001 §14.5) need a
  file-level scope — deferred until that feature lands.

## References

- [0001 — Universal Abstract Syntax Tree](0001-universal-ast-specification.md), §5.4 (trivia/losslessness), §7.4 (dialect opacity), §11 (requirements S-1..S-5)
- [0004 — Stream node protocol](0004-stream-node-protocol.md), §8 (journal rides the extension mechanism)
- Project development plan — corpus throughput targets, rkyv/serde split
