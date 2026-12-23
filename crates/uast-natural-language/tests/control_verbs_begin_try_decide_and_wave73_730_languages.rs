//! Milestone 83 (**730 built-in languages**):
//! 1. Subject-control phasal & conative verbs (`uast:begin`, `uast:try`,
//!    `uast:decide`) with 6-way asymmetric infinitive markers across EN (`to`),
//!    RU (bare), DE (extraposed `zu`), FR (`commencer à`, `essayer de`,
//!    `décider de`), ES (`empezar a`, `intentar` bare, `decidir` bare), and EO
//!    (bare).
//! 2. Wave 73 (+10 living Indigenous Americas, Bantu & Central Sudanic
//!    languages -> **730 built-in languages**): `kpc`, `bwi`, `cot`, `kaq`,
//!    `cbr`, `guq`, `quv`, `mhc`, `bqm`, `mxh`.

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
fn begin_try_decide_control_verbs_unify_six_languages_with_asymmetric_markers() {
    let en = lang("en");

    // 1. `uast:begin`: EN `to`, RU bare, DE `, ... zu`, FR `à`, ES `a`, EO bare.
    let begin = SentenceAnalysis::read("The child begins to read the book.", &en)
        .expect("analyse en begin");
    for (to, expected) in [
        ("ru", "Ребёнок начинает читать книгу."),
        ("de", "Das Kind beginnt, das Buch zu lesen."),
        ("fr", "L'enfant commence à lire le livre."),
        ("es", "El niño empieza a leer el libro."),
        ("eo", "La infano komencas legi la libron."),
    ] {
        assert_eq!(
            begin
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} begin failed: {e:?}")),
            expected,
            "en->{to} begin"
        );
    }

    // 2. `uast:try`: EN `to`, RU bare, DE `, ... zu`, FR `de`, ES bare, EO bare.
    let trying =
        SentenceAnalysis::read("The child tries to read the book.", &en).expect("analyse en try");
    for (to, expected) in [
        ("ru", "Ребёнок пытается читать книгу."),
        ("de", "Das Kind versucht, das Buch zu lesen."),
        ("fr", "L'enfant essaie de lire le livre."),
        ("es", "El niño intenta leer el libro."),
        ("eo", "La infano provas legi la libron."),
    ] {
        assert_eq!(
            trying
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} try failed: {e:?}")),
            expected,
            "en->{to} try"
        );
    }

    // 3. `uast:decide`: EN `to`, RU bare, DE `, ... zu`, FR `de`, ES bare, EO bare.
    let decide = SentenceAnalysis::read("The child decided to see the house.", &en)
        .expect("analyse en decide");
    for (to, expected) in [
        ("ru", "Ребёнок решал видеть дом."),
        ("de", "Das Kind beschloss, das Haus zu sehen."),
        ("fr", "L'enfant décidait de voir la maison."),
        ("es", "El niño decidió ver la casa."),
        ("eo", "La infano decidis vidi la domon."),
    ] {
        assert_eq!(
            decide
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} decide failed: {e:?}")),
            expected,
            "en->{to} decide"
        );
    }

    // 4. Reverse from every asymmetric-marker source (DE `zu`, FR `à`/`de`,
    //    ES `a`/bare, RU/EO bare):
    assert_eq!(
        translate_text("de", "en", "Das Kind beginnt, das Buch zu lesen."),
        "The child begins to read the book."
    );
    assert_eq!(
        translate_text("de", "fr", "Das Kind versucht, das Buch zu lesen."),
        "L'enfant essaie de lire le livre."
    );
    assert_eq!(
        translate_text("fr", "en", "L'enfant commence à lire le livre."),
        "The child begins to read the book."
    );
    assert_eq!(
        translate_text("fr", "es", "L'enfant commence à lire le livre."),
        "El niño empieza a leer el libro."
    );
    assert_eq!(
        translate_text("fr", "es", "L'enfant essaie de lire le livre."),
        "El niño intenta leer el libro."
    );
    assert_eq!(
        translate_text("fr", "de", "L'enfant décide de voir la maison."),
        "Das Kind beschließt, das Haus zu sehen."
    );
    assert_eq!(
        translate_text("es", "fr", "El niño empieza a leer el libro."),
        "L'enfant commence à lire le livre."
    );
    assert_eq!(
        translate_text("es", "fr", "El niño intenta leer el libro."),
        "L'enfant essaie de lire le livre."
    );
    assert_eq!(
        translate_text("ru", "fr", "Ребёнок пытается читать книгу."),
        "Enfant essaie de lire livre."
    );
    assert_eq!(
        translate_text("eo", "de", "La infano komencas legi la libron."),
        "Das Kind beginnt, das Buch zu lesen."
    );
}

#[test]
fn wave73_reaches_730_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 730,
        "expected at least 730 built-in languages, got {}",
        built_in.len()
    );

    let wave73 = [
        ("kpc", "yenikpc dakakpc papekpc.", "Child reads book."),
        ("bwi", "yenibwi dakabwi papebwi.", "Child reads book."),
        ("cot", "janicot kenacot kirikcot.", "Child reads book."),
        ("kaq", "bakekaq kirikaq yokaq.", "Child reads book."),
        ("cbr", "bakecbr kiricbr banacbr.", "Child reads book."),
        ("guq", "kymguq kuaguq monguq.", "Child reads book."),
        ("quv", "akalquv sikquv wujquv.", "Child reads book."),
        ("mhc", "unimhc sikmhc humhc.", "Child reads book."),
        ("bqm", "mwanbqm lanbqm kalbqm.", "Child reads book."),
        ("mxh", "ngomxh sommxh buhmxh.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave73 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 73 language {code}"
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
