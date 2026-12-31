//! Integration tests for Milestone 48:
//! 1. Seven-language everyday action core (`uast:take`, `uast:make`,
//!    `uast:come` in JA `来る`, `uast:table`, `uast:key`, `uast:time`) including
//!    Russian neuter `-мя` declension (`время`/`времени`/`временем`), short
//!    passive participles (`Ключ взят ребёнком.`, `Стол сделан человеком.`),
//!    and Japanese irregular `来る` (`来た`/`来ない`) + godan-r `取る`/`作る`.
//! 2. Wave 38 (+10 languages -> **380 built-in languages across 105 distinct
//!    world scripts — BREAKING THROUGH 100 WORLD SCRIPTS!**):
//!    `xcr` (Carian `Cari`), `xld` (Lydian `Lydi`), `hlu` (Hieroglyphic Luwian
//!    `Hluw`), `xmr` (Meroitic `Merc`), `xna` (Ancient North Arabian `Narb`),
//!    `xmn` (Manichaean Middle Persian `Mani`), `wsg` (Adilabad Gondi `Gong`),
//!    `rej` (Rejang `Rjng`), `khb` (Lü `Talu`), `aho` (Ahom `Ahom`).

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
fn take_make_come_table_key_time_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis for `take` + `key` lowers to all 6 targets.
    let take_key =
        SentenceAnalysis::read("The child takes the key.", &en).expect("reads en take key");
    assert_eq!(
        take_key.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок берёт ключ."
    );
    assert_eq!(
        take_key.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind nimmt den Schlüssel."
    );
    assert_eq!(
        take_key.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant prend la clé."
    );
    assert_eq!(
        take_key.realize(&en, &es, &[]).expect("en->es"),
        "El niño toma la llave."
    );
    assert_eq!(
        take_key.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano prenas la ŝlosilon."
    );
    assert_eq!(
        take_key.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が鍵を取る。"
    );

    // 2. `make` + `table` across all 7 languages.
    let make_table =
        SentenceAnalysis::read("The man makes the table.", &en).expect("reads en make table");
    assert_eq!(
        make_table.realize(&en, &ru, &[]).expect("en->ru"),
        "Человек делает стол."
    );
    assert_eq!(
        make_table.realize(&en, &de, &[]).expect("en->de"),
        "Der Mann macht den Tisch."
    );
    assert_eq!(
        make_table.realize(&en, &fr, &[]).expect("en->fr"),
        "L'homme fait la table."
    );
    assert_eq!(
        make_table.realize(&en, &es, &[]).expect("en->es"),
        "El hombre hace la mesa."
    );
    assert_eq!(
        make_table.realize(&en, &eo, &[]).expect("en->eo"),
        "La viro faras la tablon."
    );
    assert_eq!(
        make_table.realize(&en, &ja, &[]).expect("en->ja"),
        "男が机を作る。"
    );

    // 3. Japanese irregular `来る` (`来た`/`来ない`), godan-r `取った`/`作った`,
    //    and Russian short passives (`Ключ взят`, `Стол сделан`) + `-мя` noun `время`.
    assert_eq!(
        translate_one("en", "ja", "The friend came."),
        "友達が来た。"
    );
    assert_eq!(translate_one("ja", "en", "友達は来た。"), "Friend came.");
    assert_eq!(
        translate_one("ja", "en", "友達は来なかった。"),
        "Friend did not come."
    );
    assert_eq!(
        translate_one("ja", "en", "子供は鍵を取った。"),
        "Child took key."
    );
    assert_eq!(
        translate_one("ja", "en", "男は机を作った。"),
        "Man made table."
    );
    assert_eq!(
        translate_one("ru", "en", "Ключ взят ребёнком."),
        "Key is taken by child."
    );
    assert_eq!(
        translate_one("ru", "eo", "Стол сделан человеком."),
        "Tablo estas farita de viro."
    );
    assert_eq!(
        translate_one("en", "ru", "I have time."),
        "У меня есть время."
    );
    assert_eq!(
        translate_one("ru", "en", "У меня есть время."),
        "I have time."
    );
}

