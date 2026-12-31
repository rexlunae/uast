//! Integration tests for Milestone 44:
//! 1. Seven-language everyday core (`uast:eat`, `uast:drink`, `uast:sleep`,
//!    `uast:bread`, `uast:water`, `uast:letter`) across EN, RU (preserving
//!    zero collision with existential `есть`, neuter passive `Письмо написано`,
//!    perfective `съел`/`выпил`/`съеден`/`выпит`), DE, FR (automatic vowel
//!    elision `l'eau`), ES (stressed-`a` feminine `el agua` with feminine
//!    agreement `El agua es blanca.`), EO (`-at-`/`-it-`), and JA (ichidan
//!    `食べる`/`寝る` + godan-m `飲む`).
//! 2. Wave 34 (+10 languages -> **340 built-in languages across 70 distinct
//!    world scripts** via Unicode `WritingSystem::Other(ScriptCode)`):
//!    `ae` (Avestan `Avst`), `arc` (Official Aramaic `Armi`), `fuf` (Pular
//!    `Adlm`), `osa` (Osage `Osge`), `mni` (Manipuri `Mtei`), `bjn` (Banjar),
//!    `pon` (Pohnpeian), `pau` (Palauan), `sid` (Sidamo), `nus` (Nuer).

use std::collections::HashSet;
use uast_core::{LanguageTag, WritingSystem};
use uast_natural_language::{Catalog, LanguageProfile, PackStore, SentenceAnalysis};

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
fn eat_drink_sleep_bread_water_letter_fan_out_from_one_analysis_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // Single English analysis for `eat` + `bread` lowers to all 6 targets without reparsing.
    let eat = SentenceAnalysis::read("The man eats the bread.", &en).expect("reads en eat");
    assert_eq!(
        eat.realize(&en, &ru, &[]).expect("en->ru"),
        "Человек ест хлеб."
    );
    assert_eq!(
        eat.realize(&en, &de, &[]).expect("en->de"),
        "Der Mann isst das Brot."
    );
    assert_eq!(
        eat.realize(&en, &fr, &[]).expect("en->fr"),
        "L'homme mange le pain."
    );
    assert_eq!(
        eat.realize(&en, &es, &[]).expect("en->es"),
        "El hombre come el pan."
    );
    assert_eq!(
        eat.realize(&en, &eo, &[]).expect("en->eo"),
        "La viro manĝas la panon."
    );
    assert_eq!(
        eat.realize(&en, &ja, &[]).expect("en->ja"),
        "男がパンを食べる。"
    );

    // Single English analysis for `drink` + `water` exercises French elision `l'eau`,
    // Spanish stressed-`a` feminine `el agua`, and Japanese godan-m `飲む`.
    let drink = SentenceAnalysis::read("The child drinks the water.", &en).expect("reads en drink");
    assert_eq!(
        drink.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок пьёт воду."
    );
    assert_eq!(
        drink.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind trinkt das Wasser."
    );
    assert_eq!(
        drink.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant boit l'eau."
    );
    assert_eq!(
        drink.realize(&en, &es, &[]).expect("en->es"),
        "El niño bebe el agua."
    );
    assert_eq!(
        drink.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano trinkas la akvon."
    );
    assert_eq!(
        drink.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が水を飲む。"
    );

    // Intransitive `sleep` across all 7 languages (present + past).
    let sleep = SentenceAnalysis::read("The dog sleeps.", &en).expect("reads en sleep");
    assert_eq!(
        sleep.realize(&en, &ru, &[]).expect("en->ru"),
        "Собака спит."
    );
    assert_eq!(
        sleep.realize(&en, &de, &[]).expect("en->de"),
        "Der Hund schläft."
    );
    assert_eq!(
        sleep.realize(&en, &fr, &[]).expect("en->fr"),
        "Le chien dort."
    );
    assert_eq!(
        sleep.realize(&en, &es, &[]).expect("en->es"),
        "El perro duerme."
    );
    assert_eq!(
        sleep.realize(&en, &eo, &[]).expect("en->eo"),
        "La hundo dormas."
    );
    assert_eq!(sleep.realize(&en, &ja, &[]).expect("en->ja"), "犬が寝る。");

    let slept = SentenceAnalysis::read("The child slept.", &en).expect("reads en slept");
    assert_eq!(
        slept.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок спал."
    );
    assert_eq!(
        slept.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind schlief."
    );
    assert_eq!(
        slept.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant dormait."
    );
    assert_eq!(
        slept.realize(&en, &es, &[]).expect("en->es"),
        "El niño durmió."
    );
    assert_eq!(
        slept.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano dormis."
    );
    assert_eq!(
        slept.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が寝た。"
    );

    // Bidirectional Japanese past godan-m (`飲んだ`) and ichidan (`食べた`/`寝た`).
    assert_eq!(
        translate_one("ja", "en", "男はパンを食べた。"),
        "Man ate bread."
    );
    assert_eq!(
        translate_one("ja", "en", "子供は水を飲んだ。"),
        "Child drank water."
    );
    assert_eq!(
        translate_one("ja", "en", "子供は手紙を読んだ。"),
        "Child read letter."
    );
    assert_eq!(
        translate_one("ja", "ru", "子供は手紙を読んだ。"),
        "Ребёнок читал письмо."
    );
}

