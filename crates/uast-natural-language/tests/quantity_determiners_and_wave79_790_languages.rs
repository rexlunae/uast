//! Milestone 89 (**790 built-in languages**):
//! 1. Plural quantity determiners `many <PluralNoun>` (`uast:many_det`: `many`,
//!    `многие`, `viele`, French `beaucoup de`/`beaucoup d'`, `muchos`/`muchas`,
//!    `multaj`/`multajn`, `たくさんの`) and `few <PluralNoun>` (`uast:few_det`:
//!    `few`, `немногие`, `wenige`, French `peu de`/`peu d'`, `pocos`/`pocas`,
//!    `malmultaj`/`malmultajn`, `少しの`), plus frequency adverb `sometimes`
//!    (`uast:sometimes`: `sometimes`, `иногда`, `manchmal`, `parfois`, `a veces`,
//!    `foje`, `時々`) across all 7 core languages.
//!    - Extends multiword token combination in `chunker/mod.rs` to `UPos::Det`
//!      (`beaucoup de`, `peu de`) and general French `... de` -> `... d'`
//!      vowel/mute-h elision in `realizer/mod.rs` (`Beaucoup d'enfants lisent
//!      les livres.`, `L'enfant voit beaucoup d'hommes.`).
//! 2. Wave 79 (+10 living Sino-Tibetan / Himalayan languages -> **790 built-in
//!    languages**): `mjw`, `njz`, `adi`, `apt`, `taj`, `tdg`, `sip`, `bft`,
//!    `lbj`, `tsj`.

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
fn many_few_determiners_and_french_de_elision_unify_seven_languages() {
    let en = lang("en");

    // 1. `Many children read the books.` (tests French `Beaucoup d'enfants` vowel elision!):
    let many_children = SentenceAnalysis::read("Many children read the books.", &en)
        .expect("analyse en many children");
    for (to, expected) in [
        ("ru", "Многие дети читают книги."),
        ("de", "Viele Kinder lesen die Bücher."),
        ("fr", "Beaucoup d'enfants lisent les livres."),
        ("es", "Muchos niños leen los libros."),
        ("eo", "Multaj infanoj legas la librojn."),
        ("ja", "たくさんの子供が本を読む。"),
    ] {
        assert_eq!(
            many_children
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} many children failed: {e:?}")),
            expected,
            "en->{to} many children"
        );
    }

    // 2. `Few houses are big.` (tests French non-elided `Peu de maisons`):
    let few_houses =
        SentenceAnalysis::read("Few houses are big.", &en).expect("analyse en few houses");
    for (to, expected) in [
        ("ru", "Немногие дома большие."),
        ("de", "Wenige Häuser sind groß."),
        ("fr", "Peu de maisons sont grandes."),
        ("es", "Pocas casas son grandes."),
        ("eo", "Malmultaj domoj estas grandaj."),
        ("ja", "少しの家が大きい。"),
    ] {
        assert_eq!(
            few_houses
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} few houses failed: {e:?}")),
            expected,
            "en->{to} few houses"
        );
    }

    // 3. Object `The child sees many men.` (Russian animate Acc `многих людей`, French mute-h `beaucoup d'hommes`):
    let many_men =
        SentenceAnalysis::read("The child sees many men.", &en).expect("analyse en many men");
    for (to, expected) in [
        ("ru", "Ребёнок видит многих людей."),
        ("de", "Das Kind sieht viele Männer."),
        ("fr", "L'enfant voit beaucoup d'hommes."),
        ("eo", "La infano vidas multajn virojn."),
        ("ja", "子供がたくさんの男を見る。"),
    ] {
        assert_eq!(
            many_men
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} many men failed: {e:?}")),
            expected,
            "en->{to} many men"
        );
    }

    // 4. Reverse from RU, DE, FR (both elided `d'enfants` and `de maisons`), ES, EO, JA -> EN:
    assert_eq!(
        translate_text("ru", "en", "Многие дети читают книги."),
        "Many children read books."
    );
    assert_eq!(
        translate_text("de", "en", "Wenige Häuser sind groß."),
        "Few houses are big."
    );
    assert_eq!(
        translate_text("fr", "en", "Beaucoup d'enfants lisent les livres."),
        "Many children read the books."
    );
    assert_eq!(
        translate_text("fr", "en", "Peu de maisons sont grandes."),
        "Few houses are big."
    );
    assert_eq!(
        translate_text("es", "en", "Muchos niños leen los libros."),
        "Many children read the books."
    );
    assert_eq!(
        translate_text("eo", "en", "La infano legas malmultajn librojn."),
        "The child reads few books."
    );
    assert_eq!(
        translate_text("ja", "en", "たくさんの家が大きい。"),
        "Many houses are big."
    );
}

#[test]
fn sometimes_frequency_adverb_unifies_all_seven_core_languages() {
    let en = lang("en");
    let sometimes = SentenceAnalysis::read("The child sometimes reads the book.", &en)
        .expect("analyse en sometimes");
    for (to, expected) in [
        ("ru", "Ребёнок иногда читает книгу."),
        ("de", "Manchmal liest das Kind das Buch."),
        ("fr", "L'enfant lit le livre parfois."),
        ("es", "El niño lee el libro a veces."),
        ("eo", "La infano legas la libron foje."),
        ("ja", "子供が本を時々読む。"),
    ] {
        assert_eq!(
            sometimes
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} sometimes failed: {e:?}")),
            expected,
            "en->{to} sometimes"
        );
    }
    assert_eq!(
        translate_text("es", "en", "El niño lee el libro a veces."),
        "The child reads the book sometimes."
    );
    assert_eq!(
        translate_text("ja", "en", "子供が時々本を読む。"),
        "Child reads book sometimes."
    );
}

#[test]
fn wave79_reaches_790_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 790,
        "expected at least 790 built-in languages, got {}",
        built_in.len()
    );

    let wave79 = [
        ("mjw", "osomjw kitmjw pormjw.", "Child reads book."),
        ("njz", "konjz potnjz pornjz.", "Child reads book."),
        ("adi", "koadi potadi poradi.", "Child reads book."),
        ("apt", "himapt potapt porapt.", "Child reads book."),
        ("taj", "kolataj kittaj portaj.", "Child reads book."),
        ("tdg", "koltdg kittdg portdg.", "Child reads book."),
        ("sip", "alogsip depsip lhaksip.", "Child reads book."),
        ("bft", "phrubft kitbft silbft.", "Child reads book."),
        ("lbj", "phrulbj deblbj sillbj.", "Child reads book."),
        ("tsj", "zaktsj deptsj lhaktsj.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave79 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 79 language {code}"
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
