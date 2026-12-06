# uast-natural-language

Human-language text for the [uast](https://github.com/rexlunae/uast)
workspace, in two forms:

- `DiscourseParser` reads text in any human language into a lossless spine
  tree, `Root { language, form } › Discourse › Paragraph › Sentence › Token`, using
  language-neutral Unicode rules only. Every byte of the source is in exactly
  one `Token`, so the tokens read in order give the source back.
  `parse_verse` reads line-structured text instead, `Stanza › Line › Clause`,
  where a line break is content rather than whitespace.
- `Chunker` reads a shallow clause into a `uast_core::DependencyAnalysis`, and
  `Realizer` writes one back as text: word order from the relation table,
  inflection and agreement from the lexicon, fusions for what a language writes
  as one token.
- `NaturalLanguageParser` analyses text against a `Catalog` of languages and
  a lexicon: it segments words, matches them to lexemes, classifies their
  characters by writing system, and ranks the languages the text may be
  written in, down from a family to a language and a dialect. For sufficiently
  long unmatched text, it also uses statistical evidence to distinguish
  languages that share a script. The built-in catalog includes detection
  records for every language supported by that model; a detection record does
  not imply that a parser, lexicon, or translation profile exists for it. The
  result is a `uast_core::NaturalLanguageAnalysis`, an annotation layer rather
  than a tree.
- `Translator` moves a `DependencyAnalysis` from one language to another --
  substituting lemmas through a phrase table, spelling numbers the target's
  way -- and every hop is a tree, so a chain of hops is trees all the way.
- `JapaneseMorphology` reads a language written without spaces the way its
  words are written: a lattice over the segmenter's pieces, so a listed
  compound is one word (山体, not 山 + 体) and a word's morphemes are recorded
  (である is で + ある).

`DiscourseParser::parse_detected` joins the two: it names the language the
analysis decides on, and `und` when the analysis is not decided.

## Reusable sentence translation

`SentenceAnalysis` separates reading from realization. Its public
`DependencyAnalysis` can be inspected, stored or supplied by another reader;
one source analysis can then be lowered into several target languages:

```rust
use uast_core::LanguageTag;
use uast_natural_language::SentenceAnalysis;

let ru: LanguageTag = "ru".parse()?;
let sentence = SentenceAnalysis::read(
    "Общество с ограниченной ответственностью «ИБС Экспертиза»",
    &ru,
)?;
sentence.analysis.check()?;
assert_eq!(
    sentence.realize(&ru, &"es".parse()?, &[])?,
    "Sociedad de responsabilidad limitada «IBS Expertise»",
);
# Ok::<(), uast_core::LanguageError>(())
```

For general supported clauses, supply source-to-target **lemma** pairs to
`realize`; `translation::BUILTIN_PHRASES` holds the small demonstration tables.
`translation::translate_sentence` combines reading and realization, returning
`None` for a sentence that cannot be handled in full. The separate methods
return `LanguageError` with the reason. This is a shallow deterministic
pipeline, not full coverage of Russian or every language.

Sentence readers require exactly one sentence, allowing surrounding whitespace;
multiple sentences are refused rather than truncated. Sentence realization keeps
features the target inflects for until the realizer checks them: a missing past
form, for example, is an error rather than permission to write the present.
Nominal grammatical gender is supplied by the target noun and its agreement,
not copied from the source language's noun class.
The lower-level `Translator::translate_recorded` still exposes deliberate losses.
Lemma spellings alone do not prove number, tense or a regular inflection class.
For unseeded words, `SentenceAnalysis::realize_with_catalog` accepts target lexical
data: for example, an explicit `flower` inflection with `Number=Sing` permits
the singular, while `premises` recorded only with `Number=Plur` cannot supply it.
An empty paradigm is not assumed to be singular.
Applications can also supply both languages' data: `read_with_language_data`
reads with a caller-provided `Catalog` and `LanguageProfile`,
`read_with_morphology` adds a caller-provided segmentation and morphology layer,
and `realize_with_language_data` transfers the resulting dependency analysis
using caller-provided source and target catalogs and profiles. This permits an
application to add a language without editing the built-in seed tables; it does
not supply that language's lexicon, grammar, morphology, or semantic transfer
rules. Coverage remains limited to the constructions those data and the
shared clause reader can represent.
For regional targets, entries tagged with the requested language (such as
`en-GB`) shadow base-language entries for the same lemma and part of speech,
including when a requested form is missing. A regional entry without a part of
speech shadows all base entries for that lemma. Other base-language homographs
remain available; an unrelated region's entries are not used. Both transfer
and realization use this same resolved lexical view.
The positional verb-second reader rejects case-marked object-fronted clauses
rather than reversing subject and object. Supporting those clauses remains a
source-analysis gap. Case-slot checks consider every matching inflection and
nominal agreement: German `das Haus` admits nominative and accusative, and the
selected case is recorded on the article rather than taken from the first match.
Nouns and agreeing modifiers are selected jointly, so a plural article can
select a noun's plural reading even when its singular is listed first.
Conflicting or unresolved alternative agreement readings are refused. Combined
feature values are intersected with the selected role and shared agreement.
A listed feature must cover every requested value, not just overlap it.
Compatible recorded forms unmarked for added agreement take precedence over
productive suffix rules; explicit word features still require lexical or
productive support.

The shared tables cover the English/Spanish/German demonstration clauses and
one French copular clause with gender agreement. This is not broad sentence
coverage. Other directions currently provide isolated vocabulary, not complete
clauses. They must not be completed by mechanically copying the older
transfer-only test tables: a topic particle or demonstrative is not a general
translation of an English definite article, and a past copula cannot replace a
present one. Those constructions require target-language grammatical
realization rules.

`Catalog::seed_for` and `LanguageProfile::for_language` look up seed data by
BCP 47 tag, including dialect tags; `LanguageProfile::languages` enumerates
the profiled languages. `translation::detected_language` preserves decided
built-in detections and consults merged seed evidence for undecided input,
without treating a seed catalog's sole script as a language decision. Homographs
credit every matching language once per token; competing matches remain
undecided until enough context distinguishes them.

These APIs are also re-exported by `uast-grammar` with `natural-language`.
Translation always passes through the dependency representation before
target-language realization. There is no external translation backend or
runtime dependency.

## Dependency realization

`Realizer` goes the other way. Given a `DependencyAnalysis` -- Universal
Dependencies words with lemmas, features and heads -- it orders the words by a
`LanguageProfile`'s relation table, inflects each from its lemma's paradigm by
its features and its head's, fuses what the language fuses (*de el* is *del*),
and writes the sentence, returning the span of every word and the tokens that
hold more than one. A word no lexicon lists is written by the language's own
`SuffixRule`s, and a word neither can write is an error naming it. The
`LanguageProfile` also carries the agreement a language marks, in both
directions: a determiner takes its noun's gender, and a predicate adjective
takes its subject's.

`Chunker` is the small reader that feeds it: a clause with a subject, a copula
or a verb, its object, prepositional phrases, coordination, a reported clause
a relative clause (with or without a subject of its own), a separable
verb's particle, and a verb-second clause whose subject follows its verb become
a `DependencyAnalysis`, and anything else is refused with the word it stopped
at. A token the language fuses is read as the words
it holds, so *del* comes back as *de* and *el* under one token; a run of
clitics after the verb is read as the pronouns it is; and a subject is optional
exactly where the language's `NullSubject` says it is -- always in Spanish,
only in the imperative in English.

Order can also depend on the head's own morphology -- `Rule::when_head` -- which
is how Spanish places the same clitic before a finite verb (*Me lo da.*) and
fused after an imperative (*Dámelo.*). Case is assigned from the relation
(`I` as a subject, `me` as an object; German *der Hund* against *den Mann*),
and a language with three genders and four cases is a `LanguageProfile` like
any other -- one that may also move its finite verb to second position
(`Linearization::verb_second()`) and put a separable particle last.

`Linearization::learned` is the other way to get an order: given annotated
sentences it counts, per relation, which side of its head it stands on, where
among its siblings, and which feature of a word or its head explains the cases
that go the other way -- so an exception is fitted, not judged. On UD dev with
the order learned from the train split, order as written rises from 24.1% to
36.2% for English and from 4.7% to 12.1% for Spanish, so a caller with a
treebank and the right to use it does not have to agree with the shipped
judgement.

An entry says what it is (`upos`), what it governs (`valency`), and which
forms carry which features; the last is what a writer needs, the first two are
what a reader needs. `Catalog::seed_english()` and `Catalog::seed_spanish()`
ship with the crate: the words its examples use, with all three, written for
this repository and so under its licence. `Catalog::learned` builds a full lexicon from annotated sentences, and
`examples/build_lexicon.rs` writes it as JSON, so a treebank is enough to
realize its own sentences. A `Catalog` is `Serialize`/`Deserialize`: a lexicon
is a file a caller builds, inspects and ships -- under its source's licence,
which is why the crate ships a seed of its own words and not a treebank's.

See
[`examples/realize.rs`](https://github.com/rexlunae/uast/blob/main/examples/realize.rs)
for the round trip, and `cargo run --example measure_treebank -- <file>.conllu
<language>` for how a realizer of this shape scores against a treebank.
`parse_detected_with` does the same against a `Catalog` of your own, and
`parse_detected_embedding` and `parse_detected_with_embedding` also read the
parts of the text written in another language, each into a subtree of its own.
The seed catalogs (`Catalog::seed_english()`, `seed_spanish()`,
`seed_japanese()`) carry a record of their own language, so each detects a
sentence made of its words; a lexicon built once is a file, and
`Catalog::to_json` and `Catalog::from_json` are its write and read sides.

## Every language the workspace supports

`Catalog::builtin()` names English, Spanish, Japanese, Chinese, Korean,
Indonesian, Swahili, Arabic and Russian, with a profile, a seed lexicon and a
round-trip test for each; it also names the other languages Cyrillic is
written in (Ukrainian, Bulgarian, Serbian, Macedonian, Belarusian, Kazakh,
Kyrgyz and Mongolian) so that the script is shared rather than one language's.
German, whose profile predates the catalog record, has one too. A profile
states what a language does with a clause, and the differences are data
rather than branches in the reader:

| | clause | marks roles with | writes | agreement |
|---|---|---|---|---|
| English, Spanish, German | subject first | place (and case) | spaces, capitals | number, gender |
| Japanese | verb last | particles after the phrase | no spaces, no case | none |
| Korean | verb last | particles after the phrase | spaces, no case | none |
| Chinese | subject first | place | no spaces, no case | none |
| Indonesian | subject first | place | spaces, capitals | none |
| Swahili | subject first | place | spaces, capitals | none |
| Arabic | **verb first** | place | spaces, no case | gender, number |
| Russian | subject first | place (and case) | spaces | gender, number, case |

Two of those were capabilities the crate did not have before this table did:
a **verb-initial** clause (`ClauseOrder::VerbInitial`, Arabic's *يقرأ الطفل
الكتاب*), and a **postnominal determiner**, which the reader now places by
asking the profile's order table rather than assuming a determiner precedes its
noun (Indonesian's *kucing itu*).

`tests/translation.rs` takes every supported language in turn and translates it
into another: Latin into Latin, Latin into a script with no spaces, a script
with no spaces into a verb-final one, and an abjad into a language that writes
spaces. Each hop is checked against `uast_core::Translation`, which is what a
translation must keep whatever the languages are -- a tree in, a tree out, every
word of the source carried, and nothing but punctuation and a determiner
introduced -- and each hop is then written in its target.

**A chain through a language that does not grammaticalise a category loses it,
and that is correct.** Spanish's *casas* is feminine and plural; Japanese marks
neither gender nor number on any word; so Spanish into Japanese into French
cannot carry them. The middle hop spends them and records the loss
(`uast_core::Loss`: which feature, how many words, which language could not say
it), so the third hop does not believe the feature survived.
`Translator::translate_recorded` returns the translation with its losses;
`translate` returns the tree alone.

## Japanese

Japanese is written without spaces, marks each phrase with a particle and puts
the verb last, and the crate states each of those as a fact about the language
rather than a constant of the reader or the writer:

- `LanguageProfile::japanese()` carries the order table, the particles as
  `CaseMarking`, no agreement, no articles and no relative pronoun, and an
  `Orthography` with no spaces and no case. `Chunker::analyse_with` reads a
  verb-final clause with a `Morphology`, and `ClauseOrder::of` selects the
  reader from the profile, so every other language still reads positionally.
- `JapaneseMorphology::new(&catalog, &profile.case_marking)` reads the
  segmenter's pieces through the lexicon: the longest listed word wins, so
  山体 is one noun where ICU gave 山 and 体, and a word's morphemes are kept --
  活火山である's are the noun 活火山, the copula で and its auxiliary ある.
- The realizer writes words together and without a capital where the profile
  says so, so a sentence read and written again is the sentence:
  `富士山は日本の活火山である。`.

`SentenceAnalysis` can also read a lexicon-backed nominal fragment or a
subjectless nominal predicate with `だ` or `です`. The latter retains its
copula and politeness; realization into a language requiring an explicit
subject fails instead of inventing one. Simple lexicon-backed numeral-counter
ordinals are analyzed with `NumType=Ord`; compound numerals and counters not
in the seed lexicon are not yet supported. For an English ordinal predicate,
`realize_assuming_it` optionally supplies a singular "it" and a definite
article, returning those assumptions alongside the text. Callers must report
the assumptions; ordinary `realize` remains strict.

`NumberFormat` and `Number` carry a number across a hop by its value and not
its spelling: `3775.56` is `3775,56` in Spanish, and the source's value comes
back exactly. `Translator::translate` makes that hop over trees, so a chain of
hops -- Japanese into Spanish, Spanish into English -- is trees all the way. It
takes a profile for the source as well as the target, because the source's
numbers and the features its agreement introduced can only be read if it is
named; a feature the target leaves behind is one the source's agreement put on
a word and the target does not assign, such as a Spanish noun's gender in
English, while a number -- the word's own -- crosses every hop.

## What the discourse tree holds

- Paragraphs are separated by white space that holds a blank line (two or
  more line breaks) or a Unicode paragraph separator (U+2029). That white
  space, and any at the start or end of the text, is a `Token` of the
  `Discourse`. A single `\r\n` is one line break, not a paragraph break.
- Sentences are UAX #29 sentence boundaries, so terminators of other scripts
  (`。`, `।`) end sentences. White space around a sentence is a `Token`
  of its `Paragraph`, so a sentence's span runs from its first visible
  character to its last.
- Tokens are word boundaries from ICU4X's segmenter: UAX #29 plus
  dictionaries for scripts written without spaces between words (Thai, Lao,
  Khmer, Burmese, Chinese, Japanese). Each carries a `kind` (`word`, `number`,
  `symbol`, `whitespace`) from `uast_core::TokenKind::of_text`.
- The root's `language` attribute is the BCP 47 tag you pass, written in
  `uast_core::SourceLanguage` form (so Adangme, `ada`, is `natural:ada`).
- No clause, phrase or part-of-speech structure is found. The spec's
  `Clause`, `Phrase` and `DiscourseMarker` types are not produced.

`DiscourseParser::parse_embedding` takes an `Embedder`, which finds the parts
of the text written in another language and reads each into its own tree. The
part's tree is grafted into its sentence with its own `language` (an embedded
language, spec 0001 §4.3). A part never crosses a sentence boundary; a part
that would cross a paragraph break, or that the embedder cannot read, stays as
words. Implementations live elsewhere in the workspace: `FormulaEmbedder` in
[uast-math](https://crates.io/crates/uast-math) (formulas in prose) and
`FormatEmbedder` in [uast-contents](https://crates.io/crates/uast-contents)
(`printf` and `{}` placeholders).

## Language identification

`NaturalLanguageParser::parse` returns every viable language as a
`LanguageHypothesis` with a relative score in parts per million, best first, and
`path` (family, language, dialect) for the leader. The scoring rules are
written down in the source and each has a test. Scores are normalized weights,
not calibrated probabilities.

- A lexicon match outweighs any amount of script evidence. Script-only
  candidates are capped below one lexicon match.
- Script evidence names a language only when the lexicon is silent, and
  breaks ties between equal lexicon evidence. A script is discounted by how
  many catalog languages claim it, counted only for scripts the text contains.
  Han with kana is Japanese, Han without kana is Chinese.
- A language with no positive evidence is not a candidate.
- For sufficiently long text, a character-frequency model can distinguish
  languages sharing a script. It searches its full model even when the
  caller's catalog is restricted; it cannot select a language absent from
  that catalog. Strong disagreement with lexicon leaders leaves the result
  undecided rather than overriding the lexicon.
- Ordering is deterministic: equal scores break by the earliest lexicon
  occurrence, then by tag.
- Ambiguity is reported. `is_decided()` is false when the leader is only
  the default for a shared script, evidence conflicts, or a rival's score is within
  0.2 of the leader's; read `hypotheses` then, not `path`.

The dialect comes from the lexemes' dialect votes (`colour` is `en-GB`,
`gotten` is `en-US`). Characters are matched against the language's script
inventory by NFC form, so composed and decomposed spellings match the same
entry, with sub-character components (a base and its diacritic, a Han
character's radical).

`Catalog::builtin()` is small: nine languages (English, Spanish, Japanese,
Chinese, Korean, Indonesian, Swahili, Arabic, Russian) with a few dialects and script
entries, and a lexicon of thirteen headwords. It demonstrates the model rather
than covering it, and auto-detection is only as good as it is. Pass your own
catalog to `NaturalLanguageParser::parse_with` or
`DiscourseParser::parse_detected_with`.

## Verse: when a line break is content

A line break means different things in different texts, and the parser cannot
tell which without being told. In prose it is whitespace between sentences, so a
sentence may run across it. In verse it *is* the unit: a line that ends without
a full stop is still a complete line.

Reading verse as prose loses exactly that distinction. UAX #29 ends a sentence
segment at a line break, so every line becomes its own "sentence" -- and a verse
line is usually a fragment, so a consumer that requires a complete sentence
reports that it found prose but no words to translate.

`DiscourseParser::parse_verse` (or `parse_form` with a `TextForm`) reads the same
bytes with verse structure: a `Stanza` where a `Paragraph` would be, a `Line`
where a `Sentence` would be, and a `Clause` as the innermost unit. Calling a
fragment a clause rather than a failed sentence matters: a fragment is not a
parse error, and reporting one would be a claim the text does not support. The
root records which reading was used.

```rust
use uast_natural_language::{DiscourseParser, TextForm};
use uast_core::NodeType;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let verse = "一行目\n二行目です\n\n三行目から\n四行目だ!";
let language: uast_core::LanguageTag = "ja".parse()?;
let tree = DiscourseParser::parse_verse(verse, &language)?;

let count = |kind: NodeType| {
    tree.pre_order_ids()
        .into_iter()
        .filter(|id| tree.node(*id).node_type == kind)
        .count()
};
assert_eq!(count(NodeType::LINE), 4); // four lines of verse
assert_eq!(count(NodeType::STANZA), 2); // two runs of lines
assert_eq!(count(NodeType::SENTENCE), 0); // no line claims to be a sentence
assert_eq!(
    tree.node(tree.root()).attribute("form"),
    Some(&uast_core::AttributeValue::Text("Verse".into()))
);
# // Prose is the default reading, and it says so too.

// The same bytes read as prose put paragraphs and sentences where the lines are.
let prose = DiscourseParser::parse_form(verse, &language, TextForm::Prose)?;
assert!(prose.pre_order_ids().into_iter().all(|id| prose.node(id).node_type != NodeType::LINE));
# Ok(()) }
```

## Usage

```toml
[dependencies]
uast-natural-language = "0.1"
```

```rust
use uast_core::{LanguageBearing, LanguageTag, NodeType, Tree};
use uast_natural_language::DiscourseParser;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let texts = |tree: &Tree, source: &str, kind: NodeType| -> Vec<String> {
    (tree.pre_order_ids().into_iter())
        .map(|id| tree.node(id))
        .filter(|node| node.node_type == kind)
        .map(|node| source[node.span.start as usize..node.span.end as usize].into())
        .collect()
};

let source = "The cat sat. It was warm!\n\n  A second paragraph.\n";
let tree = DiscourseParser::parse(source, &"en".parse()?)?;
assert_eq!(tree.natural_language()?, Some("en".parse::<LanguageTag>()?));
assert_eq!(texts(&tree, source, NodeType::PARAGRAPH).len(), 2);
assert_eq!(texts(&tree, source, NodeType::SENTENCE)[1], "It was warm!");
assert_eq!(texts(&tree, source, NodeType::TOKEN).concat(), source); // lossless

let thai = "ไปโรงเรียนแล้ว";
let tree = DiscourseParser::parse(thai, &"th".parse()?)?;
assert_eq!(texts(&tree, thai, NodeType::TOKEN), ["ไป", "โรงเรียน", "แล้ว"]);
# Ok(()) }
```

```rust
use uast_core::LanguageBearing;
use uast_natural_language::DiscourseParser;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
// No tag given: the analysis decides, and its decision is the root's language.
let tree = DiscourseParser::parse_detected("The colour is grey.")?;
assert_eq!(tree.natural_language()?, Some("en".parse()?));

// When the evidence is not enough, the tree says `und` rather than guessing.
let tree = DiscourseParser::parse_detected("Hello world.")?;
assert!(tree.natural_language()?.expect("a tag").is_undetermined());
# Ok(()) }
```

```rust
use uast_natural_language::NaturalLanguageParser;

let analysis = NaturalLanguageParser::parse("The colour was learnt quickly.");
assert!(analysis.is_decided());
let path = analysis.path.as_ref().expect("a language");
assert_eq!(path.language.name, "English");
assert_eq!(path.dialect.as_ref().map(|d| d.name.as_str()), Some("British English"));
let learnt = analysis.words[3].lexeme.as_ref().expect("a lexeme");
assert_eq!(learnt.headword, "learn");

// Latin script alone cannot tell English from Spanish.
assert!(!NaturalLanguageParser::parse("Hello world.").is_decided());
```

Longer unmatched text can also be identified statistically when the detected
language is present in the catalog. The built-in catalog includes every
built-in language profile; a custom catalog does not claim languages it does
not describe.

## Through `uast-grammar`

The `natural-language` feature of
[uast-grammar](https://crates.io/crates/uast-grammar), on by default,
re-exports `uast_grammar::DiscourseParser`,
`uast_grammar::NaturalLanguageParser`, `uast_grammar::Catalog` and
`uast_grammar::Embedder`. The analysis types (`NaturalLanguageAnalysis`,
`LanguagePath`, `Language`, ...) come from
[uast-core](https://crates.io/crates/uast-core) and are re-exported at the
facade root too, except `LanguageHypothesis`.
## The testing corpus

`tests/corpus/` holds one plain-text file per language, named for its BCP 47
tag (`en.txt`, `ja.txt`, `zh.txt`, ...), each written to take up the corners of
its language: the abbreviation's full stop and the decimal point of English,
Spanish's inverted marks, the three scripts of a Japanese sentence and the
dictionary boundaries between its words, the article written against an Arabic
noun, the ß and the compound noun of German, the reduplication of Indonesian,
the josa of Korean. Lines beginning with `#` say what the line below them takes
up and take part in nothing.

`tests/corpus/00-manifest.tsv` gives each line one of three kinds, and the test
below checks each kind against the code rather than trusting the word:

- *supported* -- the eight languages the built-in catalog names plus German,
  which is supported without being named by it: each has a `LanguageProfile`
  and a seed lexicon, and is read, written and detected;
- *reference* -- Hebrew, Hindi, Burmese and Russian, which the catalog names in
  their scripts without a profile or a seed: the tree layer reads them and the
  detector offers them by script alone;
- *unnamed* -- Greek, Thai, Lao and Khmer, which the catalog holds no language
  for: the text layer segments them (Thai, Lao and Khmer by ICU4X's
  dictionaries) and nothing detects them.

The tests that drive the corpus are named `corpus_*.rs` beside it, and the
apparatus they share is `tests/nl_corpus/` (that name and not `corpus/` for the
module, because `tests/corpus.rs` is already the clause reader's own English
corpus and a test crate cannot be both a file and a directory of one name):

- `corpus_tree.rs` reads every text of every language as its own tag and holds
  it to the rules the tree layer states for every language: lossless tokens,
  one discourse, paragraphs and sentences in order, no white space at the edge
  of either, one line break not making two paragraphs, and the same answer
  twice.
- `corpus_detection.rs` holds the analysis to the scoring rules on the corpus's
  sentences: a seed names a sentence of its own words, a lexicon match
  outweighs any amount of script, Han without kana is Chinese and Han with kana
  is Japanese, every language of one script and no evidence is reported
  together, and the analysis and the tree read the same letters.
- `corpus_round_trip.rs` reads each language's `*-rt.txt` with a small lexicon
  written for the corpus (`tests/nl_corpus/lexicon.rs`) and writes it back: the
  text comes back unchanged, and the lexicon names the language of its clauses.
- `corpus_english.rs`, `corpus_spanish.rs`, `corpus_japanese.rs`,
  `corpus_chinese.rs`, `corpus_korean.rs`, `corpus_arabic.rs`,
  `corpus_indonesian.rs`, `corpus_swahili.rs` and `corpus_german.rs` state the
  corner cases of one language, each as the token or the sentence the tree
  actually holds, and record the gaps where a corner is not read yet.
- `corpus_reference.rs` reads the languages the workspace does not support and
  checks the detector's answer for each script; `corpus_module_rules.rs` takes
  the module-level rules -- embedded languages, a part across a paragraph
  break, the JSON of an analysis -- over the same files.
- `corpus_manifest.rs` keeps the corpus and the code agreeing: a language added
  to one and not the other, or a manifest line whose kind is not true, fails.

A corpus file that is missing fails every test that reads it, by name, rather
than letting a language pass with no texts.



## License

MIT. See [LICENSE](LICENSE).