#[test]
fn russian_eat_drink_letter_passives_and_spanish_el_agua_agreement() {
    let ru = tag("ru");
    let es = tag("es");
    let en = tag("en");
    let fr = tag("fr");
    let eo = tag("eo");

    // Russian `uast:eat` must NEVER collide with existential `есть` (`uast:have`).
    assert_eq!(
        translate_one("ru", "en", "У меня есть хлеб."),
        "I have bread."
    );
    assert_eq!(
        translate_one("ru", "en", "Человек съел хлеб вчера."),
        "Man ate bread yesterday."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок выпил воду вчера."),
        "Child drank water yesterday."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок пьет воду."),
        "Child drinks water."
    );

    // Russian neuter short passive participle on `письмо` (`написано`) and
    // masculine/feminine passives on `хлеб` (`съеден`) / `вода` (`выпита`).
    let ru_letter =
        SentenceAnalysis::read("Письмо написано человеком.", &ru).expect("reads ru letter passive");
    assert_eq!(
        ru_letter.realize(&ru, &en, &[]).expect("ru->en"),
        "Letter is written by man."
    );
    assert_eq!(
        ru_letter.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Letero estas skribita de viro."
    );
    assert_eq!(
        translate_one("ru", "en", "Хлеб съеден собакой."),
        "Bread is eaten by dog."
    );
    assert_eq!(
        translate_one("ru", "en", "Вода выпита ребёнком."),
        "Water is drunk by child."
    );

    // French `l'eau` round-trips cleanly.
    let fr_water = SentenceAnalysis::read("L'enfant boit l'eau.", &fr).expect("reads fr l'eau");
    assert_eq!(
        fr_water.realize(&fr, &en, &[]).expect("fr->en"),
        "The child drinks the water."
    );

    // Spanish stressed-`a` feminine `el agua` takes singular `el` while keeping
    // feminine adjective agreement (`blanca`), and rejects masculine `*blanco`.
    let es_water =
        SentenceAnalysis::read("El agua es blanca.", &es).expect("reads es El agua es blanca.");
    assert_eq!(
        es_water.realize(&es, &en, &[]).expect("es->en"),
        "The water is white."
    );
    assert_eq!(
        translate_one("en", "es", "The water is white."),
        "El agua es blanca."
    );
    assert_eq!(
        translate_one("es", "en", "El niño bebe el agua."),
        "The child drinks the water."
    );
    assert!(
        SentenceAnalysis::read("El agua es blanco.", &es).is_err(),
        "Spanish `agua` is grammatically feminine and must reject masculine `blanco`"
    );
}

