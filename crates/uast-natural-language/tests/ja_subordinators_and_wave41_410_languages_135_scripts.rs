//! Integration tests for Milestone 51:
//! 1. Japanese temporal & concessive subordinators (`けれど` = `uast:although`,
//!    `前に` = `uast:before`, `まで` = `uast:until`, `間に` = `uast:while`),
//!    unifying concessive and temporal subordinate clauses across ALL 7 core
//!    languages (EN, RU, DE, FR, ES, EO, JA).
//! 2. Seven-language everyday core (`uast:work`, `uast:play`, `uast:wait`,
//!    `uast:room`, `uast:garden`, `uast:bridge`), including Russian locative-u
//!    `в саду` / `на мосту`, German neuter `Zimmer`/`Zimmern` & umlaut plural
//!    `Gärten`, Spanish `jugar`/`juega`, and Japanese `働く`/`遊ぶ`/`待つ`/
//!    `部屋`/`庭`/`橋`.
//! 3. Wave 41 (+10 languages -> **410 built-in languages across 135 distinct
//!    world scripts** via Unicode `WritingSystem::Other(ScriptCode)`):
//!    `kmr` (Yezidi `Yezi`), `nwc` (Newa `Newa`), `als` (bicameral Vithkuqi `Vith`),
//!    `hsn` (Nüshu `Nshu`), `khk` (Zanabazar Square `Zanb`), `elx` (Elymaic `Elym`),
//!    `mwr` (Mahajani `Mahj`), `koi` (Old Permic `Perm`), `ohu` (bicameral Old
//!    Hungarian `Hung`), `pmh` (Siddham `Sidd`).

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
fn japanese_although_before_until_while_unify_subordinators_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. Concessive `although` / `けれど` (`uast:although`) across core languages:
    //    one English analysis lowers cleanly to RU, DE, ES, EO, and JA.
    let en_although = SentenceAnalysis::read("The dog is small although the house is big.", &en)
        .expect("reads en although");
    assert_eq!(
        en_although.realize(&en, &ru, &[]).expect("en->ru although"),
        "Собака маленькая, хотя дом большой."
    );
    assert_eq!(
        en_although.realize(&en, &de, &[]).expect("en->de although"),
        "Der Hund ist klein, obwohl das Haus groß ist."
    );
    assert_eq!(
        en_although.realize(&en, &es, &[]).expect("en->es although"),
        "El perro es pequeño aunque la casa es grande."
    );
    assert_eq!(
        en_although.realize(&en, &eo, &[]).expect("en->eo although"),
        "La hundo estas malgranda kvankam la domo estas granda."
    );
    assert_eq!(
        en_although.realize(&en, &ja, &[]).expect("en->ja although"),
        "家が大きいけれど犬が小さい。"
    );

    // Reverse from Japanese `けれど` into EN, RU, DE, ES, EO (using unambiguous
    // singular `太陽`/`月` for targets that require subject `Number` agreement).
    let ja_although =
        SentenceAnalysis::read("太陽は暖かいけれど、月は冷たい。", &ja).expect("reads ja although");
    assert_eq!(
        ja_although.realize(&ja, &en, &[]).expect("ja->en"),
        "Moon is cold although sun is warm."
    );
    assert_eq!(
        ja_although.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Луна холодная, хотя солнце тёплое."
    );
    assert_eq!(
        translate_one("ja", "en", "家は大きいけれど、犬は小さい。"),
        "Dog is small although house is big."
    );

    // 2. Temporal `前に` (`uast:before`), `まで` (`uast:until`), and `間に` (`uast:while`):
    //    one English analysis lowers to JA and reverse Japanese analyses lower back to EN.
    assert_eq!(
        translate_one(
            "en",
            "ja",
            "The child reads the book before the friend comes."
        ),
        "友達が来る前に子供が本を読む。"
    );
    assert_eq!(
        translate_one("ja", "en", "友達が来る前に、子供は本を読む。"),
        "Child reads book before friend comes."
    );
    assert_eq!(
        translate_one("en", "ja", "The child waits until the friend comes."),
        "友達が来るまで子供が待つ。"
    );
    assert_eq!(
        translate_one("ja", "en", "友達が来るまで、子供は待つ。"),
        "Child waits until friend comes."
    );
    assert_eq!(
        translate_one("ja", "en", "子供が本を読む間に、犬は寝る。"),
        "Dog sleeps while child reads book."
    );
    // Ambiguous English `while` (temporal `uast:while` vs contrastive `uast:whereas`)
    // is honestly refused into purely temporal Japanese `間に`, while unambiguous
    // temporal `пока` (RU), `mientras` (ES), and `dum` (EO) lower directly to `間に`.
    assert!(
        SentenceAnalysis::read("The dog sleeps while the child reads the book.", &en)
            .expect("reads en while")
            .realize(&en, &ja, &[])
            .is_err(),
        "ambiguous English `while` must not guess purely temporal Japanese `間に`"
    );
    assert_eq!(
        translate_one("es", "ja", "El perro duerme mientras el niño lee el libro."),
        "子供が本を読む間に犬が寝る。"
    );
    // Cross-family direct transfer: RU -> JA (`до того как` -> `前に`, `пока` -> `間に`).
    assert_eq!(
        translate_one(
            "ru",
            "ja",
            "Ребёнок читает книгу, до того как друг приходит."
        ),
        "友達が来る前に子供が本を読む。"
    );
    assert_eq!(
        translate_one("ru", "ja", "Собака спит, пока ребёнок читает книгу."),
        "子供が本を読む間に犬が寝る。"
    );
}

