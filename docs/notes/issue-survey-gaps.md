Two gaps from the checkpoint survey (`docs/notes/2026-11-03-checkpoint-representation-gaps.md`)
are still open, and neither is a disk issue.

## 1. A safetensors checkpoint is still N trees

The GGUF side closed this with `GgufSet`: a `Set` node over one `Model` per shard,
so a tensor's shard is the model it sits under. The safetensors side has the same
shape and one extra fact: `model.safetensors.index.json` says which shard holds
which weight.

That index is JSON, which `uast-json` (dialect `4`) already parses, so the join is a
**check** rather than a guess:

```rust
pub struct SafetensorsIndex { pub total_bytes: Option<u64>, pub weight_map: Vec<(String, String)> }
```

Acceptance: a 35-shard directory reads as one tree; every name in the index is found
in the shard it names; an index naming a shard that is absent is refused, not
ignored; a shard holding a tensor the index does not name is reported.

## 2. Nothing records that the two tokenizers are one fact

Every checkpoint ships its tokenizer twice — `tokenizer.json` and the
`tokenizer.ggml.*` keys — and nothing says they agree. `AGENTS.md` calls a second
representation of one fact a defect even when both agree; here we cannot even record
that they do.

The smallest honest version is not a node but a *check*: a function taking the two
trees (a JSON tree and a GGUF tree) and reporting the differences — vocabulary size,
merge count, added tokens, and the first index that differs.

Acceptance: the two real tokenizers on this box compare equal; an edited vocabulary
entry is reported with its index rather than as "different"; the check needs no new
node type or attribute.
