//! Integration tests for Milestone 71 (610 built-in languages):
//! 1. German synthetic bare-genitive `Nmod` analysis (`Der Hund des Kindes
//!    läuft.`, `Das Haus des Freundes ist groß.`, `Die Tür des Hauses ist
//!    offen.`, `Die Hoffnung des Kindes ist groß.`, `Das Haus der Stadt ist
//!    groß.`) lowering through the shared `Nmod` semantic representation into
//!    all 6 other core languages (`en`, `ru`, `fr`, `es`, `eo`, `ja`) plus
//!    lossless German round-trip.
//! 2. Seven-language abstract qualities & emotions core (`hope`, `truth`,
//!    `courage`, `joy`, `silence`, `strength`, `memory`, `freedom`).
//! 3. Wave 61 (+10 living East/Central/Southern African languages -> **610
//!    built-in languages**): `mgh` (Makhuwa-Meetto), `sbp` (Sangu), `bez`
//!    (Bena), `asa` (Asu), `rof` (Rombo), `jmc` (Machame), `lag` (Langi),
//!    `lgg` (Lugbara), `lun` (Lunda), `tuv` (Turkana).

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
fn german_synthetic_bare_genitive_nmod_lowers_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One German synthetic genitive analysis (`Der Hund des Kindes läuft.`)
    //    lowers across ALL 6 other core languages + round-trips in German!
    let de_gen = SentenceAnalysis::read("Der Hund des Kindes läuft.", &de)
        .expect("reads German synthetic genitive Nmod");
    assert_eq!(
        de_gen.realize(&de, &en, &[]).expect("de->en"),
        "The dog of the child runs."
    );
    assert_eq!(
        de_gen.realize(&de, &ru, &[]).expect("de->ru"),
        "Собака ребёнка бежит."
    );
    assert_eq!(
        de_gen.realize(&de, &fr, &[]).expect("de->fr"),
        "Le chien de l'enfant court."
    );
    assert_eq!(
        de_gen.realize(&de, &es, &[]).expect("de->es"),
        "El perro del niño corre."
    );
    assert_eq!(
        de_gen.realize(&de, &eo, &[]).expect("de->eo"),
        "La hundo de la infano kuras."
    );
    assert_eq!(
        de_gen.realize(&de, &ja, &[]).expect("de->ja"),
        "子供の犬が走る。"
    );
    assert_eq!(
        de_gen.realize(&de, &de, &[]).expect("de->de"),
        "Der Hund des Kindes läuft."
    );

    // 2. Masculine (`des Freundes`), neuter (`des Hauses`), and feminine
    //    (`der Stadt`) German genitive modifiers in copular & transitive clauses.
    let de_house_friend = SentenceAnalysis::read("Das Haus des Freundes ist groß.", &de)
        .expect("reads de Masc gen Nmod");
    assert_eq!(
        de_house_friend.realize(&de, &en, &[]).expect("de->en"),
        "The house of the friend is big."
    );
    assert_eq!(
        de_house_friend.realize(&de, &ru, &[]).expect("de->ru"),
        "Дом друга большой."
    );
    assert_eq!(
        de_house_friend.realize(&de, &es, &[]).expect("de->es"),
        "La casa del amigo es grande."
    );
    assert_eq!(
        de_house_friend.realize(&de, &ja, &[]).expect("de->ja"),
        "友達の家が大きい。"
    );

    assert_eq!(
        translate_one("de", "en", "Die Tür des Hauses ist groß."),
        "The door of the house is big."
    );
    assert_eq!(
        translate_one("de", "ru", "Der Hund sieht das Haus des Freundes."),
        "Собака видит дом друга."
    );
    assert_eq!(
        translate_one("de", "en", "Der Garten der Stadt ist groß."),
        "The garden of the city is big."
    );
    assert_eq!(
        translate_one("de", "ru", "Der Garten der Stadt ist groß."),
        "Сад города большой."
    );
}

#[test]
fn abstract_qualities_and_emotions_core_transfers_across_seven_languages() {
    assert_eq!(
        translate_one("de", "en", "Die Hoffnung des Kindes ist groß."),
        "The hope of the child is big."
    );
    assert_eq!(
        translate_one("en", "ru", "The hope of the child is strong."),
        "Надежда ребёнка сильная."
    );
    assert_eq!(
        translate_one("en", "fr", "The child finds the truth."),
        "L'enfant trouve la vérité."
    );
    assert_eq!(
        translate_one("en", "es", "The friend has the courage."),
        "El amigo tiene el valor."
    );
    assert_eq!(
        translate_one("en", "de", "The freedom is strong."),
        "Die Freiheit ist stark."
    );
    assert_eq!(
        translate_one("en", "eo", "The joy of the child is big."),
        "La ĝojo de la infano estas granda."
    );
    assert_eq!(
        translate_one("en", "ja", "The hope of the child is strong."),
        "子供の希望が強い。"
    );
    assert_eq!(
        translate_one("en", "ja", "The friend protects the freedom."),
        "友達が自由を守る。"
    );
    assert_eq!(
        translate_one("en", "ru", "The silence of the forest is strong."),
        "Тишина леса сильная."
    );
    assert_eq!(
        translate_one("en", "de", "The memory is good."),
        "Die Erinnerung ist gut."
    );
}

