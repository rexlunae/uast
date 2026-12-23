//! Milestone 79: Cross-linguistic negative indefinite pronouns (`uast:nobody`,
//! `uast:nothing`) with language-specific negative concord across all 7 core
//! languages (English, Russian, German, French, Spanish, Esperanto, Japanese),
//! plus Wave 69 (+10 living Iranian, Turkic, and Mongolic SOV languages ->
//! 690 built-in languages).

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
fn negative_indefinite_subject_and_concord_across_7_languages() {
    let en = lang("en");
    let nobody_analysis =
        SentenceAnalysis::read("Nobody sees the house.", &en).expect("analyse nobody");
    // One English source analysis lowered to all 6 targets without reparsing:
    // - Russian: strict negative concord (`Никто не видит дом.`)
    // - German: single negative pronoun (`Niemand sieht das Haus.`)
    // - French: `ne` concord without `pas` (`Personne ne voit la maison.`)
    // - Spanish: pre-verbal `nadie` WITHOUT `no` (`Nadie ve la casa.`)
    // - Esperanto: single negative correlative (`Neniu vidas la domon.`)
    // - Japanese: bare `誰も` (no `が`) + concordant `見ない` (`誰も家を見ない。`)
    for (to, expected) in [
        ("ru", "Никто не видит дом."),
        ("de", "Niemand sieht das Haus."),
        ("fr", "Personne ne voit la maison."),
        ("es", "Nadie ve la casa."),
        ("eo", "Neniu vidas la domon."),
        ("ja", "誰も家を見ない。"),
    ] {
        assert_eq!(
            nobody_analysis
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} subject nobody failed: {e:?}")),
            expected,
            "en->{to} subject nobody"
        );
    }

    // Copular `nothing` subject — one analysis lowered to all 6 targets:
    let nothing_analysis = SentenceAnalysis::read("Nothing is big.", &en).expect("analyse nothing");
    for (to, expected) in [
        ("ru", "Ничто не большое."),
        ("de", "Nichts ist groß."),
        ("fr", "Rien n'est grand."),
        ("es", "Nada es grande."),
        ("eo", "Nenio estas granda."),
        ("ja", "何も大きくない。"),
    ] {
        assert_eq!(
            nothing_analysis
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} subject nothing failed: {e:?}")),
            expected,
            "en->{to} subject nothing"
        );
    }
}

#[test]
fn negative_indefinite_object_and_asymmetric_spanish_concord() {
    let en = lang("en");
    let obj_nobody =
        SentenceAnalysis::read("The child sees nobody.", &en).expect("analyse obj nobody");
    // Post-verbal `nobody` object:
    // - Russian: `не` + gen/acc `никого` (`Ребёнок не видит никого.`)
    // - German: acc `niemanden` (`Das Kind sieht niemanden.`)
    // - French: `ne` + post-verbal `personne` (`L'enfant ne voit personne.`)
    // - Spanish: asymmetric post-verbal `no` + personal `a` (`El niño no ve a nadie.`)
    // - Esperanto: acc `neniun` (`La infano vidas neniun.`)
    // - Japanese: `誰も` (no `を`) + concordant `見ない` (`子供が誰も見ない。`)
    for (to, expected) in [
        ("ru", "Ребёнок не видит никого."),
        ("de", "Das Kind sieht niemanden."),
        ("fr", "L'enfant ne voit personne."),
        ("es", "El niño no ve a nadie."),
        ("eo", "La infano vidas neniun."),
        ("ja", "子供が誰も見ない。"),
    ] {
        assert_eq!(
            obj_nobody
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} object nobody failed: {e:?}")),
            expected,
            "en->{to} object nobody"
        );
    }

    // Post-verbal `nothing` object:
    let obj_nothing =
        SentenceAnalysis::read("The child sees nothing.", &en).expect("analyse obj nothing");
    for (to, expected) in [
        ("ru", "Ребёнок не видит ничего."),
        ("de", "Das Kind sieht nichts."),
        ("fr", "L'enfant ne voit rien."),
        ("es", "El niño no ve nada."),
        ("eo", "La infano vidas nenion."),
        ("ja", "子供が何も見ない。"),
    ] {
        assert_eq!(
            obj_nothing
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} object nothing failed: {e:?}")),
            expected,
            "en->{to} object nothing"
        );
    }
}

