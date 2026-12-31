//! Integration tests for Milestone 53:
//! 1. Seven-language actions & elements core (`uast:carry`, `uast:hold`,
//!    `uast:forget`, `uast:name`, `uast:question`, `uast:fire`, `uast:snow`,
//!    `uast:wind`) including Russian `-мя` neuter declension `имя`/`имени`/
//!    `имена`, fleeting-vowel `огонь`/`огня` & `ветер`/`ветра`, locative-u
//!    `в снегу`, short passive `Вопрос забыт человеком.`, German strong verbs
//!    `trägt`/`hält`/`vergisst` & weak masculine `Name`/`Namen`, French
//!    `tenir`/`tient`, Spanish `sostener`/`sostiene`, and Japanese `運ぶ`/
//!    `持つ`/`忘れる`/`名前`/`質問`/`火`/`雪`/`風`.
//! 2. Wave 43 (+10 languages -> **430 built-in languages across 155 distinct
//!    world scripts** via Unicode `WritingSystem::Other(ScriptCode)`):
//!    `mdr` (Makasar `Maka`), `omy` (Kawi `Kawi`), `xbc` (Psalter Pahlavi `Phlp`),
//!    `xme` (Old Sogdian `Sogo`), `onw` (Meroitic Hieroglyphs `Mero`), `lzh`
//!    (Bopomofo `Bopo`), `ved` (Dives Akuru `Diak`), `bfq` (Nandinagari `Nand`),
//!    `enm` (bicameral Deseret `Dsrt`), `yol` (Shavian `Shaw`).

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
fn actions_and_elements_core_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis (`forget` + `name`) lowers cleanly across ALL 6 targets.
    let forget_name =
        SentenceAnalysis::read("The man forgets the name.", &en).expect("reads en forget name");
    assert_eq!(
        forget_name.realize(&en, &ru, &[]).expect("en->ru"),
        "Человек забывает имя."
    );
    assert_eq!(
        forget_name.realize(&en, &de, &[]).expect("en->de"),
        "Der Mann vergisst den Namen."
    );
    assert_eq!(
        forget_name.realize(&en, &fr, &[]).expect("en->fr"),
        "L'homme oublie le nom."
    );
    assert_eq!(
        forget_name.realize(&en, &es, &[]).expect("en->es"),
        "El hombre olvida el nombre."
    );
    assert_eq!(
        forget_name.realize(&en, &eo, &[]).expect("en->eo"),
        "La viro forgesas la nomon."
    );
    assert_eq!(
        forget_name.realize(&en, &ja, &[]).expect("en->ja"),
        "男が名前を忘れる。"
    );

    // 2. `carry`, `hold`, `question`, `fire`, `snow`, `wind` + irregular morphology.
    assert_eq!(
        translate_one("en", "ru", "The child carries the key."),
        "Ребёнок несёт ключ."
    );
    assert_eq!(
        translate_one("en", "de", "The child carries the key."),
        "Das Kind trägt den Schlüssel."
    );
    assert_eq!(
        translate_one("en", "ja", "The child carries the key."),
        "子供が鍵を運ぶ。"
    );
    assert_eq!(
        translate_one("en", "de", "The friend holds the book."),
        "Der Freund hält das Buch."
    );
    assert_eq!(
        translate_one("en", "fr", "The friend holds the book."),
        "L'ami tient le livre."
    );
    assert_eq!(
        translate_one("en", "es", "The friend holds the book."),
        "El amigo sostiene el libro."
    );
    assert_eq!(
        translate_one("en", "ru", "The dog runs in the snow."),
        "Собака бежит в снегу."
    );
    assert_eq!(
        translate_one("en", "ru", "The fire is warm."),
        "Огонь тёплый."
    );
    assert_eq!(
        translate_one("en", "ru", "The wind is cold."),
        "Ветер холодный."
    );
    assert_eq!(
        translate_one("en", "ru", "The names are new."),
        "Имена новые."
    );
    assert_eq!(
        translate_one("ru", "en", "Вопрос забыт человеком."),
        "Question is forgotten by man."
    );
    assert_eq!(
        translate_one("ru", "eo", "Вопрос забыт человеком."),
        "Demando estas forgesita de viro."
    );
    assert_eq!(
        translate_one("ja", "en", "男は名前を忘れた。"),
        "Man forgot name."
    );
    assert_eq!(
        translate_one("ja", "en", "火は雪より暖かい。"),
        "Fire is warmer than snow."
    );
}

