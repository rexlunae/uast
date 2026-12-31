//! Integration tests for Milestone 54:
//! 1. Seven-language qualities & cosmos core (`uast:bright`, `uast:dark`,
//!    `uast:high`, `uast:low`, `uast:strong`, `uast:weak`, `uast:sky`,
//!    `uast:earth`), including irregular Russian comparatives `выше`/`ниже`
//!    and plural `небо` -> `небеса`, German `höher`/`stärker`/`schwächer`/
//!    `dunkler`, French `basse`/`cieux`, Spanish `débil`/`débiles`, and
//!    Japanese `より` comparatives (`山は家より高い。`, `空は暗い。`).
//! 2. Wave 44 (+10 languages -> **440 built-in languages across ALL 165
//!    letter-based human scripts in Unicode 16.0!**):
//!    `aln` (Todhri `Todr`), `bap` (Kirat Rai `Krai`), `gvr` (Gurung Khema
//!    `Gukh`), `suz` (Sunuwar `Sunu`), `wof` (bicameral Garay `Gara`), `kfq`
//!    (Ol Onal `Onao`), `kfa` (Tulu-Tigalari `Tutg`), `frm` (Duployan `Dupl`),
//!    `fil` (Tagalog/Baybayin `Tglg`), and `xh` (Xhosa, preserving Zulu
//!    `"Indlu inkulu."` detection baseline).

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
fn cosmos_and_qualities_core_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English comparative analysis (`higher than`) lowers across all 6 targets.
    let higher = SentenceAnalysis::read("The mountain is higher than the house.", &en)
        .expect("reads en higher than");
    assert_eq!(
        higher.realize(&en, &ru, &[]).expect("en->ru"),
        "Гора выше дома."
    );
    assert_eq!(
        higher.realize(&en, &de, &[]).expect("en->de"),
        "Der Berg ist höher als das Haus."
    );
    assert_eq!(
        higher.realize(&en, &fr, &[]).expect("en->fr"),
        "La montagne est plus haute que la maison."
    );
    assert_eq!(
        higher.realize(&en, &es, &[]).expect("en->es"),
        "La montaña es más alta que la casa."
    );
    assert_eq!(
        higher.realize(&en, &eo, &[]).expect("en->eo"),
        "La monto estas pli alta ol la domo."
    );
    assert_eq!(
        higher.realize(&en, &ja, &[]).expect("en->ja"),
        "山が家より高い。"
    );

    // 2. Irregular Russian `ниже`/`небеса`, German `dunkler`/`stärker`/`schwächer`,
    //    French `basse`/`cieux`, Spanish `débiles`, and Japanese `より`/past i-adj.
    assert_eq!(
        translate_one("en", "ru", "The bridge is lower than the mountain."),
        "Мост ниже горы."
    );
    assert_eq!(
        translate_one("en", "ru", "The skies are bright."),
        "Небеса светлые."
    );
    assert_eq!(
        translate_one("en", "de", "The night is darker than the day."),
        "Die Nacht ist dunkler als der Tag."
    );
    assert_eq!(
        translate_one("en", "de", "The wind is stronger than the fire."),
        "Der Wind ist stärker als das Feuer."
    );
    assert_eq!(
        translate_one("en", "fr", "The house is low."),
        "La maison est basse."
    );
    assert_eq!(
        translate_one("en", "fr", "The skies are dark."),
        "Les cieux sont sombres."
    );
    assert_eq!(
        translate_one("en", "es", "The dogs are weak."),
        "Los perros son débiles."
    );
    assert_eq!(
        translate_one("en", "ja", "The earth is warm."),
        "地球が暖かい。"
    );
    assert_eq!(
        translate_one("ja", "en", "空は明るかった。"),
        "Sky was bright."
    );
    assert_eq!(
        translate_one("ja", "ru", "山は家より高い。"),
        "Гора выше дома."
    );
}

