# UAST Specification 0001 — Universal Abstract Syntax Tree

| | |
|---|---|
| **Number** | 0001 |
| **Title** | Universal Abstract Syntax Tree (UAST) |
| **Status** | Draft — open for review |
| **Spec version** | 1.0.0-draft.4 |
| **Requires** | — |
| **Obsoletes** | — |
| **Obsoleted by** | — |

Companion specifications planned: 0002 (tree serialization format), 0004
(Stream node protocol). Coherence semantics (0003) is developed with the first
consumer and is out of scope here.

## 0. Summary

This specification defines the universal abstract syntax tree: a single tree
data model in which natural-language discourse, structured data (JSON in v1),
and source code (Python in v1) are represented with one node-type vocabulary,
one production grammar, and one extension mechanism (dialect inheritance).

The universal AST is the interchange and training format for consumers that
operate over heterogeneous structure — parsers, editors, analysis tools, and
tree-native language models. It is designed to be:

- **Lossless.** A tree built by a conforming parser preserves enough
  information to reconstruct the input exactly: text, order, whitespace,
  comments, and error regions.
- **Small at the core.** V1 fixes 42 node types. Everything else is a
  dialect extension.
- **Extensible without breakage.** New languages attach as dialects.
  Consumers that do not know a dialect must still round-trip its subtrees.
- **Effect-transparent.** Stream nodes carry their effects at the type level,
  so a consumer can decide scheduling and side-effect handling from the tree
  alone, without interpreting token text.

## 1. Goals and non-goals

### Goals

1. Define the node-type vocabulary, production rules, and dialect-inheritance
   rules that constitute the UAST ABI.
2. Fix the structural invariants that implementations and property tests must
   uphold.
3. Fix what a serialization format (spec 0002) must preserve.
4. Reconcile the tree model with the existing `uast-core` envelope types
   (`Uast`, `Document`, `Archive`, `Stream`, `Spoken`) as an
   additive layer.

### Non-goals

1. Serialization bytes, wire layout, and zero-copy strategies — spec 0002.
2. Coherence scores, revision policies, and critic semantics — developed with
   the first consumer, outside this specification.
3. The Stream *runtime protocol* (yield/resume scheduling, commitment
   barriers as operational semantics) — spec 0004. This specification fixes
   only how Stream appears in the tree and what its type-level effect
   vocabulary is.
4. Parser algorithms and error-recovery strategies. Conforming parsers may
   differ; the trees they emit may not.
5. Morphology, alignment across translations, and per-language deep grammar.
   These are post-v1 growth (§14).

## 2. Conventions

The key words **MUST**, **MUST NOT**, **SHOULD**, and **MAY** are to be
interpreted as described in RFC 2119.

- *Tree* — a finite, ordered, rooted structure of nodes.
- *Node* — one element of a tree, carrying a node type, attributes, and an
  ordered child list.
- *Span* — a half-open byte range `[start, end)` into the source text a tree
  was parsed from.
- *Trivia* — tokens that carry no structural meaning: whitespace and
  comments.
- *Dialect* — a named, versioned extension of the core node vocabulary.
- *Envelope* — an outer `uast` container type (`Uast` enum) that selects
  between tree kinds and carries out-of-band layers.

## 3. Model overview

UAST is layered:

---
```
┌─────────────────────────────────────────────────────────┐
│ Envelope: Uast enum (Empty | Document | Archive |       │
│ NaturalLanguage | Stream | Spoken | …Tree)              │
├─────────────────────────────────────────────────────────┤
│ Tree spine: universal node vocabulary (this spec)       │
├─────────────────────────────────────────────────────────┤
│ Annotation layers (out-of-band, span-addressed):        │
│ NaturalLanguageAnalysis, speaker attribution            │
├─────────────────────────────────────────────────────────┤
│ Source text (decoded; encodings are an outer layer)     │
└─────────────────────────────────────────────────────────┘
```

The tree spine is **additive** to the existing envelope model. Existing
public types and behavior are unchanged by this specification; the spine
arrives as new types (A1 implementation) and a new envelope variant. The
mapping in §10 defines how existing types correspond to spine concepts.

