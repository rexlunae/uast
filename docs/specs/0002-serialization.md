# UAST Specification 0002 — Serialization

| | |
|---|---|
| **Number** | 0002 |
| **Title** | Serialization |
| **Status** | Draft — open for review |
| **Spec version** | 1.0.0-draft.1 |
| **Requires** | [0001](0001-universal-ast-specification.md) |
| **Obsoletes** | — |
| **Obsoleted by** | — |

## 0. Summary

Trees serialize with **serde**, like every other type in this library.
Standard formats — JSON for interoperability and debugging, MessagePack
for compactness — are applied as circumstances demand. There is no
uast-defined binary disk format, no wire format, and no custom framing:
consumers embed serialized trees in whatever transport suits them, and the
corpus pipeline (a downstream concern) puts serialized trees into its own
storage shapes.

This document records that decision and the guarantees serialization must
keep; it defines no bytes.

## 1. What serializes

- Every tree-spine type ([0001](0001-universal-ast-specification.md):
  trees, nodes, node types, spans, attributes, token kinds, effects)
  derives `Serialize` and `Deserialize`, following the crate's
  established pattern.
- Envelope types (`Uast` and its variants) serialize as they already
  do; the spine arrives as new variants/types alongside them (0001 §10).
- The coherence ledger (spec 0003) is out-of-band data owned by the
  consumer; when persisted at all, it serializes with serde too.

## 2. Guarantees

A round trip through any standard serde format **MUST** satisfy:

- **G-1 (structural identity).** Serialize → deserialize reproduces the
  tree exactly: node types, attributes, child order, spans, holes,
  barriers, and effect sets (0001 INV-3).
- **G-2 (dialect opacity survives).** Subtrees whose dialect a consumer
  does not implement round-trip unchanged (0001 §7.4, INV-7). In serde
  terms this is a property of the type model — dialect-tagged opaque
  nodes are ordinary data — and the test suite must exercise it.
- **G-3 (annotation independence).** Serialization never carries
  annotation layers inside the spine (0001 INV-8).

## 3. Format evolution

Rust-side evolution follows normal serde practice:

- Adding an enum variant or renaming a field is a breaking change for
  existing serialized data; the crate versions such changes through its
  own semver, and consumers pin versions as with any library.
- Format choice (JSON, MessagePack, …) belongs to the caller; the library
  provides the types, not format policy.
- If a consumer someday needs a self-describing version stamp inside a
  payload, it wraps the tree in its own envelope struct — the library does
  not reserve a header.

## 4. Testing

- Round-trip tests (JSON at minimum) exist for every spine type, next to
  the type per crate convention.
- The property suite checks G-1..G-3 with randomized trees (0001 §12's
  INV-3/INV-7 instantiated over serde).

## References

- [0001 — Universal Abstract Syntax Tree](0001-universal-ast-specification.md), §10 (envelope mapping), §12 (INV-3, INV-7, INV-8)
- [0004 — Stream node protocol](0004-stream-node-protocol.md), §8 (journal: serde-recorded, semantically specified)
- Project development plan — corpus storage remains a downstream concern
