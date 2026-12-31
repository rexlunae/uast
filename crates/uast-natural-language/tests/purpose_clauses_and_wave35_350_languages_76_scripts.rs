//! Integration tests for Milestone 45:
//! 1. Purpose infinitival clauses (`uast:in_order_to`) across 6 core languages:
//!    - English (`in order to` + inf)
//!    - Russian (`чтобы` + inf, with subordinate comma)
//!    - German (`um ... zu` + inf, with subordinate comma & V2 main-clause
//!      inversion when fronted, rejecting missing `zu`)
//!    - French (`pour` + inf)
//!    - Spanish (`para` + inf, coexisting cleanly with `listo para leer` `Xcomp`)
//!    - Esperanto (`por` + inf)
//! 2. Wave 35 (+10 languages -> **350 built-in languages across 76 distinct
//!    world scripts** via Unicode `WritingSystem::Other(ScriptCode)`):
//!    `rhg` (Rohingya `Rohg`), `ccp` (Chakma `Cakm`), `mro` (Mru `Mroo`),
//!    `uga` (Ugaritic `Ugar`), `ett` (Etruscan `Ital`), `xsa` (Sabaean `Sarb`),
//!    `srr` (Serer), `wal` (Wolaytta), `kos` (Kosraean), `yap` (Yapese).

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
fn purpose_infinitival_clauses_fan_out_across_six_languages_trailing_and_fronted() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Trailing purpose infinitival clause: one English analysis lowers to
    //    all 5 targets without reparsing.
    let trailing = SentenceAnalysis::read("The child opens the door in order to see the dog.", &en)
        .expect("reads en trailing purpose");
    assert_eq!(
        trailing.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок открывает дверь, чтобы видеть собаку."
    );
    assert_eq!(
        trailing.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind öffnet die Tür, um den Hund zu sehen."
    );
    assert_eq!(
        trailing.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant ouvre la porte pour voir le chien."
    );
    assert_eq!(
        trailing.realize(&en, &es, &[]).expect("en->es"),
        "El niño abre la puerta para ver el perro."
    );
    assert_eq!(
        trailing.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano malfermas la pordon por vidi la hundon."
    );

    // 2. Bidirectional parsing from every language back into English & Russian.
    for (src, sent) in [
        ("ru", "Ребёнок открывает дверь, чтобы видеть собаку."),
        ("de", "Das Kind öffnet die Tür, um den Hund zu sehen."),
        ("fr", "L'enfant ouvre la porte pour voir le chien."),
        ("es", "El niño abre la puerta para ver el perro."),
        ("eo", "La infano malfermas la pordon por vidi la hundon."),
    ] {
        let expected_en = if src == "ru" {
            "Child opens door in order to see dog."
        } else {
            "The child opens the door in order to see the dog."
        };
        assert_eq!(
            translate_one(src, "en", sent),
            expected_en,
            "{src} -> en failed for {sent:?}"
        );
        assert_eq!(
            translate_one(src, "ru", sent),
            "Ребёнок открывает дверь, чтобы видеть собаку.",
            "{src} -> ru failed for {sent:?}"
        );
    }

    // 3. Fronted purpose infinitival clauses (including German V2 main-clause
    //    inversion `Um das Buch zu lesen, öffnet das Kind die Tür.`) parse into
    //    the same shared semantic `Advcl` representation and realize cleanly.
    let fronted =
        SentenceAnalysis::read("In order to read the book, the child opens the door.", &en)
            .expect("reads en fronted purpose");
    assert_eq!(
        fronted.realize(&en, &ru, &[]).expect("fronted en->ru"),
        "Ребёнок открывает дверь, чтобы читать книгу."
    );
    assert_eq!(
        fronted.realize(&en, &de, &[]).expect("fronted en->de"),
        "Das Kind öffnet die Tür, um das Buch zu lesen."
    );
    assert_eq!(
        fronted.realize(&en, &fr, &[]).expect("fronted en->fr"),
        "L'enfant ouvre la porte pour lire le livre."
    );
    assert_eq!(
        fronted.realize(&en, &es, &[]).expect("fronted en->es"),
        "El niño abre la puerta para leer el libro."
    );
    assert_eq!(
        fronted.realize(&en, &eo, &[]).expect("fronted en->eo"),
        "La infano malfermas la pordon por legi la libron."
    );

    // Round-trip fronted German V2, Russian, French, Spanish, and Esperanto into English.
    assert_eq!(
        translate_one("de", "en", "Um das Buch zu lesen, öffnet das Kind die Tür."),
        "The child opens the door in order to read the book."
    );
    assert_eq!(
        translate_one("ru", "en", "Чтобы читать книгу, ребёнок открывает дверь."),
        "Child opens door in order to read book."
    );
    assert_eq!(
        translate_one("fr", "en", "Pour lire le livre, l'enfant ouvre la porte."),
        "The child opens the door in order to read the book."
    );
    assert_eq!(
        translate_one("es", "en", "Para leer el libro, el niño abre la puerta."),
        "The child opens the door in order to read the book."
    );
    assert_eq!(
        translate_one(
            "eo",
            "en",
            "Por legi la libron, la infano malfermas la pordon."
        ),
        "The child opens the door in order to read the book."
    );

    // 4. Intransitive purpose infinitive (`sleep`) and Spanish `listo para leer`
    //    (`Xcomp` `Adp` `para`) coexistence.
    assert_eq!(
        translate_one("en", "de", "The dog goes into the house in order to sleep."),
        "Der Hund geht in das Haus, um zu schlafen."
    );
    assert_eq!(
        translate_one("de", "en", "Der Hund geht in das Haus, um zu schlafen."),
        "The dog goes into the house in order to sleep."
    );
    assert_eq!(
        translate_one("es", "en", "El niño está listo para leer el libro."),
        "The child is ready to read the book."
    );

    // 5. Honest refusals: German `um` without mandatory `zu`, and Russian
    //    different-subject finite subjunctive `чтобы` clause.
    assert!(
        SentenceAnalysis::read("Das Kind öffnet die Tür, um den Hund sehen.", &de).is_err(),
        "German `um` purpose clause without `zu` must be rejected"
    );
    assert!(
        SentenceAnalysis::read("Человек открывает дверь, чтобы собака видела дом.", &ru).is_err(),
        "Russian finite different-subject `чтобы` clause must not be misparsed as infinitive"
    );
}

