//! Integration tests for Milestone 46:
//! 1. Seven-language communication & learning core (`uast:hear`, `uast:language`,
//!    `uast:word`, `uast:voice` across all 7 languages + Japanese `話す`/`学ぶ`)
//!    AND Japanese purpose clauses (`ために`, unifying `uast:in_order_to` across
//!    ALL 7 core languages: EN, RU, DE, FR, ES, EO, JA).
//! 2. Wave 36 (+10 languages -> **360 built-in languages across 85 distinct
//!    world scripts** via Unicode `WritingSystem::Other(ScriptCode)`):
//!    `srb` (Sora `Sora`), `bsq` (Bassa `Bass`), `syl` (Sylheti `Sylo`),
//!    `kyu` (Western Kayah `Kali`), `pal` (Pahlavi `Phli`), `sog` (Sogdian
//!    `Sogd`), `hoc` (Ho `Wara`), `men` (Mende `Mend`), `xlc` (Lycian `Lyci`),
//!    and `naq` (Khoekhoe / Nama — Khoe-Kwadi click language).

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
fn hear_language_word_voice_and_japanese_purpose_clauses_unify_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English analysis for `hear` + `voice` lowers to all 6 targets.
    let hear = SentenceAnalysis::read("The child hears the voice.", &en).expect("reads en hear");
    assert_eq!(
        hear.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок слышит голос."
    );
    assert_eq!(
        hear.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind hört die Stimme."
    );
    assert_eq!(
        hear.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant entend la voix."
    );
    assert_eq!(
        hear.realize(&en, &es, &[]).expect("en->es"),
        "El niño oye la voz."
    );
    assert_eq!(
        hear.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano aŭdas la voĉon."
    );
    assert_eq!(
        hear.realize(&en, &ja, &[]).expect("en->ja"),
        "子供が声を聞く。"
    );

    // 2. `learn` + `language` across all 7 languages (including Spanish
    //    masculine `-a` noun `el idioma` and Japanese godan-b `学ぶ` -> `学んだ`).
    let learn =
        SentenceAnalysis::read("The man learns the language.", &en).expect("reads en learn");
    assert_eq!(
        learn.realize(&en, &ru, &[]).expect("en->ru"),
        "Человек учит язык."
    );
    assert_eq!(
        learn.realize(&en, &de, &[]).expect("en->de"),
        "Der Mann lernt die Sprache."
    );
    assert_eq!(
        learn.realize(&en, &fr, &[]).expect("en->fr"),
        "L'homme apprend la langue."
    );
    assert_eq!(
        learn.realize(&en, &es, &[]).expect("en->es"),
        "El hombre aprende el idioma."
    );
    assert_eq!(
        learn.realize(&en, &eo, &[]).expect("en->eo"),
        "La viro lernas la lingvon."
    );
    assert_eq!(
        learn.realize(&en, &ja, &[]).expect("en->ja"),
        "男が言語を学ぶ。"
    );

    // Japanese past godan-k (`聞いた`), godan-s (`話した`), godan-b (`学んだ`).
    assert_eq!(
        translate_one("ja", "en", "子供は声を聞いた。"),
        "Child heard voice."
    );
    assert_eq!(translate_one("ja", "en", "男は話した。"), "Man spoke.");
    assert_eq!(
        translate_one("ja", "en", "男は言語を学んだ。"),
        "Man learned language."
    );
    assert_eq!(
        translate_one("ru", "en", "Слово услышано ребёнком."),
        "Word is heard by child."
    );
    assert_eq!(
        translate_one("ru", "eo", "Слово услышано ребёнком."),
        "Vorto estas aŭdita de infano."
    );

    // 3. Japanese purpose clause `ために` unifies `uast:in_order_to` across ALL 7
    //    core languages (EN, RU, DE, FR, ES, EO, JA).
    let en_purpose =
        SentenceAnalysis::read("The child opens the door in order to read the book.", &en)
            .expect("reads en purpose");
    assert_eq!(
        en_purpose.realize(&en, &ja, &[]).expect("en->ja purpose"),
        "本を読むために子供が戸を開ける。"
    );

    let ja_purpose = SentenceAnalysis::read("本を読むために、子供は戸を開ける。", &ja)
        .expect("reads ja purpose");
    assert_eq!(
        ja_purpose.realize(&ja, &en, &[]).expect("ja->en purpose"),
        "Child opens door in order to read book."
    );
    assert_eq!(
        ja_purpose.realize(&ja, &ru, &[]).expect("ja->ru purpose"),
        "Ребёнок открывает дверь, чтобы читать книгу."
    );
    assert_eq!(
        ja_purpose.realize(&ja, &de, &[]).expect("ja->de purpose"),
        "Kind öffnet Tür, um Buch zu lesen."
    );
    assert_eq!(
        ja_purpose.realize(&ja, &eo, &[]).expect("ja->eo purpose"),
        "Infano malfermas pordon por legi libron."
    );
}

