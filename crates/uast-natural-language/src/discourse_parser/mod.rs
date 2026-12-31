use std::ops::Range;

use serde::{Deserialize, Serialize};
use uast_core::{
    AttributeKey, LanguageTag, NodeId, NodeType, SourceLanguage, Span, TokenKind, Tree,
    TreeBuilder, TreeError,
};

mod reader;

use crate::{Catalog, Embedder, NaturalLanguageParser, TextForm};
use reader::Reader;

/// Reads text in a human language into a spine tree:
/// `Root { language } › Discourse › Paragraph › Sentence › Token`.
///
/// The tree is lossless (spec 0001 INV-2): every byte of the source is in
/// exactly one `Token`, so concatenating the leaves in order gives the source
/// back. Structure is found with language-neutral rules only:
///
/// - **Paragraphs** are separated by white space that holds a blank line (two
///   or more line breaks) or a Unicode paragraph separator. The separating
///   white space, and any at the start or end of the text, is a `Token` of the
///   `Discourse`.
/// - **Sentences** are the Unicode sentence boundaries of UAX #29. The white
///   space before or after a sentence is a `Token` of its `Paragraph`, so a
///   sentence's span runs from its first visible character to its last.
/// - **Tokens** are word boundaries: UAX #29, plus ICU4X's dictionaries for the
///   scripts written without spaces between words (Thai, Lao, Khmer, Burmese,
///   Chinese, Japanese), classified by [`TokenKind::of_text`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscourseParser;

impl DiscourseParser {
    /// Reads `source`, written in `language`, into a tree.
    pub fn parse(source: &str, language: &LanguageTag) -> Result<Tree, TreeError> {
        Self::read(source, language, None)
    }

    /// Reads `source` as verse: line breaks delimit `Line`s, and the white
    /// space that separates runs of lines delimits `Stanza`s.
    ///
    /// The tree keeps the same shape as prose -- `Root { language, form }
    /// › Discourse › …` -- but a `Stanza` stands where a `Paragraph` would, a
    /// `Line` where a `Sentence` would, and the innermost unit is a `Clause`
    /// rather than a `Sentence`, because a verse line is often a fragment and
    /// calling a fragment a sentence would report a parse failure that never
    /// happened.
    pub fn parse_verse(source: &str, language: &LanguageTag) -> Result<Tree, TreeError> {
        Self::read_form(source, language, TextForm::Verse, None)
    }

    /// Reads `source` in `form`.
    pub fn parse_form(
        source: &str,
        language: &LanguageTag,
        form: TextForm,
    ) -> Result<Tree, TreeError> {
        Self::read_form(source, language, form, None)
    }

    /// Reads `source`, written in `language`, into a tree in which each part
    /// the `embedder` finds is the subtree it reads, with its own `language`
    /// (spec 0001 §4.3): a sentence that states `$x^2 = 4$` holds the formula's
    /// tree. A part is one item of its sentence, and no sentence boundary falls
    /// inside it; a part that would cross a paragraph break, or that the
    /// embedder cannot read, stays words.
    pub fn parse_embedding(
        source: &str,
        language: &LanguageTag,
        embedder: &dyn Embedder,
    ) -> Result<Tree, TreeError> {
        Self::read(source, language, Some(embedder))
    }

    fn read(
        source: &str,
        language: &LanguageTag,
        embedder: Option<&dyn Embedder>,
    ) -> Result<Tree, TreeError> {
        Self::read_form(source, language, TextForm::Prose, embedder)
    }