#[test]
fn wave35_ten_languages_reach_350_builtins_and_76_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 350,
        "expected at least 350 built-in languages after Wave 35, got {}",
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
        scripts.len() >= 76,
        "expected at least 76 distinct world scripts across 350 built-ins, got {}",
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
            code: "rhg",
            cop_aff: "𐴒𐴡𐴌 𐴋𐴝𐴣𐴍𐴡𐴌.",
            cop_neg: "𐴒𐴡𐴌 𐴕𐴡 𐴋𐴝𐴣𐴍𐴡𐴌.",
            verb_see: "𐴑𐴟𐴑𐴟𐴌 𐴒𐴡𐴌 𐴊𐴠𐴑𐴠.",
            verb_read: "𐴉𐴟𐴀𐴝 𐴑𐴠𐴃𐴝𐴁 𐴉𐴡𐴌𐴠.",
            verb_neg_see: "𐴑𐴟𐴑𐴟𐴌 𐴒𐴡𐴌 𐴕𐴡 𐴊𐴠𐴑𐴠.",
            expected_script_code: "Rohg",
        },
        WaveCase {
            code: "ccp",
            cop_aff: "𑄊𑄧𑄢𑄴 𑄝𑄧𑄢𑄴.",
            cop_neg: "𑄊𑄧𑄢𑄴 𑄚𑄧 𑄝𑄧𑄢𑄴.",
            verb_see: "𑄇𑄪𑄉𑄪𑄢𑄴 𑄊𑄧𑄢𑄴 𑄘𑄬𑄉𑄬.",
            verb_read: "𑄉𑄪𑄢𑄧 𑄝𑄧𑄃𑄨 𑄛𑄧𑄢𑄬.",
            verb_neg_see: "𑄇𑄪𑄉𑄪𑄢𑄴 𑄊𑄧𑄢𑄴 𑄚𑄧 𑄘𑄬𑄉𑄬.",
            expected_script_code: "Cakm",
        },
        WaveCase {
            code: "mro",
            cop_aff: "𖩀𖩆𖩌 𖩆𖩌𖩍.",
            cop_neg: "𖩀𖩆𖩌 𖩆𖩌𖩍 𖩂𖩆𖩐.",
            verb_see: "𖩃𖩑𖩆 𖩎𖩑𖩆 𖩀𖩆𖩌.",
            verb_read: "𖩏𖩆𖩃 𖩄𖩆𖩎 𖩅𖩆𖩈.",
            verb_neg_see: "𖩃𖩑𖩆 𖩎𖩑𖩆 𖩂𖩆𖩐 𖩀𖩆𖩌.",
            expected_script_code: "Mroo",
        },
        WaveCase {
            code: "uga",
            cop_aff: "𐎗𐎁 𐎁𐎚.",
            cop_neg: "𐎍 𐎗𐎁 𐎁𐎚.",
            verb_see: "𐎊𐎈𐎇 𐎋𐎍𐎁 𐎁𐎚.",
            verb_read: "𐎊𐎖𐎗𐎀 𐎁𐎐 𐎒𐎔𐎗.",
            verb_neg_see: "𐎍 𐎊𐎈𐎇 𐎋𐎍𐎁 𐎁𐎚.",
            expected_script_code: "Ugar",
        },
        WaveCase {
            code: "ett",
            cop_aff: "𐌕𐌌𐌉𐌀 𐌌𐌄𐌙.",
            cop_neg: "𐌕𐌌𐌉𐌀 𐌄𐌉 𐌌𐌄𐌙.",
            verb_see: "𐌊𐌀𐌋𐌖 𐌕𐌌𐌉𐌀 𐌕𐌄𐌔𐌀𐌌.",
            verb_read: "𐌂𐌋𐌀𐌍 𐌆𐌉𐌙 𐌆𐌉𐌙𐌖.",
            verb_neg_see: "𐌊𐌀𐌋𐌖 𐌕𐌌𐌉𐌀 𐌄𐌉 𐌕𐌄𐌔𐌀𐌌.",
            expected_script_code: "Ital",
        },
        WaveCase {
            code: "xsa",
            cop_aff: "𐩫𐩨𐩧 𐩨𐩺𐩩.",
            cop_neg: "𐩱𐩡 𐩫𐩨𐩧 𐩨𐩺𐩩.",
            verb_see: "𐩧𐩱𐩺 𐩫𐩡𐩨 𐩨𐩺𐩩.",
            verb_read: "𐩤𐩧𐩱 𐩨𐩬 𐩪𐩰𐩧.",
            verb_neg_see: "𐩱𐩡 𐩧𐩱𐩺 𐩫𐩡𐩨 𐩨𐩺𐩩.",
            expected_script_code: "Sarb",
        },
        WaveCase {
            code: "srr",
            cop_aff: "Ndok maak.",
            cop_neg: "Ndok maaker.",
            verb_see: "Box xool ndok.",
            verb_read: "Ngoor jang teere.",
            verb_neg_see: "Box xooler ndok.",
            expected_script_code: "Latn",
        },
        WaveCase {
            code: "wal",
            cop_aff: "Keeta gita.",
            cop_neg: "Keeta gita kees.",
            verb_see: "Kana keeta beees.",
            verb_read: "Naa maxaafaa nabbabees.",
            verb_neg_see: "Kana keeta beees kees.",
            expected_script_code: "Latn",
        },
        WaveCase {
            code: "kos",
            cop_aff: "Naun luhlap.",
            cop_neg: "Naun tia luhlap.",
            verb_see: "Kuhs liye naun.",
            verb_read: "Tuhlihk riht sruhmuhn.",
            verb_neg_see: "Kuhs tia liye naun.",
            expected_script_code: "Latn",
        },
        WaveCase {
            code: "yap",
            cop_aff: "Gaʼ tabinaw.",
            cop_neg: "Daab gaʼ tabinaw.",
            verb_see: "Guy kaming tabinaw.",
            verb_read: "Beeg bitir babiy.",
            verb_neg_see: "Daab guy kaming tabinaw.",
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

    // Verify WritingSystem::of recognizes all 6 new Unicode scripts via Other(ScriptCode)
    // AND the graded fit decides unmatched text in a script with one catalogue
    // claimant and refuses a script with several (FF-2, FF-6).
    for (sample, expected_code) in [
        ("𐴀𐴁𐴂 𐴃𐴄.", "Rohg"),
        ("𑄃𑄄𑄅 𑄆𑄇.", "Cakm"),
        ("𖩀𖩁𖩂 𖩃𖩄.", "Mroo"),
        ("𐎀𐎁𐎂 𐎃𐎄.", "Ugar"),
        ("𐌀𐌁𐌂 𐌃𐌄.", "Ital"),
        ("𐩠𐩡𐩢 𐩣𐩤.", "Sarb"),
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
