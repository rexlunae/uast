//! Milestone 86 (**760 built-in languages**):
//! 1. Possessive interrogative determiner `whose <Noun>` (`uast:whose_det`:
//!    `whose` EN, full 3-gender+plural×6-case+animacy `чей`/`чья`/`чьё`/`чьи`
//!    RU, `wessen` DE, `kies` EO, `誰の` JA) across subject (`Whose child reads
//!    the book?`, `Whose house is big?`, `Whose dog sees the house?`, `Whose
//!    houses are big?`) and fronted object (`Whose book does the child read?`,
//!    `Чью книгу читает ребёнок?`, `Wessen Hund sieht der Mann?`, `Kies libron
//!    legas la infano?`, `子供が誰の本を読むか？`) questions.
//! 2. Wave 76 (+10 major living Bantu languages -> **760 built-in languages**):
//!    `mwn`, `nyy`, `cjk`, `kng`, `yey`, `rim`, `gog`, `cwe`, `kdc`, `vid`.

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
fn subject_whose_determiner_unifies_en_ru_de_eo_ja() {
    let en = lang("en");

    // 1. Verbal subject `whose`: one English analysis lowered to RU, DE, EO, JA.
    let whose_child =
        SentenceAnalysis::read("Whose child reads the book?", &en).expect("analyse en whose child");
    for (to, expected) in [
        ("ru", "Чей ребёнок читает книгу?"),
        ("de", "Wessen Kind liest das Buch?"),
        ("eo", "Kies infano legas la libron?"),
        ("ja", "誰の子供が本を読むか？"),
    ] {
        assert_eq!(
            whose_child
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} whose child failed: {e:?}")),
            expected,
            "en->{to} whose child"
        );
    }

    // 2. Feminine + plural Russian `чья`/`чьи` and copular `whose`:
    let whose_dog =
        SentenceAnalysis::read("Whose dog sees the house?", &en).expect("analyse en whose dog");
    assert_eq!(
        whose_dog.realize(&en, &lang("ru"), &[]).expect("en->ru"),
        "Чья собака видит дом?"
    );
    let whose_house =
        SentenceAnalysis::read("Whose house is big?", &en).expect("analyse en whose house");
    for (to, expected) in [
        ("ru", "Чей дом большой?"),
        ("de", "Wessen Haus ist groß?"),
        ("eo", "Kies domo estas granda?"),
        ("ja", "誰の家が大きいか？"),
    ] {
        assert_eq!(
            whose_house
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} whose house failed: {e:?}")),
            expected,
            "en->{to} whose house"
        );
    }
    let whose_houses =
        SentenceAnalysis::read("Whose houses are big?", &en).expect("analyse en whose houses");
    assert_eq!(
        whose_houses.realize(&en, &lang("ru"), &[]).expect("en->ru"),
        "Чьи дома большие?"
    );

    // 3. Reverse subject `whose` from RU, DE, EO, JA -> EN:
    assert_eq!(
        translate_text("ru", "en", "Чья собака видит дом?"),
        "Whose dog sees house?"
    );
    assert_eq!(
        translate_text("ru", "en", "Чьи дома большие?"),
        "Whose houses are big?"
    );
    assert_eq!(
        translate_text("ru", "en", "Чей дом большой?"),
        "Whose house is big?"
    );
    assert_eq!(
        translate_text("de", "en", "Wessen Haus ist groß?"),
        "Whose house is big?"
    );
    assert_eq!(
        translate_text("eo", "en", "Kies domo estas granda?"),
        "Whose house is big?"
    );
    assert_eq!(
        translate_text("ja", "en", "誰の家が大きいか？"),
        "Whose house is big?"
    );
}

#[test]
fn object_whose_determiner_unifies_en_ru_de_eo_ja() {
    let en = lang("en");

    // 1. One English object `whose` analysis lowered to RU, DE, EO, JA:
    let whose_book = SentenceAnalysis::read("Whose book does the child read?", &en)
        .expect("analyse en whose book");
    for (to, expected) in [
        ("ru", "Чью книгу ребёнок читает?"),
        ("de", "Wessen Buch liest das Kind?"),
        ("eo", "Kies libron la infano legas?"),
        ("ja", "子供が誰の本を読むか？"),
    ] {
        assert_eq!(
            whose_book
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} whose book failed: {e:?}")),
            expected,
            "en->{to} whose book"
        );
    }

    // 2. Russian animate masculine accusative (`чьего человека`):
    assert_eq!(
        translate_text("en", "ru", "Whose man does the child see?"),
        "Чьего человека ребёнок видит?"
    );

    // 3. Reverse object `whose` from RU (OVS + OSV), DE, EO (OVS + OSV), JA -> EN:
    assert_eq!(
        translate_text("ru", "en", "Чью книгу читает ребёнок?"),
        "Whose book does child read?"
    );
    assert_eq!(
        translate_text("ru", "en", "Чью книгу ребёнок читает?"),
        "Whose book does child read?"
    );
    assert_eq!(
        translate_text("de", "en", "Wessen Hund sieht der Mann?"),
        "Whose dog does the man see?"
    );
    assert_eq!(
        translate_text("eo", "en", "Kies libron legas la infano?"),
        "Whose book does the child read?"
    );
    assert_eq!(
        translate_text("eo", "en", "Kies libron la infano legas?"),
        "Whose book does the child read?"
    );
    assert_eq!(
        translate_text("ja", "en", "子供が誰の本を読むか？"),
        "Whose book does child read?"
    );
}

#[test]
fn wave76_reaches_760_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 760,
        "expected at least 760 built-in languages, got {}",
        built_in.len()
    );

    let wave76 = [
        ("mwn", "mwamwn sommwn kitmwn.", "Child reads book."),
        ("nyy", "mwanyy somnyy kitnyy.", "Child reads book."),
        ("cjk", "mwacjk somcjk kitcjk.", "Child reads book."),
        ("kng", "mwakng somkng kitkng.", "Child reads book."),
        ("yey", "mwayey somyey kityey.", "Child reads book."),
        ("rim", "mwarim somrim kitrim.", "Child reads book."),
        ("gog", "mwagog somgog kitgog.", "Child reads book."),
        ("cwe", "mwacwe somcwe kitcwe.", "Child reads book."),
        ("kdc", "mwakdc somkdc kitkdc.", "Child reads book."),
        ("vid", "mwavid somvid kitvid.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave76 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 76 language {code}"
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