    fn read_form(
        source: &str,
        language: &LanguageTag,
        form: TextForm,
        embedder: Option<&dyn Embedder>,
    ) -> Result<Tree, TreeError> {
        let mut builder = TreeBuilder::new();
        let mut children = Vec::new();
        let breaks = paragraph_breaks(source);
        let mut last_end = 0;
        let parts: Vec<Range<usize>> = embedder
            .map(|embedder| embedder.find(source))
            .unwrap_or_default()
            .into_iter()
            .filter(|part| {
                // Parts out of order or overlapping one already kept are dropped.
                if part.start < last_end {
                    return false;
                }
                part.start < part.end
                    && part.end <= source.len()
                    && source.is_char_boundary(part.start)
                    && source.is_char_boundary(part.end)
                    && !breaks
                        .iter()
                        .any(|&(start, end)| start < part.end && part.start < end)
                    && {
                        last_end = part.end;
                        true
                    }
            })
            .collect();
        let mut reader = Reader {
            source,
            embedder,
            parts: &parts,
        };

        let mut cursor = 0;
        for (start, end) in breaks.iter().copied() {
            if cursor < start {
                children.push(match form {
                    TextForm::Prose => reader.paragraph(&mut builder, cursor, start)?,
                    TextForm::Verse => reader.stanza(&mut builder, cursor, start)?,
                });
            }
            children.push(token(&mut builder, source, start, end)?);
            cursor = end;
        }
        if cursor < source.len() {
            children.push(match form {
                TextForm::Prose => reader.paragraph(&mut builder, cursor, source.len())?,
                TextForm::Verse => reader.stanza(&mut builder, cursor, source.len())?,
            });
        }

        let whole = span(0, source.len());
        let body = builder.push(NodeType::DISCOURSE, whole, Vec::new(), &children)?;
        let root = builder.push(
            NodeType::ROOT,
            whole,
            vec![
                AttributeKey::Language.text(SourceLanguage::Natural(language.clone()).to_string()),
                AttributeKey::Form.text(form.name()),
            ],
            &[body],
        )?;
        builder.finish(root)
    }

    /// Reads `source` into a tree, naming the language the
    /// [`NaturalLanguageParser`] identifies when it is decided, and `und`
    /// otherwise.
    ///
    /// The identification uses [`Catalog::builtin`], which is a worked
    /// example rather than a language pack: eight languages and a lexicon of
    /// thirteen headwords. Pass your own catalog to
    /// [`parse_detected_with`](Self::parse_detected_with) for real text.
    pub fn parse_detected(source: &str) -> Result<Tree, TreeError> {
        Self::parse_detected_with(Catalog::builtin(), source)
    }

    /// [`parse_detected`](Self::parse_detected) against `catalog`:
    /// identification is only as good as the lexicon it is given, and a
    /// catalog of your own is what turns it from a demonstration into a
    /// decision about your text.
    pub fn parse_detected_with(catalog: &Catalog, source: &str) -> Result<Tree, TreeError> {
        Self::parse(source, &detected_language(catalog, source))
    }

    /// [`parse_detected`](Self::parse_detected), with the parts of the text
    /// written in another language read into subtrees of their own, as
    /// [`parse_embedding`](Self::parse_embedding) reads them.
    pub fn parse_detected_embedding(
        source: &str,
        embedder: &dyn Embedder,
    ) -> Result<Tree, TreeError> {
        Self::parse_detected_with_embedding(Catalog::builtin(), source, embedder)
    }

    /// [`parse_detected_with`](Self::parse_detected_with), with embedded
    /// languages read as [`parse_embedding`](Self::parse_embedding) reads
    /// them: the language of the text is identified, and so are the parts the
    /// embedder finds, each by its own reader.
    pub fn parse_detected_with_embedding(
        catalog: &Catalog,
        source: &str,
        embedder: &dyn Embedder,
    ) -> Result<Tree, TreeError> {
        let language = detected_language(catalog, source);
        Self::parse_embedding(source, &language, embedder)
    }
}

/// The language `catalog`'s analysis decides `source` is written in, and `und`
/// when it decides nothing: the tree says what the evidence says, and does not
/// guess between rivals (spec 0001 §4.3).
///
/// The decision is the graded fits' (FF-6, FF-7), so the tag is the decided
/// language and never a ranked leader that cleared no floor.
fn detected_language(catalog: &Catalog, source: &str) -> LanguageTag {
    NaturalLanguageParser::parse_with(catalog, source)
        .fits
        .decided_language()
        .cloned()
        .unwrap_or_else(LanguageTag::undetermined)
}

