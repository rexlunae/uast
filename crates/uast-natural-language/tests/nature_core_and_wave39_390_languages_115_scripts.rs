//! Integration tests for Milestone 49:
//! 1. Seven-language natural world core (`uast:sun`, `uast:moon`, `uast:tree`,
//!    `uast:river`, `uast:warm`, `uast:cold`) including irregular Russian plural
//!    `дерево` -> `деревья`, comparatives `warmer`/`теплее`/`wärmer` and
//!    `colder`/`холоднее`/`kälter`, French vowel elision `l'arbre`, and Japanese
//!    i-adjectives `暖かい`/`冷たい`.
//! 2. Wave 39 (+10 languages -> **390 built-in languages across 115 distinct
//!    world scripts** via Unicode `WritingSystem::Other(ScriptCode)`):
//!    `xco` (Chorasmian `Chrs`), `xzh` (Zhang-Zhung `Marc`), `zkt` (Kitan
//!    `Kits`), `mww` (Hmong Daw `Hmng`), `hnj` (Hmong Njua `Hmnp`), `ctd`
//!    (Tedim Chin `Pauc`), `hmd` (Large Flowery Miao `Plrd`), `oui` (Old Uighur
//!    `Ougr`), `txo` (Toto `Toto`), `nst` (Tase Naga `Tnsa`).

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
fn nature_core_sun_moon_tree_river_warm_cold_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis for `sun` + `warm` lowers cleanly across all 6 targets.
    let sun_warm = SentenceAnalysis::read("The sun is warm.", &en).expect("reads en sun warm");
    assert_eq!(
        sun_warm.realize(&en, &ru, &[]).expect("en->ru"),
        "Солнце тёплое."
    );
    assert_eq!(
        sun_warm.realize(&en, &de, &[]).expect("en->de"),
        "Die Sonne ist warm."
    );
    assert_eq!(
        sun_warm.realize(&en, &fr, &[]).expect("en->fr"),
        "Le soleil est chaud."
    );
    assert_eq!(
        sun_warm.realize(&en, &es, &[]).expect("en->es"),
        "El sol es cálido."
    );
    assert_eq!(
        sun_warm.realize(&en, &eo, &[]).expect("en->eo"),
        "La suno estas varma."
    );
    assert_eq!(
        sun_warm.realize(&en, &ja, &[]).expect("en->ja"),
        "太陽が暖かい。"
    );

    // 2. `river` + `cold` and comparative `warmer`/`colder` across languages.
    let river_cold =
        SentenceAnalysis::read("The river is cold.", &en).expect("reads en river cold");
    assert_eq!(
        river_cold.realize(&en, &ru, &[]).expect("en->ru"),
        "Река холодная."
    );
    assert_eq!(
        river_cold.realize(&en, &de, &[]).expect("en->de"),
        "Der Fluss ist kalt."
    );
    assert_eq!(
        river_cold.realize(&en, &fr, &[]).expect("en->fr"),
        "La rivière est froide."
    );
    assert_eq!(
        river_cold.realize(&en, &es, &[]).expect("en->es"),
        "El río es frío."
    );
    assert_eq!(
        river_cold.realize(&en, &eo, &[]).expect("en->eo"),
        "La rivero estas malvarma."
    );
    assert_eq!(
        river_cold.realize(&en, &ja, &[]).expect("en->ja"),
        "川が冷たい。"
    );

    // 3. Comparative `warmer`, French `l'arbre`, Russian irregular plural `деревья`,
    //    and Japanese past i-adjective `冷たかった`.
    assert_eq!(
        translate_one("en", "ru", "The sun is warmer than the moon."),
        "Солнце теплее луны."
    );
    assert_eq!(
        translate_one("en", "de", "The sun is warmer than the moon."),
        "Die Sonne ist wärmer als der Mond."
    );
    assert_eq!(
        translate_one("en", "fr", "The child sees the tree."),
        "L'enfant voit l'arbre."
    );
    assert_eq!(
        translate_one("en", "ru", "The trees are big."),
        "Деревья большие."
    );
    assert_eq!(
        translate_one("ru", "en", "Деревья большие."),
        "Trees are big."
    );
    assert_eq!(
        translate_one("ja", "en", "川は冷たかった。"),
        "River was cold."
    );
}