Every tree **MUST** have exactly one root node of type `Root`. A multi-root
document set (e.g., a file archive) is an envelope-level collection of trees;
it is not a tree with several roots.

## 4. Tree structure

### 4.1 Representation requirements

These constrain implementations; they are testable via the invariants in §12.

- **Arena allocation.** Nodes live in an arena; subtrees are addressed by
  stable node identifiers, not by recursive Rust types. Node identifiers
  **MUST** remain stable across copy-on-write revision of unrelated parts of
  the tree.
- **Copy-on-write revision.** Mutation **MUST** be expressible without
  mutating shared subtrees: revising one branch clones only the path to it.
  Consumers holding node identifiers into un-revised regions continue to see
  the pre-revision structure.
- **Ordered children.** Child order is significant and **MUST** be
  preserved by every operation, including serialization.
- **Spans.** Every node **MUST** carry the span of the source text it was
  parsed from. Spans **MUST** satisfy: a parent's span contains the union of
  its children's spans (§12, INV-4). Synthesized nodes (holes, barriers that
  are not in the source) carry an empty span.
- **Losslessness.** A conforming parser **MUST** produce a tree from which
  the original byte sequence can be reconstructed exactly: every byte of the
  source appears in exactly one token or trivia token, and child order plus
  spans reproduce the source order (§12, INV-2).

### 4.2 Node identity

A node's type is the pair **(dialect id, type id)** of small non-negative
integers (the reference implementation fixes their widths):

- Dialect `0` is the **core** vocabulary fixed by this specification
  (§5.2).
- Dialects `1–65535` are assigned from the registry (§7.3); the reference
  implementation stores a dialect id in 16 bits and a type id in 8. A
  dialect's type ids are private to that dialect.
- The pair is what serializes; the human-readable name (`py:FunctionDef`)
  is for tooling only.

### 4.3 Language identity

The `language` attribute names what a subtree is written in. `Root` carries
it for the whole tree, and any other node **MAY** carry it for its own
subtree: a node's *effective language* is its own `language`, or else that of
its nearest ancestor that has one, and `und` when no node on the path names
one. A nested `language` that differs from the effective language it inherits
opens an *embedded language*: CSS in HTML, a code fence in Markdown, SQL in a
Rust string, an English word in a German sentence. PR-6 (§6) constrains where
one may open. The attribute is text in one of two forms:

- **An artificial language** — programming, markup, data, configuration,
  query or notation — is written `code:<name>[@<version>]`: `code:lua`,
  `code:python@3.12`, `code:c++@23`. Names come from the registry (§7.3): a
  grammar that owns a dialect id is named by its registry row, and the
  registry also lists languages that have no dialect id and reach the spine
  through core types and `Group` roles. A version distinguishes grammars that
  differ (Python 2 and 3) and never changes the dialect.
- **A human language** — natural or constructed, spoken, signed or written —
  is written as its BCP 47 tag: `en-GB`, `ja-Hira`, `eo`, `art-x-dothraki`.

No BCP 47 tag begins with `code:`, so the two forms cannot be confused, and
registering a grammar never changes what an existing tag means: `lua` is
Luba-Lulua and `code:lua` is Lua.

For compatibility with trees written before this section, the eleven names
`rust`, `typescript`, `javascript`, `json`, `python`, `yaml`, `tsx`, `java`,
`ada`, `chat` and `gguf` **MAY** appear bare and are read as `code:<name>`.
That set is frozen. Writers **MUST** emit the prefixed form. A human tag spelled
like one of those eleven (Adangme, `ada`) is written `natural:<tag>`.

### 4.4 Byte order

The `byte_order` attribute states the order in which a subtree's multi-byte
values are stored: the text `little` or `big`, and nothing else. Like
`language` it is inherited: a node's *effective byte order* is its own
`byte_order`, or else that of its nearest ancestor that has one, and *none*
when no node on the path states one.