#[test]
fn wave43_ten_languages_reach_430_builtins_and_155_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 430,
        "expected at least 430 built-in languages after Wave 43, got {}",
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
        scripts.len() >= 155,
        "expected at least 155 distinct world scripts across 430 built-ins, got {}",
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
            code: "mdr",
            cop_aff: "𑻠𑻡 𑻢𑻣.",
            cop_neg: "𑻠𑻡 𑻲𑻠 𑻢𑻣.",
            verb_see: "𑻦𑻧 𑻮𑻯 𑻠𑻡.",
            verb_read: "𑻪𑻫 𑻰𑻱 𑻨𑻩.",
            verb_neg_see: "𑻦𑻧 𑻲𑻠 𑻮𑻯 𑻠𑻡.",
            expected_script_code: "Maka",
        },
        WaveCase {
            code: "omy",
            cop_aff: "𑼄𑼅𑼆 𑼇𑼈𑼉.",
            cop_neg: "𑼄𑼅𑼆 𑼠𑼡 𑼇𑼈𑼉.",
            verb_see: "𑼍𑼎𑼏 𑼚𑼛𑼜 𑼄𑼅𑼆.",
            verb_read: "𑼔𑼕𑼖 𑼝𑼞𑼟 𑼐𑼒𑼓.",
            verb_neg_see: "𑼍𑼎𑼏 𑼠𑼡 𑼚𑼛𑼜 𑼄𑼅𑼆.",
            expected_script_code: "Kawi",
        },
        WaveCase {
            code: "xbc",
            cop_aff: "𐮀𐮁 𐮂𐮃.",
            cop_neg: "𐮀𐮁 𐮀𐮂 𐮂𐮃.",
            verb_see: "𐮆𐮇 𐮀𐮁 𐮎𐮏.",
            verb_read: "𐮊𐮋 𐮈𐮉 𐮐𐮑.",
            verb_neg_see: "𐮆𐮇 𐮀𐮁 𐮀𐮂 𐮎𐮏.",
            expected_script_code: "Phlp",
        },
        WaveCase {
            code: "xme",
            cop_aff: "𐼀𐼁𐼂 𐼃𐼄𐼅.",
            cop_neg: "𐼀𐼁𐼂 𐼛𐼜 𐼃𐼄𐼅.",
            verb_see: "𐼉𐼊𐼋 𐼀𐼁𐼂 𐼕𐼖𐼗.",
            verb_read: "𐼏𐼐𐼑 𐼌𐼍𐼎 𐼘𐼙𐼚.",
            verb_neg_see: "𐼉𐼊𐼋 𐼀𐼁𐼂 𐼛𐼜 𐼕𐼖𐼗.",
            expected_script_code: "Sogo",
        },
        WaveCase {
            code: "onw",
            cop_aff: "𐦀𐦁𐦂 𐦃𐦄𐦅.",
            cop_neg: "𐦀𐦁𐦂 𐦃𐦄𐦅 𐦛𐦜.",
            verb_see: "𐦉𐦊𐦋 𐦀𐦁𐦂 𐦕𐦖𐦗.",
            verb_read: "𐦏𐦐𐦑 𐦌𐦍𐦎 𐦘𐦙𐦚.",
            verb_neg_see: "𐦉𐦊𐦋 𐦀𐦁𐦂 𐦕𐦖𐦗 𐦛𐦜.",
            expected_script_code: "Mero",
        },
        WaveCase {
            code: "lzh",
            cop_aff: "ㄅㄆㄇ ㄈㄉㄊ.",
            cop_neg: "ㄅㄆㄇ ㄠㄡ ㄈㄉㄊ.",
            verb_see: "ㄎㄏㄐ ㄚㄛㄜ ㄅㄆㄇ.",
            verb_read: "ㄔㄕㄖ ㄝㄞㄟ ㄑㄒㄓ.",
            verb_neg_see: "ㄎㄏㄐ ㄠㄡ ㄚㄛㄜ ㄅㄆㄇ.",
            expected_script_code: "Bopo",
        },
        WaveCase {
            code: "ved",
            cop_aff: "𑤀𑤁𑤂 𑤃𑤄𑤅.",
            cop_neg: "𑤀𑤁𑤂 𑤡𑤢 𑤃𑤄𑤅.",
            verb_see: "𑤍𑤎𑤏 𑤀𑤁𑤂 𑤛𑤜𑤝.",
            verb_read: "𑤓𑤕𑤖 𑤐𑤑𑤒 𑤞𑤟𑤠.",
            verb_neg_see: "𑤍𑤎𑤏 𑤀𑤁𑤂 𑤡𑤢 𑤛𑤜𑤝.",
            expected_script_code: "Diak",
        },
        WaveCase {
            code: "bfq",
            cop_aff: "𑦠𑦡𑦢 𑦣𑦤𑦥.",
            cop_neg: "𑦠𑦡𑦢 𑦽𑦾 𑦣𑦤𑦥.",
            verb_see: "𑦫𑦬𑦭 𑦠𑦡𑦢 𑦷𑦸𑦹.",
            verb_read: "𑦱𑦲𑦳 𑦮𑦯𑦰 𑦺𑦻𑦼.",
            verb_neg_see: "𑦫𑦬𑦭 𑦠𑦡𑦢 𑦽𑦾 𑦷𑦸𑦹.",
            expected_script_code: "Nand",
        },
        WaveCase {
            code: "enm",
            cop_aff: "𐐀𐐩𐐪 𐐫𐐬𐐭.",
            cop_neg: "𐐀𐐩𐐪 𐑃𐑄 𐐫𐐬𐐭.",
            verb_see: "𐐉𐐲𐐳 𐐽𐐾𐐿 𐐨𐐩𐐪.",
            verb_read: "𐐏𐐸𐐹 𐑀𐑁𐑂 𐐴𐐵𐐶.",
            verb_neg_see: "𐐉𐐲𐐳 𐑃𐑄 𐐽𐐾𐐿 𐐨𐐩𐐪.",
            expected_script_code: "Dsrt",
        },
        WaveCase {
            code: "yol",
            cop_aff: "𐑐𐑑𐑒 𐑓𐑔𐑕.",
            cop_neg: "𐑐𐑑𐑒 𐑫𐑬 𐑓𐑔𐑕.",
            verb_see: "𐑙𐑚𐑛 𐑥𐑦𐑧 𐑐𐑑𐑒.",
            verb_read: "𐑟𐑠𐑡 𐑨𐑩𐑪 𐑜𐑝𐑞.",
            verb_neg_see: "𐑙𐑚𐑛 𐑫𐑬 𐑥𐑦𐑧 𐑐𐑑𐑒.",
            expected_script_code: "Shaw",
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
        ("𑻲𑻡 𑻲𑻢.", "Maka"),
        ("𑼢𑼣 𑼤𑼄.", "Kawi"),
        ("𐮁𐮃 𐮄𐮆.", "Phlp"),
        ("𐼀𐼃 𐼄𐼇.", "Sogo"),
        ("𐦝𐦞 𐦟𐦀.", "Mero"),
        ("ㄢㄣ ㄤㄅ.", "Bopo"),
        ("𑤣𑤤 𑤥𑤀.", "Diak"),
        ("𑦿𑧀 𑧁𑦠.", "Nand"),
        ("𐑅𐑆 𐑇𐐨.", "Dsrt"),
        ("𐑭𐑮 𐑯𐑐.", "Shaw"),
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
