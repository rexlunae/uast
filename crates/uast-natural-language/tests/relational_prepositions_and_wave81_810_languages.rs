//! Milestone 91 (**810 built-in languages**):
//! 1. Relational & spatial case-governing prepositions `instead of`
//!    (`uast:instead_of`), `except` (`uast:except`), and `near` (`uast:near`)
//!    across EN, RU, DE, FR, ES, and EO:
//!    - `uast:instead_of`: EN `instead of`, RU `вместо` + Gen, DE `statt` +
//!      Gen, FR `au lieu de` / `au lieu du` / `au lieu des` / `au lieu de l'`,
//!      ES `en lugar de` / `en lugar del`, EO `anstataŭ`.
//!    - `uast:except`: EN `except`, RU `кроме` + Gen, DE `außer` + Dat, FR
//!      `sauf`, ES `excepto`, EO `krom`.
//!    - `uast:near`: EN `near`, RU `около` + Gen, DE `neben` + Dat, FR
//!      `près de` / `près du` / `près des` / `près de l'`, ES `cerca de` /
//!      `cerca del`, EO `apud`.
//!    - Adds bidirectional French multiword `... de` + `le`/`les` <->
//!      `... du`/`... des` contraction/splitting (blocking contraction before
//!      elided `l'enfant`/`l'homme`).
//! 2. Wave 81 (+10 living South Asian Indo-Aryan, Dravidian & Munda languages
//!    -> **810 built-in languages**): `sck`, `hoj`, `gbl`, `vas`, `dub`, `bfz`,
//!    `kfc`, `kfb`, `pci`, `pcj`.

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
fn relational_prepositions_instead_of_except_near_unify_six_languages() {
    let en = lang("en");

    // 1. `near` + feminine (`the house`) and masculine (`the book` -> FR `près du`, ES `cerca del`,
    //    `the child` -> FR `près de l'enfant` blocking `du` contraction!):
    let near_house =
        SentenceAnalysis::read("The dog runs near the house.", &en).expect("analyse en near house");
    for (to, expected) in [
        ("ru", "Собака бежит около дома."),
        ("de", "Der Hund läuft neben dem Haus."),
        ("fr", "Le chien court près de la maison."),
        ("es", "El perro corre cerca de la casa."),
        ("eo", "La hundo kuras apud la domo."),
    ] {
        assert_eq!(
            near_house
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} near house failed: {e:?}")),
            expected,
            "en->{to} near house"
        );
    }
    assert_eq!(
        translate_text("en", "fr", "The dog runs near the book."),
        "Le chien court près du livre."
    );
    assert_eq!(
        translate_text("en", "es", "The dog runs near the book."),
        "El perro corre cerca del libro."
    );
    assert_eq!(
        translate_text("en", "fr", "The dog runs near the child."),
        "Le chien court près de l'enfant."
    );
    assert_eq!(
        translate_text("en", "fr", "The dog runs near the houses."),
        "Le chien court près des maisons."
    );

    // 2. `instead of` (German Genitive `statt`, Russian Genitive `вместо`, FR `au lieu du`, ES `en lugar del`):
    let instead_of = SentenceAnalysis::read("The child reads the letter instead of the book.", &en)
        .expect("analyse en instead of");
    for (to, expected) in [
        ("ru", "Ребёнок читает письмо вместо книги."),
        ("de", "Das Kind liest den Brief statt des Buches."),
        ("fr", "L'enfant lit la lettre au lieu du livre."),
        ("es", "El niño lee la carta en lugar del libro."),
        ("eo", "La infano legas la leteron anstataŭ la libro."),
    ] {
        assert_eq!(
            instead_of
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} instead of failed: {e:?}")),
            expected,
            "en->{to} instead of"
        );
    }

    // 3. `except` (Russian Genitive `кроме`, German Dative `außer`, FR `sauf`, ES `excepto`, EO `krom`):
    let except_dog =
        SentenceAnalysis::read("Everyone sleeps except the dog.", &en).expect("analyse en except");
    for (to, expected) in [
        ("ru", "Все спят кроме собаки."),
        ("de", "Jeder schläft außer dem Hund."),
        ("fr", "Tout le monde dort sauf le chien."),
        ("es", "Todos duermen excepto el perro."),
        ("eo", "Ĉiu dormas krom la hundo."),
    ] {
        assert_eq!(
            except_dog
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} except failed: {e:?}")),
            expected,
            "en->{to} except"
        );
    }

    // 4. Reverse from RU, DE, FR (`près du`, `au lieu du`, `près des`, `près de l'enfant`), ES (`en lugar del`), EO -> EN:
    assert_eq!(
        translate_text("ru", "en", "Ребёнок читает письмо вместо книги."),
        "Child reads letter instead of book."
    );
    assert_eq!(
        translate_text("de", "en", "Das Kind liest den Brief statt des Buches."),
        "The child reads the letter instead of the book."
    );
    assert_eq!(
        translate_text("fr", "en", "Le chien court près du livre."),
        "The dog runs near the book."
    );
    assert_eq!(
        translate_text("fr", "en", "Le chien court près des maisons."),
        "The dog runs near the houses."
    );
    assert_eq!(
        translate_text("fr", "en", "L'enfant lit la lettre au lieu du livre."),
        "The child reads the letter instead of the book."
    );
    assert_eq!(
        translate_text("es", "en", "El niño lee la carta en lugar del libro."),
        "The child reads the letter instead of the book."
    );
    assert_eq!(
        translate_text("eo", "en", "La hundo kuras apud la domo."),
        "The dog runs near the house."
    );
}

#[test]
fn wave81_reaches_810_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 810,
        "expected at least 810 built-in languages, got {}",
        built_in.len()
    );

    let wave81 = [
        ("sck", "chhawsck kitsck padhsck.", "Child reads book."),
        ("hoj", "chhorhoj kithoj padhhoj.", "Child reads book."),
        ("gbl", "pohgbl chopgbl vancgbl.", "Child reads book."),
        ("vas", "pohvas chopvas vancvas.", "Child reads book."),
        ("dub", "chokdub chopdub vancdub.", "Child reads book."),
        ("bfz", "chotbfz kitbfz padhbfz.", "Child reads book."),
        ("kfc", "korokfc puskfc sadkfc.", "Child reads book."),
        ("kfb", "balakfb puskfb vackfb.", "Child reads book."),
        ("pci", "pilpci puspci padpci.", "Child reads book."),
        ("pcj", "onpcj bahpcj padpcj.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave81 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 81 language {code}"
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
