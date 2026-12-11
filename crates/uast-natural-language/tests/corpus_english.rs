//! The corner cases of English, as the corpus records them.
//!
//! English is the language the tree layer was first written for, and its
//! corners are mostly about its punctuation: an abbreviation's full stop, a
//! decimal point, an ellipsis, a quotation that closes a sentence, and the
//! white space a paragraph break is made of. The tree layer reads them by
//! UAX #29 and by nothing else -- it does not know that `Mr` is an
//! abbreviation -- and these tests say what that costs and what it does not.

mod nl_corpus;

use nl_corpus as corpus;

use corpus::{paragraphs, read_and_check, sentences, tokens};

/// The sentence texts of `source`.
fn sentences_of(source: &str) -> Vec<String> {
    let tree = read_and_check("en", source);
    corpus::sentences(&tree, source)
}

/// The token texts of `source`.
fn tokens_of(source: &str) -> Vec<String> {
    let tree = read_and_check("en", source);
    tokens(&tree, source)
}

#[test]
fn a_decimal_point_inside_a_number_is_not_the_end_of_a_sentence() {
    // 3.5 is one token and one number, and the full stop after it ends the
    // sentence: a reader that split at every point would make *5.* a sentence.
    assert_eq!(
        sentences_of("The value is 3.5. The other is 40."),
        ["The value is 3.5.", "The other is 40."]
    );
    assert_eq!(tokens_of("3.5"), ["3.5"]);
    // A dotted version number is one token too, and one sentence.
    assert_eq!(
        sentences_of("Section 3.2.1 is here."),
        ["Section 3.2.1 is here."]
    );
    assert_eq!(tokens_of("3.2.1"), ["3.2.1"]);
}

#[test]
fn an_abbreviation_s_full_stop_ends_a_sentence_because_nothing_says_it_does_not() {
    // `Mr.` is read exactly as UAX #29 reads it: a boundary after a full stop
    // that is followed by a capital letter. The tree layer does not keep a
    // list of abbreviations -- a list would be a dictionary of one language in
    // a layer meant for all -- so the title is a sentence and what follows is
    // one too, and both are lossless. This is the cost recorded as a test.
    let source = "Mr. Smith went to Washington.";
    assert_eq!(sentences_of(source), ["Mr.", "Smith went to Washington."]);
    // A full stop that no capital follows is not a boundary: `e.g` and `i.e`
    // are read as one token ending in their point, and the sentence goes on.
    assert_eq!(
        sentences_of("e.g. this, i.e. that."),
        ["e.g. this, i.e. that."]
    );
    assert_eq!(tokens_of("e.g."), ["e.g", "."]);
}

#[test]
fn an_ellipsis_and_a_quotation_keep_their_marks_with_their_sentence() {
    // Three full stops are three boundaries, and the sentence that ends with
    // them ends after the last one.
    assert_eq!(
        sentences_of("Wait... What happened?"),
        ["Wait...", "What happened?"]
    );
    assert_eq!(tokens_of("..."), [".", ".", "."]);
    // A quotation closes after the full stop inside it, and the closing mark
    // belongs to the sentence rather than to the next one.
    let source = "She said, \"I am here.\"";
    assert_eq!(sentences_of(source), [source]);
    assert_eq!(
        tokens_of(source),
        [
            "She", " ", "said", ",", " ", "\"", "I", " ", "am", " ", "here", ".", "\""
        ]
    );
    // An interrobang ends the sentence, and a run of `?!` ends it once.
    assert_eq!(sentences_of("You did what‽"), ["You did what‽"]);
    assert_eq!(sentences_of("What?! Really?"), ["What?!", "Really?"]);
}

#[test]
fn a_hyphenated_compound_and_an_apostrophe_stay_inside_their_word() {
    assert_eq!(
        tokens_of("well-known"),
        ["well", "-", "known"],
        "a hyphen is a boundary UAX #29 draws between letters"
    );
    assert_eq!(tokens_of("doesn't"), ["doesn't"]);
    assert_eq!(tokens_of("cat's"), ["cat's"]);
    assert_eq!(tokens_of("$3,499.99"), ["$", "3,499.99"]);
}

#[test]
fn a_paragraph_break_is_a_blank_line_and_a_line_break_is_not() {
    let source = "The first paragraph.\nStill the first paragraph.\n\nThe second paragraph.";
    let tree = read_and_check("en", source);
    assert_eq!(
        paragraphs(&tree, source),
        [
            "The first paragraph.\nStill the first paragraph.",
            "The second paragraph."
        ]
    );
    assert_eq!(
        sentences(&tree, source),
        [
            "The first paragraph.",
            "Still the first paragraph.",
            "The second paragraph."
        ]
    );
}

#[test]
fn the_english_corpus_reads_with_its_white_space_kept() {
    // White space at the edge of a text, a newline at its end, and a run
    // between two lines are tokens: the tree gives the source back byte for
    // byte, which is what lossless means for text written to be read by a
    // person.
    for source in [
        "   Indented and followed by a newline.\n",
        "The cat sat.\r\nThe dog ran.\r\n",
        "The cat sat.  \n \n The dog ran.",
    ] {
        let tree = read_and_check("en", source);
        assert_eq!(tokens(&tree, source).concat(), source);
    }
}
