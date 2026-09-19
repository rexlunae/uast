# UAST Specification 0004 — Stream Node Protocol

| | |
|---|---|
| **Number** | 0004 |
| **Title** | Stream Node Protocol |
| **Status** | Draft — open for review |
| **Spec version** | 1.0.0-draft.1 |
| **Requires** | [0001](0001-universal-ast-specification.md), [0002](0002-tree-serialization-format.md) |
| **Obsoletes** | — |
| **Obsoleted by** | — |

## 0. Summary

Spec 0001 fixes how a `Stream` node appears in a tree and what its
type-level effect vocabulary is. This specification fixes what a Stream
*does* when executed: the state machine of a stream execution, the
commitment semantics of barriers, the gating of environment effects, the
yield/resume contract, tool-call dispatch, and the journal that makes
execution replayable and checkpointable.

It defines the boundary between the **engine** (which owns the tree and the
execution state machine) and the **environment** (which grants effects and
executes them). Everything the environment can observe is a committed
prefix; nothing provisional ever leaks.

Decisions recorded here: 0001 Q3 is answered — `call` subsumes tool
dispatch; no separate tool class. Spec 0002's unit registry gains the
**journal** kind (§8), an additive assignment per 0002 §4/§5.

## 1. Definitions

- **Engine** — the component executing a stream: owns tree state, the
  cursor, commitment, revision within the provisional window, journaling,
  and checkpointing.
- **Environment** — everything outside the engine that effects interact
  with: the executor of `read`/`write`/`call`/`external`
  actions and the source of grants. A tool executor, a filesystem, a human
  operator channel are environments.
- **Segment** — a direct child of a `Stream` node (0001 §8.1): a
  `Barrier` or a value segment.
- **Phase** — a maximal run of value segments between barriers. Each phase
  is *opened* by the barrier immediately before its first segment (the
  stream start acts as an implicit gate declaring `pure`); that
  barrier is the phase's **gate**.
- **Attempt** — one execution of a stream (or of a continuation of it after
  rollback or resume), identified by an attempt id.
- **Committed prefix** — the longest prefix of segments through the last
  accepted barrier.
- **Provisional window** — segments after the committed prefix.

## 2. The boundary contract

- The engine **MUST** be able to decide, from the tree alone, which phases
  require which effects (0001 §8.2 type-level rule). Barrier attributes are
  the only effect declarations; the engine **MUST NOT** inspect token text.
- The environment **MUST NOT** observe any state that is not part of the
  committed prefix, except the effect interactions themselves (an executed
  action and its result), which §4.3 makes committed at execution.
- The environment **MUST** deliver results for executed actions and
  **MUST** persist nothing on the engine's behalf except what the action
  itself implies.
- All engine state needed to resume — committed prefix, cursor, journal —
  serializes through the scale format (0002 §8). There is no out-of-band
  execution state.

## 3. Execution state machine

A stream execution is a state machine over one attempt:

| State | Meaning |
|---|---|
| `Ready` | Attempt created; no segments produced by this attempt |
| `Running` | Producing or executing segments |
| `Suspended` | Stopped at a suspension point (§6); resumable |
| `Committed` | Final barrier accepted; terminal success |
| `Failed` | Terminal failure of the attempt; committed prefix retained |
| `RolledBack` | Provisional window discarded (§4.4); committed prefix retained |

- `Running` and `Suspended` transition freely; any number of
  suspensions may occur within an attempt.
- `RolledBack` is terminal for the attempt. A **retry** is a new attempt
  whose initial state is the shared committed prefix (fresh attempt id,
  fresh journal).
- A stream in a *finished tree* (0001 PR-2) **MUST** be in the
  `Committed` state.

## 4. Phases, barriers, effects, commitment

### 4.1 Effect gating (grant before execute)

- **R1 (phase effects).** A phase's effect class is the `effect`
  attribute of its gate; a phase whose gate is the implicit stream start, or
  whose gate has no `effect` attribute, has class `pure`. This
  matches 0001's aggregation rule: the stream's `effects` set is the
  union of its phases' classes.
