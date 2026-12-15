//! Every text in the corpus, read.
//!
//! The tests here do not know one language from another: they take each file
//! the manifest names, read every text in it as that file's tag, and hold the
//! tree to the rules the tree layer states for every language -- lossless
//! tokens, one discourse, paragraphs and sentences named in order, the root's
//! language, white space kept where it is written, and the same answer given
//! twice. A language's own corner cases are the files under `tests/corpus/`;
//! what is left here is the layer underneath all of them.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{manifest, paragraphs, read_and_check, read_twice, sentences, texts, tokens};

#[test]
fn every_text_of_every_language_reads_losslessly() {
    let mut read = 0;
    for entry in manifest() {
        for text in texts(entry.file) {
            read_and_check(entry.tag, text);
            read += 1;
        }
    }
    // A guard against a corpus that loses its lines: every file's texts must
    // be here, or the loop above reads a language as empty and passes.
    assert!(
        read >= 150,
        "the corpus read {read} texts; the files must hold at least 150"
    );
}

#[test]
fn reading_the_corpus_twice_gives_the_same_trees_and_the_same_detection() {
    for entry in manifest() {
        for text in texts(entry.file) {
            read_twice(entry.tag, text);
        }
    }
}

#[test]
fn the_tree_holds_every_token_of_the_source_in_order() {
    for entry in manifest() {
        for text in texts(entry.file) {
            let tree = read_and_check(entry.tag, text);
            let leaves = tokens(&tree, text);
            assert_eq!(
                leaves.concat(),
                text,
                "{}: the tokens of {text:?}",
                entry.tag
            );
            // No token is empty, and no token crosses a byte that is not a
            // character boundary: a token is a slice of the source.
            for token in &leaves {
                assert!(!token.is_empty(), "{}: an empty token", entry.tag);
                assert!(
                    text.contains(token.as_str()),
                    "{}: {token:?} is not in {text:?}",
                    entry.tag
                );
            }
        }
    }
}

#[test]
fn a_sentence_is_what_its_paragraph_holds_and_nothing_is_dropped_between_them() {
    for entry in manifest() {
        for text in texts(entry.file) {
            let tree = read_and_check(entry.tag, text);
            let sentences = sentences(&tree, text);
            let paragraphs = paragraphs(&tree, text);
            // Every sentence is inside exactly one paragraph, and the letters
            // the paragraphs hold are the letters the sentences hold: a
            // paragraph may add the white space between its sentences, but no
            // word.
            let letters = |text: &str| -> String {
                text.chars()
                    .filter(|character| !character.is_whitespace())
                    .collect()
            };
            assert_eq!(
                letters(&paragraphs.concat().replace('\u{2029}', "")),
                letters(&sentences.concat()),
                "{}: the paragraphs and sentences of {text:?} hold different letters",
                entry.tag
            );
            for sentence in &sentences {
                let holders = paragraphs
                    .iter()
                    .filter(|paragraph| paragraph.contains(sentence.as_str()))
                    .count();
                assert_eq!(
                    holders, 1,
                    "{}: the sentence {sentence:?} of {text:?} is in {holders} paragraphs",
                    entry.tag
                );
            }
        }
    }
}

#[test]
fn white_space_between_sentences_belongs_to_the_paragraph_and_not_to_a_sentence() {
    for entry in manifest() {
        for text in texts(entry.file) {
            let tree = read_and_check(entry.tag, text);
            for sentence in sentences(&tree, text) {
                assert!(
                    sentence.trim() == sentence,
                    "{}: the sentence {sentence:?} of {text:?} carries white space",
                    entry.tag
                );
            }
        }
    }
}

#[test]
fn a_paragraph_break_is_a_blank_line_or_a_paragraph_separator_and_nothing_else() {
    for entry in manifest() {
        for text in texts(entry.file) {
            let tree = read_and_check(entry.tag, text);
            let paragraphs = paragraphs(&tree, text);
            // The text's own paragraph breaks, as the layer defines them: a run
            // of white space holding two line breaks, or a paragraph separator.
            let breaks = text.matches("\n\n").count() + text.matches("\u{2029}").count();
            assert_eq!(
                paragraphs.len(),
                breaks + 1,
                "{}: {text:?} reads as {} paragraphs and holds {breaks} breaks",
                entry.tag,
                paragraphs.len()
            );
            // A line that is one break and no text is no paragraph.
            assert!(
                paragraphs.iter().all(|paragraph| !paragraph.is_empty()),
                "{}: {text:?} holds an empty paragraph",
                entry.tag
            );
        }
    }
}

#[test]
fn a_paragraph_separator_ends_a_paragraph_and_a_line_break_does_not() {
    // The rule is the layer's, not a language's: the same two characters make
    // the same paragraphs whatever tag the text is read as.
    for entry in manifest() {
        let source = "One.\u{2029}Two.";
        let tree = read_and_check(entry.tag, source);
        assert_eq!(
            paragraphs(&tree, source),
            ["One.", "Two."],
            "{}: a paragraph separator",
            entry.tag
        );
        let source = "One.\nTwo.";
        let tree = read_and_check(entry.tag, source);
        assert_eq!(
            paragraphs(&tree, source),
            ["One.\nTwo."],
            "{}: one line break",
            entry.tag
        );
        let source = "One.\r\nTwo.";
        let tree = read_and_check(entry.tag, source);
        assert_eq!(
            paragraphs(&tree, source),
            ["One.\r\nTwo."],
            "{}: one CRLF",
            entry.tag
        );
    }
}

#[test]
fn an_empty_text_is_a_root_and_a_discourse_with_nothing_in_them() {
    for entry in manifest() {
        for source in ["", " ", "\n", "  \n \n "] {
            let tree = read_and_check(entry.tag, source);
            assert!(
                paragraphs(&tree, source).is_empty(),
                "{}: {source:?} made a paragraph",
                entry.tag
            );
            assert!(
                sentences(&tree, source).is_empty(),
                "{}: {source:?} made a sentence",
                entry.tag
            );
            // The white space is still a token of the discourse, so the source
            // comes back from the tree even when it holds no word.
            assert_eq!(
                tokens(&tree, source).concat(),
                source,
                "{}: the white space of {source:?}",
                entry.tag
            );
        }
    }
}