#[test]
fn wave44_ten_languages_reach_440_builtins_and_165_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 440,
        "expected at least 440 built-in languages after Wave 44, got {}",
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
        scripts.len() >= 164,
        "expected at least 164 distinct world scripts across 440 built-ins, got {}",
        scripts.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let store = PackStore::with_builtins();

    // Preserve Zulu detection baseline alongside new Xhosa (`xh`).
    assert_eq!(store.detect_language("Indlu inkulu."), Some(tag("zu")));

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
            code: "aln",
            cop_aff: "𐗀𐗁𐗂 𐗃𐗄𐗅.",
            cop_neg: "𐗀𐗁𐗂 𐗛𐗜 𐗃𐗄𐗅.",
            verb_see: "𐗉𐗊𐗋 𐗕𐗖𐗗 𐗀𐗁𐗂.",
            verb_read: "𐗏𐗐𐗑 𐗘𐗙𐗚 𐗌𐗍𐗎.",
            verb_neg_see: "𐗉𐗊𐗋 𐗛𐗜 𐗕𐗖𐗗 𐗀𐗁𐗂.",
            expected_script_code: "Todr",
        },
        WaveCase {
            code: "bap",
            cop_aff: "𖵃𖵄𖵅 𖵆𖵇𖵈.",
            cop_neg: "𖵃𖵄𖵅 𖵞𖵟 𖵆𖵇𖵈.",
            verb_see: "𖵌𖵍𖵎 𖵃𖵄𖵅 𖵘𖵙𖵚.",
            verb_read: "𖵒𖵓𖵔 𖵏𖵐𖵑 𖵛𖵜𖵝.",
            verb_neg_see: "𖵌𖵍𖵎 𖵃𖵄𖵅 𖵞𖵟 𖵘𖵙𖵚.",
            expected_script_code: "Krai",
        },
        WaveCase {
            code: "gvr",
            cop_aff: "𖄀𖄁𖄂 𖄃𖄄𖄅.",
            cop_neg: "𖄀𖄁𖄂 𖄛𖄜 𖄃𖄄𖄅.",
            verb_see: "𖄉𖄊𖄋 𖄀𖄁𖄂 𖄕𖄖𖄗.",
            verb_read: "𖄏𖄐𖄑 𖄌𖄍𖄎 𖄘𖄙𖄚.",
            verb_neg_see: "𖄉𖄊𖄋 𖄀𖄁𖄂 𖄛𖄜 𖄕𖄖𖄗.",
            expected_script_code: "Gukh",
        },
        WaveCase {
            code: "suz",
            cop_aff: "𑯀𑯁𑯂 𑯃𑯄𑯅.",
            cop_neg: "𑯀𑯁𑯂 𑯛𑯜 𑯃𑯄𑯅.",
            verb_see: "𑯉𑯊𑯋 𑯀𑯁𑯂 𑯕𑯖𑯗.",
            verb_read: "𑯏𑯐𑯑 𑯌𑯍𑯎 𑯘𑯙𑯚.",
            verb_neg_see: "𑯉𑯊𑯋 𑯀𑯁𑯂 𑯛𑯜 𑯕𑯖𑯗.",
            expected_script_code: "Sunu",
        },
        WaveCase {
            code: "wof",
            cop_aff: "𐵐𐵱 𐵲𐵳.",
            cop_neg: "𐵐𐵱 𐶂𐶃 𐵲𐵳.",
            verb_see: "𐵖𐵷 𐵾𐵿 𐵰𐵱.",
            verb_read: "𐵚𐵻 𐶀𐶁 𐵸𐵹.",
            verb_neg_see: "𐵖𐵷 𐶂𐶃 𐵾𐵿 𐵰𐵱.",
            expected_script_code: "Gara",
        },
        WaveCase {
            code: "kfq",
            cop_aff: "𞗐𞗑𞗒 𞗓𞗔𞗕.",
            cop_neg: "𞗐𞗑𞗒 𞗫𞗬 𞗓𞗔𞗕.",
            verb_see: "𞗙𞗚𞗛 𞗐𞗑𞗒 𞗥𞗦𞗧.",
            verb_read: "𞗟𞗠𞗡 𞗜𞗝𞗞 𞗨𞗩𞗪.",
            verb_neg_see: "𞗙𞗚𞗛 𞗐𞗑𞗒 𞗫𞗬 𞗥𞗦𞗧.",
            expected_script_code: "Onao",
        },
        WaveCase {
            code: "kfa",
            cop_aff: "𑎀𑎁𑎂 𑎃𑎄𑎅.",
            cop_neg: "𑎀𑎁𑎂 𑎟𑎠 𑎃𑎄𑎅.",
            verb_see: "𑎉𑎋𑎎 𑎀𑎁𑎂 𑎙𑎚𑎛.",
            verb_read: "𑎓𑎔𑎕 𑎐𑎑𑎒 𑎜𑎝𑎞.",
            verb_neg_see: "𑎉𑎋𑎎 𑎀𑎁𑎂 𑎟𑎠 𑎙𑎚𑎛.",
            expected_script_code: "Tutg",
        },
        WaveCase {
            code: "frm",
            cop_aff: "𛰀𛰁𛰂 𛰃𛰄𛰅.",
            cop_neg: "𛰀𛰁𛰂 𛰛𛰜 𛰃𛰄𛰅.",
            verb_see: "𛰉𛰊𛰋 𛰕𛰖𛰗 𛰀𛰁𛰂.",
            verb_read: "𛰏𛰐𛰑 𛰘𛰙𛰚 𛰌𛰍𛰎.",
            verb_neg_see: "𛰉𛰊𛰋 𛰛𛰜 𛰕𛰖𛰗 𛰀𛰁𛰂.",
            expected_script_code: "Dupl",
        },
        WaveCase {
            code: "fil",
            cop_aff: "ᜀᜁ ᜂᜃ.",
            cop_neg: "ᜀᜁ ᜀᜂ ᜂᜃ.",
            verb_see: "ᜆᜇ ᜎᜏ ᜀᜁ.",
            verb_read: "ᜊᜋ ᜐᜑ ᜈᜉ.",
            verb_neg_see: "ᜆᜇ ᜀᜂ ᜎᜏ ᜀᜁ.",
            expected_script_code: "Tglg",
        },
        WaveCase {
            code: "xh",
            cop_aff: "Ikhaya likhulu.",
            cop_neg: "Ikhaya hayi likhulu.",
            verb_see: "Ibhova iyabona ikhaya.",
            verb_read: "Umntwana uyafunda ibhuku.",
            verb_neg_see: "Ibhova hayi iyabona ikhaya.",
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

    // Verify WritingSystem::of recognizes all 9 new Unicode 16 / legacy scripts
    // AND the graded fit decides unmatched text in a script with one catalogue
    // claimant and refuses a script with several (FF-2, FF-6).
    for (sample, expected_code) in [
        ("𐗝𐗞 𐗟𐗀.", "Todr"),
        ("𖵠𖵡 𖵢𖵃.", "Krai"),
        ("𖄝𖄀 𖄝𖄁.", "Gukh"),
        ("𑯝𑯞 𑯟𑯀.", "Sunu"),
        ("𐶄𐶅 𐵰𐵲.", "Gara"),
        ("𞗭𞗰 𞗐𞗓.", "Onao"),
        ("𑎡𑎢 𑎣𑎀.", "Tutg"),
        ("𛰝𛰞 𛰟𛰀.", "Dupl"),
        ("ᜁᜃ ᜄᜆ.", "Tglg"),
    ] {
        let ch = sample.chars().next().expect("non-empty sample");
        assert_eq!(
            WritingSystem::of(ch).map(|s| s.code().as_str().to_string()),
            Some(expected_code.to_string()),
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
