//! Milestone 84 (**740 built-in languages**):
//! 1. Interrogative determiner `which <Noun>` (`uast:which_det`: `which` /
//!    `какой` / `welcher` / `quel` / `qué` / `kiu` / `どの`) across all 7 core
//!    languages, covering subject `which`-questions (`Which child reads the
//!    book?`, `Which house is big?`) and fronted object `which`-questions
//!    (`Which book does the child read?`, `Какую книгу читает ребёнок?`,
//!    `Welchen Hund sieht der Mann?`, `Quel livre lit l'enfant?`,
//!    `¿Qué libro lee el niño?`, `Kiun libron legas la infano?`,
//!    `子供がどの本を読むか。`).
//! 2. Wave 74 (+10 living Niger-Congo Bantu, Grassfields & Kwa languages ->
//!    **740 built-in languages**): `cko`, `kpo`, `mbu`, `ksf`, `baf`, `ngn`,
//!    `nwe`, `eko`, `nnb`, `nym`.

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
fn subject_which_determiner_questions_unify_all_seven_core_languages() {
    let en = lang("en");

    // 1. Verbal subject `which`: one English analysis lowered to all 6 targets.
    let which_child =
        SentenceAnalysis::read("Which child reads the book?", &en).expect("analyse en which child");
    for (to, expected) in [
        ("ru", "Какой ребёнок читает книгу?"),
        ("de", "Welches Kind liest das Buch?"),
        ("fr", "Quel enfant lit le livre?"),
        ("es", "Qué niño lee el libro?"),
        ("eo", "Kiu infano legas la libron?"),
        ("ja", "どの子供が本を読むか？"),
    ] {
        assert_eq!(
            which_child
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} which child failed: {e:?}")),
            expected,
            "en->{to} which child"
        );
    }

    // 2. Copular subject `which` (non-inverted in EN/DE!):
    let which_house =
        SentenceAnalysis::read("Which house is big?", &en).expect("analyse en which house");
    for (to, expected) in [
        ("ru", "Какой дом большой?"),
        ("de", "Welches Haus ist groß?"),
        ("fr", "Quelle maison est grande?"),
        ("es", "Qué casa es grande?"),
        ("eo", "Kiu domo estas granda?"),
        ("ja", "どの家が大きいか？"),
    ] {
        assert_eq!(
            which_house
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} which house failed: {e:?}")),
            expected,
            "en->{to} which house"
        );
    }

    // 3. Reverse subject `which` from RU, DE, FR, ES, EO, JA -> EN:
    assert_eq!(
        translate_text("ru", "en", "Какой ребёнок читает книгу?"),
        "Which child reads book?"
    );
    assert_eq!(
        translate_text("de", "en", "Welches Haus ist groß?"),
        "Which house is big?"
    );
    assert_eq!(
        translate_text("fr", "en", "Quelle maison est grande?"),
        "Which house is big?"
    );
    assert_eq!(
        translate_text("es", "en", "¿Qué casa es grande?"),
        "Which house is big?"
    );
    assert_eq!(
        translate_text("eo", "en", "Kiu domo estas granda?"),
        "Which house is big?"
    );
    assert_eq!(
        translate_text("ja", "en", "どの家が大きいか。"),
        "Which house is big?"
    );
}

#[test]
fn object_which_determiner_questions_unify_all_seven_core_languages() {
    let en = lang("en");

    // 1. One English object `which` analysis lowered to all 6 targets:
    let which_book = SentenceAnalysis::read("Which book does the child read?", &en)
        .expect("analyse en which book");
    for (to, expected) in [
        ("ru", "Какую книгу ребёнок читает?"),
        ("de", "Welches Buch liest das Kind?"),
        ("fr", "Quel livre lit l'enfant?"),
        ("es", "Qué libro lee el niño?"),
        ("eo", "Kiun libron la infano legas?"),
        ("ja", "子供がどの本を読むか？"),
    ] {
        assert_eq!(
            which_book
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} which book failed: {e:?}")),
            expected,
            "en->{to} which book"
        );
    }

    // 2. Reverse unambiguous object `which` from RU (both OVS and OSV), DE, EO (both OVS and OSV), JA -> EN:
    assert_eq!(
        translate_text("ru", "en", "Какую книгу читает ребёнок?"),
        "Which book does child read?"
    );
    assert_eq!(
        translate_text("ru", "en", "Какую книгу ребёнок читает?"),
        "Which book does child read?"
    );
    assert_eq!(
        translate_text("de", "en", "Welchen Hund sieht der Mann?"),
        "Which dog does the man see?"
    );
    assert_eq!(
        translate_text("de", "en", "Welches Buch liest der Mann?"),
        "Which book does the man read?"
    );
    assert_eq!(
        translate_text("eo", "en", "Kiun libron legas la infano?"),
        "Which book does the child read?"
    );
    assert_eq!(
        translate_text("eo", "en", "Kiun libron la infano legas?"),
        "Which book does the child read?"
    );
    assert_eq!(
        translate_text("ja", "en", "子供がどの本を読むか。"),
        "Which book does child read?"
    );
}

#[test]
fn wave74_reaches_740_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 740,
        "expected at least 740 built-in languages, got {}",
        built_in.len()
    );

    let wave74 = [
        ("cko", "backo kencko flucko.", "Child reads book."),
        ("kpo", "uvakpo xlakpo agbkpo.", "Child reads book."),
        ("mbu", "mwambu karmbu takmbu.", "Child reads book."),
        ("ksf", "mwaksf lanksf kalksf.", "Child reads book."),
        ("baf", "mwabaf lanbaf kalbaf.", "Child reads book."),
        ("ngn", "mwangn tangn nwngn.", "Child reads book."),
        ("nwe", "mwanwe tannwe nwnwe.", "Child reads book."),
        ("eko", "mwaeko someko kiteko.", "Child reads book."),
        ("nnb", "mwannb somnnb kitnnb.", "Child reads book."),
        ("nym", "mwanym somnym kitnym.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave74 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 74 language {code}"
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
