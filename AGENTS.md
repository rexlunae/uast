# AGENTS.md

## Translation principles

These come from the project owner. They bind every pass in `uast-semantic`
and `uast-rustgen` and every frontend that feeds them. The specifications in
`docs/specs/` say how each capability is built; these say what the work is
for. When a design or a review is unsure which way to go, it goes this way.

1. **Equivalent semantic translation, not call-for-call shadowing of the
   input.** In the owner's words: "We're doing equivalent semantic
   translation, not literal call for call shadowing of the input." What has
   to match is what the program does. The source's calls, signatures,
   parameter lists and statement shapes are not kept for their own sake: a
   call need not stay a call, and a parameter need not stay a parameter.
   The output is what a Rust programmer would write for the same behavior.
2. **A parameter the Rust types make redundant is removed.** C passes a
   count (`size_t n`) beside a pointer because the pointer carries none.
   Once the pointer is a slice, a `Vec` or text, a count that only repeats
   the length the value already has is detected and removed, at the
   definition and at every call: `fn copy(dst: &mut [u8], src: &[u8])`, not
   `fn copy(dst: &mut [u8], src: &[u8], n: usize)`.
3. **A library call becomes a basic language feature where the two mean
   the same.** Calls that copy, move, fill or compare a counted amount of
   data (`memcpy`, `memmove`, `memset`, `memcmp` and their kin in any
   language) become Rust's own operations on values, arrays and slices:
   assignment, `copy_from_slice`, `copy_within`, `fill`, `==`. Those need no
   foreign call, and the compiler can turn them into SSE, NEON or other
   vector instructions. A call stays a call only where no such form is
   equivalent.
4. **Equivalence is shown, never guessed.** The translation is a
   deterministic compiler. No model takes part, and nothing is decided by
   how a name is spelled (`n`, `len` and `count` mean nothing). A rewrite
   that cannot be shown to keep every behavior the source defined is
   declined with a recorded reason and the construct is left as stated; a
   program that cannot be translated at all is an error.
5. **The semantic layer is for all languages.** Intents and analyses in
   `uast-semantic` are language-neutral. A frontend states facts about its
   program and does not carry its language's spellings into the layer, so
   that what is built for C serves every other frontend.
6. **What the source relied on survives.** Code written to run in constant
   time stays constant-time: a comparison built not to exit early does not
   become `==`. A name from outside the translated program stays a name,
   and system headers are not read.
7. **No built-in caps.** There is no fixed limit on size, count or depth.
   A limit exists only as a flag someone chose to pass.

Principles 1 to 3 were stated on 2026-11-22 and are being built as the
passes of specification 0005 that follow views (section 4 there lists
them). Where a specification falls short of a principle, it describes
the state of the work and not its aim.

## Structure

- Keep the repository as a workspace with shared types in `uast-core` and language-specific logic in language crates.
- Put one `struct` or `enum` definition in each Rust source file.
- Keep the primary impls, constructors, trait impls, and tightly related support items with that definition.
- Prefer small modules with explicit `pub use` re-exports from each crate root.

## Rust practices

- Reuse mature Rust parser and AST crates for language-specific support when they are reliable and actively maintained.
- Preserve existing public behavior unless a task explicitly changes it.
- Prefer expressive types and `Result`-based APIs over panics for parsing workflows.
- Keep tests close to the crate they validate and cover public behavior changes.
- Run `just check` (or `scripts/pre-push-check.sh`) before finishing code changes.
- Keep dependencies minimal and use workspace-managed versions when multiple crates share them.

## Local checks

- Run `just check` (or `scripts/pre-push-check.sh`) before pushing. It runs,
  in order: `cargo fmt --all -- --check`; `cargo clippy --workspace
  --all-targets -- -D warnings`; `cargo test --workspace`; `cargo audit` when
  `cargo-audit` is on `PATH`; a `gitleaks` secret scan when `gitleaks` is on
  `PATH`; an accessibility scan (SKIP, because this repository has no web/UI
  surface); and `git diff --check` (working tree, index, and commits since the
  base branch). Missing external tools are non-fatal
  SKIPs and are never installed by the gate.