/// How many line breaks `character` adds after `previous`.
///
/// This is the one definition of a line break that both readings share: the
/// prose reader counts them to find paragraph breaks, and the verse reader ends
/// a line at each one. Splitting the definition is how a verse reader comes to
/// split on LF alone and silently merge lines that end in CR or U+2028.
pub(crate) fn line_break_weight(character: char, previous: Option<char>) -> usize {
    match character {
        // A CRLF pair is one line break, not two.
        '\n' if previous == Some('\r') => 0,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' => 1,
        // A paragraph separator ends a paragraph by itself.
        '\u{2029}' => 2,
        _ => 0,
    }
}

/// The white-space runs that separate paragraphs, in order: any run at the
/// start or end of the text, and any run that holds a blank line.
fn paragraph_breaks(source: &str) -> Vec<(usize, usize)> {
    let mut breaks = Vec::new();
    let mut run: Option<usize> = None;
    let mut line_breaks = 0;
    let mut previous = None;

    let mut close = |start: usize, end: usize, line_breaks: usize| {
        if start == 0 || end == source.len() || line_breaks >= 2 {
            breaks.push((start, end));
        }
    };

    for (index, character) in source.char_indices() {
        if character.is_whitespace() {
            run.get_or_insert(index);
            line_breaks += line_break_weight(character, previous);
        } else if let Some(start) = run.take() {
            close(start, index, line_breaks);
            line_breaks = 0;
        }
        previous = Some(character);
    }
    if let Some(start) = run {
        close(start, source.len(), line_breaks);
    }
    breaks
}

fn token(
    builder: &mut TreeBuilder,
    source: &str,
    start: usize,
    end: usize,
) -> Result<NodeId, TreeError> {
    let kind = TokenKind::of_text(&source[start..end]);
    builder.push_leaf(
        NodeType::TOKEN,
        span(start, end),
        vec![AttributeKey::Kind.text(kind.as_str())],
    )
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).expect("offsets come from one string in order")
}

#[cfg(test)]
mod tests {
    use super::{DiscourseParser, Embedder};
    use crate::{Catalog, NaturalLanguageParser};
    use std::ops::Range;
    use uast_core::{
        AttributeValue, Language, LanguageBearing, LanguageFamily, LanguageTag, Lexeme, NodeType,
        SourceLanguage, Tree,
    };

    fn parse(source: &str, tag: &str) -> Tree {
        let tag: LanguageTag = tag.parse().expect("valid tag");
        DiscourseParser::parse(source, &tag).expect("well-formed")
    }

    fn leaves(tree: &Tree, source: &str) -> String {
        tree.pre_order_ids()
            .into_iter()
            .map(|id| tree.node(id))
            .filter(|node| node.node_type == NodeType::TOKEN)
            .map(|node| &source[node.span.start as usize..node.span.end as usize])
            .collect()
    }

    fn count(tree: &Tree, node_type: NodeType) -> usize {
        tree.pre_order_ids()
            .into_iter()
            .filter(|&id| tree.node(id).node_type == node_type)
            .count()
    }

    fn texts(tree: &Tree, source: &str, node_type: NodeType) -> Vec<String> {
        tree.pre_order_ids()
            .into_iter()
            .map(|id| tree.node(id))
            .filter(|node| node.node_type == node_type)
            .map(|node| source[node.span.start as usize..node.span.end as usize].to_string())
            .collect()
    }

    #[test]
    fn paragraphs_and_sentences_are_found_and_nothing_is_lost() {
        let source = "\n  The cat sat. It was warm!\nStill warm?\n\n\r\nA second paragraph.  \n";
        let tree = parse(source, "en");
        assert_eq!(leaves(&tree, source), source);
        assert_eq!(
            texts(&tree, source, NodeType::PARAGRAPH),
            [
                "The cat sat. It was warm!\nStill warm?",
                "A second paragraph."
            ]
        );
        assert_eq!(
            texts(&tree, source, NodeType::SENTENCE),
            [
                "The cat sat.",
                "It was warm!",
                "Still warm?",
                "A second paragraph."
            ]
        );
    }

