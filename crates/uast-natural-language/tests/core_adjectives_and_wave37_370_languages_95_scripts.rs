//! Integration tests for Milestone 47:
//! 1. Seven-language core adjectives & everyday nouns (`uast:good`, `uast:bad`,
//!    `uast:new`, `uast:old`, `uast:friend`, `uast:city`) including irregular
//!    comparatives (`better` / `лучше` / `besser`, `worse` / `хуже`, `older` /
//!    `старше` / `älter`), Russian animate declension (`друг` -> `друга`),
//!    French vowel elision (`l'ami`), and Japanese i-adjective inflection
//!    (`新しい`/`古い`/`悪い`).
//! 2. Wave 37 (+10 languages -> **370 built-in languages across 95 distinct
//!    world scripts** via Unicode `WritingSystem::Other(ScriptCode)`):
//!    `pi` (Pali `Brah`), `pgd` (Gandhari `Khar`), `saz` (Saurashtra `Saur`),
//!    `dgo` (Dogri `Dogr`), `esg` (Aheri Gondi `Gonm`), `nnp` (Wancho `Wcho`),
//!    `txg` (Tangut `Tang`), `bku` (Buhid `Buhd`), `hnn` (Hanunoo `Hano`),
//!    `tbw` (Tagbanwa `Tagb`).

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
fn core_adjectives_irregular_comparatives_and_friend_city_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis for `new` + `city` lowers cleanly across all 6 targets.
    let new_city =
        SentenceAnalysis::read("The city is new.", &en).expect("reads en The city is new.");
    assert_eq!(
        new_city.realize(&en, &ru, &[]).expect("en->ru"),
        "Город новый."
    );
    assert_eq!(
        new_city.realize(&en, &de, &[]).expect("en->de"),
        "Die Stadt ist neu."
    );
    assert_eq!(
        new_city.realize(&en, &fr, &[]).expect("en->fr"),
        "La ville est nouvelle."
    );
    assert_eq!(
        new_city.realize(&en, &es, &[]).expect("en->es"),
        "La ciudad es nueva."
    );
    assert_eq!(
        new_city.realize(&en, &eo, &[]).expect("en->eo"),
        "La urbo estas nova."
    );
    assert_eq!(
        new_city.realize(&en, &ja, &[]).expect("en->ja"),
        "町が新しい。"
    );

    // 2. `friend` exercises Russian animate accusative (`видит друга`), French
    //    vowel elision (`l'ami`), and German/Spanish/Esperanto/Japanese.
    let sees_friend =
        SentenceAnalysis::read("The child sees the friend.", &en).expect("reads en sees friend");
    assert_eq!(
        sees_friend.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок видит друга."
    );
    assert_eq!(
        sees_friend.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind sieht den Freund."
    );
    assert_eq!(
        sees_friend.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant voit l'ami."
    );
    assert_eq!(
        sees_friend.realize(&en, &es, &[]).expect("en->es"),
        "El niño ve al amigo."
    );
    assert_eq!(
        sees_friend.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano vidas la amikon."
    );
    assert_eq!(
        sees_friend.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が友達を見る。"
    );

    // 3. Irregular comparatives (`better`/`лучше`/`besser`, `worse`/`хуже`,
    //    `older`/`старше`/`älter`) through the shared semantic `Degree=Cmp`.
    let better = SentenceAnalysis::read("The book is better than the letter.", &en)
        .expect("reads en better comparative");
    assert_eq!(
        better.realize(&en, &ru, &[]).expect("en->ru better"),
        "Книга лучше письма."
    );
    assert_eq!(
        better.realize(&en, &de, &[]).expect("en->de better"),
        "Das Buch ist besser als der Brief."
    );
    assert_eq!(
        better.realize(&en, &eo, &[]).expect("en->eo better"),
        "La libro estas pli bona ol la letero."
    );
    assert_eq!(
        translate_one("ru", "en", "Книга лучше письма."),
        "Book is better than letter."
    );
    assert_eq!(
        translate_one("de", "en", "Das Buch ist besser als der Brief."),
        "The book is better than the letter."
    );
    assert_eq!(
        translate_one("en", "ru", "The house is older than the book."),
        "Дом старше книги."
    );
    assert_eq!(
        translate_one("en", "de", "The house is older than the book."),
        "Das Haus ist älter als das Buch."
    );

    // 4. Japanese past i-adjectives (`新しかった`, `古かった`, `悪かった`).
    assert_eq!(
        translate_one("ja", "en", "町は新しかった。"),
        "City was new."
    );
    assert_eq!(
        translate_one("ja", "en", "家は古かった。"),
        "House was old."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок видит старого друга."),
        "Child sees old friend."
    );
}

