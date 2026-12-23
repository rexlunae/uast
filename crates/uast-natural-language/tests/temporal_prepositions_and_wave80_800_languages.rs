//! Milestone 90 (**800 built-in languages!**):
//! 1. Temporal case-governing prepositions `before <NP>` (`uast:before_adp`),
//!    `after <NP>` (`uast:after_adp`), and `during <NP>` (`uast:during` +
//!    Russian multiword `во время + Gen`) across all 6 core European languages:
//!    - `uast:during`: EN `during`, RU `во время` + Gen, DE `während` + Gen,
//!      FR `pendant`, ES `durante`, EO `dum`.
//!    - `uast:before_adp`: EN `before`, RU `до` + Gen, DE `vor` + Dat, FR
//!      `avant`, ES `antes de` / `antes del`, EO `antaŭ`.
//!    - `uast:after_adp`: EN `after`, RU `после` + Gen, DE `nach` + Dat, FR
//!      `après`, ES `después de` / `después del`, EO `post`.
//!    - Extends `combine_multiword_sconj_tokens` in `chunker/mod.rs` to
//!      `UPos::Adp` (`во время`, `antes de`, `después de`) and adds Spanish
//!      `... de` + `el` <-> `... del` contraction/splitting (`antes del
//!      invierno`, `después del verano`).
//! 2. Wave 80 (+10 living Austroasiatic & Papuan languages -> **800 built-in
//!    languages!**): `bru`, `brv`, `pac`, `sed`, `cma`, `kew`, `yss`, `kpr`,
//!    `nco`, `kcb`.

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
fn temporal_prepositions_during_before_after_unify_six_core_languages() {
    let en = lang("en");

    // 1. `during` (Russian multiword `во время` + Gen, German `während` + Gen):
    let during_night = SentenceAnalysis::read("The child reads the book during the night.", &en)
        .expect("analyse en during night");
    for (to, expected) in [
        ("ru", "Ребёнок читает книгу во время ночи."),
        ("de", "Das Kind liest das Buch während der Nacht."),
        ("fr", "L'enfant lit le livre pendant la nuit."),
        ("es", "El niño lee el libro durante la noche."),
        ("eo", "La infano legas la libron dum la nokto."),
    ] {
        assert_eq!(
            during_night
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} during night failed: {e:?}")),
            expected,
            "en->{to} during night"
        );
    }

    // 2. `before` + feminine NP (`the night`) and masculine NP (`the winter` -> ES `antes del invierno`!):
    let before_night = SentenceAnalysis::read("The child reads the book before the night.", &en)
        .expect("analyse en before night");
    for (to, expected) in [
        ("ru", "Ребёнок читает книгу до ночи."),
        ("de", "Das Kind liest das Buch vor der Nacht."),
        ("fr", "L'enfant lit le livre avant la nuit."),
        ("es", "El niño lee el libro antes de la noche."),
        ("eo", "La infano legas la libron antaŭ la nokto."),
    ] {
        assert_eq!(
            before_night
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} before night failed: {e:?}")),
            expected,
            "en->{to} before night"
        );
    }
    let before_winter = SentenceAnalysis::read("The child reads the book before the winter.", &en)
        .expect("analyse en before winter");
    for (to, expected) in [
        ("ru", "Ребёнок читает книгу до зимы."),
        ("de", "Das Kind liest das Buch vor dem Winter."),
        ("fr", "L'enfant lit le livre avant l'hiver."),
        ("es", "El niño lee el libro antes del invierno."),
        ("eo", "La infano legas la libron antaŭ la vintro."),
    ] {
        assert_eq!(
            before_winter
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} before winter failed: {e:?}")),
            expected,
            "en->{to} before winter"
        );
    }

    // 3. `after` + `the rain` (RU `после дождя`, DE `nach dem Regen`, ES `después de la lluvia`):
    let after_rain =
        SentenceAnalysis::read("The dog runs after the rain.", &en).expect("analyse en after rain");
    for (to, expected) in [
        ("ru", "Собака бежит после дождя."),
        ("de", "Der Hund läuft nach dem Regen."),
        ("fr", "Le chien court après la pluie."),
        ("es", "El perro corre después de la lluvia."),
        ("eo", "La hundo kuras post la pluvo."),
    ] {
        assert_eq!(
            after_rain
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} after rain failed: {e:?}")),
            expected,
            "en->{to} after rain"
        );
    }

    // 4. Reverse from RU (`во время`/`до`/`после`), DE (`während`/`vor`/`nach`), FR, ES (`antes del`/`después de`), EO -> EN:
    assert_eq!(
        translate_text("ru", "en", "Ребёнок читает книгу во время ночи."),
        "Child reads book during night."
    );
    assert_eq!(
        translate_text("ru", "en", "Собака бежит после дождя."),
        "Dog runs after rain."
    );
    assert_eq!(
        translate_text("de", "en", "Das Kind liest das Buch vor der Nacht."),
        "The child reads the book before the night."
    );
    assert_eq!(
        translate_text("de", "en", "Der Hund läuft nach dem Regen."),
        "The dog runs after the rain."
    );
    assert_eq!(
        translate_text("fr", "en", "L'enfant lit le livre avant la nuit."),
        "The child reads the book before the night."
    );
    assert_eq!(
        translate_text("es", "en", "El niño lee el libro antes del invierno."),
        "The child reads the book before the winter."
    );
    assert_eq!(
        translate_text("es", "en", "El perro corre después de la lluvia."),
        "The dog runs after the rain."
    );
    assert_eq!(
        translate_text("eo", "en", "La infano legas la libron antaŭ la nokto."),
        "The child reads the book before the night."
    );
}

#[test]
fn wave80_reaches_800_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 800,
        "expected at least 800 built-in languages, got {}",
        built_in.len()
    );

    let wave80 = [
        ("bru", "konbru dokbru sacbru.", "Child reads book."),
        ("brv", "konbrv dokbrv sacbrv.", "Child reads book."),
        ("pac", "aconpac dokpac sacpac.", "Child reads book."),
        ("sed", "kuansed dorsed hlased.", "Child reads book."),
        ("cma", "koncma dokcma sraccma.", "Child reads book."),
        ("kew", "naakew bukkew ritkew.", "Child reads book."),
        ("yss", "tamyss bukyss rityss.", "Child reads book."),
        ("kpr", "sandkpr bukkpr ritkpr.", "Child reads book."),
        ("nco", "tonnco buknco ritnco.", "Child reads book."),
        ("kcb", "nakcb bukkcb ritkcb.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave80 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 80 language {code}"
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