#[test]
fn wave34_ten_languages_reach_340_builtins_and_70_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 340,
        "expected at least 340 built-in languages after Wave 34, got {}",
        languages.len()
    );

    let catalog = Catalog::builtin();
    let scripts: HashSet<String> = languages
        .iter()
        .filter_map(|lang| catalog.language(lang))
        .flat_map(|rec| {
            rec.scripts
                .iter()
                .map(|s| s.system.code().as_str().to_string())
        })
        .collect();
    assert!(
        scripts.len() >= 70,
        "expected at least 70 distinct world scripts across 340 built-ins, got {}",
        scripts.len()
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
        expected_script_code: &'static str,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "ae",
            cop_aff: "𐬥𐬨𐬁𐬥𐬀 𐬨𐬀𐬰𐬀𐬥𐬙.",
            cop_neg: "𐬥𐬨𐬁𐬥𐬀 𐬥𐬋𐬌𐬙 𐬨𐬀𐬰𐬀𐬥𐬙.",
            verb_see: "𐬯𐬞𐬀𐬥 𐬥𐬨𐬁𐬥𐬀 𐬬𐬀𐬉𐬥𐬀𐬌𐬙𐬌.",
            verb_read: "𐬞𐬎𐬚𐬭𐬀 𐬥𐬀𐬯𐬐𐬀 𐬟𐬭𐬁𐬨𐬀𐬭𐬀𐬌𐬙𐬌.",
            verb_neg_see: "𐬯𐬞𐬀𐬥 𐬥𐬨𐬁𐬥𐬀 𐬥𐬋𐬌𐬙 𐬬𐬀𐬉𐬥𐬀𐬌𐬙𐬌.",
            expected_script_code: "Avst",
        },
        WaveCase {
            code: "arc",
            cop_aff: "𐡓𐡁 𐡁𐡉𐡕.",
            cop_neg: "𐡋𐡀 𐡓𐡁 𐡁𐡉𐡕.",
            verb_see: "𐡉𐡇𐡆𐡄 𐡊𐡋𐡁 𐡁𐡉𐡕.",
            verb_read: "𐡉𐡒𐡓𐡀 𐡁𐡓 𐡎𐡐𐡓.",
            verb_neg_see: "𐡋𐡀 𐡉𐡇𐡆𐡄 𐡊𐡋𐡁 𐡁𐡉𐡕.",
            expected_script_code: "Armi",
        },
        WaveCase {
            code: "fuf",
            cop_aff: "𞤧𞤵𞥅𞤣𞤵 𞤳𞤮 𞤥𞤢𞤱𞤲𞤣𞤵.",
            cop_neg: "𞤧𞤵𞥅𞤣𞤵 𞤱𞤮𞤲𞤢𞥄 𞤥𞤢𞤱𞤲𞤣𞤵.",
            verb_see: "𞤪𞤢𞤱𞤢𞥄𞤲𞤣𞤵 𞤴𞤭𞤴𞤢𞤼𞤢 𞤧𞤵𞥅𞤣𞤵.",
            verb_read: "𞤦𞤭𞤯𞥆𞤮 𞤶𞤢𞤲𞤺𞤢𞤼𞤢 𞤣𞤫𞤬𞤼𞤫𞤪𞤫.",
            verb_neg_see: "𞤪𞤢𞤱𞤢𞥄𞤲𞤣𞤵 𞤴𞤭𞤴𞤢𞥄 𞤧𞤵𞥅𞤣𞤵.",
            expected_script_code: "Adlm",
        },
        WaveCase {
            code: "osa",
            cop_aff: "𐓳𐓣 𐓰𐓘𐓩𐓐𐓘.",
            cop_neg: "𐓳𐓣 𐓰𐓘𐓩𐓐𐓘 𐓨𐓘𐓻𐓣.",
            verb_see: "𐓯𐓪𐓩𐓐𐓟 𐓳𐓣 𐓰𐓪𐓩𐓬𐓟.",
            verb_read: "𐓯𐓣𐓩𐓐𐓘 𐓷𐓘𐓷𐓘𐓐𐓪𐓮𐓟 𐓷𐓘𐓐𐓘𐓧𐓣.",
            verb_neg_see: "𐓯𐓪𐓩𐓐𐓟 𐓳𐓣 𐓰𐓪𐓩𐓬𐓟 𐓨𐓘𐓻𐓣.",
            expected_script_code: "Osge",
        },
        WaveCase {
            code: "mni",
            cop_aff: "ꯌꯨꯝ ꯆꯥꯎꯕ.",
            cop_neg: "ꯌꯨꯝ ꯆꯥꯎꯕ ꯅꯠꯇꯦ.",
            verb_see: "ꯍꯨꯏ ꯌꯨꯝ ꯎꯏ.",
            verb_read: "ꯑꯉꯥꯡ ꯂꯥꯏꯔꯤꯛ ꯄꯥꯏ.",
            verb_neg_see: "ꯍꯨꯏ ꯌꯨꯝ ꯎꯏ ꯅꯠꯇꯦ.",
            expected_script_code: "Mtei",
        },
        WaveCase {
            code: "bjn",
            cop_aff: "Banua ganal.",
            cop_neg: "Banua kada ganal.",
            verb_see: "Kuyuk maitihi banua.",
            verb_read: "Kakanakan mambaca pustaka.",
            verb_neg_see: "Kuyuk kada maitihi banua.",
            expected_script_code: "Latn",
        },
        WaveCase {
            code: "pon",
            cop_aff: "Ihmw laud.",
            cop_neg: "Ihmw sohte laud.",
            verb_see: "Kidi kilang ihmw.",
            verb_read: "Seri wadek pwuhk.",
            verb_neg_see: "Kidi sohte kilang ihmw.",
            expected_script_code: "Latn",
        },
        WaveCase {
            code: "pau",
            cop_aff: "Blai klou.",
            cop_neg: "Blai diak klou.",
            verb_see: "Bilis omes blai.",
            verb_read: "Ngalek menguiu babier.",
            verb_neg_see: "Bilis diak omes blai.",
            expected_script_code: "Latn",
        },
        WaveCase {
            code: "sid",
            cop_aff: "Mine lowo.",
            cop_neg: "Mine lowo dikko.",
            verb_see: "Woshicho mine laanno.",
            verb_read: "Qaaqqo maxaafa nabbabanno.",
            verb_neg_see: "Woshicho mine laanno dikko.",
            expected_script_code: "Latn",
        },
        WaveCase {
            code: "nus",
            cop_aff: "Duël di̱t.",
            cop_neg: "Duël ci̱ di̱t.",
            verb_see: "Ji̱o̱k nɛnɛ duël.",
            verb_read: "Gat kuɛnɛ buuk.",
            verb_neg_see: "Ji̱o̱k ci̱ nɛnɛ duël.",
            expected_script_code: "Latn",
        },
    ];

    for case in cases {
        let lang = tag(case.code);
        let rec = catalog.language(&lang).expect("catalog record");
        assert_eq!(
            rec.scripts[0].system.code().as_str(),
            case.expected_script_code,
            "unexpected script for {}",
            case.code
        );

        // 1. Source analysis -> English + Chinese multi-target lowering (shared semantic layer).
        let a_cop = SentenceAnalysis::read(case.cop_aff, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.cop_aff));
        assert_eq!(
            a_cop.realize(&lang, &en, &[]).expect("to en"),
            "House is big."
        );
        assert_eq!(a_cop.realize(&lang, &zh, &[]).expect("to zh"), "房子是大。");
        let a_see = SentenceAnalysis::read(case.verb_see, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.verb_see));
        assert_eq!(a_see.realize(&lang, &zh, &[]).expect("to zh"), "狗看房子。");

        assert_eq!(
            translate_one(case.code, "en", case.cop_neg),
            "House is not big."
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_see),
            "Dog sees house."
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_read),
            "Child reads book."
        );
        assert_eq!(
            translate_one(case.code, "en", case.verb_neg_see),
            "Dog does not see house."
        );

        // 2. English -> target realization.
        assert_eq!(
            translate_one("en", case.code, "House is big."),
            case.cop_aff
        );
        assert_eq!(
            translate_one("en", case.code, "House is not big."),
            case.cop_neg
        );
        assert_eq!(
            translate_one("en", case.code, "Dog sees house."),
            case.verb_see
        );
        assert_eq!(
            translate_one("en", case.code, "Child reads book."),
            case.verb_read
        );
        assert_eq!(
            translate_one("en", case.code, "Dog does not see house."),
            case.verb_neg_see
        );

        // 3. Automatic language detection on lexical evidence.
        assert_eq!(
            store.detect_language(case.verb_see),
            Some(lang.clone()),
            "auto-detection failed for {} ({:?})",
            case.code,
            case.verb_see
        );
    }

    // 4. Verify WritingSystem::of recognizes all 5 new Unicode scripts via Other(ScriptCode)
    //    AND unmatched text in those 5 scripts stays undetermined (never guessed!).
    for (sample, expected_code) in [
        ("𐬁𐬂𐬃 𐬄𐬅.", "Avst"),
        ("𐡀𐡁𐡂 𐡃𐡄.", "Armi"),
        ("𞤢𞤣𞤤 𞤥𞤦.", "Adlm"),
        ("𐓘𐓙𐓚 𐓛𐓜.", "Osge"),
        ("ꯀꯁꯂ ꯃꯄ.", "Mtei"),
    ] {
        let ch = sample.chars().next().expect("non-empty sample");
        assert_eq!(
            WritingSystem::of(ch),
            Some(WritingSystem::Other(
                expected_code.parse().expect("valid script code")
            )),
            "WritingSystem::of failed for {expected_code}"
        );
        // FF-2/FF-6: the graded fit discounts a script by how many catalogue
        // languages claim it and holds no hard-coded shared-script list, so
        // unmatched text in a script with one claimant decides that language on
        // script and orthography (555_556) and with several decides nothing.
        let script = WritingSystem::of(sample.chars().next().expect("non-empty sample"))
            .expect("the sample's script");
        let claimants: Vec<_> = catalog
            .languages
            .iter()
            .filter(|language| language.scripts.iter().any(|s| s.system == script))
            .map(|language| language.code.clone())
            .collect();
        let expected = if claimants.len() == 1 {
            Some(claimants[0].clone())
        } else {
            None
        };
        assert_eq!(
            store.detect_language(sample),
            expected,
            "graded detection of {script:?} text {sample:?}, claimants {claimants:?}"
        );
    }
}