#[test]
fn wave36_ten_languages_reach_360_builtins_and_85_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 360,
        "expected at least 360 built-in languages after Wave 36, got {}",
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
        scripts.len() >= 85,
        "expected at least 85 distinct world scripts across 360 built-ins, got {}",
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
            code: "srb",
            cop_aff: "𑃒𑃝𑃐 𑃓𑃛𑃚.",
            cop_neg: "𑃒𑃝𑃐 𑃐𑃓 𑃓𑃛𑃚.",
            verb_see: "𑃕𑃣𑃒 𑃒𑃝𑃐 𑃙𑃧𑃖.",
            verb_read: "𑃗𑃥𑃔 𑃖𑃤𑃓 𑃚𑃨𑃗.",
            verb_neg_see: "𑃕𑃣𑃒 𑃒𑃝𑃐 𑃐𑃓 𑃙𑃧𑃖.",
            expected_script_code: "Sora",
        },
        WaveCase {
            code: "bsq",
            cop_aff: "𖫕𖫧𖫧 𖫡𖫪.",
            cop_neg: "𖫕𖫧𖫧 𖫕𖫬 𖫡𖫪.",
            verb_see: "𖫓𖫨𖫨 𖫘𖫬 𖫕𖫧𖫧.",
            verb_read: "𖫖𖫪𖫪 𖫙𖫭 𖫔𖫩𖫩.",
            verb_neg_see: "𖫓𖫨𖫨 𖫕𖫬 𖫘𖫬 𖫕𖫧𖫧.",
            expected_script_code: "Bass",
        },
        WaveCase {
            code: "syl",
            cop_aff: "ꠊꠞ ꠛꠠ.",
            cop_neg: "ꠊꠞ ꠘꠣ ꠛꠠ.",
            verb_see: "ꠇꠥꠔ꠆ꠔꠣ ꠊꠞ ꠖꠦꠈꠦ.",
            verb_read: "ꠙꠥꠀ ꠇꠤꠔꠣꠛ ꠙꠠꠦ.",
            verb_neg_see: "ꠇꠥꠔ꠆ꠔꠣ ꠊꠞ ꠘꠣ ꠖꠦꠈꠦ.",
            expected_script_code: "Sylo",
        },
        WaveCase {
            code: "kyu",
            cop_aff: "ꤒꤟꤢ ꤒꤛꤢ.",
            cop_neg: "ꤒꤟꤢ ꤒꤛꤢ ꤒꤤ.",
            verb_see: "ꤔꤝꤤ ꤘꤢ ꤒꤟꤢ.",
            verb_read: "ꤖꤠꤢ ꤙꤣ ꤕꤞꤥ.",
            verb_neg_see: "ꤔꤝꤤ ꤘꤢ ꤒꤤ ꤒꤟꤢ.",
            expected_script_code: "Kali",
        },
        WaveCase {
            code: "pal",
            cop_aff: "𐭧𐭠𐭭𐭪 𐭥𐭦𐭥𐭪.",
            cop_neg: "𐭧𐭠𐭭𐭪 𐭭𐭠 𐭥𐭦𐭥𐭪.",
            verb_see: "𐭮𐭪 𐭧𐭠𐭭𐭪 𐭥𐭩𐭭𐭩𐭲.",
            verb_read: "𐭯𐭥𐭧𐭥 𐭭𐭠𐭬𐭪 𐭧𐭥𐭠𐭭𐭩𐭲.",
            verb_neg_see: "𐭮𐭪 𐭧𐭠𐭭𐭪 𐭭𐭠 𐭥𐭩𐭭𐭩𐭲.",
            expected_script_code: "Phli",
        },
        WaveCase {
            code: "sog",
            cop_aff: "𐼺𐼷𐽀𐼸 𐼺𐼴𐽀𐼸.",
            cop_neg: "𐼺𐼷𐽀𐼸 𐼽𐼰 𐼺𐼴𐽀𐼸.",
            verb_see: "𐼸𐼴𐼶 𐼺𐼷𐽀𐼸 𐼴𐼷𐼽𐽂.",
            verb_read: "𐼾𐼴𐽀 𐼽𐼰𐼼𐼸 𐼵𐽀𐼰𐼼𐽂.",
            verb_neg_see: "𐼸𐼴𐼶 𐼺𐼷𐽀𐼸 𐼽𐼰 𐼴𐼷𐼽𐽂.",
            expected_script_code: "Sogd",
        },
        WaveCase {
            code: "hoc",
            cop_aff: "𑣉𑣘𑣁 𑣖𑣁𑣜𑣁𑣍.",
            cop_neg: "𑣉𑣘𑣁 𑣌𑣁 𑣖𑣁𑣜𑣁𑣍.",
            verb_see: "𑣚𑣁𑣚𑣁 𑣉𑣘𑣁 𑣐𑣇𑣚𑣁.",
            verb_read: "𑣙𑣉𑣜𑣉 𑣘𑣃𑣕𑣂 𑣘𑣁𑣜𑣁𑣈.",
            verb_neg_see: "𑣚𑣁𑣚𑣁 𑣉𑣘𑣁 𑣌𑣁 𑣐𑣇𑣚𑣁.",
            expected_script_code: "Wara",
        },
        WaveCase {
            code: "men",
            cop_aff: "𞠑𞠓 𞠖𞠘.",
            cop_neg: "𞠑𞠓 𞠖𞠘 𞠚𞠜.",
            verb_see: "𞠒𞠔 𞠑𞠓 𞠡𞠣.",
            verb_read: "𞠝𞠟 𞠕𞠛 𞠢𞠤.",
            verb_neg_see: "𞠒𞠔 𞠑𞠓 𞠡𞠣 𞠚𞠜.",
            expected_script_code: "Mend",
        },
        WaveCase {
            code: "xlc",
            cop_aff: "𐊕𐊖𐊗 𐊋𐊄𐊅.",
            cop_neg: "𐊕𐊖𐊗 𐊏𐊁 𐊋𐊄𐊅.",
            verb_see: "𐊋𐊌𐊍 𐊕𐊖𐊗 𐊗𐊘𐊙.",
            verb_read: "𐊑𐊒𐊓 𐊎𐊏𐊐 𐊚𐊛𐊜.",
            verb_neg_see: "𐊋𐊌𐊍 𐊕𐊖𐊗 𐊏𐊁 𐊗𐊘𐊙.",
            expected_script_code: "Lyci",
        },
        WaveCase {
            code: "naq",
            cop_aff: "Oms kai.",
            cop_neg: "Oms kai tama.",
            verb_see: "Arib oms mû.",
            verb_read: "ǀgôab ǂkhanis khomai.",
            verb_neg_see: "Arib oms mû tama.",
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

    // Verify WritingSystem::of recognizes all 9 new Unicode scripts via Other(ScriptCode)
    // AND the graded fit decides unmatched text in a script with one catalogue
    // claimant and refuses a script with several (FF-2, FF-6).
    for (sample, expected_code) in [
        ("𑃐𑃑𑃒 𑃓𑃔.", "Sora"),
        ("𖫐𖫑𖫒 𖫓𖫔.", "Bass"),
        ("ꠀꠁꠃ ꠄꠅ.", "Sylo"),
        ("ꤊꤋꤌ ꤍꤎ.", "Kali"),
        ("𐭠𐭡𐭢 𐭣𐭤.", "Phli"),
        ("𐼰𐼱𐼲 𐼳𐼴.", "Sogd"),
        ("𑣀𑣁𑣂 𑣃𑣄.", "Wara"),
        ("𞠀𞠁𞠂 𞠃𞠄.", "Mend"),
        ("𐊀𐊁𐊂 𐊃𐊄.", "Lyci"),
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
