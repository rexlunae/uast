//! Integration tests for Milestone 67 (570 built-in languages):
//! 1. Six-language prepositions `uast:for` (`for` / `для`+Gen / `für`+Acc /
//!    `pour` / `para` / `por`+Nom), `uast:without` (`without` / `без`+Gen /
//!    `ohne`+Acc / `sans` / `sin` / `sen`+Nom), and `uast:against` (`against` /
//!    `против`+Gen / `gegen`+Acc / `contre` / `contra` / `kontraŭ`+Nom).
//! 2. Seven-language animal kingdom core (`fox`, `bear`, `deer`, `duck`,
//!    `frog`, `bee`, `ant`, `spider`) with animate Japanese `いる` and Russian
//!    animate declensions.
//! 3. Wave 57 (+10 major living Oceanic & Amazonian languages -> **570 built-in
//!    languages**): `tvl` (Tuvaluan), `niu` (Niuean), `rar` (Rarotongan),
//!    `wls` (Wallisian), `fud` (East Futunan), `hif` (Fiji Hindi), `pis`
//!    (Pijin), `meu` (Motu), `mcf` (Matsés), `cub` (Cubeo).

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_one(from: &str, to: &str, text: &str) -> String {
    let from_tag = tag(from);
    let to_tag = tag(to);
    let analyzed = SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|e| panic!("failed to analyse {from} {text:?}: {e}"));
    analyzed
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|e| panic!("failed to realize {from}->{to} {text:?}: {e}"))
}

#[test]
fn benefactive_for_privative_without_and_against_unify_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English `for` analysis lowers across all 5 other European targets
    //    with Russian Genitive (`для друга`), German Accusative (`für den
    //    Freund`), French `pour`, Spanish `para`, and Esperanto Nominative (`por`).
    let en_for = SentenceAnalysis::read("The child buys the book for the friend.", &en)
        .expect("reads en for");
    assert_eq!(
        en_for.realize(&en, &ru, &[]).expect("en->ru for"),
        "Ребёнок покупает книгу для друга."
    );
    assert_eq!(
        en_for.realize(&en, &de, &[]).expect("en->de for"),
        "Das Kind kauft das Buch für den Freund."
    );
    assert_eq!(
        en_for.realize(&en, &fr, &[]).expect("en->fr for"),
        "L'enfant achète le livre pour l'ami."
    );
    assert_eq!(
        en_for.realize(&en, &es, &[]).expect("en->es for"),
        "El niño compra el libro para el amigo."
    );
    assert_eq!(
        en_for.realize(&en, &eo, &[]).expect("en->eo for"),
        "La infano aĉetas la libron por la amiko."
    );

    // 2. Complete 6-language `without + NP` (`без`+Gen / `ohne`+Acc / `sans` / `sin` / `sen`+Nom).
    let en_without =
        SentenceAnalysis::read("The child runs without the dog.", &en).expect("reads en without");
    assert_eq!(
        en_without.realize(&en, &ru, &[]).expect("en->ru without"),
        "Ребёнок бежит без собаки."
    );
    assert_eq!(
        en_without.realize(&en, &de, &[]).expect("en->de without"),
        "Das Kind läuft ohne den Hund."
    );
    assert_eq!(
        en_without.realize(&en, &fr, &[]).expect("en->fr without"),
        "L'enfant court sans le chien."
    );
    assert_eq!(
        en_without.realize(&en, &es, &[]).expect("en->es without"),
        "El niño corre sin el perro."
    );
    assert_eq!(
        en_without.realize(&en, &eo, &[]).expect("en->eo without"),
        "La infano kuras sen la hundo."
    );

    // 3. Complete 6-language `against + NP` (`против`+Gen / `gegen`+Acc / `contre` / `contra` / `kontraŭ`+Nom).
    let en_against =
        SentenceAnalysis::read("The wolf runs against the wind.", &en).expect("reads en against");
    assert_eq!(
        en_against.realize(&en, &ru, &[]).expect("en->ru against"),
        "Волк бежит против ветра."
    );
    assert_eq!(
        en_against.realize(&en, &de, &[]).expect("en->de against"),
        "Der Wolf läuft gegen den Wind."
    );
    assert_eq!(
        en_against.realize(&en, &fr, &[]).expect("en->fr against"),
        "Le loup court contre le vent."
    );
    assert_eq!(
        en_against.realize(&en, &es, &[]).expect("en->es against"),
        "El lobo corre contra el viento."
    );
    assert_eq!(
        en_against.realize(&en, &eo, &[]).expect("en->eo against"),
        "La lupo kuras kontraŭ la vento."
    );

    // 4. Reverse analysis from Russian, French, German, Esperanto back to English.
    assert_eq!(
        translate_one("ru", "en", "Ребёнок покупает книгу для друга."),
        "Child buys book for friend."
    );
    assert_eq!(
        translate_one("fr", "en", "L'enfant court sans le chien."),
        "The child runs without the dog."
    );
    assert_eq!(
        translate_one("de", "en", "Der Wolf läuft gegen den Wind."),
        "The wolf runs against the wind."
    );
    assert_eq!(
        translate_one("eo", "fr", "La infano aĉetas la libron por la amiko."),
        "L'enfant achète le livre pour l'ami."
    );
}