- **R2 (grant).** The engine **MUST NOT** execute any segment of a phase of
  class E ≠ `pure` until the environment has granted E for that phase
  instance in that attempt. Reaching an ungranted gate is a suspension
  reason (§6.2).
- **R3 (grant granularity).** A grant covers exactly one phase instance in
  one attempt. Replaying a suspended phase from the journal (§8.3) does not
  consume a new grant; entering a new phase instance always does.

### 4.2 Commitment

- **R4 (acceptance).** A closing barrier is **accepted** by an engine policy
  decision once its phase's segments are produced and any required
  validations pass. Acceptance is the commitment act: the committed prefix
  extends through the accepted barrier. Which policies qualify is coherence
  semantics (spec 0003) — here, acceptance is a pluggable engine hook.
- **R5 (monotonicity).** Within an attempt, the committed prefix only
  grows.
- **R6 (provisional revision).** Coherence-driven revision (spec 0003)
  operates only within the provisional window. Committed segments are
  frozen: the copy-on-write machinery (0001 §4.1) **MUST NOT** expose
  revised views of them within the attempt.

### 4.3 Effect execution forces commitment

- **R7.** Executing an effect-ful action atomically extends the committed
  prefix through the executed segment and its gate. An irreversible
  interaction cannot live in a revisable window: the world may only ever
  observe committed prefixes (§2), so the moment the world is touched, the
  prefix the world observed becomes committed.
- Corollary: pure phases revise freely; a phase whose class is not
  `pure` commits at its first executed action.

### 4.4 Rollback

- **R8.** Rolling back an attempt discards exactly the provisional window
  (segments, cursor, uncommitted journal tail) and retains the committed
  prefix and its journal prefix. The discarded journal tail **MUST** be
  retained in the journal marked void (§8.4) rather than deleted, so replay
  history stays auditable.
- Rollback is an engine decision driven by revision outcomes (0003) or by
  environment signals (a tool reports failure, a human rejects).

## 5. Well-formed execution (runtime flow rules)

A stream execution is **flow-well-formed** when, in addition to 0001's tree
well-formedness:

- **SF-1.** Every executed effect-ful action belongs to a phase whose gate
  declares a class covering the action (`read`/`write`/
  `call`/`external`). The engine **MUST** refuse to execute
  otherwise (this is R2 restated at the action level).
- **SF-2.** A tool **result** segment is placed immediately after its
  request segment, in the same phase (§7).
- **SF-3.** A trailing `Hole` child marks the continuation point
  (0001 §9); the cursor may point at it; a finished stream has none.
- **SF-4.** — reserved for a future flow rule.

Barrier placement follows 0001 PR-4; stream children ordering is production
order (0002 §6 append semantics).

## 6. Yield and resume

### 6.1 The cursor

The resumable state of an attempt is the **cursor**:

---
```
cursor = (stream_node_id, produced_segment_count,
          open_hole_path, granted_classes, attempt_id)
```
---

Every field is derivable from the serialized tree prefix plus the journal —
there is no hidden engine state (§2). The **open-hole path** records, for
each enclosing repetition, whether its trailing hole is open (0001 §9), so a
resume can distinguish "continue the list" from "close the list".

### 6.2 Suspension reasons

The engine may suspend at any segment boundary (scheduling, backpressure),
and **MUST** suspend at:

| Reason | Condition |
|---|---|
| `await-grant` | cursor at an ungranted gate (R2) |
| `await-external` | an `external` action issued, human response pending (§7.2) |
| `await-call` | a `call` action issued, executor response pending (§7.1) |
| `checkpoint` | a boundary checkpoint was requested (§8.5) |

### 6.3 Resume

Resuming an attempt = load checkpoint (tree prefix + journal), validate
continuity (§8.3), restore cursor and granted classes, and re-enter
`Running`. Resume **MUST** be possible on a different engine instance;
the checkpoint is the whole contract.