    #[test]
    fn the_root_names_the_language_and_holds_a_discourse() {
        let tree = parse("Hola, mundo.", "es-MX");
        assert_eq!(
            tree.natural_language().unwrap(),
            Some("es-MX".parse().unwrap())
        );
        let body = tree.body().expect("a body");
        assert_eq!(tree.node(body).node_type, NodeType::DISCOURSE);
    }

    #[test]
    fn a_tag_spelled_like_a_legacy_grammar_name_keeps_its_escape() {
        let tree = parse("Mɔ ni ji.", "ada");
        assert_eq!(
            tree.node(tree.root())
                .attribute(uast_core::AttributeKey::Language),
            Some(&AttributeValue::Text("natural:ada".into()))
        );
        assert!(matches!(
            tree.source_language().unwrap(),
            Some(SourceLanguage::Natural(_))
        ));
    }

    #[test]
    fn tokens_carry_their_class() {
        let source = "Pay 42 € now.";
        let tree = parse(source, "en");
        let kinds: Vec<_> = tree
            .pre_order_ids()
            .into_iter()
            .map(|id| tree.node(id))
            .filter(|node| node.node_type == NodeType::TOKEN)
            .filter_map(|node| node.attribute("kind").and_then(AttributeValue::as_text))
            .map(str::to_string)
            .collect();
        assert_eq!(
            kinds,
            [
                "word",
                "whitespace",
                "number",
                "whitespace",
                "symbol",
                "whitespace",
                "word",
                "symbol"
            ]
        );
    }

    #[test]
    fn every_script_round_trips() {
        for (source, tag) in [
            ("Привет. Как дела?", "ru"),
            ("مرحبا بالعالم. كيف حالك؟", "ar"),
            ("שלום עולם.", "he"),
            ("我们今天去学校。明天不去。", "zh-Hans"),
            ("日本語の文章です。二つ目。", "ja"),
            ("ไปโรงเรียนแล้ว", "th"),
            ("नमस्ते दुनिया। कैसे हो?", "hi"),
            ("ʻŌlelo Hawaiʻi.", "haw"),
            ("qaŋittaalillaŋŋiliqtuq.", "iu-Latn"),
            ("Mi estas feliĉa. Ĉu vi?", "eo"),
            ("👩‍👩‍👧 x²+y² ∀x∈ℝ", "und"),
            ("", "und"),
            ("   \n\n  ", "en"),
        ] {
            let tree = parse(source, tag);
            assert_eq!(leaves(&tree, source), source, "{tag}");
        }
    }

    #[test]
    fn sentence_terminators_of_other_scripts_end_sentences() {
        let source = "我们今天去学校。明天不去。";
        let tree = parse(source, "zh");
        assert_eq!(count(&tree, NodeType::SENTENCE), 2);
        let source = "नमस्ते दुनिया। कैसे हो?";
        let tree = parse(source, "hi");
        assert_eq!(count(&tree, NodeType::SENTENCE), 2);
    }

    #[test]
    fn indentation_after_a_line_break_belongs_to_the_paragraph() {
        for source in ["A\n  B", "A\r\n  B", "A\u{2028}  B", "One.  \n\t Two."] {
            let tree = parse(source, "en");
            assert_eq!(leaves(&tree, source), source, "{source:?}");
            for sentence in texts(&tree, source, NodeType::SENTENCE) {
                assert_eq!(sentence.trim(), sentence, "{source:?}");
            }
            assert_eq!(count(&tree, NodeType::SENTENCE), 2, "{source:?}");
        }
    }

    #[test]
    fn scripts_without_spaces_get_word_tokens() {
        for (source, tag, words) in [
            ("ไปโรงเรียนแล้ว", "th", vec!["ไป", "โรงเรียน", "แล้ว"]),
            (
                "我们今天去学校。",
                "zh",
                vec!["我们", "今天", "去", "学校", "。"],
            ),
        ] {
            let tree = parse(source, tag);
            assert_eq!(texts(&tree, source, NodeType::TOKEN), words, "{tag}");
        }
    }