#[test]
fn everyday_core_work_play_wait_room_garden_bridge_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English analysis for `play` in `garden` lowers across all 6 targets.
    let play_garden = SentenceAnalysis::read("The child plays in the garden.", &en)
        .expect("reads en play garden");
    assert_eq!(
        play_garden.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок играет в саду."
    );
    assert_eq!(
        play_garden.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind spielt im Garten."
    );
    assert_eq!(
        play_garden.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant joue dans le jardin."
    );
    assert_eq!(
        play_garden.realize(&en, &es, &[]).expect("en->es"),
        "El niño juega en el jardín."
    );
    assert_eq!(
        play_garden.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano ludas en la ĝardeno."
    );
    assert_eq!(
        translate_one("en", "ja", "The child plays."),
        "子供が遊ぶ。"
    );

    // 2. `work`, `wait`, `room`, `bridge`, and irregular plurals.
    assert_eq!(
        translate_one("en", "ru", "The man works in the room."),
        "Человек работает в комнате."
    );
    assert_eq!(
        translate_one("en", "de", "The man works in the room."),
        "Der Mann arbeitet im Zimmer."
    );
    assert_eq!(
        translate_one("en", "fr", "The friend waits."),
        "L'ami attend."
    );
    assert_eq!(
        translate_one("en", "es", "The bridge is old."),
        "El puente es viejo."
    );
    assert_eq!(
        translate_one("en", "de", "The gardens are big."),
        "Die Gärten sind groß."
    );
    assert_eq!(
        translate_one("en", "ja", "The room is warm."),
        "部屋が暖かい。"
    );
    assert_eq!(
        translate_one("en", "ja", "The bridge is old."),
        "橋が古い。"
    );
    assert_eq!(
        translate_one("ja", "en", "友達は働いた。"),
        "Friend worked."
    );
}