It is stated **only where it changes meaning**. A format that fixes its order
(x86 machine code, an IP header, a GGUF file) does not repeat it on its
nodes; the order is part of what the dialect is. A writer **MUST** state it
on the node an order governs when the content allows more than one order and
this one was chosen or declared: a program for a bi-endian instruction set
(MIPS, PowerPC, Arm), an ELF file (from `EI_DATA`), a capture file whose magic
says which order it was written in. A nested `byte_order` that differs from
the inherited one marks a subtree written in the other order. A writer
**SHOULD NOT** state an order that equals the one the format fixes, and
**MUST NOT** state one on content that has no byte order (text).

Readers that swap bytes do so at this boundary: the tree records the order the
bytes are in, and a value read through it means the same whatever order the
reading machine uses.

Attributes are a finite, ordered list of key–value pairs with string keys and
values drawn from a small set (see §5.3). Attribute keys and value shapes are
part of this ABI.

## 5. Node type system

### 5.1 Categories

Core node types fall into five categories:

| Category | Purpose |
|---|---|
| **Structural** | The spine: root, grouping, tokens, holes, error regions |
| **Discourse** | English document and discourse structure (v1 seed) |
| **Data** | Structured data: JSON (v1 seed) |
| **Code** | Source code: Python (v1 seed) |
| **Stream** | Effect-carrying sequential nodes (type-level only; protocol in 0004) |

The v1 core deliberately contains three seed families. A future major version
MAY promote or regroup families; until then "core" means exactly the set in
§5.2.

### 5.2 Core node-type table (v1 — 42 types)

Children constraints use: `T+` one or more, `T*` zero or more, `a | b`
alternation, `[T]` optional, `⟨any⟩` any node. All interior nodes may
interleave trivia tokens with their children (§5.4).

**Structural (0x00–0x0F)**

| Id | Name | Children | Attributes |
|---|---|---|---|
| 0x00 | `Root` | exactly 1 body node | `language` (default `und`) |
| 0x01 | `Group` | ⟨any⟩* | `role` (free tag; dialects declare their roles) |
| 0x02 | `Token` | — (leaf) | `kind`: `word` \| `number` \| `symbol` \| `whitespace` \| `comment` \| `other` |
| 0x03 | `Hole` | — (leaf) | `expect` (node type or category; optional) |
| 0x04 | `Error` | ⟨any⟩* (recovered) | `message` (optional) |

**Discourse — English seed (0x10–0x1F)**

| Id | Name | Children | Attributes |
|---|---|---|---|
| 0x10 | `Discourse` | (`Heading` \| `Paragraph` \| `Stanza` \| `List` \| `Quotation` \| `Error`)* | `title` (optional) |
| 0x11 | `Heading` | `Sentence`+ | `level` (1–6) |
| 0x12 | `Paragraph` | `Sentence`+ | — |
| 0x13 | `Sentence` | (`Clause` \| `Phrase` \| `Token` \| `DiscourseMarker` \| `Emphasis`)* | — |
| 0x14 | `Clause` | (`Phrase` \| `Clause` \| `Token`)* | `kind`: `main` \| `subordinate` \| `relative` (optional) |
| 0x15 | `Phrase` | (`Phrase` \| `Token`)* | `kind`: `np` \| `vp` \| `pp` \| `adjp` \| `advp` |
| 0x16 | `DiscourseMarker` | — (leaf; token-backed) | `relation`: `elaboration` \| `contrast` \| `cause` \| `temporal` \| `other` |
| 0x17 | `List` | `ListItem`+ | `ordered` (bool) |
| 0x18 | `ListItem` | (`Sentence` \| `Paragraph` \| `List`)+ | `marker` (optional) |
| 0x19 | `Quotation` | `Paragraph`+ | `kind`: `inline` \| `block` |
| 0x1A | `Definition` | `Sentence`+ | `term` (string) |
| 0x1B | `Emphasis` | `Sentence`-fragment content* | `kind`: `strong` \| `weak` |
| 0x1C | `Line` | (`Clause` \| `Phrase` \| `Token` \| `Emphasis`)* | — |
| 0x1D | `Stanza` | (`Line` \| `Token`)* | — |

A `Clause`'s `kind` is optional. It states the grammatical role an analysis
has established, and an unanalysed clause does not have one yet: the
discourse reader emits clauses with no `kind`, because position and
punctuation do not decide whether a clause is main, subordinate or
relative, and guessing would put a claim in the tree that nothing
supports. A consumer that needs the role must supply an analysis.

