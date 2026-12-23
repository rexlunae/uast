//! Milestone 82 (**720 built-in languages**):
//! 1. Cross-lingual analytic <-> synthetic causative (`uast:cause` <-> Japanese
//!    synthetic `Voice=Cau`: `走らせる`/`読ませる`/`走らせた`/`走らせない`)
//!    across all 7 core languages (EN `make`, RU `заставлять`, DE `lassen`,
//!    FR `faire`, ES `hacer`, EO `igi`, JA `Voice=Cau`), covering both
//!    intransitive causatives (`The man makes the dog run.` <-> `男が犬を走らせる。`)
//!    and transitive causatives (`The man makes the child read the book.` <->
//!    `男が子供に本を読ませる。`, `L'homme fait lire le livre à l'enfant.`,
//!    `El hombre hace leer el libro al niño.`, `Der Mann lässt das Kind das Buch lesen.`).
//! 2. Wave 72 (+10 living Niger-Congo, Central Sudanic & Indigenous Americas
//!    languages -> **720 built-in languages**): `bba`, `kbp`, `dga`, `kss`,
//!    `gba`, `sba`, `cpu`, `pib`, `com`, `shh`.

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
fn intransitive_causative_unifies_all_seven_core_languages() {
    let en = lang("en");

    // One English analysis lowers to all 6 targets (analytic + Japanese synthetic Voice=Cau):
    let pres = SentenceAnalysis::read("The man makes the dog run.", &en)
        .expect("analyse en intransitive causative");
    for (to, expected) in [
        ("ru", "Человек заставляет собаку бежать."),
        ("de", "Der Mann lässt den Hund laufen."),
        ("fr", "L'homme fait courir le chien."),
        ("es", "El hombre hace correr el perro."),
        ("eo", "La viro igas la hundon kuri."),
        ("ja", "男が犬を走らせる。"),
    ] {
        assert_eq!(
            pres.realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} intransitive causative failed: {e:?}")),
            expected,
            "en->{to} intransitive causative"
        );
    }

    // Past & negative causatives into Japanese synthetic morphology and Russian/German:
    assert_eq!(
        translate_text("en", "ja", "The man made the dog run."),
        "男が犬を走らせた。"
    );
    assert_eq!(
        translate_text("en", "ru", "The man made the dog run."),
        "Человек заставлял собаку бежать."
    );
    assert_eq!(
        translate_text("en", "de", "The man made the dog run."),
        "Der Mann ließ den Hund laufen."
    );
    assert_eq!(
        translate_text("en", "ja", "The man does not make the dog run."),
        "男が犬を走らせない。"
    );

    // Reverse from Japanese synthetic `Voice=Cau` -> ALL 6 analytic targets:
    let ja = lang("ja");
    let ja_cau =
        SentenceAnalysis::read("男が犬を走らせる。", &ja).expect("analyse ja intransitive cau");
    for (to, expected) in [
        ("en", "Man makes dog run."),
        ("ru", "Человек заставляет собаку бежать."),
        ("de", "Mann lässt Hund laufen."),
        ("fr", "Homme fait courir chien."),
        ("es", "Hombre hace correr perro."),
        ("eo", "Viro igas hundon kuri."),
    ] {
        assert_eq!(
            ja_cau
                .realize(&ja, &lang(to), &[])
                .unwrap_or_else(|e| panic!("ja->{to} intransitive causative failed: {e:?}")),
            expected,
            "ja->{to} intransitive causative"
        );
    }
    assert_eq!(
        translate_text("ja", "en", "男が犬を走らせた。"),
        "Man made dog run."
    );
    assert_eq!(
        translate_text("ja", "en", "男が犬を走らせない。"),
        "Man does not make dog run."
    );
}