## 7. Effect execution

### 7.1 Tool calls (`call` — answers 0001 Q3)

- A tool invocation is a value segment whose subtree root is a `Group`
  with `role` = `tool:invoke`, attributes `tool` (the
  executor's name for the tool) and `call_id` (unique within the
  attempt); its children are the argument subtrees.
- The result is a value segment immediately after it (SF-2): a `Group`
  with `role` = `tool:result`, attribute `call_id` matching,
  child = the returned value as a tree (a dialect subtree, or an `Error`
  node on failure).
- The **tree records resolved results**; the **journal records transport**
  (§8). Trees stay the single source of truth; replay can re-derive results
  from the journal without re-executing.
- Q3 decision: `call` subsumes tool dispatch. Tools are the common case
  of a call; no separate vocabulary class in v1. Integration with an
  external agent runtime (e.g. a Rust tool-executor process) is the
  environment's implementation detail behind the grant/execute/result
  contract above.

### 7.2 Human-in-the-loop (`external`)

- An `external` phase's segments represent prompts or artifacts for a
  human channel; the grant is the human's consent to proceed; the result is
  whatever the human channel returns, recorded like a tool result.
- Engines **SHOULD** expose review hooks at `await-external`
  suspensions: the committed prefix, the provisional window, and the pending
  action are all presentable from serialized state alone.

### 7.3 `read` and `write`

- `read` actions fetch from the environment without observable
  mutation; results are recorded as `tool:result`-shaped segments with
  the same journaling. Idempotence is the environment's contract to keep;
  replay (§8.3) uses journaled results and **MUST NOT** re-execute.
- `write` actions mutate the environment; the journal records the
  environment's durable acknowledgement. Replay after a crash consults the
  acknowledgement before deciding whether a write needs re-issuing
  (exactly-once is the environment's contract to expose; the journal makes
  it detectable).

## 8. Journal and checkpoints

### 8.1 Journal records

The journal is a sequence of framed **Journal units** in the scale format
(assigned into 0002's unit registry as the journal kind; the concrete
layout is pinned by the reference implementation, per 0002 §4). Each
journal unit groups records for one attempt and carries:

- «TB»attempt_id«TB» — which attempt the records belong to;
- «TB»seq«TB» — the sequence number of the unit's first record, gap-free
  across the attempt (§8.2).

Each record carries:

- «TB»record_type«TB» — one of **grant**, **result**, **void**;
- «TB»effect class«TB» — a term of 0001 §8.2's vocabulary;
- «TB»phase_index«TB» — the number of accepted barriers before the phase the
  record belongs to;
- a payload depending on the type: a **grant** carries nothing (the grant
  is the record); a **result** carries the environment's returned bytes
  with a format tag agreed per effect executor; a **void** carries nothing
  and marks prior records as discarded by rollback (R8).

Record payloads **MUST** be self-delimiting so a reader can always reach
the next record; recovery on corruption follows the framing rules of the
scale format (0002 P-4/P-5).

### 8.2 Journal ordering

Records are numbered by `seq` per attempt, gap-free, in execution
order. Grants and results interleave; every result has a preceding grant of
the same class and phase in the same attempt (invariant P-3).

### 8.3 Replay

Replay = rebuild cursor and results from (committed prefix, journal):

- Grants restore `granted_classes` per phase instance.
- Results are matched to request segments by `call_id` and phase; the
  engine **MUST NOT** re-execute an action whose result is journaled.
- A journal whose `seq` has gaps, or whose records reference phases
  beyond the serialized prefix, is corrupt (fail closed).

### 8.4 Void and audit

Rollback appends `void` records covering the discarded tail rather
than truncating (R8). Engines **SHOULD** compact voided prefixes only when
no audit consumer remains, and **MUST** compact by rewriting, never by
reordering history.

### 8.5 Checkpoints

