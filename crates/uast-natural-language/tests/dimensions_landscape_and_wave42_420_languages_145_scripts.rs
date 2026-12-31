//! Integration tests for Milestone 52:
//! 1. Seven-language dimensions & landscape core (`uast:long`, `uast:short`,
//!    `uast:fast`, `uast:slow`, `uast:mountain`, `uast:sea`, `uast:forest`,
//!    `uast:star`) with full irregular morphology and 7-language comparatives:
//!    Russian irregular comparative `короче`, locative-u `в лесу`, `ё` plural
//!    `звёзды`; German umlaut comparatives `länger`/`kürzer`, umlaut plural
//!    `Wälder`, contraction `im Wald`; French irregular feminine `longue`,
//!    vowel elision `l'étoile`, epicene `rapide`; Japanese `より` comparatives
//!    and past i-adjectives (`長かった`, `速かった`).
//! 2. Wave 42 (+10 languages -> **420 built-in languages across 145 distinct
//!    world scripts** via Unicode `WritingSystem::Other(ScriptCode)`):
//!    `psu` (Bhaiksuki `Bhks`), `xnr` (Sharada `Shrd`), `anp` (Tirhuta `Tirh`),
//!    `syc` (Palmyrene `Palm`), `oar` (Nabataean `Nbat`), `tmr` (Hatran `Hatr`),
//!    `sbn` (Khudawadi `Sind`), `ecy` (Cypro-Minoan `Cpmn`), `aae` (Elbasan `Elba`),
//!    `tcy` (Grantha `Gran`).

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
fn dimensions_and_landscape_core_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English comparative analysis (`longer than`) lowers across all 6 targets.
    let longer = SentenceAnalysis::read("The road is longer than the bridge.", &en)
        .expect("reads en longer than");
    assert_eq!(
        longer.realize(&en, &ru, &[]).expect("en->ru"),
        "Дорога длиннее моста."
    );
    assert_eq!(
        longer.realize(&en, &de, &[]).expect("en->de"),
        "Die Straße ist länger als die Brücke."
    );
    assert_eq!(
        longer.realize(&en, &fr, &[]).expect("en->fr"),
        "La route est plus longue que le pont."
    );
    assert_eq!(
        longer.realize(&en, &es, &[]).expect("en->es"),
        "El camino es más largo que el puente."
    );
    assert_eq!(
        longer.realize(&en, &eo, &[]).expect("en->eo"),
        "La vojo estas pli longa ol la ponto."
    );
    assert_eq!(
        longer.realize(&en, &ja, &[]).expect("en->ja"),
        "道が橋より長い。"
    );

    // 2. Irregular Russian `короче`, `в лесу`, `звёзды`, German `kürzer`/`Wälder`/`im Wald`,
    //    French `l'étoile`/`longue`/`rapide`, and Japanese `より`/past i-adjectives.
    assert_eq!(
        translate_one("en", "ru", "The bridge is shorter than the road."),
        "Мост короче дороги."
    );
    assert_eq!(
        translate_one("en", "de", "The bridge is shorter than the road."),
        "Die Brücke ist kürzer als die Straße."
    );
    assert_eq!(
        translate_one("en", "ru", "The dog runs in the forest."),
        "Собака бежит в лесу."
    );
    assert_eq!(
        translate_one("en", "de", "The dog runs in the forest."),
        "Der Hund läuft im Wald."
    );
    assert_eq!(
        translate_one("en", "de", "The forests are old."),
        "Die Wälder sind alt."
    );
    assert_eq!(
        translate_one("en", "ru", "The stars are small."),
        "Звёзды маленькие."
    );
    assert_eq!(
        translate_one("en", "fr", "The child sees the star."),
        "L'enfant voit l'étoile."
    );
    assert_eq!(
        translate_one("en", "es", "The sea is cold."),
        "El mar es frío."
    );
    assert_eq!(
        translate_one("en", "fr", "The dog is fast."),
        "Le chien est rapide."
    );
    assert_eq!(
        translate_one("en", "ja", "The mountain is big."),
        "山が大きい。"
    );
    assert_eq!(
        translate_one("ja", "en", "道は川より長かった。"),
        "Road was longer than river."
    );
    assert_eq!(translate_one("ja", "en", "星は小さい。"), "Star is small.");
}