#[test]
fn wave41_ten_languages_reach_410_builtins_and_135_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 410,
        "expected at least 410 built-in languages after Wave 41, got {}",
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
        scripts.len() >= 135,
        "expected at least 135 distinct world scripts across 410 built-ins, got {}",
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
            code: "kmr",
            cop_aff: "𐺀𐺁𐺂 𐺃𐺄𐺅.",
            cop_neg: "𐺀𐺁𐺂 𐺛𐺜 𐺃𐺄𐺅.",
            verb_see: "𐺉𐺊𐺋 𐺀𐺁𐺂 𐺕𐺖𐺗.",
            verb_read: "𐺏𐺐𐺑 𐺌𐺍𐺎 𐺘𐺙𐺚.",
            verb_neg_see: "𐺉𐺊𐺋 𐺀𐺁𐺂 𐺛𐺜 𐺕𐺖𐺗.",
            expected_script_code: "Yezi",
        },
        WaveCase {
            code: "nwc",
            cop_aff: "𑐀𑐁𑐂 𑐃𑐄𑐅.",
            cop_neg: "𑐀𑐁𑐂 𑐛𑐜 𑐃𑐄𑐅.",
            verb_see: "𑐉𑐊𑐋 𑐀𑐁𑐂 𑐕𑐖𑐗.",
            verb_read: "𑐏𑐐𑐑 𑐌𑐍𑐎 𑐘𑐙𑐚.",
            verb_neg_see: "𑐉𑐊𑐋 𑐀𑐁𑐂 𑐛𑐜 𑐕𑐖𑐗.",
            expected_script_code: "Newa",
        },
        WaveCase {
            code: "als",
            cop_aff: "𐕰𐖘𐖙 𐖚𐖛𐖜.",
            cop_neg: "𐕰𐖘𐖙 𐖴𐖵 𐖚𐖛𐖜.",
            verb_see: "𐕹𐖡𐖣 𐖭𐖮𐖯 𐖗𐖘𐖙.",
            verb_read: "𐖀𐖨𐖩 𐖰𐖱𐖳 𐖤𐖥𐖦.",
            verb_neg_see: "𐕹𐖡𐖣 𐖴𐖵 𐖭𐖮𐖯 𐖗𐖘𐖙.",
            expected_script_code: "Vith",
        },
        WaveCase {
            code: "hsn",
            cop_aff: "𛅰 𛅱.",
            cop_neg: "𛅰 𛅹 𛅱.",
            verb_see: "𛅳 𛅷 𛅰.",
            verb_read: "𛅵 𛅸 𛅴.",
            verb_neg_see: "𛅳 𛅹 𛅷 𛅰.",
            expected_script_code: "Nshu",
        },
        WaveCase {
            code: "khk",
            cop_aff: "𑨋𑨌𑨍 𑨎𑨏𑨐.",
            cop_neg: "𑨋𑨌𑨍 𑨎𑨏𑨐 𑨦𑨧.",
            verb_see: "𑨔𑨕𑨖 𑨋𑨌𑨍 𑨠𑨡𑨢.",
            verb_read: "𑨚𑨛𑨜 𑨗𑨘𑨙 𑨣𑨤𑨥.",
            verb_neg_see: "𑨔𑨕𑨖 𑨋𑨌𑨍 𑨠𑨡𑨢 𑨦𑨧.",
            expected_script_code: "Zanb",
        },
        WaveCase {
            code: "elx",
            cop_aff: "𐿠𐿡 𐿢𐿣.",
            cop_neg: "𐿠𐿡 𐿲𐿳 𐿢𐿣.",
            verb_see: "𐿦𐿧 𐿠𐿡 𐿮𐿯.",
            verb_read: "𐿪𐿫 𐿨𐿩 𐿰𐿱.",
            verb_neg_see: "𐿦𐿧 𐿠𐿡 𐿲𐿳 𐿮𐿯.",
            expected_script_code: "Elym",
        },
        WaveCase {
            code: "mwr",
            cop_aff: "𑅐𑅑𑅒 𑅓𑅔𑅕.",
            cop_neg: "𑅐𑅑𑅒 𑅫𑅬 𑅓𑅔𑅕.",
            verb_see: "𑅙𑅚𑅛 𑅐𑅑𑅒 𑅥𑅦𑅧.",
            verb_read: "𑅟𑅠𑅡 𑅜𑅝𑅞 𑅨𑅩𑅪.",
            verb_neg_see: "𑅙𑅚𑅛 𑅐𑅑𑅒 𑅫𑅬 𑅥𑅦𑅧.",
            expected_script_code: "Mahj",
        },
        WaveCase {
            code: "koi",
            cop_aff: "𐍐𐍑𐍒 𐍓𐍔𐍕.",
            cop_neg: "𐍐𐍑𐍒 𐍫𐍬 𐍓𐍔𐍕.",
            verb_see: "𐍙𐍚𐍛 𐍐𐍑𐍒 𐍥𐍦𐍧.",
            verb_read: "𐍟𐍠𐍡 𐍜𐍝𐍞 𐍨𐍩𐍪.",
            verb_neg_see: "𐍙𐍚𐍛 𐍐𐍑𐍒 𐍫𐍬 𐍥𐍦𐍧.",
            expected_script_code: "Perm",
        },
        WaveCase {
            code: "ohu",
            cop_aff: "𐲀𐳁𐳂 𐳃𐳄𐳅.",
            cop_neg: "𐲀𐳁𐳂 𐳛𐳜 𐳃𐳄𐳅.",
            verb_see: "𐲉𐳊𐳋 𐳀𐳁𐳂 𐳕𐳖𐳗.",
            verb_read: "𐲏𐳐𐳑 𐳌𐳍𐳎 𐳘𐳙𐳚.",
            verb_neg_see: "𐲉𐳊𐳋 𐳀𐳁𐳂 𐳛𐳜 𐳕𐳖𐳗.",
            expected_script_code: "Hung",
        },
        WaveCase {
            code: "pmh",
            cop_aff: "𑖀𑖁𑖂 𑖃𑖄𑖅.",
            cop_neg: "𑖀𑖁𑖂 𑖛𑖜 𑖃𑖄𑖅.",
            verb_see: "𑖉𑖊𑖋 𑖀𑖁𑖂 𑖕𑖖𑖗.",
            verb_read: "𑖏𑖐𑖑 𑖌𑖍𑖎 𑖘𑖙𑖚.",
            verb_neg_see: "𑖉𑖊𑖋 𑖀𑖁𑖂 𑖛𑖜 𑖕𑖖𑖗.",
            expected_script_code: "Sidd",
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
        ("𐺝𐺞 𐺟𐺀.", "Yezi"),
        ("𑐝𑐞 𑐟𑐀.", "Newa"),
        ("𐖶𐖷 𐖶𐖸.", "Vith"),
        ("𛅺𛅻 𛅼𛅽.", "Nshu"),
        ("𑨨𑨩 𑨋𑨎.", "Zanb"),
        ("𐿴𐿵 𐿶𐿠.", "Elym"),
        ("𑅭𑅮 𑅯𑅐.", "Mahj"),
        ("𐍭𐍮 𐍯𐍐.", "Perm"),
        ("𐳝𐳞 𐳟𐳀.", "Hung"),
        ("𑖝𑖞 𑖟𑖀.", "Sidd"),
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
