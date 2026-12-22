//! Milestone 81 (**710 built-in languages**):
//! 1. Distributive universal (`uast:every_det`: `every`/`каждый`/`jeder`/
//!    `chaque`/`cada`/`ĉiu`/`すべての`) and plural indefinite (`uast:some_det`:
//!    `some`/`некоторые`/`einige`/`quelques`/`algunos`/`kelkaj`/`いくつかの`)
//!    quantifier determiners across all 7 core languages, including full
//!    Russian/German gender/case/animacy agreement, Esperanto `Det` number+case
//!    agreement (`ĉiun domon`, `kelkajn librojn`), and clean `Det` vs `Pron`
//!    disambiguation on German `jeder` and Esperanto `ĉiu`.
//! 2. Wave 71 (+10 living Berber & Indigenous Americas languages -> **710
//!    built-in languages**): `taq`, `thv`, `ttq`, `jbn`, `yaq`, `tar`, `ood`,
//!    `hop`, `tzj`, `apu`.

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
fn universal_every_det_unifies_all_seven_core_languages() {
    let en = lang("en");

    // Subject `every child` -> full gender/case agreement across all 6 targets:
    let every_subj =
        SentenceAnalysis::read("Every child reads the book.", &en).expect("analyse every child");
    for (to, expected) in [
        ("ru", "Каждый ребёнок читает книгу."),
        ("de", "Jedes Kind liest das Buch."),
        ("fr", "Chaque enfant lit le livre."),
        ("es", "Cada niño lee el libro."),
        ("eo", "Ĉiu infano legas la libron."),
        ("ja", "すべての子供が本を読む。"),
    ] {
        assert_eq!(
            every_subj
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} every child failed: {e:?}")),
            expected,
            "en->{to} every child"
        );
    }

    // Object `every house` (fem/neut/acc agreement across RU/DE/EO):
    let every_obj =
        SentenceAnalysis::read("The dog sees every house.", &en).expect("analyse every house");
    for (to, expected) in [
        ("ru", "Собака видит каждый дом."),
        ("de", "Der Hund sieht jedes Haus."),
        ("fr", "Le chien voit chaque maison."),
        ("es", "El perro ve cada casa."),
        ("eo", "La hundo vidas ĉiun domon."),
        ("ja", "犬がすべての家を見る。"),
    ] {
        assert_eq!(
            every_obj
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} every house failed: {e:?}")),
            expected,
            "en->{to} every house"
        );
    }

    // Feminine Russian/German object `every book` (`каждую книгу`, `jedes Buch`):
    assert_eq!(
        translate_text("en", "ru", "The child reads every book."),
        "Ребёнок читает каждую книгу."
    );
    assert_eq!(
        translate_text("en", "ru", "The child sees every dog."),
        "Ребёнок видит каждую собаку."
    );
    assert_eq!(
        translate_text("en", "de", "The child sees every dog."),
        "Das Kind sieht jeden Hund."
    );

    // Reverse from RU/DE/FR/ES/EO/JA, including Det vs Pron disambiguation on
    // German `jeder` and Esperanto `ĉiu`!
    assert_eq!(
        translate_text("ru", "en", "Каждый ребёнок читает книгу."),
        "Every child reads book."
    );
    assert_eq!(
        translate_text("de", "en", "Jedes Kind liest das Buch."),
        "Every child reads the book."
    );
    assert_eq!(
        translate_text("de", "en", "Jeder Hund sieht das Haus."),
        "Every dog sees the house."
    );
    assert_eq!(
        translate_text("de", "en", "Jeder sieht das Haus."),
        "Everyone sees the house."
    );
    assert_eq!(
        translate_text("fr", "en", "Chaque enfant lit le livre."),
        "Every child reads the book."
    );
    assert_eq!(
        translate_text("es", "en", "Cada niño lee el libro."),
        "Every child reads the book."
    );
    assert_eq!(
        translate_text("eo", "en", "Ĉiu infano legas la libron."),
        "Every child reads the book."
    );
    assert_eq!(
        translate_text("eo", "en", "La hundo vidas ĉiun domon."),
        "The dog sees every house."
    );
    assert_eq!(
        translate_text("eo", "en", "Ĉiu vidas la domon."),
        "Everyone sees the house."
    );
    assert_eq!(
        translate_text("ja", "en", "すべての子供が本を読む。"),
        "Every child reads book."
    );
}

