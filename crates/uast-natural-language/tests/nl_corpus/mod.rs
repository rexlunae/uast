// The apparatus every language in the natural-language corpus is held to.
//
// The corpus is a directory of plain-text files beside this one --
// `tests/corpus/` -- one per language, listed in `tests/corpus/00-manifest.tsv`.
// The apparatus lives here, in `tests/nl_corpus/`, because `tests/corpus.rs`
// is already the clause reader's English corpus and a test crate cannot be
// both a file and a directory of the same name.
//
// The files are read here and nowhere else: if a corpus file cannot be read,
// every test that uses this module fails at once with the reason below, rather
// than passing over nothing. A corpus that is not there is not a corpus every
// text passed.
//
// The module is one apparatus shared by every corpus test, so a helper a file
// does not use is not dead: it is used by whichever corpus test reads what
// that file does not.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use uast_core::{LanguageBearing, LanguageTag, NodeType, TokenKind, Tree};
use uast_natural_language::{
    Catalog, Chunker, DiscourseParser, JapaneseMorphology, LanguageProfile, NaturalLanguageParser,
    Realizer,
};

pub mod lexicon;

/// Where a file of the corpus is.
pub fn corpus_path(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("corpus")
        .join(file)
}

/// The text of a corpus file.
pub fn read(file: &str) -> String {
    let path = corpus_path(file);
    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "the corpus file {} cannot be read ({error}). The corpus is \
             crates/uast-natural-language/tests/corpus/*.txt; restore it rather \
             than letting the tests pass over a language with no texts.",
            path.display()
        )
    })
}

/// What a language in the corpus is here for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A language with a profile and a seed: read, written and detected.
    Supported,
    /// A language the built-in catalog names, with no profile and no seed.
    Reference,
    /// A language neither supported nor named: only the text layer reads it.
    Unnamed,
}

/// One line of the manifest: a language, its file, and what it is here for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The BCP 47 tag the file's text is written in.
    pub tag: &'static str,
    /// The language's English name.
    pub name: &'static str,
    /// The file of text.
    pub file: &'static str,
    /// What the language is here for.
    pub kind: Kind,
}

impl Entry {
    /// Whether the workspace supports the language, with a profile and a seed.
    pub fn supported(&self) -> bool {
        self.kind == Kind::Supported
    }

    /// Whether the built-in catalog names the language in its script.
    pub fn named(&self) -> bool {
        self.kind != Kind::Unnamed
    }
}

const MANIFEST: &str = include_str!("../corpus/00-manifest.tsv");

/// Every language the corpus holds, in manifest order.
pub fn manifest() -> Vec<Entry> {
    let mut entries = Vec::new();
    for line in MANIFEST.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        assert_eq!(
            columns.len(),
            4,
            "a manifest line has four columns: {line:?}"
        );
        let kind = match columns[3] {
            "supported" => Kind::Supported,
            "reference" => Kind::Reference,
            "unnamed" => Kind::Unnamed,
            other => panic!("{other:?} is not a manifest kind: {line:?}"),
        };
        entries.push(Entry {
            tag: columns[0],
            name: columns[1],
            file: columns[2],
            kind,
        });
    }
    assert!(!entries.is_empty(), "the corpus manifest names no language");
    entries
}

/// The languages the workspace supports, in manifest order.
pub fn supported() -> Vec<Entry> {
    manifest()
        .into_iter()
        .filter(|entry| entry.supported())
        .collect()
}

const ROUND_TRIP: &str = include_str!("../corpus/01-round-trip.tsv");

/// The round-trip file of each supported language, as a tag and a file name.
pub fn round_trip_files() -> Vec<(&'static str, &'static str)> {
    let mut files = Vec::new();
    for line in ROUND_TRIP.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        assert_eq!(columns.len(), 2, "a round-trip line names a tag and a file");
        files.push((columns[0], columns[1]));
    }
    files
}

/// The texts of a file, in order: its lines with white space at their edges
/// removed, and the comment lines left out.
///
/// A line starting with `#` is a note about the line below it -- what corner of
/// the language that line takes up -- and takes part in no run.
pub fn texts(file: &str) -> Vec<&'static str> {
    // A corpus is a fixture, not a program's data: each file is read once and
    // kept for the length of the run.
    static ARENA: OnceLock<Mutex<BTreeMap<String, &'static [&'static str]>>> = OnceLock::new();
    let mut arena = ARENA
        .get_or_init(|| Mutex::new(BTreeMap::new()))
        .lock()
        .expect("the corpus arena is not poisoned");
    if let Some(lines) = arena.get(file) {
        return lines.to_vec();
    }
    let body = read(file);
    let body = body.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&'static str> = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        lines.push(Box::leak(line.to_string().into_boxed_str()));
    }
    let lines: &'static [&'static str] = Box::leak(lines.into_boxed_slice());
    arena.insert(file.to_string(), lines);
    lines.to_vec()
}

