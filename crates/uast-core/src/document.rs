use crate::Fragment;
use crate::Line;
use crate::TokenKind;
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub source: String,
    pub lines: Vec<Line>,
}

impl Document {
    /// Builds a document from already-decoded text, splitting it into
    /// tokenized lines. An empty source yields a document with no lines,
    /// while a lone newline yields two empty lines, mirroring
    /// [`Uast::from_text`](crate::Uast::from_text).
    pub fn new(source: String) -> Self {
        let lines = source
            .split_inclusive('\n')
            .map(|raw_line| {
                let ends_with_newline = raw_line.ends_with('\n');
                let content = raw_line.strip_suffix('\n').unwrap_or(raw_line);
                let content = if ends_with_newline {
                    content.strip_suffix('\r').unwrap_or(content)
                } else {
                    content
                };

                Line {
                    fragments: tokenize(content),
                    ends_with_newline,
                }
            })
            .collect::<Vec<_>>();

        let mut lines = lines;
        if source.ends_with('\n') {
            lines.push(Line {
                fragments: Vec::new(),
                ends_with_newline: false,
            });
        }

        Self { source, lines }
    }
}

fn tokenize(content: &str) -> Vec<Fragment> {
    let mut fragments = Vec::new();
    let mut current = String::new();
    let mut current_kind: Option<TokenKind> = None;

    // Grapheme clusters, not characters, so a base and every mark that modifies
    // it stay in one fragment: that is the pre-tokenizer's `[\p{L}\p{M}]+` rule
    // and the Unicode answer to it, since std has no mark predicate.
    for cluster in content.graphemes(true) {
        let Some(base) = cluster.chars().next() else {
            continue;
        };
        if base.is_whitespace() && cluster.chars().count() > 1 {
            // A cluster can start with a space and carry a trailing mark. The
            // mark is not white space, so the scalars are taken one at a time
            // rather than letting the space claim them.
            for character in cluster.chars() {
                let mut buffer = [0u8; 4];
                push_text(
                    &mut fragments,
                    &mut current,
                    &mut current_kind,
                    character.encode_utf8(&mut buffer),
                );
            }
        } else {
            push_text(&mut fragments, &mut current, &mut current_kind, cluster);
        }
    }

    push_fragment(&mut fragments, &mut current, current_kind);
    fragments
}

/// Appends `text` to the fragment being built, closing it first when the class
/// changes.
fn push_text(
    fragments: &mut Vec<Fragment>,
    current: &mut String,
    current_kind: &mut Option<TokenKind>,
    text: &str,
) {
    let kind = TokenKind::of_text(text);
    if current_kind.is_some() && *current_kind != Some(kind) {
        push_fragment(fragments, current, current_kind.take());
    }
    *current_kind = Some(kind);
    current.push_str(text);
}

/// Closes the fragment being built, if there is one.
fn push_fragment(fragments: &mut Vec<Fragment>, current: &mut String, kind: Option<TokenKind>) {
    if current.is_empty() {
        return;
    }

    let value = std::mem::take(current);
    let fragment = match kind {
        Some(TokenKind::Word) => Fragment::Word(value),
        Some(TokenKind::Number) => Fragment::Number(value),
        Some(TokenKind::Symbol) => Fragment::Symbol(value),
        Some(TokenKind::Whitespace) => Fragment::Whitespace(value),
        // `Comment` and `Other` are never produced by the segmenter.
        Some(TokenKind::Comment | TokenKind::Other) | None => return,
    };

    fragments.push(fragment);
}

#[cfg(test)]
mod tests {
    use super::Document;
    use crate::Fragment;

    #[test]
    fn empty_sources_yield_the_documented_line_boundaries() {
        assert!(Document::new(String::new()).lines.is_empty());

        let lone_newline = Document::new("\n".to_string());
        assert_eq!(lone_newline.lines.len(), 2);
        assert!(
            lone_newline
                .lines
                .iter()
                .all(|line| line.fragments.is_empty())
        );
    }

    #[test]
    fn marks_join_the_run_they_belong_to_in_every_script() {
        // Printable scalars are written as character literals; a combining mark
        // is written as an escape because the character has no width of its own.
        //
        // Ka, virama, ssa.
        let devanagari: String = ['क', '\u{094D}', 'ष'].iter().collect();
        assert_eq!(devanagari.chars().count(), 3);
        assert_eq!(
            Document::new(devanagari.clone()).lines[0].fragments,
            vec![Fragment::Word(devanagari)]
        );
        // Kaf, fatha, teh, fatha, beh: Arabic harakat are marks.
        let arabic: String = ['ك', '\u{064E}', 'ت', '\u{064E}', 'ب'].iter().collect();
        assert_eq!(arabic.chars().count(), 5);
        assert_eq!(
            Document::new(arabic.clone()).lines[0].fragments,
            vec![Fragment::Word(arabic)]
        );
        // Ko kai, mai han akat, sara a: a Thai vowel sign is a mark.
        let thai: String = ['ก', '\u{0E31}', 'า'].iter().collect();
        assert_eq!(thai.chars().count(), 3);
        assert_eq!(
            Document::new(thai.clone()).lines[0].fragments,
            vec![Fragment::Word(thai)]
        );
    }

    #[test]
    fn a_mark_after_a_space_is_not_white_space() {
        // A space and a following mark form one grapheme cluster, and a mark is
        // not white space, so it gets a fragment of its own.
        let text: String = [' ', '\u{0301}'].iter().collect();
        assert_eq!(text.chars().count(), 2);
        assert_eq!(
            Document::new(text).lines[0].fragments,
            vec![
                Fragment::Whitespace(" ".to_string()),
                Fragment::Symbol("\u{0301}".to_string()),
            ]
        );
    }

    #[test]
    fn kana_punctuation_splits_the_word_run() {
        // A katakana middle dot sits inside the kana block but is punctuation,
        // so it separates two kana runs.
        assert_eq!(
            Document::new("あ・い".to_string()).lines[0].fragments,
            vec![
                Fragment::Word("あ".to_string()),
                Fragment::Symbol("・".to_string()),
                Fragment::Word("い".to_string()),
            ]
        );
    }

    #[test]
    fn the_cjk_split_classes_form_word_runs() {
        assert_eq!(
            Document::new("漢字かなカナ".to_string()).lines[0].fragments,
            vec![Fragment::Word("漢字かなカナ".to_string())]
        );
    }

    #[test]
    fn the_ascii_class_splits_into_words_numbers_symbols_and_space() {
        assert_eq!(
            Document::new("a=1+2".to_string()).lines[0].fragments,
            vec![
                Fragment::Word("a".to_string()),
                Fragment::Symbol("=".to_string()),
                Fragment::Number("1".to_string()),
                Fragment::Symbol("+".to_string()),
                Fragment::Number("2".to_string()),
            ]
        );
        assert_eq!(
            Document::new("x y".to_string()).lines[0].fragments,
            vec![
                Fragment::Word("x".to_string()),
                Fragment::Whitespace(" ".to_string()),
                Fragment::Word("y".to_string()),
            ]
        );
    }

    #[test]
    fn fullwidth_punctuation_is_a_symbol_run() {
        assert_eq!(
            Document::new("世界！".to_string()).lines[0].fragments,
            vec![
                Fragment::Word("世界".to_string()),
                Fragment::Symbol("！".to_string()),
            ]
        );
    }
}