#[test]
fn negative_indefinites_reverse_from_concord_languages() {
    // Russian strict negative concord -> non-concord & concord targets:
    assert_eq!(
        translate_text("ru", "en", "Никто не видит дом."),
        "Nobody sees house."
    );
    assert_eq!(
        translate_text("ru", "fr", "Никто не видит дом."),
        "Personne ne voit maison."
    );
    assert_eq!(
        translate_text("ru", "es", "Никто не видит дом."),
        "Nadie ve casa."
    );
    assert_eq!(
        translate_text("ru", "de", "Никто не видит дом."),
        "Niemand sieht Haus."
    );
    assert_eq!(
        translate_text("ru", "en", "Ребёнок не видит ничего."),
        "Child sees nothing."
    );
    assert_eq!(
        translate_text("ru", "es", "Ребёнок не видит ничего."),
        "Niño no ve nada."
    );
    assert_eq!(
        translate_text("ru", "en", "Ребёнок не видит никого."),
        "Child sees nobody."
    );
    assert_eq!(
        translate_text("ru", "es", "Ребёнок не видит никого."),
        "Niño no ve a nadie."
    );

    // French `ne` concord -> English, Russian, Spanish:
    assert_eq!(
        translate_text("fr", "en", "Personne ne voit la maison."),
        "Nobody sees the house."
    );
    assert_eq!(
        translate_text("fr", "ru", "Personne ne voit la maison."),
        "Никто не видит дом."
    );
    assert_eq!(
        translate_text("fr", "es", "Personne ne voit la maison."),
        "Nadie ve la casa."
    );
    assert_eq!(
        translate_text("fr", "en", "L'enfant ne voit rien."),
        "The child sees nothing."
    );
    assert_eq!(
        translate_text("fr", "ru", "L'enfant ne voit rien."),
        "Ребёнок не видит ничего."
    );
    assert_eq!(
        translate_text("fr", "en", "L'enfant ne voit personne."),
        "The child sees nobody."
    );

    // Spanish asymmetric concord -> English, Russian, French:
    assert_eq!(
        translate_text("es", "en", "Nadie ve la casa."),
        "Nobody sees the house."
    );
    assert_eq!(
        translate_text("es", "ru", "Nadie ve la casa."),
        "Никто не видит дом."
    );
    assert_eq!(
        translate_text("es", "en", "El niño no ve a nadie."),
        "The child sees nobody."
    );
    assert_eq!(
        translate_text("es", "fr", "El niño no ve a nadie."),
        "L'enfant ne voit personne."
    );
    assert_eq!(
        translate_text("es", "en", "El niño no ve nada."),
        "The child sees nothing."
    );
    assert_eq!(
        translate_text("es", "ru", "El niño no ve nada."),
        "Ребёнок не видит ничего."
    );

    // German & Esperanto -> English, Russian, Japanese:
    assert_eq!(
        translate_text("de", "en", "Niemand sieht das Haus."),
        "Nobody sees the house."
    );
    assert_eq!(
        translate_text("de", "ru", "Das Kind sieht niemanden."),
        "Ребёнок не видит никого."
    );
    assert_eq!(
        translate_text("eo", "en", "Neniu vidas la domon."),
        "Nobody sees the house."
    );
    assert_eq!(
        translate_text("eo", "ja", "La infano vidas nenion."),
        "子供が何も見ない。"
    );

    // Japanese concord (`誰も`/`何も` + `ない`) -> English, Russian, Spanish:
    assert_eq!(
        translate_text("ja", "en", "誰も家を見ない。"),
        "Nobody sees house."
    );
    assert_eq!(
        translate_text("ja", "ru", "誰も家を見ない。"),
        "Никто не видит дом."
    );
    assert_eq!(
        translate_text("ja", "es", "誰も家を見ない。"),
        "Nadie ve casa."
    );
    assert_eq!(
        translate_text("ja", "en", "子供が何も見ない。"),
        "Child sees nothing."
    );
    assert_eq!(
        translate_text("ja", "ru", "子供が何も見ない。"),
        "Ребёнок не видит ничего."
    );
    assert_eq!(
        translate_text("ja", "en", "何も大きくない。"),
        "Nothing is big."
    );
}

#[test]
fn wave69_brings_builtin_languages_to_690_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 690,
        "expected at least 690 built-in languages, got {}",
        built_in.len()
    );

    let wave69 = [
        ("lrc", "baclrc kitlrc xanlrc.", "Child reads book."),
        ("bqi", "bacbqi kitbqi xanbqi.", "Child reads book."),
        ("luz", "bacluz kitluz xanluz.", "Child reads book."),
        ("tly", "hyrdtly kitobtly handtly.", "Child reads book."),
        ("haz", "bacahaz kitobhaz xonhaz.", "Child reads book."),
        ("qxq", "usaqqxq kitabqxq oxuqxq.", "Child reads book."),
        ("slr", "balaslr suuslr oxuslr.", "Child reads book."),
        ("sce", "kewunsce bicigsce unshisce.", "Child reads book."),
        ("mjg", "kuumjg bicigmjg unshimjg.", "Child reads book."),
        ("dta", "kukdta bitigdta ungshidta.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave69 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 69 language {code}"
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
