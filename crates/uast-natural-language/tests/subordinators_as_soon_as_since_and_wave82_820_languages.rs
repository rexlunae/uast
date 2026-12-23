//! Milestone 92 (**820 built-in languages**):
//! 1. Subordinating conjunctions `as soon as` (`uast:as_soon_as`) and causal
//!    `since` (`uast:since_reason`) across EN, RU, DE, FR, ES, and EO:
//!    - `uast:as_soon_as`: EN `as soon as`, RU `как только`, DE `sobald` (V2
//!      verb-final subordinate clause + fronted inversion), FR `dès que` / `dès
//!      qu'`, ES `en cuanto`, EO `tuj kiam`.
//!    - `uast:since_reason`: EN `since`, RU `поскольку`, DE `da` (V2
//!      verb-final), FR `puisque` / `puisqu'` (bidirectional elision before
//!      `il`/`elle`/`un`/`une`/`on`/`en`), ES `ya que`, EO `pro tio ke`.
//! 2. Wave 82 (+10 living West & Central African Fulani, Kanuri & Chadic
//!    languages -> **820 built-in languages**): `fub`, `ffm`, `fuc`, `fue`,
//!    `fuq`, `fuh`, `knc`, `kby`, `bwr`, `bol`.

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
fn subordinators_as_soon_as_and_since_unify_six_languages() {
    let en = lang("en");

    // 1. Trailing `as soon as` (`uast:as_soon_as`) lowered from one English
    //    analysis into RU, DE (verb-final), FR (`dès qu'il`), ES, and EO:
    let as_soon_as_trailing =
        SentenceAnalysis::read("The child reads the book as soon as he sleeps.", &en)
            .expect("analyse en as soon as trailing");
    for (to, expected) in [
        ("ru", "Ребёнок читает книгу, как только он спит."),
        ("de", "Das Kind liest das Buch, sobald er schläft."),
        ("fr", "L'enfant lit le livre dès qu'il dort."),
        ("es", "El niño lee el libro en cuanto él duerme."),
        ("eo", "La infano legas la libron tuj kiam li dormas."),
    ] {
        assert_eq!(
            as_soon_as_trailing
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} as soon as trailing failed: {e:?}")),
            expected,
            "en->{to} as soon as trailing"
        );
    }

    // 2. Fronted `As soon as ...` parses into the same semantic `advcl`
    //    representation and lowers cleanly into all 5 targets:
    let as_soon_as_fronted =
        SentenceAnalysis::read("As soon as the dog runs, the child reads the book.", &en)
            .expect("analyse en as soon as fronted");
    for (to, expected) in [
        ("ru", "Ребёнок читает книгу, как только собака бежит."),
        ("de", "Das Kind liest das Buch, sobald der Hund läuft."),
        ("fr", "L'enfant lit le livre dès que le chien court."),
        ("es", "El niño lee el libro en cuanto el perro corre."),
        ("eo", "La infano legas la libron tuj kiam la hundo kuras."),
    ] {
        assert_eq!(
            as_soon_as_fronted
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} as soon as fronted failed: {e:?}")),
            expected,
            "en->{to} as soon as fronted"
        );
    }

    // 3. Causal `since` (`uast:since_reason`) lowered from one English analysis
    //    into RU (`поскольку`), DE (`da` + verb-final), FR (`puisqu'il`), ES
    //    (`ya que`), and EO (`pro tio ke`):
    let since_trailing = SentenceAnalysis::read("The child sleeps since he reads the book.", &en)
        .expect("analyse en since trailing");
    for (to, expected) in [
        ("ru", "Ребёнок спит, поскольку он читает книгу."),
        ("de", "Das Kind schläft, da er das Buch liest."),
        ("fr", "L'enfant dort puisqu'il lit le livre."),
        ("es", "El niño duerme ya que él lee el libro."),
        ("eo", "La infano dormas pro tio ke li legas la libron."),
    ] {
        assert_eq!(
            since_trailing
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} since trailing failed: {e:?}")),
            expected,
            "en->{to} since trailing"
        );
    }

    // 4. Fronted `Since ...` lowers cleanly into all 5 targets (including
    //    French `puisqu'il` elision):
    let since_fronted = SentenceAnalysis::read("Since he sleeps, the child reads the book.", &en)
        .expect("analyse en since fronted");
    for (to, expected) in [
        ("ru", "Ребёнок читает книгу, поскольку он спит."),
        ("de", "Das Kind liest das Buch, da er schläft."),
        ("fr", "L'enfant lit le livre puisqu'il dort."),
        ("es", "El niño lee el libro ya que él duerme."),
        ("eo", "La infano legas la libron pro tio ke li dormas."),
    ] {
        assert_eq!(
            since_fronted
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} since fronted failed: {e:?}")),
            expected,
            "en->{to} since fronted"
        );
    }

    // 5. Reverse from RU, DE (fronted V2 + trailing), FR (`dès qu'il` &
    //    `Puisqu'il` fronted), ES, EO -> EN:
    assert_eq!(
        translate_text("ru", "en", "Ребёнок читает книгу, как только он спит."),
        "Child reads book as soon as he sleeps."
    );
    assert_eq!(
        translate_text(
            "de",
            "en",
            "Sobald der Hund läuft, liest das Kind das Buch."
        ),
        "The child reads the book as soon as the dog runs."
    );
    assert_eq!(
        translate_text("fr", "en", "L'enfant lit le livre dès qu'un chien court."),
        "The child reads the book as soon as a dog runs."
    );
    assert_eq!(
        translate_text("fr", "en", "Puisqu'un chien dort, l'enfant lit le livre."),
        "The child reads the book since a dog sleeps."
    );
    assert_eq!(
        translate_text("de", "en", "Das Kind schläft, da er das Buch liest."),
        "The child sleeps since he reads the book."
    );
    assert_eq!(
        translate_text("es", "en", "El niño lee el libro en cuanto el perro corre."),
        "The child reads the book as soon as the dog runs."
    );
    assert_eq!(
        translate_text("es", "en", "El niño duerme ya que el perro corre."),
        "The child sleeps since the dog runs."
    );
    assert_eq!(
        translate_text("eo", "en", "La infano dormas pro tio ke la hundo kuras."),
        "The child sleeps since the dog runs."
    );
}

#[test]
fn wave82_reaches_820_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 820,
        "expected at least 820 built-in languages, got {}",
        built_in.len()
    );

    let wave82 = [
        ("fub", "bingfub janfub deftfub.", "Child reads book."),
        ("ffm", "bingffm janffm deftffm.", "Child reads book."),
        ("fuc", "bingfuc janfuc deftfuc.", "Child reads book."),
        ("fue", "bingfue janfue deftfue.", "Child reads book."),
        ("fuq", "bingfuq janfuq deftfuq.", "Child reads book."),
        ("fuh", "bingfuh janfuh deftfuh.", "Child reads book."),
        ("knc", "tadknc kitknc karaknc.", "Child reads book."),
        ("kby", "tadkby kitkby karakby.", "Child reads book."),
        ("bwr", "bzybwr karabwr kakkabwr.", "Child reads book."),
        ("bol", "laabol karabol kitabol.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave82 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 82 language {code}"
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