`Line` and `Stanza` carry line-structured text -- verse, song, and any text
whose line breaks are content rather than whitespace. In that reading a
`Stanza` stands where a `Paragraph` would and a `Line` where a `Sentence`
would, and the innermost unit is a `Clause` rather than a `Sentence`,
because a verse line is often a deliberate fragment and calling a fragment
a sentence would report a parse failure that never happened. Which reading
applies is recorded on the root as `form`: `Prose` (the default) or
`Verse`. Reading a text in the wrong form is lossless either way -- the
tokens still tile the source -- so the form is a statement about structure,
not about content.

**Data — JSON seed (0x20–0x2F)**

| Id | Name | Children | Attributes |
|---|---|---|---|
| 0x20 | `Object` | `Member`* | — |
| 0x21 | `Member` | 1 `String` key, 1 value node | — |
| 0x22 | `Array` | value* | — |
| 0x23 | `String` | — (leaf; token-backed) | — |
| 0x24 | `Number` | — (leaf) | — |
| 0x25 | `Boolean` | — (leaf) | `value` |
| 0x26 | `Null` | — (leaf) | — |

Array/object *value* positions accept any data value node, a `Hole`, or an
`Error`.

**Code — Python seed (0x30–0x3F)**

| Id | Name | Children | Attributes |
|---|---|---|---|
| 0x30 | `Module` | (`Block` \| `FunctionDef` \| `ClassDef` \| `Assignment` \| `ExpressionStatement` \| `Import`)* | — |
| 0x31 | `FunctionDef` | `Decorator`*, `Parameter`*, `Block` | `name`, `async` (bool) |
| 0x32 | `ClassDef` | `Decorator`*, `Block` | `name` |
| 0x33 | `Block` | statement* | — |
| 0x34 | `Decorator` | 1 expression node | — |
| 0x35 | `Parameter` | — | `name`, `kind`: `positional` \| `keyword` \| `vararg` \| `kwarg`, `default` (optional) |
| 0x36 | `Assignment` | 1+ target expressions, 1 value expression | — |
| 0x37 | `Call` | 1 callee expression, `Argument`* | — |
| 0x38 | `Name` | — (leaf) | `identifier` |
| 0x39 | `Literal` | — (leaf) | `kind`: `string` \| `number` \| `boolean` \| `none` |
| 0x3A | `ExpressionStatement` | 1 expression | — |
| 0x3B | `Return` | [1 expression] | — |
| 0x3C | `If` | 1 condition expression, `Block`, [`If` \| `Block`] (else) | — |
| 0x3D | `Loop` | 1+ header expressions, `Block` | `kind`: `for` \| `while` |
| 0x3E | `Import` | — | `module`, `names` (optional), `kind`: `module` \| `from` |
| 0x3F | `Argument` | 1 expression | `keyword` (optional) |

*Generic expressions:* Python's operator expressions are represented with
`Group` nodes with `role` set to the operator (e.g. `role` = `binop:+`)
pending v1 feedback (§15, Q5). This keeps the core table small; a future
minor version MAY promote frequent operator groups to named types
**additively**.

The operator roles are a closed vocabulary inside the otherwise free
`role` tag:

| `role` | Operands expected | Operators |
|---|---|---|
| `binop:OP` | 2 | `+` `-` `*` `/` `//` `%` `**` `@` `<<` `>>` `&` `\|` `^` `and` `or` `==` `!=` `<` `<=` `>` `>=` `in` `not in` `is` `is not` |
| `unop:OP` | 1 | `-` `+` `~` `not` |
| `paren` | 1 | a parenthesized expression |

The operand counts say what an operator group means and what a consumer
such as `uast-rustgen` requires when it lowers one; they are not a
production rule. `Group` keeps the arity of the generic table above, so
tree validation does not check them, and a consumer that relies on a count
checks it and reports a malformed group itself.

