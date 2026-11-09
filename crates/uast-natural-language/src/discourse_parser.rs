use std::ops::Range;

use serde::{Deserialize, Serialize};
use uast_core::{
    AttributeValue, LanguageTag, NodeId, NodeType, SourceLanguage, Span, TokenKind, Tree,
    TreeBuilder, TreeError,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{Embedder, NaturalLanguageParser, words};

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
                children.push(reader.paragraph(&mut builder, cursor, start)?);
            }
            children.push(token(&mut builder, source, start, end)?);
            cursor = end;
        }
        if cursor < source.len() {
            children.push(reader.paragraph(&mut builder, cursor, source.len())?);
        }

        let whole = span(0, source.len());
        let body = builder.push(NodeType::DISCOURSE, whole, Vec::new(), &children)?;
        let root = builder.push(
            NodeType::ROOT,
            whole,
            vec![(
                "language".to_string(),
                AttributeValue::Text(SourceLanguage::Natural(language.clone()).to_string()),
            )],
            &[body],
        )?;
        builder.finish(root)
    }

    /// Reads `source` into a tree, naming the language the
    /// [`NaturalLanguageParser`] identifies when it is decided, and `und`
    /// otherwise.
    pub fn parse_detected(source: &str) -> Result<Tree, TreeError> {
        let analysis = NaturalLanguageParser::parse(source);
        let language = match analysis.best() {
            Some(best) if analysis.is_decided() => best.tag().clone(),
            _ => LanguageTag::undetermined(),
        };
        Self::parse(source, &language)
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
            line_breaks += match character {
                // A CRLF pair is one line break.
                '\n' if previous == Some('\r') => 0,
                '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' => 1,
                // A paragraph separator ends a paragraph by itself.
                '\u{2029}' => 2,
                _ => 0,
            };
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

/// The source being read, and the parts of it in another language.
struct Reader<'a> {
    source: &'a str,
    embedder: Option<&'a dyn Embedder>,
    parts: &'a [Range<usize>],
}

impl Reader<'_> {
    /// A `Paragraph` over `source[start..end]`, which begins and ends with a
    /// visible character.
    fn paragraph(
        &mut self,
        builder: &mut TreeBuilder,
        start: usize,
        end: usize,
    ) -> Result<NodeId, TreeError> {
        let source = self.source;
        let text = &source[start..end];
        let mut children = Vec::new();
        // Sentence boundaries, with any that falls inside an embedded part
        // dropped, so the part stays in one sentence.
        let mut segments: Vec<(usize, usize)> = Vec::new();
        for (offset, segment) in text.split_sentence_bound_indices() {
            let segment_start = start + offset;
            let segment_end = segment_start + segment.len();
            match segments.last_mut() {
                Some(last) if self.inside_part(last.1) => last.1 = segment_end,
                _ => segments.push((segment_start, segment_end)),
            }
        }
        for (segment_start, segment_end) in segments {
            // A sentence boundary can fall at a line break inside a paragraph, and
            // the next line's indentation then leads the segment. White space on
            // either side of the visible text is the paragraph's, not the
            // sentence's, so a sentence spans exactly its visible characters.
            let segment = &source[segment_start..segment_end];
            let visible_start = segment_end - segment.trim_start().len();
            let visible_end = segment_start + segment.trim_end().len();
            if visible_start >= visible_end {
                children.push(token(builder, source, segment_start, segment_end)?);
                continue;
            }
            if segment_start < visible_start {
                children.push(token(builder, source, segment_start, visible_start)?);
            }
            children.push(self.sentence(builder, visible_start, visible_end)?);
            if visible_end < segment_end {
                children.push(token(builder, source, visible_end, segment_end)?);
            }
        }
        builder.push(NodeType::PARAGRAPH, span(start, end), Vec::new(), &children)
    }

    /// Whether `offset` falls strictly inside an embedded part.
    fn inside_part(&self, offset: usize) -> bool {
        self.parts
            .iter()
            .any(|part| part.start < offset && offset < part.end)
    }

    /// A `Sentence` whose children are the word-boundary tokens of its text,
    /// and the subtrees of the embedded parts in it.
    fn sentence(
        &mut self,
        builder: &mut TreeBuilder,
        start: usize,
        end: usize,
    ) -> Result<NodeId, TreeError> {
        let mut children = Vec::new();
        let mut cursor = start;
        for part in self.parts {
            if part.start < start || part.end > end {
                continue;
            }
            let Some(embedded) = self.embed(builder, part)? else {
                continue;
            };
            self.words(builder, cursor, part.start, &mut children)?;
            children.push(embedded);
            cursor = part.end;
        }
        self.words(builder, cursor, end, &mut children)?;
        builder.push(NodeType::SENTENCE, span(start, end), Vec::new(), &children)
    }

    /// The word-boundary tokens of `source[start..end]`.
    fn words(
        &self,
        builder: &mut TreeBuilder,
        start: usize,
        end: usize,
        children: &mut Vec<NodeId>,
    ) -> Result<(), TreeError> {
        if start >= end {
            return Ok(());
        }
        for piece in words::pieces(&self.source[start..end]) {
            let piece_start = start + piece.offset;
            children.push(token(
                builder,
                self.source,
                piece_start,
                piece_start + piece.text.len(),
            )?);
        }
        Ok(())
    }

    /// The subtree of an embedded part, placed where it is written, or `None`
    /// when it cannot be read.
    fn embed(
        &self,
        builder: &mut TreeBuilder,
        part: &Range<usize>,
    ) -> Result<Option<NodeId>, TreeError> {
        let Some(tree) = self
            .embedder
            .and_then(|embedder| embedder.read(&self.source[part.clone()]))
        else {
            return Ok(None);
        };
        let (Some(body), Some(language)) =
            (tree.body(), tree.node(tree.root()).attribute("language"))
        else {
            return Ok(None);
        };
        let mark = builder.len();
        match builder.graft(
            &tree,
            body,
            part.start as u64,
            vec![("language".to_string(), language.clone())],
        ) {
            Ok(id) => Ok(Some(id)),
            Err(_) => {
                builder.truncate(mark);
                Ok(None)
            }
        }
    }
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
        vec![(
            "kind".to_string(),
            AttributeValue::Text(kind.as_str().to_string()),
        )],
    )
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).expect("offsets come from one string in order")
}

#[cfg(test)]
mod tests {
    use super::DiscourseParser;
    use uast_core::{AttributeValue, LanguageBearing, LanguageTag, NodeType, SourceLanguage, Tree};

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
            tree.node(tree.root()).attribute("language"),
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
    fn a_paragraph_separator_breaks_by_itself() {
        let source = "One.\u{2029}Two.";
        let tree = parse(source, "en");
        assert_eq!(count(&tree, NodeType::PARAGRAPH), 2);
        let source = "One.\r\nTwo.";
        let tree = parse(source, "en");
        assert_eq!(count(&tree, NodeType::PARAGRAPH), 1, "one CRLF is one line");
    }
}