A checkpoint = the scale-format serialization of the committed prefix plus
extensions produced so far (0002 §4), the journal units for the attempt,
and the cursor. Because both the tree layer (0002 F-2) and the journal are
append-only, checkpointing at any boundary is
writing a new suffix — and a checkpoint at a barrier boundary contains no
provisional state at all.

## 9. Reconciliation with existing `uast-core` types

| Existing | Target |
|---|---|
| `Stream { parts: Vec<Uast> }` | Gains barrier entries and per-phase effect declarations (0001 §8). `push` keeps its meaning: append a value segment. `iter` iterates segments in production order, barriers included. |
| `Spoken<Speaker, Uast>` | Unchanged: attribution is metadata (0001 §10). A stream's segments **MAY** be attributed individually by wrapping segments in `Spoken`. |
| Archive envelopes | A stream execution's checkpoints may be stored as archive entries; no protocol change. |

The protocol types (cursor, journal) arrive as new modules; existing public
behavior is preserved (additive, per the uast repo conventions).

## 10. Protocol invariants (test requirements)

- **P-1 (prefix visibility).** Every observable environment state corresponds
  to some committed prefix; no provisional segment reaches the environment
  except as part of an executed action (which commits by R7).
- **P-2 (replay determinism).** Same committed prefix + same journal ⇒
  identical restored cursor, grants, and results.
- **P-3 (grant before result).** Every result record has a preceding grant
  of the same class and phase, same attempt.
- **P-4 (commitment monotonicity).** The committed prefix grows only (R5);
  barrier acceptance and effect execution are its only causes.
- **P-5 (rollback precision).** After rollback, tree and journal equal their
  state at the last accepted barrier, plus void records.
- **P-6 (checkpoint round-trip).** Resuming from a checkpoint + journal
  satisfies P-2 against the original execution.
- **P-7 (serialization symmetry).** The committed prefix at any barrier
  boundary serializes to a scale-format file satisfying 0002 F-1/F-2 and
  0001 INV-1..INV-3.

## 11. Versioning

- Additive: new suspension reasons, new record types (with opaque
  preservation per 0002 §9), new grant semantics — minor revisions.
- Changing commitment semantics (R4–R7), the boundary contract (§2), or
  cursor derivation is a major revision.
- The journal unit kind is assigned here; 0002's unit registry gains the
  row at its next minor revision.

## 12. Open questions

- **Q1.** Grant capability tokens: v1 grants are per-phase-instance
  booleans in the journal. Should grants carry scoped capabilities (e.g.,
  "call: tool=X only")? Likely yes for `write`/`call` in
  production; deferred until a concrete executor demands it.
- **Q2.** Grant expiry/timeouts: none in v1. An expired grant is modeled as
  a failed action; revisit with real human-in-loop latencies.
- **Q3.** Large results: results are journaled inline; a blob-reference
  indirection (like 0002 Q5) may be needed for big reads. Decide with
  corpus/agent evidence.
- **Q4.** Nested streams: how do grants aggregate across nested
  `Stream` attempts? 0001's aggregation rule covers declared sets;
  runtime grant propagation is deferred.
- **Q5.** Cancellation mid-action: the v1 model assumes actions run to
  completion; a cancelled action is a failed attempt with the action's
  side-effects handled by the environment's own idempotency. Revisit when a
  non-cancellable-but-long executor exists.
- **Q6.** Should barrier acceptance support *conditional* commitment
  (accepted pending later validation)? Spec 0003's revision machinery is
  the natural owner; kept out of v1.

## References

- [0001 — Universal Abstract Syntax Tree](0001-universal-ast-specification.md), §8 (type-level surface), §9 (holes), §15 Q3
- [0002 — Tree Serialization Requirements](0002-tree-serialization-format.md), §4 (reference design), §5 F-2
- Spec 0003 (planned, first consumer) — coherence semantics; owns barrier-acceptance policy
- Project development plan — Workstreams C3/E3 (commitment barriers in the training loop; stream and agent execution)
