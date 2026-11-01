# UAST Dialect Registry

Assigned dialect ids for node-type identity pairs (dialect id, type id) per
[spec 0001 §7.3](0001-universal-ast-specification.md).

Ids are assigned by this repository, first come first served. To request an
id, open a PR adding a row below with: id, dialect name, spec or grammar
reference, contact, and specialization declarations (which core categories
the dialect's types specialize).

| Id | Dialect | Status | Reference | Specializations |
|---|---|---|---|---|
| 0 | core (spec 0001) | frozen at spec 1.0.0 freeze | [0001](0001-universal-ast-specification.md) | — |
| 1 | rust | reserved (parser exists in-repo) | `crates/uast-rust` | TBD |
| 2 | typescript | reserved (parser exists in-repo) | `crates/uast-typescript` | TBD |
| 3 | javascript | reserved (parser exists in-repo) | `crates/uast-javascript` | TBD |
| 4 | json | reserved (body uses core data types) | `sllm-parse` | core `Object`/`Array`/`String`/`Number`/`Boolean`/`Null` |
| 5 | python | reserved (body uses core types) | `sllm-parse` | core `Module` and statement types |
| 6 | yaml | reserved (body uses core types) | `sllm-parse` | core data types |
| 7 | tsx | reserved (distinct grammar from TypeScript) | `uast-treesitter` | core types; accepts JSX |

| 8 | java | reserved identity; parser integration pending | Java Language Specification | TBD |
| 9 | ada | reserved identity; parser integration pending | Ada Reference Manual | TBD |

Identity does not imply parser support. The human language tag `ada`
(Adangme) remains a `LanguageTag`; `SourceLanguage::Ada` names the programming
grammar. The combined wire identity uses `ada` for the grammar and `natural:ada`
for Adangme. A `natural:` escape is canonical only for a colliding tag;
other human tags keep their BCP 47 spelling.

## Rules

1. Ids `1–255` are assignable; `0` is permanently core.
2. A dialect owns its type-id space (`0–255`) privately; pairs are unique
   across the registry.
3. Ids are never reused. Retired dialects are marked retired and their ids
   stay reserved.