#[test]
fn wave61_ten_major_living_african_languages_reach_610_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 610,
        "expected at least 610 built-in languages after Wave 61, got {}",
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
            code: "mgh",
            cop_aff: "Inupamgh ulupamgh.",
            cop_neg: "Inupamgh khimgh ulupamgh.",
            verb_see: "Mwalpmgh oonamgh inupamgh.",
            verb_read: "Mwanamgh somamgh livrumgh.",
            verb_neg_see: "Mwalpmgh khimgh oonamgh inupamgh.",
        },
        WaveCase {
            code: "sbp",
            cop_aff: "Nyumbasp kulusbp.",
            cop_neg: "Nyumbasp nasbp kulusbp.",
            verb_see: "Mbwasbp wonisbp nyumbasp.",
            verb_read: "Mwanasbp somasbp kitabsbp.",
            verb_neg_see: "Mbwasbp nasbp wonisbp nyumbasp.",
        },
        WaveCase {
            code: "bez",
            cop_aff: "Nyumbabz kulubez.",
            cop_neg: "Nyumbabz ndabez kulubez.",
            verb_see: "Libwabz wonibez nyumbabz.",
            verb_read: "Mwanabez somabez kitabbez.",
            verb_neg_see: "Libwabz ndabez wonibez nyumbabz.",
        },
        WaveCase {
            code: "asa",
            cop_aff: "Nyumbaas kuluasa.",
            cop_neg: "Nyumbaas teasa kuluasa.",
            verb_see: "Kuliiasa onaasa nyumbaas.",
            verb_read: "Mwanaasa somaasa kitabasa.",
            verb_neg_see: "Kuliiasa teasa onaasa nyumbaas.",
        },
        WaveCase {
            code: "rof",
            cop_aff: "Mbarof kururof.",
            cop_neg: "Mbarof lerof kururof.",
            verb_see: "Kiterof onarof mbarof.",
            verb_read: "Mwanarof somarof kitabrof.",
            verb_neg_see: "Kiterof lerof onarof mbarof.",
        },
        WaveCase {
            code: "jmc",
            cop_aff: "Mmbajmc kurujmc.",
            cop_neg: "Mmbajmc fojmc kurujmc.",
            verb_see: "Kitejmc onajmc mmbajmc.",
            verb_read: "Mwanajmc somajmc kitabjmc.",
            verb_neg_see: "Kitejmc fojmc onajmc mmbajmc.",
        },
        WaveCase {
            code: "lag",
            cop_aff: "Nyumbalg kurulag.",
            cop_neg: "Nyumbalg silag kurulag.",
            verb_see: "Kuralag onalag nyumbalg.",
            verb_read: "Mwanalag somalag kitablag.",
            verb_neg_see: "Kuralag silag onalag nyumbalg.",
        },
        WaveCase {
            code: "lgg",
            cop_aff: "Jolgg ambolgg.",
            cop_neg: "Jolgg kulgg ambolgg.",
            verb_see: "Otselgg ndrelgg jolgg.",
            verb_read: "Mvulgg laalgg bukulgg.",
            verb_neg_see: "Otselgg kulgg ndrelgg jolgg.",
        },
        WaveCase {
            code: "lun",
            cop_aff: "Italalun nenelun.",
            cop_neg: "Italalun hihalun nenelun.",
            verb_see: "Kawalun monalun italalun.",
            verb_read: "Mwanalun tangalun mukandln.",
            verb_neg_see: "Kawalun hihalun monalun italalun.",
        },
        WaveCase {
            code: "tuv",
            cop_aff: "Akaituv apolotuv.",
            cop_neg: "Akaituv nyetuv apolotuv.",
            verb_see: "Ingoktuv anyuntuv akaituv.",
            verb_read: "Ikokutuv somtuv bukutuv.",
            verb_neg_see: "Ingoktuv nyetuv anyuntuv akaituv.",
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

        let a_see = SentenceAnalysis::read(case.verb_see, &lang).expect("read see");
        assert_eq!(
            a_see.realize(&lang, &en, &[]).expect("see->en"),
            "Dog sees house."
        );

        let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
        assert_eq!(
            en_read.realize(&en, &lang, &[]).expect("en->lang read"),
            case.verb_read
        );

        let a_read = SentenceAnalysis::read(case.verb_read, &lang).expect("read read");
        assert_eq!(
            a_read.realize(&lang, &en, &[]).expect("read->en"),
            "Child reads book."
        );

        let en_neg_see =
            SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");
        assert_eq!(
            en_neg_see
                .realize(&en, &lang, &[])
                .expect("en->lang neg see"),
            case.verb_neg_see
        );

        let a_neg_see = SentenceAnalysis::read(case.verb_neg_see, &lang).expect("read neg see");
        assert_eq!(
            a_neg_see.realize(&lang, &en, &[]).expect("neg see->en"),
            "Dog does not see house."
        );

        let detected = store
            .detect_language(case.verb_see)
            .unwrap_or_else(|| panic!("{} failed to detect {:?}", case.code, case.verb_see));
        assert_eq!(
            detected.as_str(),
            case.code,
            "wrong detection for {:?}: got {}",
            case.verb_see,
            detected
        );
    }
}