- `just check-fast` (or `scripts/pre-push-check.sh --fast` / `PRE_PUSH_FAST=1
  scripts/pre-push-check.sh`) skips the workspace tests and runs fmt and
  clippy only.
- Enable the hook with `git config core.hooksPath .githooks`. It runs the fast
  gate by default, the full gate when `PRE_PUSH_FULL=1`, and chains the
  spec-follow pre-push guard when present.

## Types over strings

This repository models many closed sets, and they belong in the type system
rather than in `String`.

1. **A closed set with defined semantics is a type, not a `String`** — even
   when the value is externally specified. `DialectId`, `LanguageTag`,
   `WritingSystem`, `NodeType` and `CharacterCategory` are all types.
2. **Never store two representations of one fact.** A dialect name in an
   attribute beside `NodeType::dialect` is a defect even when both agree.
3. **Parse to a type at the boundary.** A `&str` may exist in a file format,
   a config, a CLI argument or leaf text. Past that boundary it becomes a
   type, via `from_name`, `FromStr`, or a constructor.
4. **Where several differently-shaped values answer the same question, use a
   trait.** `LanguageBearing` is the worked example: a `Tree`, a fragment and
   a stream segment each answer "what language is this" from different data.
5. **A newtype over an id is still a type.** `DialectId(u8)`, not `u8`.
6. **`String` is correct for open data**: leaf text, paths, messages, and
   lexicon headwords. If the set is not enumerable, a string is honest.

Newtypes derive `Debug`, `Clone`, `PartialEq`, `Eq`, `Hash` and serde, are
`Copy` when their payload is, and implement `Display` for messages. Keep
`Eq` on containing types: when a field is not `Eq` (a float confidence),
store a scaled integer rather than forfeiting the bound.

### Write it typed from the start

The owner's words (2026-12-07): "in places where a semantic meaning is
assigned to a fixed number of possible states, we should generally be using
enums to represent that." A whole-repository scan that month found these
shapes and filed them as issues (#410 to #431); do not add new ones. When
you write code that names a kind, mode, op, role, state, phase, category,
operator, intrinsic or similar, make it an enum (or a newtype with
constants) at the moment you introduce it, not as a later refactor:

- **No string tags between our own functions or stages.** A `&str` or
  `String` parameter, field or return value whose values our code chooses
  from a fixed list (`"while"`, `"binop:+"`, `"$add"`, `"unit" | "tuple"`,
  `"&&"`, `"reactant"`) is an enum. So is a `match` on string literals, or a
  chain of `== "..."`, over a value our own code produced.
- **Read a typed attribute through its type.** When a node attribute's
  values are a closed set (`LiteralKind`, `TokenKind`, `LoopKind`,
  `GroupRole`), write it from the enum and read it back with the typed
  accessor; never compare the attribute text with a literal.
- **Name an attribute key through its type.** A core key is an
  `AttributeKey` (`node.attribute(AttributeKey::Kind)`,
  `AttributeKey::Role.text(role)`), not `"kind"` or `"role".to_string()`.
  A dialect with fixed keys of its own gives them an enum implementing
  `AttributeName`; a bare key string is for a key read from input.
- **Don't compare a typed value through its text.** `isa.as_str() ==
  "x86_64"` is a defect; compare with the constant or match the variant.
- **Intrinsics and runtime calls are named by an enum.** A lowering that
  hands the runtime a call named `"$list"` or `"$machine.add"` uses an enum
  for the name; the spelling exists only where it is printed.
- **A closed set used as a map key or table key is the enum**, not
  `HashMap<String, _>` or `&[(&str, ..)]`.
- **Keep the wire text.** Emitted attributes, serialized fields, printed
  output and hashes keep their exact spelling: put it in one `as_str()` /
  `name()` / `Display` and parse it once with `FromStr` / `from_name` where it
  is read.
- **Partly open sets get an escape variant.** When a dialect or an input can
  add values (tree-sitter kinds used as roles, user-added platforms), use
  `enum Foo { Known.., Other(String) }` rather than leaving the whole set a
  string. Unknown input is an error or `Other`, never a panic.

Still strings, because the set is open: identifiers and names from the
translated program, external names kept as names (`O_RDONLY`), file paths,
user text, messages and diagnostics, lexicon headwords, and a token or
tree-sitter kind matched where it is read and converted on the spot.
