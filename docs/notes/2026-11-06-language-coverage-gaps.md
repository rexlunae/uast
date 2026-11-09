# Language coverage: gaps and a design to close them

*2026-11-06. Audit of how the UAST represents languages, against a sample across
programming, data, markup, natural and constructed languages.*

"Every human and artificial language" cannot be proven, so this note asks a
narrower question that can be: **for a representative sample of each family,
can the UAST name the language, hold its text losslessly, and carry the
structure that family is known for?** Where the answer is no, it says why and
what would fix it.

## How languages are represented today

| Layer | What it holds | Where |
|---|---|---|
| Identity | `SourceLanguage`: 11 hard-coded grammars, or `Natural(LanguageTag)` (BCP 47). Bare grammar names, with a `natural:` escape for a tag that collides | `language/source_language.rs` |
| Node vocabulary | `NodeType = (DialectId(u8), type_id: u8)`. Core is an English discourse seed, a JSON seed and a Python seed | `tree/node_type.rs`, `tree/dialect_id.rs` |
| Generic code path | tree-sitter bridge: unknown kinds become `Group { role: <kind> }` | `uast-treesitter` |
| Natural language | `NaturalLanguageAnalysis`: a flat `Document`, `unicode_words` segmentation, lexicon matches, language hypotheses | `uast-natural-language`, `language/` |
| Writing | `WritingSystem` (67 scripts from the vocabulary census, plus `Other(String)`), `ScriptKind`, `Character`/`Component` | `language/writing/` |
| Morphology | `Lexeme` → `Inflection { form, category }`, `GrammaticalCategory` (7 values + `Other(String)`) | `language/` |
| Classification | `LanguageFamily` (9 values + `Other(String)`), `Dialect { name, tag, region }` | `language/` |

The core is in good shape for what it set out to do: lossless byte spans, an
opaque-dialect rule that lets unknown grammars round-trip, and `Group` roles
that let any tree-sitter grammar land in the spine without new type ids. The
gaps are mostly in the layers above and below that spine.

## Sample results

Probed directly against the current `main` (`SourceLanguage::from_str`,
`unicode_words`, `WritingSystem::of_grapheme`).

| Sample | Family | Result |
|---|---|---|
| Rust, TS, JS, TSX, Python, JSON, YAML, Java, Ada | programming / data | Named. Rust, TS, JSON have parsers |
| Go, C, SQL, Haskell, OCaml, Bash, HTML, TOML, Markdown, LaTeX, PHP, Ruby, Swift, Kotlin, Zig, COBOL… | programming / markup / data | **Cannot be named.** Rejected as invalid BCP 47 |
| Lua, CSS, XML, Tcl, Awk, Sed, Nix, Elm, Coq, DOT, CSV | programming / markup / data | **Silently misread as human languages** (`lua` = Luba-Lulua, `css` = Southern Ohlone, `xml` = Malaysian Sign Language…) |
| English, Spanish, Japanese, Arabic… | natural | Named; analysed as a flat document; **never reaches the spine** (no parser emits a `Discourse` tree) |
| Thai `ไปโรงเรียนแล้ว` | natural, no spaces | **Split into 12 single letters**, not 3 words |
| Chinese `我们今天去学校`, Japanese | natural, no spaces | Split per character |
| Burmese | natural, no spaces | Split into syllables |
| Turkish `İstanbul'da`, Spanish `dámelo` | agglutinative / clitics | One word each; no morphemes, no clitic split |
| Inuktitut `qaŋittaalillaŋŋiliqtuq` | polysynthetic | One word; a whole sentence's morphology has nowhere to go |
| Hawaiian `ʻōlelo` | natural | The ʻokina (a letter) gets **no writing system** |
| Adlam, Osage, Hanifi Rohingya, SignWriting | scripts | Not in the 67-script census → `Other(String)` |
| Esperanto `eo`, Klingon `tlh`, Lojban `jbo`, Quenya `qya` | constructed | Named |
| Toki Pona `tok` | constructed | **Rejected**: the embedded IANA registry (language-tags 0.3.2, 2021) predates it. Accepted since D4. |
| `art-x-dothraki`, `x-klingon` | constructed, private use | Named |
| ASL `ase`, `sgn` | sign | Named, but only as a tag; nothing models a non-linear modality |
| Emoji, `x²+y²`, `∀x∈ℝ` | symbols / notation | Kept in the `Document`, dropped from word analysis |