    #[test]
    fn white_space_only_text_has_no_paragraphs() {
        let source = " \n\n ";
        let tree = parse(source, "en");
        assert_eq!(count(&tree, NodeType::PARAGRAPH), 0);
        assert_eq!(leaves(&tree, source), source);
    }

    #[test]
    fn detection_names_the_language_or_leaves_it_undetermined() {
        let tree = DiscourseParser::parse_detected("The colour is grey.").unwrap();
        let tag = tree.natural_language().unwrap().expect("a tag");
        assert!(tag.as_str().starts_with("en"), "{tag}");
        let tree = DiscourseParser::parse_detected("zzz qqq").unwrap();
        assert!(tree.natural_language().unwrap().unwrap().is_undetermined());
    }

    #[test]
    fn detection_uses_the_catalog_it_is_given() {
        let catalog = Catalog {
            languages: vec![Language {
                name: "Klingon".to_string(),
                code: "tlh".parse::<LanguageTag>().expect("valid language tag"),
                family: LanguageFamily::Constructed,
                lineage: Vec::new(),
                dialects: Vec::new(),
                scripts: Vec::new(),
            }],
            lexicon: vec![Lexeme {
                headword: "nuqneH".to_string(),
                language: "tlh".parse::<LanguageTag>().expect("valid language tag"),
                upos: None,
                spellings: Vec::new(),
                inflections: Vec::new(),
                ..Lexeme::default()
            }],
        };

        // The catalog given is the one scored: its one word ranks Klingon
        // first and fits it — on lexicon evidence alone, because a constructed
        // language claims no script here, so the fit is 250_000, below the
        // floor (FF-3, FF-4). Detection therefore leaves the tree undetermined.
        let analysis = NaturalLanguageParser::parse_with(&catalog, "nuqneH");
        let tlh = "tlh".parse::<LanguageTag>().expect("valid language tag");
        assert_eq!(analysis.best().map(|h| h.tag()), Some(&tlh));
        assert_eq!(analysis.fits.fit_ppm(&tlh), 250_000);
        assert!(!analysis.is_decided());
        let tree = DiscourseParser::parse_detected_with(&catalog, "nuqneH").expect("reads");
        assert!(
            tree.natural_language()
                .expect("a language")
                .expect("a tag")
                .is_undetermined()
        );

        // The built-in catalog has never seen the word, so the same text is
        // left undetermined rather than guessed at.
        let tree = DiscourseParser::parse_detected("nuqneH").expect("reads");
        assert!(
            tree.natural_language()
                .expect("a language")
                .expect("a tag")
                .is_undetermined()
        );

        // A catalog that makes one language the only claimant of the script
        // the text is written in decides that language: the graded fit is
        // taken against the catalog it is given (FF-2).
        let mut spanish_only = Catalog::builtin().clone();
        spanish_only
            .languages
            .retain(|language| language.code.as_str() == "es");
        let tree = DiscourseParser::parse_detected_with(&spanish_only, "Der Hund sieht den Mann.")
            .expect("reads");
        assert_eq!(
            tree.natural_language().expect("a language"),
            Some("es".parse::<LanguageTag>().expect("valid language tag"))
        );
    }