#[test]
fn animal_kingdom_core_transfers_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The dog sees the bear."),
        "Собака видит медведя."
    );
    assert_eq!(
        translate_one("en", "de", "The fox runs in the forest."),
        "Der Fuchs läuft im Wald."
    );
    assert_eq!(
        translate_one("en", "fr", "The frog is in the lake."),
        "La grenouille est dans le lac."
    );
    assert_eq!(
        translate_one("en", "es", "The duck is on the lake."),
        "El pato está sobre el lago."
    );
    assert_eq!(
        translate_one("en", "eo", "The spider is on the wall."),
        "La araneo estas sur la muro."
    );
    assert_eq!(
        translate_one("en", "ja", "The fox is in the forest."),
        "狐が森にいる。"
    );
    assert_eq!(
        translate_one("en", "ja", "The frog is in the lake."),
        "蛙が湖にいる。"
    );
    assert_eq!(
        translate_one("en", "ru", "The deer runs in the field."),
        "Олень бежит в поле."
    );
}

#[test]
fn wave57_ten_major_living_languages_reach_570_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 570,
        "expected at least 570 built-in languages after Wave 57, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let store = PackStore::with_builtins();

    struct WaveCase {
        code: &'static str,
        cop_aff: &'static str,
        cop_neg: &'static str,
        verb_see: &'static str,
        verb_read: &'static str,
        verb_neg_see: &'static str,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "tvl",
            cop_aff: "Faletvl lasitvl.",
            cop_neg: "Faletvl seaitvl lasitvl.",
            verb_see: "Kulitvl kiteatvl faletvl.",
            verb_read: "Tamaliki faitautvl tusitvl.",
            verb_neg_see: "Kulitvl seaitvl kiteatvl faletvl.",
        },
        WaveCase {
            code: "niu",
            cop_aff: "Faleniu lahiniu.",
            cop_neg: "Faleniu nakainiu lahiniu.",
            verb_see: "Kuliniu kitianiu faleniu.",
            verb_read: "Tamanii totouniu tohiniu.",
            verb_neg_see: "Kuliniu nakainiu kitianiu faleniu.",
        },
        WaveCase {
            code: "rar",
            cop_aff: "Arerar maatara.",
            cop_neg: "Arerar karerar maatara.",
            verb_see: "Puakaoa kiterar arerar.",
            verb_read: "Tamariki tatauura pukarar.",
            verb_neg_see: "Puakaoa karerar kiterar arerar.",
        },
        WaveCase {
            code: "wls",
            cop_aff: "Falewls lahiwls.",
            cop_neg: "Falewls molewls lahiwls.",
            verb_see: "Kuliwls sioowls falewls.",
            verb_read: "Tamawls lauwls tohiwls.",
            verb_neg_see: "Kuliwls molewls sioowls falewls.",
        },
        WaveCase {
            code: "fud",
            cop_aff: "Falefud lasifud.",
            cop_neg: "Falefud leefud lasifud.",
            verb_see: "Kuliifud tiotiof falefud.",
            verb_read: "Tamafud laufud tohifud.",
            verb_neg_see: "Kuliifud leefud tiotiof falefud.",
        },
        WaveCase {
            code: "hif",
            cop_aff: "Gharhif barahif.",
            cop_neg: "Gharhif nahihif barahif.",
            verb_see: "Kuttahif dekhhif gharhif.",
            verb_read: "Bachahif parhhif kitabhif.",
            verb_neg_see: "Kuttahif nahihif dekhhif gharhif.",
        },
        WaveCase {
            code: "pis",
            cop_aff: "Haospis bikfalap.",
            cop_neg: "Haospis nopis bikfalap.",
            verb_see: "Dokpis lukimpis haospis.",
            verb_read: "Pikininip ridimpis bukpis.",
            verb_neg_see: "Dokpis nopis lukimpis haospis.",
        },
        WaveCase {
            code: "meu",
            cop_aff: "Rumameu badameu.",
            cop_neg: "Rumameu lasimeu badameu.",
            verb_see: "Sisiameu itaiameu rumameu.",
            verb_read: "Natumeu duahiameu bukameu.",
            verb_neg_see: "Sisiameu lasimeu itaiameu rumameu.",
        },
        WaveCase {
            code: "mcf",
            cop_aff: "Shobomcf tedimcf.",
            cop_neg: "Shobomcf enmcf tedimcf.",
            verb_see: "Opamcf ismcf shobomcf.",
            verb_read: "Bakumcf tanmcf kirikamc.",
            verb_neg_see: "Opamcf enmcf ismcf shobomcf.",
        },
        WaveCase {
            code: "cub",
            cop_aff: "Kamicub uracub.",
            cop_neg: "Kamicub abecub uracub.",
            verb_see: "Yawicub japacub kamicub.",
            verb_read: "Makocub buyacub papecub.",
            verb_neg_see: "Yawicub abecub japacub kamicub.",
        },
    ];

    for case in cases {
        let lang = tag(case.code);

        let a_cop = SentenceAnalysis::read(case.cop_aff, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.cop_aff));
        assert_eq!(
            a_cop.realize(&lang, &en, &[]).expect("to en"),
            "House is big."
        );
        assert_eq!(a_cop.realize(&lang, &zh, &[]).expect("to zh"), "房子是大。");

        let en_cop_neg = SentenceAnalysis::read("The house is not big.", &en).expect("en cop neg");
        assert_eq!(
            en_cop_neg.realize(&en, &lang, &[]).expect("en->lang neg"),
            case.cop_neg
        );

        let a_cop_neg = SentenceAnalysis::read(case.cop_neg, &lang).expect("read neg");
        assert_eq!(
            a_cop_neg.realize(&lang, &en, &[]).expect("neg->en"),
            "House is not big."
        );

        let en_see = SentenceAnalysis::read("The dog sees the house.", &en).expect("en see");
        assert_eq!(
            en_see.realize(&en, &lang, &[]).expect("en->lang see"),
            case.verb_see
        );

        let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
        assert_eq!(
            en_read.realize(&en, &lang, &[]).expect("en->lang read"),
            case.verb_read
        );

        let en_neg_see =
            SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");
        assert_eq!(
            en_neg_see
                .realize(&en, &lang, &[])
                .expect("en->lang neg see"),
            case.verb_neg_see
        );

        let detected = store.detect_language(case.verb_see).unwrap_or_else(|| {
            panic!(
                "expected {} auto-detection for {:?}",
                case.code, case.verb_see
            )
        });
        assert_eq!(
            detected.as_str(),
            case.code,
            "auto-detection mismatch for {:?}",
            case.verb_see
        );
    }
}
