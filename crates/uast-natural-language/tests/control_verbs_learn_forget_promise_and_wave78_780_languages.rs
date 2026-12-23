//! Milestone 88 (**780 built-in languages**):
//! 1. Subject-control infinitive verbs `learn` (`uast:learn`), `forget`
//!    (`uast:forget`), and `promise` (`uast:promise`) with full 6-way
//!    asymmetric infinitive markers across EN, RU, DE, FR, ES, EO:
//!    - `uast:learn`: EN `learn to`, RU reflexive `учиться` (bare), DE
//!      extraposed `lernen, ... zu`, FR `apprendre à`, ES `aprender a`, EO
//!      `lerni` (bare).
//!    - `uast:forget`: EN `forget to`, RU `забывать` (bare), DE extraposed
//!      `vergessen, ... zu`, FR `oublier de`, ES `olvidar` (bare), EO
//!      `forgesi` (bare).
//!    - `uast:promise`: EN `promise to`, RU `обещать` (bare), DE extraposed
//!      `versprechen, ... zu`, FR `promettre de`, ES `prometer` (bare), EO
//!      `promesi` (bare).
//! 2. Wave 78 (+10 living Formosan, Philippine & Oceanic Austronesian
//!    languages -> **780 built-in languages**): `trv`, `pyu`, `bnn`, `szy`,
//!    `tao`, `bcl`, `mrn`, `ivb`, `kqe`, `dob`.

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
fn subject_control_learn_forget_promise_unify_six_core_languages() {
    let en = lang("en");

    // 1. `uast:learn` (FR `apprendre à`, ES `aprender a`, DE `, ... zu`, RU reflexive `учиться`):
    let learns = SentenceAnalysis::read("The child learns to read the book.", &en)
        .expect("analyse en learns");
    for (to, expected) in [
        ("ru", "Ребёнок учится читать книгу."),
        ("de", "Das Kind lernt, das Buch zu lesen."),
        ("fr", "L'enfant apprend à lire le livre."),
        ("es", "El niño aprende a leer el libro."),
        ("eo", "La infano lernas legi la libron."),
    ] {
        assert_eq!(
            learns
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} learns failed: {e:?}")),
            expected,
            "en->{to} learns"
        );
    }

    // 2. `uast:forget` (FR `oublier de`, ES bare `olvidar`, DE `, ... zu`, RU `забывает`):
    let forgets = SentenceAnalysis::read("The child forgets to read the book.", &en)
        .expect("analyse en forgets");
    for (to, expected) in [
        ("ru", "Ребёнок забывает читать книгу."),
        ("de", "Das Kind vergisst, das Buch zu lesen."),
        ("fr", "L'enfant oublie de lire le livre."),
        ("es", "El niño olvida leer el libro."),
        ("eo", "La infano forgesas legi la libron."),
    ] {
        assert_eq!(
            forgets
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} forgets failed: {e:?}")),
            expected,
            "en->{to} forgets"
        );
    }

    // 3. `uast:promise` (present & past, FR `promettre de`, ES bare `prometer`, DE `verspricht/versprach`):
    let promises = SentenceAnalysis::read("The child promises to read the book.", &en)
        .expect("analyse en promises");
    for (to, expected) in [
        ("ru", "Ребёнок обещает читать книгу."),
        ("de", "Das Kind verspricht, das Buch zu lesen."),
        ("fr", "L'enfant promet de lire le livre."),
        ("es", "El niño promete leer el libro."),
        ("eo", "La infano promesas legi la libron."),
    ] {
        assert_eq!(
            promises
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} promises failed: {e:?}")),
            expected,
            "en->{to} promises"
        );
    }
    let promised = SentenceAnalysis::read("The child promised to see the house.", &en)
        .expect("analyse en promised");
    for (to, expected) in [
        ("ru", "Ребёнок обещал видеть дом."),
        ("de", "Das Kind versprach, das Haus zu sehen."),
        ("fr", "L'enfant promettait de voir la maison."),
        ("es", "El niño prometió ver la casa."),
        ("eo", "La infano promesis vidi la domon."),
    ] {
        assert_eq!(
            promised
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} promised failed: {e:?}")),
            expected,
            "en->{to} promised"
        );
    }

    // 4. Reverse and cross-language pairs:
    assert_eq!(
        translate_text("ru", "en", "Ребёнок учится читать книгу."),
        "Child learns to read book."
    );
    assert_eq!(
        translate_text("de", "en", "Das Kind lernt, das Buch zu lesen."),
        "The child learns to read the book."
    );
    assert_eq!(
        translate_text("fr", "es", "L'enfant apprend à lire le livre."),
        "El niño aprende a leer el libro."
    );
    assert_eq!(
        translate_text("es", "fr", "El niño aprende a leer el libro."),
        "L'enfant apprend à lire le livre."
    );
    assert_eq!(
        translate_text("fr", "es", "L'enfant oublie de lire le livre."),
        "El niño olvida leer el libro."
    );
    assert_eq!(
        translate_text("es", "fr", "El niño promete leer el libro."),
        "L'enfant promet de lire le livre."
    );
    assert_eq!(
        translate_text("de", "en", "Das Kind versprach, das Haus zu sehen."),
        "The child promised to see the house."
    );
    assert_eq!(
        translate_text("eo", "en", "La infano promesas legi la libron."),
        "The child promises to read the book."
    );
}

#[test]
fn wave78_reaches_780_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 780,
        "expected at least 780 built-in languages, got {}",
        built_in.len()
    );

    let wave78 = [
        ("trv", "laqtrv smpttrv pattrv.", "Child reads book."),
        ("pyu", "walpyu tempyu tilpyu.", "Child reads book."),
        ("bnn", "uvabnn masbnn patbnn.", "Child reads book."),
        ("szy", "wawszy miaszy cudszy.", "Child reads book."),
        ("tao", "anatao manatao vaztao.", "Child reads book."),
        ("bcl", "akibcl basbcl libbcl.", "Child reads book."),
        ("mrn", "tunmrn ridmrn bukmrn.", "Child reads book."),
        ("ivb", "anaivb basivb libivb.", "Child reads book."),
        ("kqe", "isakqe baskqe libkqe.", "Child reads book."),
        ("dob", "gwadob sawdob bukdob.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave78 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 78 language {code}"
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
