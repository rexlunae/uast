//! Milestone 94 (**840 built-in languages**):
//! 1. Subject-control infinitive verbs `plan` (`uast:plan`) and `intend`
//!    (`uast:intend`) plus epistemic adverbs `probably` (`uast:probably`) and
//!    `certainly` (`uast:certainly`) across EN, RU, DE, FR, ES, and EO:
//!    - `uast:plan`: EN `plan to`, RU `планировать` (bare inf), DE `planen, ...
//!      zu`, FR `prévoir de`, ES `planear` (bare inf), EO `plani` (bare inf).
//!    - `uast:intend`: EN `intend to`, RU reflexive `намереваться` (bare inf),
//!      DE `beabsichtigen, ... zu`, FR `compter` (bare inf), ES `pretender`
//!      (bare inf), EO `intenci` (bare inf).
//!    - `uast:probably`: EN `probably`, RU `вероятно`, DE `wahrscheinlich`, FR
//!      `probablement`, ES `probablemente`, EO `probable`.
//!    - `uast:certainly`: EN `certainly`, RU `наверняка`, DE `sicherlich`, FR
//!      `certainement`, ES `seguramente`, EO `certe`.
//! 2. Wave 84 (+10 living Dogon, Adamawa, Central Sudanic, Ubangi, Kru & Chadic
//!    languages -> **840 built-in languages**): `djm`, `dts`, `mdd`, `tui`,
//!    `mua`, `krs`, `gbg`, `bjo`, `krw`, `bta`.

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
fn control_verbs_plan_intend_and_epistemic_adverbs_unify_six_languages() {
    let en = lang("en");

    // 1. `plan` (`uast:plan`: EN `to`, RU bare, DE `, ... zu`, FR `de`, ES bare, EO bare):
    let plan =
        SentenceAnalysis::read("The child plans to read the book.", &en).expect("analyse en plan");
    for (to, expected) in [
        ("ru", "Ребёнок планирует читать книгу."),
        ("de", "Das Kind plant, das Buch zu lesen."),
        ("fr", "L'enfant prévoit de lire le livre."),
        ("es", "El niño planea leer el libro."),
        ("eo", "La infano planas legi la libron."),
    ] {
        assert_eq!(
            plan.realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} plan failed: {e:?}")),
            expected,
            "en->{to} plan"
        );
    }

    // 2. `intend` (`uast:intend`: EN `to`, RU reflexive `намереваться`, DE `, ... zu`, FR bare `compter`, ES bare `pretender`, EO bare `intenci`):
    let intend = SentenceAnalysis::read("The child intends to read the book.", &en)
        .expect("analyse en intend");
    for (to, expected) in [
        ("ru", "Ребёнок намеревается читать книгу."),
        ("de", "Das Kind beabsichtigt, das Buch zu lesen."),
        ("fr", "L'enfant compte lire le livre."),
        ("es", "El niño pretende leer el libro."),
        ("eo", "La infano intencas legi la libron."),
    ] {
        assert_eq!(
            intend
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} intend failed: {e:?}")),
            expected,
            "en->{to} intend"
        );
    }

    // 3. Epistemic adverbs `probably` (`uast:probably`) and `certainly` (`uast:certainly`):
    let probably = SentenceAnalysis::read("The child probably reads the book.", &en)
        .expect("analyse en probably");
    for (to, expected) in [
        ("ru", "Ребёнок вероятно читает книгу."),
        ("de", "Wahrscheinlich liest das Kind das Buch."),
        ("fr", "L'enfant lit le livre probablement."),
        ("es", "El niño lee el libro probablemente."),
        ("eo", "La infano legas la libron probable."),
    ] {
        assert_eq!(
            probably
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} probably failed: {e:?}")),
            expected,
            "en->{to} probably"
        );
    }

    let certainly = SentenceAnalysis::read("The child certainly reads the book.", &en)
        .expect("analyse en certainly");
    for (to, expected) in [
        ("ru", "Ребёнок наверняка читает книгу."),
        ("de", "Sicherlich liest das Kind das Buch."),
        ("fr", "L'enfant lit le livre certainement."),
        ("es", "El niño lee el libro seguramente."),
        ("eo", "La infano legas la libron certe."),
    ] {
        assert_eq!(
            certainly
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} certainly failed: {e:?}")),
            expected,
            "en->{to} certainly"
        );
    }

    // 4. Reverse from RU, DE (including V2 fronted epistemic adverb), FR (marked `prévoir de` + bare `compter`), ES, EO -> EN:
    assert_eq!(
        translate_text("ru", "en", "Ребёнок планирует читать книгу."),
        "Child plans to read book."
    );
    assert_eq!(
        translate_text("ru", "en", "Ребёнок намеревается читать книгу."),
        "Child intends to read book."
    );
    assert_eq!(
        translate_text("de", "en", "Das Kind plant, das Buch zu lesen."),
        "The child plans to read the book."
    );
    assert_eq!(
        translate_text("de", "en", "Das Kind beabsichtigt, das Buch zu lesen."),
        "The child intends to read the book."
    );
    assert_eq!(
        translate_text("fr", "en", "L'enfant prévoit de lire le livre."),
        "The child plans to read the book."
    );
    assert_eq!(
        translate_text("fr", "en", "L'enfant compte lire le livre."),
        "The child intends to read the book."
    );
    assert_eq!(
        translate_text("es", "en", "El niño planea leer el libro."),
        "The child plans to read the book."
    );
    assert_eq!(
        translate_text("es", "en", "El niño pretende leer el libro."),
        "The child intends to read the book."
    );
    assert_eq!(
        translate_text("eo", "en", "La infano intencas legi la libron."),
        "The child intends to read the book."
    );
    assert_eq!(
        translate_text("de", "en", "Wahrscheinlich liest das Kind das Buch."),
        "The child reads the book probably."
    );
    assert_eq!(
        translate_text("ru", "en", "Ребёнок наверняка читает книгу."),
        "Child reads book certainly."
    );
}

#[test]
fn wave84_reaches_840_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 840,
        "expected at least 840 built-in languages, got {}",
        built_in.len()
    );

    let wave84 = [
        ("djm", "idjm kitdjm kardjm.", "Child reads book."),
        ("dts", "idts kitdts kardts.", "Child reads book."),
        ("mdd", "njumdd janmdd defmdd.", "Child reads book."),
        ("tui", "weetui jantui deftui.", "Child reads book."),
        ("mua", "weemua janmua defmua.", "Child reads book."),
        ("krs", "ngakrs karkrs bukkrs.", "Child reads book."),
        ("gbg", "molgbg dikgbg bukgbg.", "Child reads book."),
        ("bjo", "anbjo dikbjo bukbjo.", "Child reads book."),
        ("krw", "jukrw cakrw cinkrw.", "Child reads book."),
        ("bta", "nzebta janbta defbta.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave84 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 84 language {code}"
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