## Gaps, most important first

### G1. Artificial languages cannot be named (blocker)

`SourceLanguage` is a closed enum of 11 grammars, and every other string is
parsed as a BCP 47 tag. So most programming languages are rejected, and the
ones whose names happen to be registered ISO 639-3 codes are accepted **as the
wrong thing**. This also makes adding a grammar a breaking change: the day
`lua` becomes a grammar, every tree already serialized with `language: "lua"`
changes meaning from Luba-Lulua to Lua. The `natural:` escape only works for
collisions known when the data was written.

There is also no version: Python 2 and 3, Rust editions, C++17 and C++23,
PostgreSQL and MySQL SQL are different grammars.

### G2. The dialect id space is too small for "every language"

`DialectId` is a `u8`: 255 dialects. Nineteen are taken and the disk work in
flight takes it to about 25. tree-sitter alone ships 300+ grammars and GitHub
Linguist knows about 700 languages. Not every grammar needs a dialect id (the
`Group`-role path works without one), but identity and node namespace are
currently the same thing (`SourceLanguage::grammar() -> DialectId`), so a
language with no id has no identity either.

### G3. Natural language never reaches the tree

Spec 0001 PR-1 requires a natural-language root to hold a `Discourse` body, and
the core has `Discourse`/`Paragraph`/`Sentence`/`Clause`/`Phrase`, but no
parser emits them. Natural language exists only as `NaturalLanguageAnalysis`
beside a flat `Document`. For a "tree that represents anything", the largest
family of languages is not in the tree.

*Status: closed by D2 — `uast_natural_language::DiscourseParser`.*

### G4. Word segmentation is wrong for about a third of the world's text