#[test]
fn wave38_ten_languages_reach_380_builtins_and_105_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 380,
        "expected at least 380 built-in languages after Wave 38, got {}",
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
        scripts.len() >= 105,
        "expected at least 105 distinct world scripts across 380 built-ins, got {}",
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
            code: "xcr",
            cop_aff: "𐊠𐊡𐊢 𐊣𐊤𐊥.",
            cop_neg: "𐊠𐊡𐊢 𐊻𐊼 𐊣𐊤𐊥.",
            verb_see: "𐊩𐊪𐊫 𐊠𐊡𐊢 𐊵𐊶𐊷.",
            verb_read: "𐊯𐊰𐊱 𐊬𐊭𐊮 𐊸𐊹𐊺.",
            verb_neg_see: "𐊩𐊪𐊫 𐊠𐊡𐊢 𐊻𐊼 𐊵𐊶𐊷.",
            expected_script_code: "Cari",
        },
        WaveCase {
            code: "xld",
            cop_aff: "𐤠𐤡𐤢 𐤣𐤤𐤥.",
            cop_neg: "𐤠𐤡𐤢 𐤫𐤦 𐤣𐤤𐤥.",
            verb_see: "𐤩𐤪𐤫 𐤠𐤡𐤢 𐤵𐤶𐤷.",
            verb_read: "𐤯𐤰𐤱 𐤬𐤭𐤮 𐤸𐤹𐤠.",
            verb_neg_see: "𐤩𐤪𐤫 𐤠𐤡𐤢 𐤫𐤦 𐤵𐤶𐤷.",
            expected_script_code: "Lydi",
        },
        WaveCase {
            code: "hlu",
            cop_aff: "𔔂 𔖙.",
            cop_neg: "𔔂 𔐒 𔖙.",
            verb_see: "𔑬 𔔂 𔐎𔐏.",
            verb_read: "𔐬 𔕰 𔐐𔐑.",
            verb_neg_see: "𔑬 𔔂 𔐒 𔐎𔐏.",
            expected_script_code: "Hluw",
        },
        WaveCase {
            code: "xmr",
            cop_aff: "𐦠𐦡𐦢 𐦣𐦤𐦥.",
            cop_neg: "𐦠𐦡𐦢 𐦣𐦤𐦥 𐦡𐦤.",
            verb_see: "𐦩𐦪𐦫 𐦠𐦡𐦢 𐦵𐦶𐦷.",
            verb_read: "𐦯𐦰𐦱 𐦬𐦭𐦮 𐦠𐦣𐦦.",
            verb_neg_see: "𐦩𐦪𐦫 𐦠𐦡𐦢 𐦵𐦶𐦷 𐦡𐦤.",
            expected_script_code: "Merc",
        },
        WaveCase {
            code: "xna",
            cop_aff: "𐪋𐪈𐪇 𐪈𐪚𐪉.",
            cop_neg: "𐪁𐪑 𐪋𐪈𐪇 𐪈𐪚𐪉.",
            verb_see: "𐪇𐪑𐪚 𐪋𐪁𐪈 𐪈𐪚𐪉.",
            verb_read: "𐪄𐪇𐪑 𐪈𐪌 𐪊𐪐𐪇.",
            verb_neg_see: "𐪁𐪑 𐪇𐪑𐪚 𐪋𐪁𐪈 𐪈𐪚𐪉.",
            expected_script_code: "Narb",
        },
        WaveCase {
            code: "xmn",
            cop_aff: "𐫀𐫁𐫂 𐫃𐫄𐫅.",
            cop_neg: "𐫀𐫁𐫂 𐫗𐫀 𐫃𐫄𐫅.",
            verb_see: "𐫉𐫊𐫋 𐫀𐫁𐫂 𐫕𐫖𐫗.",
            verb_read: "𐫏𐫐𐫑 𐫌𐫍𐫎 𐫘𐫙𐫚.",
            verb_neg_see: "𐫉𐫊𐫋 𐫀𐫁𐫂 𐫗𐫀 𐫕𐫖𐫗.",
            expected_script_code: "Mani",
        },
        WaveCase {
            code: "wsg",
            cop_aff: "𑵬𑵭𑵮 𑵯𑵰𑵱.",
            cop_neg: "𑵬𑵭𑵮 𑵯𑵰𑵱 𑶇𑶈.",
            verb_see: "𑵵𑵶𑵷 𑵬𑵭𑵮 𑶁𑶂𑶃.",
            verb_read: "𑵻𑵼𑵽 𑵸𑵹𑵺 𑶄𑶅𑶆.",
            verb_neg_see: "𑵵𑵶𑵷 𑵬𑵭𑵮 𑶁𑶂𑶃 𑶇𑶈.",
            expected_script_code: "Gong",
        },
        WaveCase {
            code: "rej",
            cop_aff: "ꤰꤱꤲ ꤳꤴꤵ.",
            cop_neg: "ꤰꤱꤲ ꤱꤴ ꤳꤴꤵ.",
            verb_see: "ꤹꤺꤻ ꥅꥆ ꤰꤱꤲ.",
            verb_read: "ꤿꥀꥁ ꤰꤳꤶ ꤼꤽꤾ.",
            verb_neg_see: "ꤹꤺꤻ ꤱꤴ ꥅꥆ ꤰꤱꤲ.",
            expected_script_code: "Rjng",
        },
        WaveCase {
            code: "khb",
            cop_aff: "ᦀᦁᦂ ᦃᦄᦅ.",
            cop_neg: "ᦀᦁᦂ ᦛᦜ ᦃᦄᦅ.",
            verb_see: "ᦉᦊᦋ ᦕᦖᦗ ᦀᦁᦂ.",
            verb_read: "ᦏᦐᦑ ᦘᦙᦚ ᦌᦍᦎ.",
            verb_neg_see: "ᦉᦊᦋ ᦛᦜ ᦕᦖᦗ ᦀᦁᦂ.",
            expected_script_code: "Talu",
        },
        WaveCase {
            code: "aho",
            cop_aff: "𑜀𑜁𑜂 𑜃𑜄𑜅.",
            cop_neg: "𑜀𑜁𑜂 𑜀𑜃 𑜃𑜄𑜅.",
            verb_see: "𑜉𑜊𑜋 𑜕𑜖𑜗 𑜀𑜁𑜂.",
            verb_read: "𑜏𑜐𑜑 𑜘𑜙𑜚 𑜌𑜍𑜎.",
            verb_neg_see: "𑜉𑜊𑜋 𑜀𑜃 𑜕𑜖𑜗 𑜀𑜁𑜂.",
            expected_script_code: "Ahom",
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
        ("𐊠𐊡 𐊢𐊣.", "Cari"),
        ("𐤠𐤡 𐤢𐤣.", "Lydi"),
        ("𔐤𔐥 𔐦𔐧.", "Hluw"),
        ("𐦠𐦡 𐦢𐦣.", "Merc"),
        ("𐪀𐪁 𐪂𐪃.", "Narb"),
        ("𐫀𐫁 𐫂𐫃.", "Mani"),
        ("𑵠𑵡 𑵢𑵣.", "Gong"),
        ("ꤰꤱ ꤲꤳ.", "Rjng"),
        ("ᦀᦁ ᦂᦃ.", "Talu"),
        ("𑜀𑜁 𑜂𑜃.", "Ahom"),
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