#[test]
fn wave42_ten_languages_reach_420_builtins_and_145_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 420,
        "expected at least 420 built-in languages after Wave 42, got {}",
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
        scripts.len() >= 145,
        "expected at least 145 distinct world scripts across 420 built-ins, got {}",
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
            code: "psu",
            cop_aff: "𑰀𑰁𑰂 𑰃𑰄𑰅.",
            cop_neg: "𑰀𑰁𑰂 𑰜𑰝 𑰃𑰄𑰅.",
            verb_see: "𑰊𑰋𑰌 𑰀𑰁𑰂 𑰖𑰗𑰘.",
            verb_read: "𑰐𑰑𑰒 𑰍𑰎𑰏 𑰙𑰚𑰛.",
            verb_neg_see: "𑰊𑰋𑰌 𑰀𑰁𑰂 𑰜𑰝 𑰖𑰗𑰘.",
            expected_script_code: "Bhks",
        },
        WaveCase {
            code: "xnr",
            cop_aff: "𑆃𑆄𑆅 𑆆𑆇𑆈.",
            cop_neg: "𑆃𑆄𑆅 𑆞𑆟 𑆆𑆇𑆈.",
            verb_see: "𑆌𑆍𑆎 𑆃𑆄𑆅 𑆘𑆙𑆚.",
            verb_read: "𑆒𑆓𑆔 𑆏𑆐𑆑 𑆛𑆜𑆝.",
            verb_neg_see: "𑆌𑆍𑆎 𑆃𑆄𑆅 𑆞𑆟 𑆘𑆙𑆚.",
            expected_script_code: "Shrd",
        },
        WaveCase {
            code: "anp",
            cop_aff: "𑒁𑒂𑒃 𑒄𑒅𑒆.",
            cop_neg: "𑒁𑒂𑒃 𑒜𑒝 𑒄𑒅𑒆.",
            verb_see: "𑒊𑒋𑒌 𑒁𑒂𑒃 𑒖𑒗𑒘.",
            verb_read: "𑒐𑒑𑒒 𑒍𑒎𑒏 𑒙𑒚𑒛.",
            verb_neg_see: "𑒊𑒋𑒌 𑒁𑒂𑒃 𑒜𑒝 𑒖𑒗𑒘.",
            expected_script_code: "Tirh",
        },
        WaveCase {
            code: "syc",
            cop_aff: "𐡠𐡡 𐡢𐡣.",
            cop_neg: "𐡠𐡡 𐡲𐡳 𐡢𐡣.",
            verb_see: "𐡦𐡧 𐡮𐡯 𐡠𐡡.",
            verb_read: "𐡪𐡫 𐡰𐡱 𐡨𐡩.",
            verb_neg_see: "𐡦𐡧 𐡲𐡳 𐡮𐡯 𐡠𐡡.",
            expected_script_code: "Palm",
        },
        WaveCase {
            code: "oar",
            cop_aff: "𐢀𐢁𐢂 𐢃𐢄𐢅.",
            cop_neg: "𐢀𐢁𐢂 𐢛𐢜 𐢃𐢄𐢅.",
            verb_see: "𐢉𐢊𐢋 𐢕𐢖𐢗 𐢀𐢁𐢂.",
            verb_read: "𐢏𐢐𐢑 𐢘𐢙𐢚 𐢌𐢍𐢎.",
            verb_neg_see: "𐢉𐢊𐢋 𐢛𐢜 𐢕𐢖𐢗 𐢀𐢁𐢂.",
            expected_script_code: "Nbat",
        },
        WaveCase {
            code: "tmr",
            cop_aff: "𐣠𐣡 𐣢𐣣.",
            cop_neg: "𐣠𐣡 𐣲𐣴 𐣢𐣣.",
            verb_see: "𐣦𐣧 𐣮𐣯 𐣠𐣡.",
            verb_read: "𐣪𐣫 𐣰𐣱 𐣨𐣩.",
            verb_neg_see: "𐣦𐣧 𐣲𐣴 𐣮𐣯 𐣠𐣡.",
            expected_script_code: "Hatr",
        },
        WaveCase {
            code: "sbn",
            cop_aff: "𑊰𑊱𑊲 𑊳𑊴𑊵.",
            cop_neg: "𑊰𑊱𑊲 𑋋𑋌 𑊳𑊴𑊵.",
            verb_see: "𑊹𑊺𑊻 𑊰𑊱𑊲 𑋅𑋆𑋇.",
            verb_read: "𑊿𑋀𑋁 𑊼𑊽𑊾 𑋈𑋉𑋊.",
            verb_neg_see: "𑊹𑊺𑊻 𑊰𑊱𑊲 𑋋𑋌 𑋅𑋆𑋇.",
            expected_script_code: "Sind",
        },
        WaveCase {
            code: "ecy",
            cop_aff: "𒾐𒾑𒾒 𒾓𒾔𒾕.",
            cop_neg: "𒾐𒾑𒾒 𒾫𒾬 𒾓𒾔𒾕.",
            verb_see: "𒾙𒾚𒾛 𒾐𒾑𒾒 𒾥𒾦𒾧.",
            verb_read: "𒾟𒾠𒾡 𒾜𒾝𒾞 𒾨𒾩𒾪.",
            verb_neg_see: "𒾙𒾚𒾛 𒾐𒾑𒾒 𒾫𒾬 𒾥𒾦𒾧.",
            expected_script_code: "Cpmn",
        },
        WaveCase {
            code: "aae",
            cop_aff: "𐔀𐔁𐔂 𐔃𐔄𐔅.",
            cop_neg: "𐔀𐔁𐔂 𐔛𐔜 𐔃𐔄𐔅.",
            verb_see: "𐔉𐔊𐔋 𐔕𐔖𐔗 𐔀𐔁𐔂.",
            verb_read: "𐔏𐔐𐔑 𐔘𐔙𐔚 𐔌𐔍𐔎.",
            verb_neg_see: "𐔉𐔊𐔋 𐔛𐔜 𐔕𐔖𐔗 𐔀𐔁𐔂.",
            expected_script_code: "Elba",
        },
        WaveCase {
            code: "tcy",
            cop_aff: "𑌅𑌆𑌇 𑌈𑌉𑌊.",
            cop_neg: "𑌅𑌆𑌇 𑌤𑌥 𑌈𑌉𑌊.",
            verb_see: "𑌐𑌓𑌔 𑌅𑌆𑌇 𑌞𑌟𑌠.",
            verb_read: "𑌘𑌙𑌚 𑌕𑌖𑌗 𑌡𑌢𑌣.",
            verb_neg_see: "𑌐𑌓𑌔 𑌅𑌆𑌇 𑌤𑌥 𑌞𑌟𑌠.",
            expected_script_code: "Gran",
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

        assert_eq!(
            store.detect_language(case.verb_see),
            Some(lang.clone()),
            "auto-detection failed for {} ({:?})",
            case.code,
            case.verb_see
        );
    }

    // Verify WritingSystem::of recognizes all 10 new Unicode scripts via Other(ScriptCode)
    // AND the graded fit decides unmatched text in a script with one catalogue
    // claimant and refuses a script with several (FF-2, FF-6).
    for (sample, expected_code) in [
        ("𑰞𑰟 𑰠𑰀.", "Bhks"),
        ("𑆠𑆡 𑆢𑆃.", "Shrd"),
        ("𑒞𑒟 𑒠𑒁.", "Tirh"),
        ("𐡴𐡵 𐡶𐡠.", "Palm"),
        ("𐢝𐢞 𐢀𐢃.", "Nbat"),
        ("𐣵𐣠 𐣢𐣤.", "Hatr"),
        ("𑋍𑋎 𑋏𑊰.", "Sind"),
        ("𒾭𒾮 𒾯𒾐.", "Cpmn"),
        ("𐔝𐔞 𐔟𐔀.", "Elba"),
        ("𑌦𑌧 𑌨𑌅.", "Gran"),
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
