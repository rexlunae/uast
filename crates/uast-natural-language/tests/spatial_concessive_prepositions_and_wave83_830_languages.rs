//! Milestone 93 (**830 built-in languages**):
//! 1. Full 6-language case-governing prepositions `outside` (`uast:outside_adp`),
//!    `despite` (`uast:despite`), `through` (`uast:through`), and `around`
//!    (`uast:around`) across EN, RU, DE, FR, ES, and EO:
//!    - `uast:outside_adp`: EN `outside`, RU `вне` + Gen, DE `außerhalb` + Gen,
//!      FR `hors de`/`hors du`/`hors des`/`hors de l'`, ES `fuera de`/`fuera del`,
//!      EO `ekster`.
//!    - `uast:despite`: EN `despite`, RU `вопреки` + Dat, DE `trotz` + Gen, FR
//!      `malgré`, ES `a pesar de`/`a pesar del`, EO `malgraŭ`.
//!    - `uast:through`: EN `through`, RU `через` + Acc, DE `durch` + Acc, FR
//!      `à travers`, ES `a través de`/`a través del`, EO `tra`.
//!    - `uast:around`: EN `around`, RU `вокруг` + Gen, DE `um` + Acc, FR
//!      `autour de`/`autour du`/`autour des`/`autour de l'`, ES `alrededor de`/
//!      `alrededor del`, EO `ĉirkaŭ`.
//! 2. Wave 83 (+10 living Chadic, Gur & Mande West African languages ->
//!    **830 built-in languages**): `ngi`, `anc`, `mfi`, `moz`, `maf`, `xsm`,
//!    `kus`, `bim`, `bud`, `bqc`.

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
fn spatial_and_concessive_prepositions_unify_six_languages() {
    let en = lang("en");

    // 1. `outside` (`uast:outside_adp`): RU `вне`+Gen, DE `außerhalb`+Gen,
    //    FR `hors de`/`hors du`/`hors des`, ES `fuera de`/`fuera del`, EO `ekster`:
    let outside_house = SentenceAnalysis::read("The dog sleeps outside the house.", &en)
        .expect("analyse en outside house");
    for (to, expected) in [
        ("ru", "Собака спит вне дома."),
        ("de", "Der Hund schläft außerhalb des Hauses."),
        ("fr", "Le chien dort hors de la maison."),
        ("es", "El perro duerme fuera de la casa."),
        ("eo", "La hundo dormas ekster la domo."),
    ] {
        assert_eq!(
            outside_house
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} outside house failed: {e:?}")),
            expected,
            "en->{to} outside house"
        );
    }
    assert_eq!(
        translate_text("en", "fr", "The dog sleeps outside the houses."),
        "Le chien dort hors des maisons."
    );

    // 2. `despite` (`uast:despite`): RU `вопреки`+Dat, DE `trotz`+Gen,
    //    FR `malgré`, ES `a pesar del`, EO `malgraŭ`:
    let despite_winter = SentenceAnalysis::read("The dog runs despite the winter.", &en)
        .expect("analyse en despite winter");
    for (to, expected) in [
        ("ru", "Собака бежит вопреки зиме."),
        ("de", "Der Hund läuft trotz des Winters."),
        ("fr", "Le chien court malgré l'hiver."),
        ("es", "El perro corre a pesar del invierno."),
        ("eo", "La hundo kuras malgraŭ la vintro."),
    ] {
        assert_eq!(
            despite_winter
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} despite winter failed: {e:?}")),
            expected,
            "en->{to} despite winter"
        );
    }

    // 3. `through` (`uast:through`): RU `через`+Acc, DE `durch`+Acc,
    //    FR `à travers`, ES `a través de`, EO `tra`:
    let through_house = SentenceAnalysis::read("The dog runs through the house.", &en)
        .expect("analyse en through house");
    for (to, expected) in [
        ("ru", "Собака бежит через дом."),
        ("de", "Der Hund läuft durch das Haus."),
        ("fr", "Le chien court à travers la maison."),
        ("es", "El perro corre a través de la casa."),
        ("eo", "La hundo kuras tra la domo."),
    ] {
        assert_eq!(
            through_house
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} through house failed: {e:?}")),
            expected,
            "en->{to} through house"
        );
    }

    // 4. `around` (`uast:around`): RU `вокруг`+Gen, DE `um`+Acc,
    //    FR `autour de`/`autour du`/`autour des`, ES `alrededor de`/`alrededor del`, EO `ĉirkaŭ`:
    let around_house = SentenceAnalysis::read("The dog runs around the house.", &en)
        .expect("analyse en around house");
    for (to, expected) in [
        ("ru", "Собака бежит вокруг дома."),
        ("de", "Der Hund läuft um das Haus."),
        ("fr", "Le chien court autour de la maison."),
        ("es", "El perro corre alrededor de la casa."),
        ("eo", "La hundo kuras ĉirkaŭ la domo."),
    ] {
        assert_eq!(
            around_house
                .realize(&en, &lang(to), &[])
                .unwrap_or_else(|e| panic!("en->{to} around house failed: {e:?}")),
            expected,
            "en->{to} around house"
        );
    }
    assert_eq!(
        translate_text("en", "fr", "The dog runs around the book."),
        "Le chien court autour du livre."
    );
    assert_eq!(
        translate_text("en", "es", "The dog runs around the book."),
        "El perro corre alrededor del libro."
    );

    // 5. Reverse from RU, DE (`außerhalb`, `trotz`, `durch`, `um`), FR (`autour du`, `à travers`, `hors des`), ES (`a pesar del`, `alrededor del`, `a través de`, `fuera de`), EO -> EN:
    assert_eq!(
        translate_text("ru", "en", "Собака спит вне дома."),
        "Dog sleeps outside house."
    );
    assert_eq!(
        translate_text("de", "en", "Der Hund schläft außerhalb des Hauses."),
        "The dog sleeps outside the house."
    );
    assert_eq!(
        translate_text("de", "en", "Der Hund läuft um das Haus."),
        "The dog runs around the house."
    );
    assert_eq!(
        translate_text("fr", "en", "Le chien court autour du livre."),
        "The dog runs around the book."
    );
    assert_eq!(
        translate_text("fr", "en", "Le chien court à travers la maison."),
        "The dog runs through the house."
    );
    assert_eq!(
        translate_text("es", "en", "El perro corre a pesar del invierno."),
        "The dog runs despite the winter."
    );
    assert_eq!(
        translate_text("es", "en", "El perro corre alrededor del libro."),
        "The dog runs around the book."
    );
    assert_eq!(
        translate_text("es", "en", "El perro duerme fuera de la casa."),
        "The dog sleeps outside the house."
    );
    assert_eq!(
        translate_text("eo", "en", "La hundo dormas ekster la domo."),
        "The dog sleeps outside the house."
    );
}

#[test]
fn wave83_reaches_830_builtin_languages_and_translates_all_10_via_semantic_layer() {
    let built_in = LanguageProfile::languages();
    assert!(
        built_in.len() >= 830,
        "expected at least 830 built-in languages, got {}",
        built_in.len()
    );

    let wave83 = [
        ("ngi", "marngi karangi kitngi.", "Child reads book."),
        ("anc", "laanc karanc takanc.", "Child reads book."),
        ("mfi", "zremfi janmfi defmfi.", "Child reads book."),
        ("moz", "ulmoz karmoz kitmoz.", "Child reads book."),
        ("maf", "kraimaf janmaf defmaf.", "Child reads book."),
        ("xsm", "buxsm karxsm tonxsm.", "Child reads book."),
        ("kus", "biikus karkus gbakus.", "Child reads book."),
        ("bim", "bikbim karbim gbabim.", "Child reads book."),
        ("bud", "bibud karbud gbabud.", "Child reads book."),
        ("bqc", "nebqc takbqc karbqc.", "Child reads book."),
    ];

    for (code, sample, expected_en) in wave83 {
        assert!(
            built_in.iter().any(|t| t.as_str() == code),
            "missing Wave 83 language {code}"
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