/// A tag, or the panic that names it.
pub fn tag(code: &str) -> LanguageTag {
    code.parse()
        .unwrap_or_else(|error| panic!("{code:?} is not a language tag: {error}"))
}

/// What a paragraph is, as text.
pub fn paragraphs(tree: &Tree, source: &str) -> Vec<String> {
    texts_of(tree, source, NodeType::PARAGRAPH)
}

/// What a sentence is, as text.
pub fn sentences(tree: &Tree, source: &str) -> Vec<String> {
    texts_of(tree, source, NodeType::SENTENCE)
}

/// What a token is, as text.
pub fn tokens(tree: &Tree, source: &str) -> Vec<String> {
    texts_of(tree, source, NodeType::TOKEN)
}

fn texts_of(tree: &Tree, source: &str, kind: NodeType) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .map(|id| tree.node(id))
        .filter(|node| node.node_type == kind)
        .map(|node| source[node.span.start as usize..node.span.end as usize].to_string())
        .collect()
}

/// The tokens that are white space: the only leaves a reader adds that are not
/// words, and the ones a lossless tree must still hold.
pub fn whitespace_tokens(tree: &Tree, source: &str) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .map(|id| tree.node(id))
        .filter(|node| node.node_type == NodeType::TOKEN)
        .filter(|node| {
            TokenKind::of_text(&source[node.span.start as usize..node.span.end as usize])
                == TokenKind::Whitespace
        })
        .map(|node| source[node.span.start as usize..node.span.end as usize].to_string())
        .collect()
}

/// Read `source` as `code` and hold it to every rule the tree layer states,
/// for one language or for any: the tree is well formed, it gives the source
/// back leaf for leaf, its root names the language, and its paragraphs and
/// sentences are named in order with no white space at the edges of either.
pub fn read_and_check(code: &str, source: &str) -> Tree {
    let language = tag(code);
    let tree = DiscourseParser::parse(source, &language)
        .unwrap_or_else(|error| panic!("{code} cannot read {source:?}: {error}"));

    // The tree is well formed: one root, a span inside the source, and every
    // child inside its parent.
    tree.check().unwrap_or_else(|error| {
        panic!("{code} read {source:?} into something that is not a tree: {error}")
    });
    assert_eq!(
        tree.node(tree.root()).node_type,
        NodeType::ROOT,
        "{code}: the root of {source:?}"
    );
    assert!(
        tree.body().is_some(),
        "{code}: the root of {source:?} holds no body"
    );

    // Lossless (spec 0001 INV-2): every byte in one token, in order.
    let leaves: String = tokens(&tree, source).concat();
    assert_eq!(leaves, source, "{code}: the tokens of {source:?}");

    // The root says what it was read as, in `SourceLanguage` form.
    assert_eq!(
        tree.natural_language()
            .unwrap_or_else(|error| panic!("{code}: the root's language: {error}")),
        Some(language.clone()),
        "{code}: the root of {source:?}"
    );

    // A paragraph holds no paragraph break, and a sentence holds no white space
    // at its edge: white space between is a token of the paragraph.
    for paragraph in paragraphs(&tree, source) {
        assert!(
            !paragraph.contains("\n\n") && !paragraph.contains('\u{2029}'),
            "{code}: {paragraph:?} is more than one paragraph"
        );
        assert!(
            paragraph.trim() == paragraph,
            "{code}: the paragraph {paragraph:?} has white space at its edge"
        );
    }
    for sentence in sentences(&tree, source) {
        assert!(
            sentence.trim() == sentence,
            "{code}: the sentence {sentence:?} has white space at its edge"
        );
        assert!(
            !sentence.is_empty(),
            "{code}: {source:?} holds an empty sentence"
        );
    }

    tree
}

/// The corpus must say the same thing twice: reading a text again gives the
/// same tree, and detection gives the same ranked languages. Nothing here may
/// depend on a model or on the order the tests happen to run in.
pub fn read_twice(code: &str, source: &str) {
    let language = tag(code);
    let first = DiscourseParser::parse(source, &language).expect("it reads");
    let second = DiscourseParser::parse(source, &language).expect("it reads again");
    assert_eq!(first, second, "{code}: {source:?} reads differently twice");
    let first = NaturalLanguageParser::parse_with(Catalog::builtin(), source);
    let second = NaturalLanguageParser::parse_with(Catalog::builtin(), source);
    assert_eq!(
        first, second,
        "{code}: {source:?} is detected differently twice"
    );
}