    #[test]
    fn a_one_language_catalog_decides_its_script_by_fit_not_by_rationale() {
        // The legacy ranking still calls the script shared — Greek and Georgian
        // have rivals elsewhere — but the graded fit is taken against the
        // catalog it is given (FF-2), so with one claimant of the script the
        // passage clears the floor on script and orthography (FF-6).
        for (source, code) in [("ἄνδρα μοι ἔννεπε", "el"), ("მარგალური ნინა", "ka")]
        {
            let mut catalog = Catalog::builtin().clone();
            catalog
                .languages
                .retain(|language| language.code.as_str() == code);
            catalog.lexicon.clear();
            let analysis = NaturalLanguageParser::parse_with(&catalog, source);
            assert!(analysis.is_decided(), "{source:?}: {:?}", analysis.fits);
            assert_eq!(
                analysis.fits.decided_language().map(|tag| tag.as_str()),
                Some(code),
                "{source:?}"
            );
            assert!(
                analysis
                    .hypotheses
                    .iter()
                    .all(|hypothesis| !hypothesis.is_finding()),
                "{source:?}: {:?}",
                analysis.hypotheses
            );
            let tree = DiscourseParser::parse_detected_with(&catalog, source).expect("it parses");
            assert_eq!(
                tree.natural_language()
                    .expect("a language")
                    .map(|tag| tag.as_str().to_string()),
                Some(code.to_string()),
                "{source:?}"
            );
        }
    }

    #[test]
    fn the_graded_decision_names_the_language_and_the_tree_records_it() {
        // FF-7: the decision is the graded fits', and the tree records the
        // decided language — never a ranked leader that cleared no floor.
        let source = "안녕하세요 안녕하세요 안녕하세요 안녕하세요.";
        let analysis = NaturalLanguageParser::parse(source);
        assert!(
            analysis.is_decided(),
            "Hangul is Korean's alone: {:?}",
            analysis.fits
        );
        assert_eq!(
            analysis.fits.decided_language().map(|tag| tag.as_str()),
            Some("ko")
        );
        let tree = DiscourseParser::parse_detected(source).expect("it parses");
        assert_eq!(
            tree.natural_language()
                .expect("a language")
                .expect("a tag")
                .as_str(),
            "ko"
        );
        // A passage of three scripts has no script that holds the majority,
        // so the graded score refuses it even though the ranking names Korean:
        // 317_461 is below the floor (FF-6).
        let mixed = "안녕하세요 안녕하세요 안녕하세요 안녕하세요 բարեւ ձեզ բարեւ აქ";
        let analysis = NaturalLanguageParser::parse(mixed);
        assert_eq!(analysis.best().map(|h| h.tag().as_str()), Some("ko"));
        assert!(!analysis.is_decided(), "{:?}", analysis.fits);
        let tree = DiscourseParser::parse_detected(mixed).expect("it parses");
        assert!(
            tree.natural_language()
                .expect("a language")
                .expect("a tag")
                .is_undetermined()
        );
    }

    /// A part between parentheses, read as French.
    struct Parenthesised;

    impl Embedder for Parenthesised {
        fn find(&self, source: &str) -> Vec<Range<usize>> {
            let mut parts = Vec::new();
            let mut start = None;
            for (at, character) in source.char_indices() {
                match character {
                    '(' if start.is_none() => start = Some(at),
                    ')' => {
                        if let Some(from) = start.take() {
                            parts.push(from..at + 1);
                        }
                    }
                    _ => {}
                }
            }
            parts
        }

        fn read(&self, text: &str) -> Option<Tree> {
            Some(parse(text, "fr"))
        }
    }

    #[test]
    fn detection_with_an_embedder_reads_the_parts_in_their_own_language() {
        let source = "The colour is grey (le chat est gris).";
        let tree =
            DiscourseParser::parse_detected_embedding(source, &Parenthesised).expect("reads");
        assert_eq!(leaves(&tree, source), source);
        let french = tree
            .pre_order_ids()
            .into_iter()
            .filter(|&id| {
                matches!(
                    tree.node(id).source_language(),
                    Ok(Some(SourceLanguage::Natural(ref tag))) if tag.as_str() == "fr"
                )
            })
            .count();
        assert_eq!(french, 1, "the parenthesised part is one French subtree");
    }

    #[test]
    fn a_paragraph_separator_breaks_by_itself() {
        let source = "One.\u{2029}Two.";
        let tree = parse(source, "en");
        assert_eq!(count(&tree, NodeType::PARAGRAPH), 2);
        let source = "One.\r\nTwo.";
        let tree = parse(source, "en");
        assert_eq!(count(&tree, NodeType::PARAGRAPH), 1, "one CRLF is one line");
    }
}