`unicode_words` (UAX #29) has no dictionary, so Thai, Lao, Khmer, Burmese,
Chinese and Japanese come out per letter or per syllable. Case folding is a
hand-written table (`lexeme.rs: fold_case`) that gets Turkish `İ`/`ı` wrong.

*Status: closed. Word segmentation by D3a (ICU4X dictionary segmenter in
`uast-natural-language`); case folding by D3b (ICU4X full case folding, with
Turkic folding for `tr` and `az` lexemes).*

### G5. Writing systems are a census, not Unicode

67 of the roughly 170 scripts Unicode encodes, chosen by what model vocabularies contained.
Anything else is `Other(String)`, which the repo's own types-over-strings rule
forbids for a closed, registered set. ISO 15924 is exactly that set, and BCP 47
already uses its codes (`ja-Hira`, `und-Zmth`). Characters in the Common and
Inherited scripts (ʻokina, emoji, math) get no system at all.

*Status: closed by D3b. Every Unicode script now has its ISO 15924
`ScriptCode`, read from the Unicode Script property; scripts outside the
census are `Other(ScriptCode)`. Common and Inherited letters such as the ʻokina
take the script of their word; digits, symbols and emoji stay unscripted.*

### G6. Syntax is English constituency

`Phrase.kind` is `np | vp | pp | adjp | advp` and `Clause.kind` is
`main | subordinate | relative`. That fits English; it does not fit free word
order, head-final, ergative or polysynthetic languages. The cross-linguistic
standard is Universal Dependencies (150+ languages, 17 POS tags, 37 relations).
UD also separates *tokens* from *syntactic words*: `dámelo` is one token and
three words (`da me lo`), German `zum` is `zu dem`. The spine has no node for a
word that is not a contiguous substring.

*Status: closed by D5a. `DependencyAnalysis` is a UD annotation layer over a
`Sentence`: closed `UPos` and `UniversalRelation` enums, subtyped relations,
features, multiword tokens, a checked CoNLL-U reader and writer, and span
alignment. Constituency `Phrase`/`Clause` kinds are unchanged.*

### G7. Morphology is seven English categories

`GrammaticalCategory` has `Plural`, `Genitive`, `PastTense`… plus
`Other(String)`, and an `Inflection` carries **one** category. Latin
*amābāmus* is first person, plural, imperfect, indicative, active at once.
There are no morphemes (Turkish, Finnish, Inuktitut), no discontinuous roots
(Arabic *k-t-b*), no reduplication, no tone. Spec 0001 Q1 already defers this.

*Status: closed by D5b. `Inflection` carries UD `features`, and
`GrammaticalCategory` is now a shorthand that expands to them (the old
`category` field still reads). A `SyntacticWord` can hold `Morpheme`s with a
`MorphemeKind` (root, prefix, suffix, infix, circumfix, clitic, transfix,
reduplicant), a gloss, and byte segments into the word, several for a
discontinuous root or circumfix. Tone stays a language-specific feature
(`Tone=…`) rather than a closed enum.*

### G8. Classification is closed where it should be open, and doubles a fact

`LanguageFamily` has nine families plus `Other(String)`; it has no isolates
(Basque), creoles, pidgins, sign languages or constructed languages, and is
flat where real classification is a tree (Indo-European › Germanic › West
Germanic). `Dialect` stores `region: Option<String>` **and** a `tag` whose
region subtag says the same thing, which AGENTS.md rule 2 calls a defect.

*Status: closed by D4. `LanguageFamily` names any other family by its
Glottolog `Glottocode` and has `Isolate`, `Creole`, `Pidgin`, `Mixed`, `Sign`,
`Constructed` and `Unclassified`; `Language::lineage` holds the deeper tree;
`Dialect` reads its region from its tag. Tags validate against the crate's
registry plus the subtags registered up to 2023-10-16, so `tok` parses.*

### G9. Embedded languages and code-switching are unspecified

HTML holds CSS and JS, Markdown holds code fences, a Rust string holds SQL, a
German sentence holds an English word. `LanguageBearing` lets any node carry a
`language` attribute, but the spec only defines it on `Root` and `Stream`, so
what a nested one means (scope, inheritance, what PR-1 checks) is unwritten.

*Status: closed by D6. Spec 0001 §4.3 defines the effective language and PR-6
the shape a nested grammar opens on; `Tree::language_of` reads a node's
effective language and `Tree::check` enforces PR-6.*

### G10. Non-text modalities (later)

Sign languages are spatial, speech is time-aligned, both carry prosody and
tone. Spans are byte ranges, and `Spoken` only attributes a speaker. Scripts
also have a direction (RTL, vertical Mongolian) that is not recorded. These
are real gaps but each is a project of its own; they are listed so the designs
above do not close the door on them.

## Design

### D1. Open, versioned language identity (closes G1, G2)

Split *what language this is* from *which node namespace it uses*:

```rust
pub enum SourceLanguage {
    Grammar(GrammarId),          // an artificial language
    Natural(LanguageTag),        // BCP 47, unchanged
}

pub struct GrammarId {           // a registered name, parsed at the boundary
    name: GrammarName,           // e.g. "lua", "postgresql", "html"
    version: Option<GrammarVersion>, // "3.12", "2024", "c++23"
}
```

- Grammar names come from a registry table in `uast-core` seeded from GitHub
  Linguist's canonical names, so the set is closed and typed (rule 1) but
  large, and adding one is a data change, not an enum change.
- `GrammarId::dialect() -> Option<DialectId>` replaces
  `SourceLanguage::grammar()`. Most grammars return `None` and use the
  `Group`-role path; only grammars with a typed node vocabulary own an id.
- **Wire form (decision for Erica):** give grammars a prefix that can never be
  a BCP 47 tag, for example `code:lua@5.4`, and read today's eleven bare names
  as aliases so existing trees still load. This removes the collision class for
  good. The alternative is to keep bare names and require the escape, which
  keeps today's format but leaves the meaning of `lua`, `css`, `xml`… frozen as
  human languages forever.
- **Dialect width (decision for Erica):** widen `DialectId` to `u16` while the
  spec is still a draft. It changes the binary serialization of every
  `NodeType`, so it gets harder after freeze. With D1, `u8` might be enough,
  because ids are only for typed vocabularies, so this one is a judgement call.

### D2. Natural language as a spine tree (closes G3)

A `uast-natural-language` parser that emits
`Root { language } › Discourse › Paragraph › Sentence › Token`, lossless,
with sentence boundaries from UAX #29 and paragraph breaks from blank lines.
`NaturalLanguageAnalysis` stays as the annotation layer it is (spec §10), now
pointing at spans in a real tree. No syntax yet: that is D5.

### D3. Unicode-correct segmentation and scripts (closes G4, G5)

- Word and sentence segmentation through ICU4X `icu_segmenter`, which has
  dictionary and LSTM models for Thai, Lao, Khmer, Burmese, Chinese and
  Japanese. Case folding through ICU4X `icu_casemap` (handles Turkish).
- `WritingSystem` becomes a newtype over an ISO 15924 code, derived from the
  Unicode Script property (ICU4X `icu_properties`) instead of hand ranges,
  with `Common`/`Inherited` resolved from the surrounding text. The census
  stays as data (which scripts the models cover), not as the type.
- One new dependency family (ICU4X), which is the mature, maintained choice
  AGENTS.md asks for.

### D4. Classification cleanup (closes G8, Toki Pona)

- `LanguageFamily` gains `Isolate`, `Creole`, `Pidgin`, `Sign`, `Constructed`,
  `Mixed`, `Unclassified`, and carries an optional Glottolog glottocode path
  for the tree, replacing `Other(String)`.
- `Dialect.region` is removed; the region is read from the tag.
- The registry gap: either update `language-tags` (unmaintained since 2021) or
  validate the primary subtag against a current ISO 639-3 table we ship.

### D5. Syntax and morphology as annotation layers (closes G6, G7)

Following spec Q1 (annotation, not spine), so INV-2 stays simple:

- A UD layer: per token, `upos: UPos` (17 values), `feats: Vec<Feature>`,
  `head`, `deprel: DepRel` (37 values plus language subtypes). All closed
  enums from the UD v2 schema.
- Multiword tokens: a token span maps to one or more syntactic words, each with
  its own `form` (so `zum` → `zu`, `dem`).
- Morphology: `Inflection.features: Vec<Feature>` (UD/UniMorph dimensions and
  values as enums) replaces the single category; `Morpheme { span, form, kind:
  Root | Prefix | Suffix | Infix | Circumfix | Clitic | Transfix, gloss }` with
  discontinuous spans for root-and-pattern languages.
- `Phrase`/`Clause` kinds stay for corpora that use constituency, opened to
  per-language values through the dialect mechanism.

### D6. Embedded languages (closes G9)

Specify `language` on any node: it governs that subtree until a nested
`language` overrides it, PR-1's grammar shapes are checked at every such
boundary (a human language switches at any granularity, so it fixes none
below the root), and a consumer reads a node's effective language by walking
up. This is a spec
change and a validator change; no new types.

## Proposed order

1. **D1** language identity — done (#43).
2. **D2** natural language in the spine — done (`DiscourseParser`).
3. **D3** segmentation and scripts — done (D3a, D3b).
4. **D6** embedded languages — done.
5. **D4** classification cleanup — done.
6. **D5** UD and morphology layers (largest) — done.
7. G10 modalities, and markup dialects (HTML, XML, Markdown, LaTeX) through the
   tree-sitter bridge once D1 can name them.

D1 touches `DialectId`, so it should land after, or be rebased onto, the disk
work in flight (PR #42), which is assigning dialect ids 19–25.