/// The analysis layer and the tree layer must read the same text: every word
/// the analysis holds is a token of the tree or a run of them, and the letters
/// each layer reads are the letters the other reads, in order.
///
/// The two layers answer two questions -- the analysis says which word lexeme
/// a piece of text might be, the tree says where the segmentation puts a
/// boundary -- so they are allowed to cut one mark differently. What they may
/// not do is read different letters: a text whose words the analysis drops
/// without a trace is a text one of the two layers does not hold whole.
pub fn analysis_matches_tree(code: &str, source: &str, catalog: &Catalog) {
    let tree = read_and_check(code, source);
    let analysis = NaturalLanguageParser::parse_with(catalog, source);
    assert_eq!(
        analysis.text.source, source,
        "{code}: the analysis does not hold its text"
    );
    let tokens: Vec<String> = tokens(&tree, source)
        .into_iter()
        .filter(|token| TokenKind::of_text(token) != TokenKind::Whitespace)
        .collect();
    let words: Vec<String> = analysis
        .words
        .iter()
        .map(|word| word.word.clone())
        .collect();
    for word in &words {
        assert!(
            word.chars().any(|character| character.is_alphanumeric()),
            "{code}: the analysis read {word:?}, which is no word"
        );
        assert!(
            tokens.concat().contains(word.as_str()),
            "{code}: the analysis read {word:?}, which the tree does not hold: {tokens:?}"
        );
    }
    let letters = |text: &str| -> String {
        text.chars()
            .filter(|character| character.is_alphanumeric())
            .collect()
    };
    let from_analysis = letters(&words.concat());
    let from_tree = letters(&tokens.concat());
    assert!(
        from_tree.starts_with(&from_analysis) || from_tree.contains(&from_analysis),
        "{code}: the analysis reads {from_analysis:?} of {source:?}, and the tree reads {from_tree:?}"
    );
    // Neither layer drops a letter the other reads: the letters they agree on
    // are every letter the shorter one read.
    assert_eq!(
        from_analysis.chars().count(),
        from_analysis
            .chars()
            .filter(|character| from_tree.contains(*character))
            .count(),
        "{code}: the analysis and the tree read different letters of {source:?}"
    );
}

/// Read `source` as `code` with `catalog` and its profile, and write it back:
/// the analysis, and the text the realizer gives it. An error is the reader's
/// or the writer's message, which is what a refusal names.
pub fn try_round_trip(
    catalog: &Catalog,
    profile: &LanguageProfile,
    code: &str,
    source: &str,
) -> Result<String, String> {
    let language = tag(code);
    let analysis = if code == "ja" {
        let morphology = JapaneseMorphology::new(catalog, &profile.case_marking);
        Chunker::new(catalog, profile).analyse_with(source, &language, &morphology)
    } else {
        Chunker::new(catalog, profile).analyse(source, &language)
    }
    .map_err(|error| error.to_string())?;
    analysis.check().map_err(|error| error.to_string())?;
    Realizer::new(catalog)
        .realize(&analysis, &language, profile)
        .map(|written| written.text)
        .map_err(|error| error.to_string())
}

/// Read `source` as `code` and write it back, returning the text written.
pub fn round_trip(
    catalog: &Catalog,
    profile: &LanguageProfile,
    code: &str,
    source: &str,
) -> String {
    try_round_trip(catalog, profile, code, source)
        .unwrap_or_else(|error| panic!("{code} cannot read {source:?}: {error}"))
}

/// The seed a supported language ships with, and the profile that states its
/// shape.
pub fn seed(code: &str) -> Option<(Catalog, LanguageProfile)> {
    Some(match code {
        "en" => (Catalog::seed_english(), LanguageProfile::english()),
        "es" => (Catalog::seed_spanish(), LanguageProfile::spanish()),
        "de" => (Catalog::seed_german(), LanguageProfile::german()),
        "ja" => (Catalog::seed_japanese(), LanguageProfile::japanese()),
        "zh" => (Catalog::seed_chinese(), LanguageProfile::chinese()),
        "ko" => (Catalog::seed_korean(), LanguageProfile::korean()),
        "id" => (Catalog::seed_indonesian(), LanguageProfile::indonesian()),
        "sw" => (Catalog::seed_swahili(), LanguageProfile::swahili()),
        "ar" => (Catalog::seed_arabic(), LanguageProfile::arabic()),
        _ => return None,
    })
}