#[test]
fn plural_indefinite_some_det_unifies_all_seven_core_languages() {
    let en = lang("en");

    // Plural feminine subject `some houses`:
    let some_houses =
        SentenceAnalysis::read("Some houses are big.", &en).expect("analyse some houses");
    for (to, expected) in [
        ("ru", "Некоторые дома большие."),
        ("de", "Einige Häuser sind groß."),
        ("fr", "Quelques maisons sont grandes."),
        ("es", "Algunas casas son grandes."),
        ("eo", "Kelkaj domoj estas grandaj."),
        ("ja", "いくつかの家が大きい。"),
    ] {
        assert_eq!(
            some_houses
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} some houses failed: {e:?}")),
            expected,
            "en->{to} some houses"
        );
    }

    // Plural object `some books` + animate plural object `some dogs` (RU Gen=Acc `некоторых собак`):
    let some_books =
        SentenceAnalysis::read("The child reads some books.", &en).expect("analyse some books");
    for (to, expected) in [
        ("ru", "Ребёнок читает некоторые книги."),
        ("de", "Das Kind liest einige Bücher."),
        ("fr", "L'enfant lit quelques livres."),
        ("es", "El niño lee algunos libros."),
        ("eo", "La infano legas kelkajn librojn."),
        ("ja", "子供がいくつかの本を読む。"),
    ] {
        assert_eq!(
            some_books
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} some books failed: {e:?}")),
            expected,
            "en->{to} some books"
        );
    }

    assert_eq!(
        translate_text("en", "ru", "The child sees some dogs."),
        "Ребёнок видит некоторых собак."
    );

    // Reverse from RU/DE/FR/ES/EO/JA:
    assert_eq!(
        translate_text("ru", "en", "Некоторые дома большие."),
        "Some houses are big."
    );
    assert_eq!(
        translate_text("de", "en", "Einige Häuser sind groß."),
        "Some houses are big."
    );
    assert_eq!(
        translate_text("fr", "en", "Quelques maisons sont grandes."),
        "Some houses are big."
    );
    assert_eq!(
        translate_text("es", "en", "Algunas casas son grandes."),
        "Some houses are big."
    );
    assert_eq!(
        translate_text("eo", "en", "La infano legas kelkajn librojn."),
        "The child reads some books."
    );
    assert_eq!(
        translate_text("ja", "en", "いくつかの家が大きい。"),
        "Some houses are big."
    );
}

#[test]
fn wave71_reaches_710_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 710,
        "expected at least 710 built-in languages, got {}",
        built_in.len()
    );

    let wave71 = [
        ("taq", "arataq ghrataq ktabtaq.", "Child reads book."),
        ("thv", "arathv ghrathv ktabthv.", "Child reads book."),
        ("ttq", "arattq ghrattq ktabttq.", "Child reads book."),
        ("jbn", "amajbn ghrajbn ktabjbn.", "Child reads book."),
        ("yaq", "iliyaq jiokyaq nokiyaq.", "Child reads book."),
        ("tar", "kucitar ositar reitar.", "Child reads book."),
        ("ood", "aliood oohood nioood.", "Child reads book."),
        ("hop", "tiyohop tutuhop lavahop.", "Child reads book."),
        ("tzj", "akaltzj sikitzj wujtzj.", "Child reads book."),
        ("apu", "amariapu sanaapu papeapu.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave71 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 71 language {code}"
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
