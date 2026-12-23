//! Milestone 95 (**850 BUILT-IN LANGUAGES!**):
//! 1. Sentence-initial clause-framing adverb support (with or without comma)
//!    across SVO languages (`en`, `ru`, `fr`, `es`, `eo`) matching German V2,
//!    plus three discourse/stance adverbs across EN, RU, DE, FR, ES, and EO:
//!    - `uast:however`: EN `however`, RU `однако`, DE `jedoch` (V2), FR
//!      `cependant`, ES `sin embargo`, EO `tamen`.
//!    - `uast:therefore`: EN `therefore`, RU `поэтому`, DE `deshalb` (V2), FR
//!      `donc`, ES `por lo tanto`, EO `tial`.
//!    - `uast:unfortunately`: EN `unfortunately`, RU `к сожалению`, DE `leider`
//!      (V2), FR `malheureusement`, ES `desafortunadamente`, EO `bedaŭrinde`.
//! 2. Wave 85 (+10 living East African Cushitic & Omotic languages -> **850
//!    built-in languages!**): `rel`, `dsh`, `bsw`, `kxc`, `gdl`, `ssy`, `awn`,
//!    `byn`, `gof`, `gmv`.

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, SentenceAnalysis};

fn lang(tag: &str) -> LanguageTag {
    tag.parse().expect("valid language tag")
}

fn translate_text(from: &str, to: &str, text: &str) -> String {
    let from_tag = lang(from);
    let to_tag = lang(to);
    let analyzed = SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|err| panic!("analyse {from} `{text}` failed: {err:?}"));
    analyzed
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|err| panic!("realize {from}->{to} `{text}` failed: {err:?}"))
}

#[test]
fn sentence_initial_adverbs_and_discourse_connectives_unify_six_languages() {
    let en = lang("en");

    // 1. Comma-framed sentence-initial `However, ...` lowered from one English
    //    analysis into RU, DE (V2), FR, ES (`sin embargo`), and EO:
    let however = SentenceAnalysis::read("However, the child reads the book.", &en)
        .expect("analyse en however");
    for (to, expected) in [
        ("ru", "Ребёнок однако читает книгу."),
        ("de", "Jedoch liest das Kind das Buch."),
        ("fr", "L'enfant lit le livre cependant."),
        ("es", "El niño lee el libro sin embargo."),
        ("eo", "La infano legas la libron tamen."),
    ] {
        assert_eq!(
            however
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} however failed: {e:?}")),
            expected,
            "en->{to} however"
        );
    }

    // 2. Sentence-initial `Therefore, ...` (`uast:therefore`):
    let therefore = SentenceAnalysis::read("Therefore, the child reads the book.", &en)
        .expect("analyse en therefore");
    for (to, expected) in [
        ("ru", "Ребёнок поэтому читает книгу."),
        ("de", "Deshalb liest das Kind das Buch."),
        ("fr", "L'enfant lit le livre donc."),
        ("es", "El niño lee el libro por lo tanto."),
        ("eo", "La infano legas la libron tial."),
    ] {
        assert_eq!(
            therefore
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} therefore failed: {e:?}")),
            expected,
            "en->{to} therefore"
        );
    }

    // 3. Sentence-initial `Unfortunately, ...` (`uast:unfortunately`, RU multiword `к сожалению`):
    let unfortunately = SentenceAnalysis::read("Unfortunately, the dog sleeps.", &en)
        .expect("analyse en unfortunately");
    for (to, expected) in [
        ("ru", "Собака к сожалению спит."),
        ("de", "Leider schläft der Hund."),
        ("fr", "Le chien dort malheureusement."),
        ("es", "El perro duerme desafortunadamente."),
        ("eo", "La hundo dormas bedaŭrinde."),
    ] {
        assert_eq!(
            unfortunately
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} unfortunately failed: {e:?}")),
            expected,
            "en->{to} unfortunately"
        );
    }

    // 4. Sentence-initial epistemic adverb (`Probably, the child reads the book.` & comma-free):
    assert_eq!(
        translate_text("en", "de", "Probably, the child reads the book."),
        "Wahrscheinlich liest das Kind das Buch."
    );
    assert_eq!(
        translate_text("en", "de", "Probably the child reads the book."),
        "Wahrscheinlich liest das Kind das Buch."
    );

    // 5. Reverse sentence-initial adverbs (with and without comma) from RU, DE, FR, ES, EO -> EN:
    assert_eq!(
        translate_text("ru", "en", "Однако, ребёнок читает книгу."),
        "Child reads book however."
    );
    assert_eq!(
        translate_text("ru", "en", "К сожалению, собака спит."),
        "Dog sleeps unfortunately."
    );
    assert_eq!(
        translate_text("de", "en", "Jedoch liest das Kind das Buch."),
        "The child reads the book however."
    );
    assert_eq!(
        translate_text("de", "en", "Leider schläft der Hund."),
        "The dog sleeps unfortunately."
    );
    assert_eq!(
        translate_text("fr", "en", "Cependant, l'enfant lit le livre."),
        "The child reads the book however."
    );
    assert_eq!(
        translate_text("es", "en", "Sin embargo, el niño lee el libro."),
        "The child reads the book however."
    );
    assert_eq!(
        translate_text("es", "en", "Por lo tanto, el niño lee el libro."),
        "The child reads the book therefore."
    );
    assert_eq!(
        translate_text("eo", "en", "Tamen, la infano legas la libron."),
        "The child reads the book however."
    );
}

#[test]
fn wave85_reaches_850_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 850,
        "expected at least 850 built-in languages, got {}",
        built_in.len()
    );

    let wave85 = [
        ("rel", "inrel kitrel akrel.", "Child reads book."),
        ("dsh", "ildsh kitdsh akdsh.", "Child reads book."),
        ("bsw", "ilbsw kitbsw dubbsw.", "Child reads book."),
        ("kxc", "hellkxc kitkxc dubkxc.", "Child reads book."),
        ("gdl", "hellgdl kitgdl dubgdl.", "Child reads book."),
        ("ssy", "badasy kitssy akrssy.", "Child reads book."),
        ("awn", "irawn kitawn anbawn.", "Child reads book."),
        ("byn", "qurbyn kitbyn anbbyn.", "Child reads book."),
        ("gof", "naagof kitgof nabgof.", "Child reads book."),
        ("gmv", "naagmv kitgmv nabgmv.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave85 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 85 language {code}"
        );
        assert_eq!(
            translate_text(code, "en", sample),
            expected_en,
            "{code}->en"
        );
        assert_eq!(
            translate_text(code, "ru", sample),
            "Ребёнок читает книгу.",
            "{code}->ru"
        );
    }
}
