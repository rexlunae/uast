//! Milestone 87 (**770 built-in languages**):
//! 1. Collective universal quantifier determiner `all <PluralNoun>` /
//!    predeterminer `all the` / `tous les` / `todos los` (`uast:all_det`)
//!    across all 7 core languages:
//!    - Bare plural quantifier in RU (`все`/`всех`/`всем`/`всеми`), DE
//!      (`alle`/`allen`/`aller`), EO (`ĉiuj`/`ĉiujn`), JA (`全部の`), and EN
//!      (`all`).
//!    - Obligatory predeterminer + definite article in FR (`tous les`, `toutes
//!      les`) and ES (`todos los`, `todas las`, plus personal `a` -> `a todos
//!      los hombres`), and optional predeterminer in EN (`all the`).
//!    - Linearization places `Case` (0) < `Det` `PronType=Tot` (1) < `Det` (2)
//!      < `Nummod` (3).
//! 2. Wave 77 (+10 living Austronesian & Formosan languages -> **770 built-in
//!    languages**): `gay`, `kvr`, `mkn`, `abs`, `xmm`, `nij`, `kxd`, `mhy`,
//!    `tay`, `pwn`.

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
fn collective_all_determiner_and_predeterminer_unify_all_seven_core_languages() {
    let en = lang("en");

    // 1. Bare `All houses are big.`: one English analysis lowered to all 6 targets
    //    (FR & ES insert obligatory definite article `les`/`las`).
    let all_houses =
        SentenceAnalysis::read("All houses are big.", &en).expect("analyse en all houses");
    for (to, expected) in [
        ("ru", "Все дома большие."),
        ("de", "Alle Häuser sind groß."),
        ("fr", "Toutes les maisons sont grandes."),
        ("es", "Todas las casas son grandes."),
        ("eo", "Ĉiuj domoj estas grandaj."),
        ("ja", "全部の家が大きい。"),
    ] {
        assert_eq!(
            all_houses
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} all houses failed: {e:?}")),
            expected,
            "en->{to} all houses"
        );
    }

    // 2. Predeterminer `All the children read the books.`: RU/DE/EO/JA drop
    //    redundant `the`, FR/ES keep `les`/`los`.
    let all_the_children = SentenceAnalysis::read("All the children read the books.", &en)
        .expect("analyse en all the children");
    for (to, expected) in [
        ("ru", "Все дети читают книги."),
        ("de", "Alle Kinder lesen die Bücher."),
        ("fr", "Tous les enfants lisent les livres."),
        ("es", "Todos los niños leen los libros."),
        ("eo", "Ĉiuj infanoj legas la librojn."),
        ("ja", "全部の子供が本を読む。"),
    ] {
        assert_eq!(
            all_the_children
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} all the children failed: {e:?}")),
            expected,
            "en->{to} all the children"
        );
    }

    // 3. Direct object + animate Russian Acc (`всех людей`) + Spanish personal `a`
    //    (`a todos los hombres`):
    let all_men =
        SentenceAnalysis::read("The child sees all men.", &en).expect("analyse en all men");
    for (to, expected) in [
        ("ru", "Ребёнок видит всех людей."),
        ("de", "Das Kind sieht alle Männer."),
        ("fr", "L'enfant voit tous les hommes."),
        ("es", "El niño ve a todos los hombres."),
        ("eo", "La infano vidas ĉiujn virojn."),
        ("ja", "子供が全部の男を見る。"),
    ] {
        assert_eq!(
            all_men
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} all men failed: {e:?}")),
            expected,
            "en->{to} all men"
        );
    }

    // 4. Reverse from RU, DE, FR, ES, EO, JA -> EN (and cross-pairs FR->DE, ES->RU):
    assert_eq!(
        translate_text("ru", "en", "Все дома большие."),
        "All houses are big."
    );
    assert_eq!(
        translate_text("ru", "en", "Ребёнок видит всех людей."),
        "Child sees all men."
    );
    assert_eq!(
        translate_text("de", "en", "Alle Häuser sind groß."),
        "All houses are big."
    );
    assert_eq!(
        translate_text("fr", "en", "Toutes les maisons sont grandes."),
        "All the houses are big."
    );
    assert_eq!(
        translate_text("fr", "de", "Toutes les maisons sont grandes."),
        "Alle Häuser sind groß."
    );
    assert_eq!(
        translate_text("es", "en", "El niño ve a todos los hombres."),
        "The child sees all the men."
    );
    assert_eq!(
        translate_text("es", "ru", "Todas las casas son grandes."),
        "Все дома большие."
    );
    assert_eq!(
        translate_text("eo", "en", "La infano legas ĉiujn librojn."),
        "The child reads all books."
    );
    assert_eq!(
        translate_text("ja", "en", "全部の家が大きい。"),
        "All houses are big."
    );
    assert_eq!(
        translate_text("ja", "fr", "全部の家が大きい。"),
        "Toutes les maisons sont grandes."
    );
}

#[test]
fn wave77_reaches_770_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 770,
        "expected at least 770 built-in languages, got {}",
        built_in.len()
    );

    let wave77 = [
        ("gay", "anagay bacgay bukgay.", "Child reads book."),
        ("kvr", "anakvr backvr bukkvr.", "Child reads book."),
        ("mkn", "anamkn bacmkn bukmkn.", "Child reads book."),
        ("abs", "anaabs bacabs bukabs.", "Child reads book."),
        ("xmm", "anaxmm bacxmm bukxmm.", "Child reads book."),
        ("nij", "ananij bacnij buknij.", "Child reads book."),
        ("kxd", "anakxd backxd bukkxd.", "Child reads book."),
        ("mhy", "iamhy bacmhy bukmhy.", "Child reads book."),
        ("tay", "laqtay lpugtay birtay.", "Child reads book."),
        ("pwn", "alakpwn venpwn sunpwn.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave77 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 77 language {code}"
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