A reader also accepts `binop:&&`, `binop:\|\|` and `unop:!` for `and`, `or`
and `not`, and `parenthesized` or `parenthesized_expression` (a grammar's
node kind) for `paren`; a writer emits the spellings in the table. Any
other `role` is a dialect's own tag. In `uast-core` the vocabulary is
`GroupRole` (`Binary(BinaryOperator)`, `Unary(UnaryOperator)`, `Paren`,
`Other(String)`), read with `Node::group_role` and written with
`role_group`; `group` writes a dialect's tag as given.

**Stream and special (0xF0–0xFF)**

| Id | Name | Children | Attributes |
|---|---|---|---|
| 0xF0 | `Stream` | segment* (§8) | `effects` (§8.2), `language` (optional) |
| 0xF1 | `Barrier` | ⟨any⟩* | `effect` (optional; the class this barrier gates) |

A `Stream` node's `language` attribute names the dialect whose
production rules govern its segments, so a stream can mix languages without
ambiguity.

### 5.3 Attributes

- Attribute values are one of: string, boolean, integer, or a reference to
  another node identifier (for links such as coreference, reserved — not
  populated in v1).
- Attribute lists are ordered by key; duplicate keys within one node are
  ill-formed.
- Attributes **MUST NOT** carry structure. Anything structural is a child
  node. (This keeps serialization flat and revision uniform.)
- Keys are text in the tree and on the wire, and the key set is open: a
  dialect adds keys of its own. The keys this specification defines
  (`language`, `byte_order`, the attributes of the tables in §5.2, `effects`,
  `effect` and `expect`) and the ones the reference implementation reads on
  core and math nodes (`position`, `syntax_kind`, `syntax_field`,
  `syntax_named`, `type`, `returns`, `text`) are `AttributeKey` in
  `uast-core`, and code names them through it rather than by spelling.

### 5.4 Trivia and losslessness