#[test]
fn wave37_ten_languages_reach_370_builtins_and_95_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 370,
        "expected at least 370 built-in languages after Wave 37, got {}",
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
        scripts.len() >= 95,
        "expected at least 95 distinct world scripts across 370 built-ins, got {}",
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
            code: "pi",
            cop_aff: "𑀕𑁂𑀳 𑀫𑀳𑀦𑁆𑀢.",
            cop_neg: "𑀕𑁂𑀳 𑀦 𑀫𑀳𑀦𑁆𑀢.",
            verb_see: "𑀲𑀼𑀦𑀔 𑀕𑁂𑀳 𑀧𑀲𑁆𑀲𑀢𑀺.",
            verb_read: "𑀤𑀸𑀭𑀓 𑀧𑁄𑀢𑁆𑀣𑀓 𑀧𑀞𑀢𑀺.",
            verb_neg_see: "𑀲𑀼𑀦𑀔 𑀕𑁂𑀳 𑀦 𑀧𑀲𑁆𑀲𑀢𑀺.",
            expected_script_code: "Brah",
        },
        WaveCase {
            code: "pgd",
            cop_aff: "𐨒𐨱 𐨨𐨱𐨟.",
            cop_neg: "𐨒𐨱 𐨣 𐨨𐨱𐨟.",
            verb_see: "𐨭𐨂𐨣𐨐 𐨒𐨱 𐨤𐨭𐨟𐨁.",
            verb_read: "𐨡𐨪𐨐 𐨤𐨆𐨠𐨐 𐨤𐨛𐨟𐨁.",
            verb_neg_see: "𐨭𐨂𐨣𐨐 𐨒𐨱 𐨣 𐨤𐨭𐨟𐨁.",
            expected_script_code: "Khar",
        },
        WaveCase {
            code: "saz",
            cop_aff: "ꢕꢬ ꢪꢸꢞꢸ.",
            cop_neg: "ꢕꢬ ꢥꢶ ꢪꢸꢞꢸ.",
            verb_see: "ꢒꢸꢡꢬ ꢕꢬ ꢣꢼꢓ.",
            verb_read: "ꢦꢶꢭ ꢦꢸꢱꢡꢒ ꢦꢝ.",
            verb_neg_see: "ꢒꢸꢡꢬ ꢕꢬ ꢥꢶ ꢣꢼꢓ.",
            expected_script_code: "Saur",
        },
        WaveCase {
            code: "dgo",
            cop_aff: "𑠌𑠤 𑠠𑠖𑠬.",
            cop_neg: "𑠌𑠤 𑠝𑠩 𑠠𑠖𑠬.",
            verb_see: "𑠊𑠯𑠙𑠬 𑠌𑠤 𑠛𑠳𑠋𑠛𑠬.",
            verb_read: "𑠠𑠏𑠬 𑠊𑠭𑠙𑠬𑠠 𑠞𑠗𑠛𑠬.",
            verb_neg_see: "𑠊𑠯𑠙𑠬 𑠌𑠤 𑠝𑠩 𑠛𑠳𑠋𑠛𑠬.",
            expected_script_code: "Dogr",
        },
        WaveCase {
            code: "esg",
            cop_aff: "𑴤𑴮𑴦 𑴠𑴦𑴮.",
            cop_neg: "𑴤𑴮𑴦 𑴠𑴦𑴮 𑴜𑴤.",
            verb_see: "𑴝𑴱𑴥 𑴤𑴮𑴦 𑴘𑴶𑴟𑴱.",
            verb_read: "𑴠𑴶𑴦𑴱 𑴠𑴳𑴫𑴙 𑴠𑴘𑴮𑴱.",
            verb_neg_see: "𑴝𑴱𑴥 𑴤𑴮𑴦 𑴘𑴶𑴟𑴱 𑴜𑴤.",
            expected_script_code: "Gonm",
        },
        WaveCase {
            code: "nnp",
            cop_aff: "𞋄𞋁𞋆 𞋂𞋁𞋇.",
            cop_neg: "𞋄𞋁𞋆 𞋂𞋁𞋇 𞋈𞋁.",
            verb_see: "𞋅𞋋𞋌 𞋄𞋁𞋆 𞋖𞋗.",
            verb_read: "𞋐𞋑𞋒 𞋍𞋎𞋏 𞋘𞋙.",
            verb_neg_see: "𞋅𞋋𞋌 𞋄𞋁𞋆 𞋖𞋗 𞋈𞋁.",
            expected_script_code: "Wcho",
        },
        WaveCase {
            code: "txg",
            cop_aff: "𗡬 𗊤.",
            cop_neg: "𗡬 𗗙 𗊤.",
            verb_see: "𗤆 𗡬 𗈉.",
            verb_read: "𗼎 𗕻 𗼳.",
            verb_neg_see: "𗤆 𗡬 𗗙 𗈉.",
            expected_script_code: "Tang",
        },
        WaveCase {
            code: "bku",
            cop_aff: "ᝇᝃ ᝊᝎ.",
            cop_neg: "ᝈᝆ ᝇᝃ ᝊᝎ.",
            verb_see: "ᝃᝆ ᝀᝐ ᝊᝎ.",
            verb_read: "ᝊᝐ ᝀᝈᝃ ᝉᝃ.",
            verb_neg_see: "ᝈᝆ ᝃᝆ ᝀᝐ ᝊᝎ.",
            expected_script_code: "Buhd",
        },
        WaveCase {
            code: "hnn",
            cop_aff: "ᜧᜣ ᜪᜮ.",
            cop_neg: "ᜨᜦ ᜧᜣ ᜪᜮ.",
            verb_see: "ᜣᜦ ᜠᜰ ᜪᜮ.",
            verb_read: "ᜪᜰ ᜠᜨᜣ ᜩᜣ.",
            verb_neg_see: "ᜨᜦ ᜣᜦ ᜠᜰ ᜪᜮ.",
            expected_script_code: "Hano",
        },
        WaveCase {
            code: "tbw",
            cop_aff: "ᝧᝣ ᝪᝮ.",
            cop_neg: "ᝨᝦ ᝧᝣ ᝪᝮ.",
            verb_see: "ᝣᝦ ᝠᝰ ᝪᝮ.",
            verb_read: "ᝪᝰ ᝠᝨᝣ ᝩᝣ.",
            verb_neg_see: "ᝨᝦ ᝣᝦ ᝠᝰ ᝪᝮ.",
            expected_script_code: "Tagb",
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
        ("𑀅𑀆𑀇 𑀈𑀉.", "Brah"),
        ("𐨀𐨐𐨑 𐨒𐨓.", "Khar"),
        ("ꢂꢃꢄ ꢅꢆ.", "Saur"),
        ("𑠀𑠁𑠂 𑠃𑠄.", "Dogr"),
        ("𑴀𑴁𑴂 𑴃𑴄.", "Gonm"),
        ("𞋀𞋁𞋂 𞋃𞋄.", "Wcho"),
        ("𗀀𗀁 𗀂𗀃.", "Tang"),
        ("ᝀᝁᝂ ᝃᝄ.", "Buhd"),
        ("ᜠᜡᜢ ᜣᜤ.", "Hano"),
        ("ᝠᝡᝢ ᝣᝤ.", "Tagb"),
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
