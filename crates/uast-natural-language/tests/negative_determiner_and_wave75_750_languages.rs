//! Milestone 85 (**750 built-in languages**):
//! 1. Negative determiner `no <Noun>` (`uast:no_det`: `no` / `никакой` /
//!    `kein` / `aucun` / `ningún` / `neniu` / Japanese `どの <Noun> も ... ない`)
//!    with full 5-way negative concord across all 7 core languages:
//!    - Non-concordant: English (`no`), German (`kein`), Esperanto (`neniu`).
//!    - Strict Russian concord: `никакой ... не`.
//!    - French `ne` without `pas`: `aucun ... ne`.
//!    - Asymmetric Spanish concord + personal `a`: pre-verbal `Ningún niño lee
//!      el libro.` vs post-verbal `El niño no lee ningún libro.` / `El niño no
//!      ve a ningún hombre.`.
//!    - Japanese circumfixal `どの <Noun> も ... ない`: `どの子供も本を読まない。`,
//!      `子供がどの本も読まない。`, `どの家も大きくない。`.
//! 2. Wave 75 (+10 living Indigenous Americas & Bantu languages -> **750
//!    built-in languages**): `pbb`, `kbc`, `xav`, `bor`, `cax`, `suk`, `nyk`,
//!    `kiz`, `sbs`, `kde`.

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
fn subject_negative_determiner_unifies_all_seven_core_languages() {
    let en = lang("en");

    // 1. Verbal subject `no <Noun>`: one English analysis lowered to all 6 targets.
    let no_child =
        SentenceAnalysis::read("No child reads the book.", &en).expect("analyse en no child");
    for (to, expected) in [
        ("ru", "Никакой ребёнок не читает книгу."),
        ("de", "Kein Kind liest das Buch."),
        ("fr", "Aucun enfant ne lit le livre."),
        ("es", "Ningún niño lee el libro."),
        ("eo", "Neniu infano legas la libron."),
        ("ja", "どの子供も本を読まない。"),
    ] {
        assert_eq!(
            no_child
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} no child failed: {e:?}")),
            expected,
            "en->{to} no child"
        );
    }

    // 2. Copular subject `no <Noun>` across all 6 targets:
    let no_house = SentenceAnalysis::read("No house is big.", &en).expect("analyse en no house");
    for (to, expected) in [
        ("ru", "Никакой дом не большой."),
        ("de", "Kein Haus ist groß."),
        ("fr", "Aucune maison n'est grande."),
        ("es", "Ninguna casa es grande."),
        ("eo", "Neniu domo estas granda."),
        ("ja", "どの家も大きくない。"),
    ] {
        assert_eq!(
            no_house
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} no house failed: {e:?}")),
            expected,
            "en->{to} no house"
        );
    }

    // 3. Reverse subject `no <Noun>` from RU, DE, FR, ES, EO, JA -> EN:
    assert_eq!(
        translate_text("ru", "en", "Никакой ребёнок не читает книгу."),
        "No child reads book."
    );
    assert_eq!(
        translate_text("de", "en", "Kein Kind liest das Buch."),
        "No child reads the book."
    );
    assert_eq!(
        translate_text("fr", "en", "Aucun enfant ne lit le livre."),
        "No child reads the book."
    );
    assert_eq!(
        translate_text("es", "en", "Ningún niño lee el libro."),
        "No child reads the book."
    );
    assert_eq!(
        translate_text("eo", "en", "Neniu infano legas la libron."),
        "No child reads the book."
    );
    assert_eq!(
        translate_text("ja", "en", "どの子供も本を読まない。"),
        "No child reads book."
    );
    assert_eq!(
        translate_text("ja", "en", "どの家も大きくない。"),
        "No house is big."
    );
}

#[test]
fn object_negative_determiner_concord_and_personal_a_unify_seven_languages() {
    let en = lang("en");

    // 1. Inanimate object `no <Noun>`: one English analysis lowered to all 6 targets.
    let no_book =
        SentenceAnalysis::read("The child reads no book.", &en).expect("analyse en no book");
    for (to, expected) in [
        ("ru", "Ребёнок не читает никакую книгу."),
        ("de", "Das Kind liest kein Buch."),
        ("fr", "L'enfant ne lit aucun livre."),
        ("es", "El niño no lee ningún libro."),
        ("eo", "La infano legas neniun libron."),
        ("ja", "子供がどの本も読まない。"),
    ] {
        assert_eq!(
            no_book
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} no book failed: {e:?}")),
            expected,
            "en->{to} no book"
        );
    }

    // 2. Human object `no man`: Russian animate Acc (`никакого человека`),
    //    German masc Acc (`keinen Mann`), Spanish concord + personal `a` (`no ve a ningún hombre`).
    let no_man = SentenceAnalysis::read("The child sees no man.", &en).expect("analyse en no man");
    for (to, expected) in [
        ("ru", "Ребёнок не видит никакого человека."),
        ("de", "Das Kind sieht keinen Mann."),
        ("fr", "L'enfant ne voit aucun homme."),
        ("es", "El niño no ve a ningún hombre."),
        ("eo", "La infano vidas neniun viron."),
        ("ja", "子供がどの男も見ない。"),
    ] {
        assert_eq!(
            no_man
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} no man failed: {e:?}")),
            expected,
            "en->{to} no man"
        );
    }

    // 3. Reverse object `no <Noun>` from RU, DE, FR, ES, EO, JA -> EN:
    assert_eq!(
        translate_text("ru", "en", "Ребёнок не читает никакую книгу."),
        "Child reads no book."
    );
    assert_eq!(
        translate_text("de", "en", "Der Mann sieht keinen Hund."),
        "The man sees no dog."
    );
    assert_eq!(
        translate_text("fr", "en", "L'enfant ne lit aucun livre."),
        "The child reads no book."
    );
    assert_eq!(
        translate_text("es", "en", "El niño no lee ningún libro."),
        "The child reads no book."
    );
    assert_eq!(
        translate_text("es", "en", "El niño no ve a ningún hombre."),
        "The child sees no man."
    );
    assert_eq!(
        translate_text("eo", "en", "La infano legas neniun libron."),
        "The child reads no book."
    );
    assert_eq!(
        translate_text("ja", "en", "子供がどの本も読まない。"),
        "Child reads no book."
    );
}

#[test]
fn wave75_reaches_750_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 750,
        "expected at least 750 built-in languages, got {}",
        built_in.len()
    );

    let wave75 = [
        ("pbb", "lukpbb libpbb lekpbb.", "Child reads book."),
        ("kbc", "nigkbc lekkbc libkbc.", "Child reads book."),
        ("xav", "aibxav libxav lekxav.", "Child reads book."),
        ("bor", "imedbor libbor lekbor.", "Child reads book."),
        ("cax", "auncax lekcax libcax.", "Child reads book."),
        ("suk", "mwasuk somsuk kitsuk.", "Child reads book."),
        ("nyk", "mwanyk somnyk kitnyk.", "Child reads book."),
        ("kiz", "mwakiz somkiz kitkiz.", "Child reads book."),
        ("sbs", "mwasbs somsbs kitsbs.", "Child reads book."),
        ("kde", "mwakde somkde kitkde.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave75 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 75 language {code}"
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