- `Token` nodes with `kind` = `whitespace` or `comment` are trivia.
  `Token` nodes of other kinds that carry a construct's fixed syntax
  (punctuation such as JSON's `{`, `:` and `,`, or keywords) are *syntax
  tokens*.
- Interior nodes **MAY** interleave trivia and syntax tokens anywhere among
  their children. Every such token **MUST** appear exactly once in the tree,
  under the innermost node whose span contains it.
- The child constraints of §5.2 and §6 apply to a node's *structural*
  children, which are its non-`Token` children. `Token` children are not
  counted and are not type-checked by those constraints. For example, a
  `Member` is 1 `String` key and 1 value plus any tokens between them, and
  an `Object` holds `Member`s plus its braces, commas and whitespace.
- Reconstructing the source = concatenating all token texts in a
  pre-order, left-to-right walk (§12, INV-2). Implementations **SHOULD**
  derive token text from spans rather than storing copies.

## 6. Production rules

The child constraints in §5.2 are the production rules. Beyond them:

- **PR-1 (single root).** Exactly one `Root`; it has exactly one body child
  (its only child, or else its single non-`Token` child, any other children
  being tokens outside the body's span per §5.4) whose type matches the `language` attribute's expected root type
  (`Discourse` for `en`, `Object`/`Array` for `code:json`, `Module` for
  `code:python`).
- **PR-2 (no orphan holes).** A `Hole` occupies a child position. A tree in
  a *finished* state **MUST** contain no holes; a tree in a *generating*
  state **MAY** (§9).
- **PR-3 (error containment).** An `Error` node **MUST NOT** be nested in
  another `Error` node.
- **PR-4 (barrier placement).** A `Barrier` **MUST** be a direct child of a
  `Stream` node. Barriers **MUST NOT** appear elsewhere.
- **PR-5 (dialect opacity).** A node whose dialect is unknown to a consumer
  is treated as `Group` with the node's original type preserved in its
  attributes for round-tripping (§7.4).

- **PR-6 (embedded languages).** A node other than `Root` or `Stream`
  whose `language` differs from the effective language it inherits (§4.3) is
  the body of the embedded language, so it **MUST** have the type PR-1 would
  require of a root body in that language (`Object`/`Array` for `code:json`,
  `Module` for `code:python`). A human language fixes no shape below the root,
  because people switch languages within a sentence as readily as between
  paragraphs. Restating the inherited language opens nothing. A `Stream`'s
  `language` governs its segments (§5.2), not the `Stream` itself.

A tree satisfying all child constraints and PR-1..PR-6 is **well-formed**.

### 6.1 Reading a rule before a node closes

`Tree::production(id)` returns the node's rule as an `Arity` — a least and an
optional most, counted over structural children — so a producer that builds a
tree one action at a time can ask what a node may still accept instead of
learning after the fact that the closed node broke a rule.

- The rule is read from the node's own type and attributes, so it is known
  the moment the node opens. `None` means the type has no arity rule, or the
  rule is read from an attribute the node does not carry yet (a math `Script`
  before its `position`).
- An `Arity` may carry a **stride**: a rule that admits a count and then
  every *n*th count above it. A `Prescript` is a base and whole pairs of
  scripts, so it is `at_least_every(3, 2)` — three, five, seven — and never
  four. The stride gates *closing*, not growth: at three children a
  `Prescript` must still accept a fourth on its way to a legal five.
- A node whose attributes name a rule it cannot have is not "unknown": a
  script carrying a limit's `position` is rejected by `check`, and
  `production` reports `InvalidProductionAttribute` rather than `None`.
  `None` is reserved for a rule that is genuinely not determined yet.
- A math leaf (an identifier, number, operator, text or space) is a leaf
  exactly as a core leaf type is: its spelling is its span, so it takes no
  children at all.
- **AG-1 (agreement).** For every node, closing it at a count
  `production(id)` admits passes `check`'s arity test, and closing it at any
  other count fails it. The agreement test walks every core family and every
  math kind at every count 0–6, so a rule that a contiguous count cannot
  express is a failing test rather than a latent disagreement. Child *types*
  (`Member` keys, `Object` members, a trailing `Block`, a `Fenced`'s fences)
  are not arities and remain `check`'s concern alone.

## 7. Dialect inheritance

### 7.1 What a dialect may do

A dialect (e.g., `rust`, `typescript`, `yaml`, Spanish):

1. **Adds** node types in its own id space (§7.2).
2. **Specializes** core categories by declaring, in its registration
   metadata, that a dialect type *is-a* core type (e.g., `rust:MatchExpr`
   specializes expression-hood). Specialization affects what production
   rules accept in a position: a position expecting "any expression" accepts
   anything declared to specialize expression-hood.
3. **Narrows** inherited production rules (e.g., `rust` requires `Block`
   bodies on `rust:FnDef`).

### 7.2 What a dialect MUST NOT do

1. Redefine, shadow, or remove core types or their semantics.
2. Reuse a (dialect, type) pair already assigned in the registry.
3. Assign itself a dialect id (§7.3).

### 7.3 Dialect registry

Dialect ids are assigned by this repository, first come first served, recorded
in `docs/specs/dialect-registry.md`. V1 assignments:

| Id | Dialect | Status |
|---|---|---|
| 0 | core (this spec) | frozen at spec freeze |
| 1 | rust | reserved (parser exists in-repo) |
| 2 | typescript | reserved (parser exists in-repo) |
| 3 | javascript | reserved (parser exists in-repo) |

Each dialect record carries: id, name, spec reference or grammar, contact,
and its specialization declarations.

### 7.4 Forward compatibility

Consumers **MUST** preserve subtrees whose dialect they do not implement:
store them as opaque `Group` nodes tagged with the original (dialect, type)
pair and original attributes. A consumer that reads and rewrites a tree
without understanding a dialect **MUST NOT** drop or reorder that dialect's
subtrees. This rule is what lets uast grow language-by-language without
coordinated upgrades.

## 8. Stream nodes and type-level effects

The full runtime protocol is spec 0004. This section fixes the tree-level
surface.

### 8.1 Structure

A `Stream` node is an ordered sequence of *segments*. A segment is either a
`Barrier` node or an ordinary node (often a dialect subtree). Segments
record production order: a stream grown incrementally appends segments, and
its serialized form is append-only-friendly (spec 0002 requirement S-4).

### 8.2 Effect vocabulary (v1, closed)

`Stream.effects` is a set drawn from:

| Effect | Meaning |
|---|---|
| `pure` | Produces structure only; no environment interaction |
| `read` | Reads from the environment; no observable mutation |
| `write` | Mutates the environment |
| `call` | Invokes a tool or function with observable behavior |
| `external` | Interaction outside the modeled environment (human, network) |

- Effect declarations are **type-level**: a consumer computing scheduling or
  safety decisions **MUST NOT** need to inspect token text.
- A `Barrier`'s optional `effect` attribute declares the effect class it
  gates. A barrier with no `effect` is a plain commitment marker.
- **Aggregation rule.** The effect set of a `Stream` is the union of the
  effect classes declared by its segments (a segment without a declaration
  contributes `pure`). Nested `Stream` nodes contribute their aggregated
  sets to their parent.

## 9. Continuation holes

`Hole` (0x03) is the mechanism that lets a tree represent an unfinished,
indefinitely extendable structure — the property tree-native generation
relies on.

- A `Hole` occupies one child position and carries an optional `expect`
  attribute naming the node type or category that may fill it.
- **Filling** replaces the `Hole` node with a subtree satisfying `expect`
  (one hole fills with exactly one subtree).
- **Closing** is filling's degenerate case for repetition positions: closing
  the trailing hole of a repetition ends the repetition.
- Well-formedness during generation: any number of holes **MAY** be open in
  sibling positions (they are independent); PR-2 governs finished trees.
- The revision machinery (§4.1 copy-on-write) is what makes filling cheap:
  filling a deep hole clones only the path to it.

## 10. Mapping to existing `uast-core` types

This specification is additive. The table defines correspondence; the A1
implementation introduces the spine without changing existing public
behavior.

| Existing type | Spec correspondence |
|---|---|
| `Uast` (enum) | Envelope. Gains a variant carrying a spine `Root` tree; existing variants unchanged. |
| `Document` / `Line` | The text seed family: a parsed `Discourse` tree at line granularity. Lines become `Paragraph`-level grouping; the flat `Document` remains valid as an envelope-level representation. |
| `Fragment` (`Word`/`Number`/`Whitespace`/`Symbol`) | `Token.kind` values `word`/`number`/`whitespace`/`symbol`. `comment` and `other` extend the vocabulary. |
| `AttributeKey`, `AttributeName` | The attribute keys of §5.3. `AttributeKey` is the closed set of core keys, spelled once by `as_str` and parsed by `parse`; `AttributeName` is what a key lookup accepts (a core key, a dialect's own key type, or the key text), so `Node::attribute(AttributeKey::Kind)` and `Node::attribute("vertex_count")` read the same stored text. `AttributeKey::Role.text(..)` and `.flag(..)` build the `(key, value)` pair a node holds. |
| `TokenKind`, `LiteralKind`, `LoopKind`, `ParameterKind` | The closed `kind` vocabularies of `Token`, `Literal`, `Loop` and `Parameter` (§5.2). The attribute is text in the tree and on the wire; code reads it through these types (`Node::token_kind`, `Node::literal_kind`, `Node::loop_kind`, or the type's `parse`) and writes it with their `as_str`. |
| `Archive` | Envelope-level collection of trees (one per entry) with entry metadata; not part of the spine. |
| `NaturalLanguageAnalysis` | Annotation layer: span-addressed lexical/character/component data attached to a `Discourse` tree; not spine nodes in v1. |
| `DependencyAnalysis` | Annotation layer: the Universal Dependencies analysis of one `Sentence` (syntactic words with UPOS, features, head and relation; multiword tokens), aligned to the text by byte spans. A syntactic word need not be a contiguous substring (*zum* is *zu dem*), so it cannot be a spine node under INV-2. |
| `Stream` (uast-core) | Prototype of the `Stream` node (§8). Spec 0004 will reconcile the concrete `Vec<Uast>` shape with segments and barriers. |
| `Spoken<Speaker, Uast>` | Attribution metadata (speaker monad). Remains an envelope-level wrapper; attribution is not a spine node. |
| `Encoded` / `Encoding` | Unchanged outer layer: decoding happens before parsing; trees see decoded text with byte spans. |

## 11. Serialization

Serialization is serde on derived implementations, in standard formats as
circumstances demand; spec 0002 records the decision and its guarantees.
This specification adds no serialization machinery of its own — the
relevant obligations are the round-trip invariants below (INV-3, INV-7,
INV-8), which hold for every format a consumer chooses.

## 12. Invariants (property-test requirements)

Implementations **MUST** uphold, and the test suite **MUST** check:

- **INV-1 (well-formedness).** Every tree satisfies §6. Every legal mutation
  (fill, close, insert, revise) yields a well-formed tree.
- **INV-2 (lossless reconstruction).** Pre-order concatenation of token texts
  reproduces the source bytes exactly, for every conforming parser.
- **INV-3 (serialization round-trip).** Serialize → deserialize → serialize is
  the identity; structural equality survives the round trip, including
  unknown-dialect subtrees.
- **INV-4 (span containment).** `parent.span ⊇ union(child.spans)` for
  every parsed node; synthesized nodes (holes, barriers) carry an empty span
  and are exempt.
- **INV-5 (hole discipline).** Filling a hole removes exactly that hole;
  closing terminates; no operation resurrects a closed hole.
- **INV-6 (revision isolation).** After a copy-on-write revision of node
  *n*, identifiers in unrevised regions still resolve to their pre-revision
  subtrees.
- **INV-7 (dialect opacity).** Read → rewrite → write with a consumer
  ignorant of dialect *d* preserves all *d*-subtrees bit-for-bit after
  re-serialization.
- **INV-8 (attribution independence).** Annotation layers (§10) never affect
  structural equality of spines.

## 13. Versioning and stability

- This document is versioned as a semver: `1.0.0-draft.N` until freeze;
  `1.0.0` at freeze.
- **Freeze criteria** for 1.0.0: (a) reference parsers round-trip English,
  JSON, and Python corpora losslessly (INV-2); (b) the property suite of §12
  is green on the reference implementation; (c) specs 0002 and 0004 are
  consistent with this document; (d) the seed node table survives one
  external review pass without structural change.
- **Additive changes** (new node types, new attributes, new dialect
  registry entries) are minor versions. **Breaking changes** (removing or
  re-semantics-ing types, changing child constraints, changing the identity
  scheme) are major versions.
- Implementations advertise the spec version they implement. Serialized
  trees carry no header of their own; consumers that need version stamps
  wrap payloads in their own envelope structs (0002 §3).

## 14. Growth path (documented, not built)

Post-v1 additions, in anticipated order:

1. **Dialect grammars** for rust, typescript, javascript — parsers already
   exist in this repository; dialect registration is the remaining work.
2. **More data dialects** — YAML, TOML.
3. **More natural languages** — new dialects specializing the discourse
   family; the discourse seed stays language-agnostic where possible.
4. **Morphology layer** — annotation-layer extension below word level,
   building on the existing character/component model.
5. **Alignment links** — node-reference attributes for cross-tree alignment
   (translation pairs, paraphrase pairs).
6. **Operator promotion** — frequent `Group`-encoded expressions promoted to
   named types, additively (§5.2 Code note).

## 15. Open questions

- **Q1.** Morphology: spine nodes below word level, or annotation-only? The
  draft proposes annotation-only for v1 (§10), revisiting when the natural
  language dialects land.
- **Q2.** Inline formatting (`Emphasis`) — spine (as drafted) or annotation?
  Drafted as spine because block structure interacts with it.
- **Q3.** Effect vocabulary: does `call` subsume all tool dispatch, or is a
  distinct `tool` class needed? Decided finally in spec 0004.
- **Q4.** Spans: byte offsets only (as drafted), or a secondary (line, column)
  projection? Draft keeps byte offsets primary; projections are derived.
- **Q5.** Python operator expressions: `Group`-encoded (as drafted) or
  promoted to named types in 1.0.0? Prefer feedback from parser
  implementation before freezing.
- **Q6.** Hole cardinality: are per-position `expect` types enough, or do
  parallel generation scenarios need named hole groups? Defer to consumer
  experience.

## References

- Project development plan — design-freeze rationale, milestone schedule.
- `docs/specs/dialect-registry.md` — dialect id assignments.
- Spec 0002 — serialization (serde, standard formats).
- Spec 0004 (planned) — Stream node protocol.