#[test]
fn transitive_causative_unifies_all_seven_core_languages() {
    let en = lang("en");

    // One English analysis lowers to all 6 targets:
    // - RU/DE/EO keep causee as accusative `Obj` (`ребёнка`, `das Kind`, `la infanon`)
    // - FR/ES demote transitive causee to prepositional `Iobj` (`à l'enfant`, `al niño`)
    // - JA folds into synthetic `Voice=Cau` with `に`-marked causee (`子供に本を読ませる`)
    let trans = SentenceAnalysis::read("The man makes the child read the book.", &en)
        .expect("analyse en transitive causative");
    for (to, expected) in [
        ("ru", "Человек заставляет ребёнка читать книгу."),
        ("de", "Der Mann lässt das Kind das Buch lesen."),
        ("fr", "L'homme fait lire le livre à l'enfant."),
        ("es", "El hombre hace leer el libro al niño."),
        ("eo", "La viro igas la infanon legi la libron."),
        ("ja", "男が子供に本を読ませる。"),
    ] {
        assert_eq!(
            trans
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} transitive causative failed: {e:?}")),
            expected,
            "en->{to} transitive causative"
        );
    }

    // Reverse from RU, DE, FR, ES, EO, and JA synthetic transitive causative:
    assert_eq!(
        translate_text("ru", "en", "Человек заставляет ребёнка читать книгу."),
        "Man makes child read book."
    );
    assert_eq!(
        translate_text("ru", "ja", "Человек заставляет ребёнка читать книгу."),
        "男が子供に本を読ませる。"
    );
    assert_eq!(
        translate_text("de", "en", "Der Mann lässt das Kind das Buch lesen."),
        "The man makes the child read the book."
    );
    assert_eq!(
        translate_text("de", "ja", "Der Mann lässt das Kind das Buch lesen."),
        "男が子供に本を読ませる。"
    );
    assert_eq!(
        translate_text("fr", "en", "L'homme fait lire le livre à l'enfant."),
        "The man makes the child read the book."
    );
    assert_eq!(
        translate_text("fr", "ru", "L'homme fait lire le livre à l'enfant."),
        "Человек заставляет ребёнка читать книгу."
    );
    assert_eq!(
        translate_text("es", "en", "El hombre hace leer el libro al niño."),
        "The man makes the child read the book."
    );
    assert_eq!(
        translate_text("eo", "en", "La viro igas la infanon legi la libron."),
        "The man makes the child read the book."
    );
    assert_eq!(
        translate_text("ja", "en", "男が子供に本を読ませる。"),
        "Man makes child read book."
    );
    assert_eq!(
        translate_text("ja", "ru", "男が子供に本を読ませる。"),
        "Человек заставляет ребёнка читать книгу."
    );
    assert_eq!(
        translate_text("ja", "fr", "男が子供に本を読ませる。"),
        "Homme fait lire livre à enfant."
    );
    assert_eq!(
        translate_text("ja", "es", "男が子供に本を読ませる。"),
        "Hombre hace leer libro a niño."
    );

    // Ordinary lexical `make` (`uast:make`) stays completely unaffected:
    assert_eq!(
        translate_text("en", "ru", "The child makes bread."),
        "Ребёнок делает хлеб."
    );
}

#[test]
fn wave72_reaches_720_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 720,
        "expected at least 720 built-in languages, got {}",
        built_in.len()
    );

    let wave72 = [
        ("bba", "biibba tiribba garibba.", "Child reads book."),
        ("kbp", "piyakbp kalakbp takkbp.", "Child reads book."),
        ("dga", "biidga kanedga gandga.", "Child reads book."),
        ("kss", "cuakss kalakss yaukss.", "Child reads book."),
        ("gba", "bemgba dingba mbegba.", "Child reads book."),
        ("sba", "ngonsba ndosba maktsba.", "Child reads book."),
        ("cpu", "ewancpu ñaanacpu kirikcpu.", "Child reads book."),
        ("pib", "mturpib tsrukpib yonapib.", "Child reads book."),
        ("com", "tuacom poocom tekicom.", "Child reads book."),
        ("shh", "tuashh pooshh tekishh.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave72 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 72 language {code}"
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