#[test]
fn wave39_ten_languages_reach_390_builtins_and_115_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 390,
        "expected at least 390 built-in languages after Wave 39, got {}",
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
        scripts.len() >= 115,
        "expected at least 115 distinct world scripts across 390 built-ins, got {}",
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
            code: "xco",
            cop_aff: "𐾰𐾱𐾲 𐾳𐾴𐾵.",
            cop_neg: "𐾰𐾱𐾲 𐾲𐾵 𐾳𐾴𐾵.",
            verb_see: "𐾹𐾺𐾻 𐾰𐾱𐾲 𐾰𐾳𐾶.",
            verb_read: "𐾿𐿀𐿁 𐾼𐾽𐾾 𐾱𐾴𐾷.",
            verb_neg_see: "𐾹𐾺𐾻 𐾰𐾱𐾲 𐾲𐾵 𐾰𐾳𐾶.",
            expected_script_code: "Chrs",
        },
        WaveCase {
            code: "xzh",
            cop_aff: "𑱲𑱳𑱴 𑱵𑱶𑱷.",
            cop_neg: "𑱲𑱳𑱴 𑲍𑲎 𑱵𑱶𑱷.",
            verb_see: "𑱻𑱼𑱽 𑱲𑱳𑱴 𑲇𑲈𑲉.",
            verb_read: "𑲁𑲂𑲃 𑱾𑱿𑲀 𑲊𑲋𑲌.",
            verb_neg_see: "𑱻𑱼𑱽 𑱲𑱳𑱴 𑲍𑲎 𑲇𑲈𑲉.",
            expected_script_code: "Marc",
        },
        WaveCase {
            code: "zkt",
            cop_aff: "𘬀 𘬁.",
            cop_neg: "𘬀 𘬁 𘬉.",
            verb_see: "𘬃 𘬀 𘬇.",
            verb_read: "𘬅 𘬄 𘬈.",
            verb_neg_see: "𘬃 𘬀 𘬇 𘬉.",
            expected_script_code: "Kits",
        },
        WaveCase {
            code: "mww",
            cop_aff: "𖬀𖬁𖬂 𖬃𖬄𖬅.",
            cop_neg: "𖬀𖬁𖬂 𖬛𖬜 𖬃𖬄𖬅.",
            verb_see: "𖬉𖬊𖬋 𖬕𖬖𖬗 𖬀𖬁𖬂.",
            verb_read: "𖬏𖬐𖬑 𖬘𖬙𖬚 𖬌𖬍𖬎.",
            verb_neg_see: "𖬉𖬊𖬋 𖬛𖬜 𖬕𖬖𖬗 𖬀𖬁𖬂.",
            expected_script_code: "Hmng",
        },
        WaveCase {
            code: "hnj",
            cop_aff: "𞄀𞄁𞄂 𞄃𞄄𞄅.",
            cop_neg: "𞄀𞄁𞄂 𞄛𞄜 𞄃𞄄𞄅.",
            verb_see: "𞄉𞄊𞄋 𞄕𞄖𞄗 𞄀𞄁𞄂.",
            verb_read: "𞄏𞄐𞄑 𞄘𞄙𞄚 𞄌𞄍𞄎.",
            verb_neg_see: "𞄉𞄊𞄋 𞄛𞄜 𞄕𞄖𞄗 𞄀𞄁𞄂.",
            expected_script_code: "Hmnp",
        },
        WaveCase {
            code: "ctd",
            cop_aff: "𑫀𑫁𑫂 𑫃𑫄𑫅.",
            cop_neg: "𑫀𑫁𑫂 𑫃𑫄𑫅 𑫛𑫜.",
            verb_see: "𑫉𑫊𑫋 𑫀𑫁𑫂 𑫕𑫖𑫗.",
            verb_read: "𑫏𑫐𑫑 𑫌𑫍𑫎 𑫘𑫙𑫚.",
            verb_neg_see: "𑫉𑫊𑫋 𑫀𑫁𑫂 𑫕𑫖𑫗 𑫛𑫜.",
            expected_script_code: "Pauc",
        },
        WaveCase {
            code: "hmd",
            cop_aff: "𖼀𖼁𖼂 𖼃𖼄𖼅.",
            cop_neg: "𖼀𖼁𖼂 𖼛𖼜 𖼃𖼄𖼅.",
            verb_see: "𖼉𖼊𖼋 𖼕𖼖𖼗 𖼀𖼁𖼂.",
            verb_read: "𖼏𖼐𖼑 𖼘𖼙𖼚 𖼌𖼍𖼎.",
            verb_neg_see: "𖼉𖼊𖼋 𖼛𖼜 𖼕𖼖𖼗 𖼀𖼁𖼂.",
            expected_script_code: "Plrd",
        },
        WaveCase {
            code: "oui",
            cop_aff: "𐽰𐽱𐽲 𐽳𐽴𐽵.",
            cop_neg: "𐽰𐽱𐽲 𐽳𐽴𐽵 𐽹𐽼.",
            verb_see: "𐽹𐽺𐽻 𐽰𐽱𐽲 𐽱𐽴𐽷.",
            verb_read: "𐽿𐾀𐾁 𐽼𐽽𐽾 𐽲𐽵𐽸.",
            verb_neg_see: "𐽹𐽺𐽻 𐽰𐽱𐽲 𐽱𐽴𐽷 𐽹𐽼.",
            expected_script_code: "Ougr",
        },
        WaveCase {
            code: "txo",
            cop_aff: "𞊐𞊑𞊒 𞊓𞊔𞊕.",
            cop_neg: "𞊐𞊑𞊒 𞊓𞊔𞊕 𞊫𞊬.",
            verb_see: "𞊙𞊚𞊛 𞊐𞊑𞊒 𞊥𞊦𞊧.",
            verb_read: "𞊟𞊠𞊡 𞊜𞊝𞊞 𞊨𞊩𞊪.",
            verb_neg_see: "𞊙𞊚𞊛 𞊐𞊑𞊒 𞊥𞊦𞊧 𞊫𞊬.",
            expected_script_code: "Toto",
        },
        WaveCase {
            code: "nst",
            cop_aff: "𖩰𖩱𖩲 𖩳𖩴𖩵.",
            cop_neg: "𖩰𖩱𖩲 𖩳𖩴𖩵 𖪋𖪌.",
            verb_see: "𖩹𖩺𖩻 𖩰𖩱𖩲 𖪅𖪆𖪇.",
            verb_read: "𖩿𖪀𖪁 𖩼𖩽𖩾 𖪈𖪉𖪊.",
            verb_neg_see: "𖩹𖩺𖩻 𖩰𖩱𖩲 𖪅𖪆𖪇 𖪋𖪌.",
            expected_script_code: "Tnsa",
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
        ("𐾰𐾱 𐾲𐾳.", "Chrs"),
        ("𑱲𑱳 𑱴𑱵.", "Marc"),
        ("𘬓𘬔 𘬕𘬖.", "Kits"),
        ("𖬝𖬞 𖬟𖬠.", "Hmng"),
        ("𞄝𞄞 𞄟𞄠.", "Hmnp"),
        ("𑫝𑫞 𑫟𑫠.", "Pauc"),
        ("𖼝𖼞 𖼟𖼠.", "Plrd"),
        ("𐽰𐽱 𐽲𐽳.", "Ougr"),
        ("𞊭𞊮 𞊐𞊓.", "Toto"),
        ("𖪍𖪎 𖪏𖪐.", "Tnsa"),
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
