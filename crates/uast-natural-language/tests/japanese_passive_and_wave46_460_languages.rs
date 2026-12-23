//! Integration tests for Milestone 56:
//! 1. Full seven-language passive voice (`Voice=Pass` + agent `uast:by_agent`)
//!    including Japanese synthetic passive (`〜られる` / `〜れる` + agent `に`),
//!    lowering one English passive analysis across ALL 6 targets (RU/DE/FR/ES/EO/JA),
//!    one Japanese passive analysis (`本が子供に読まれた。` / `手紙は友達に書かれた。`)
//!    across ALL 6 targets (EN/RU/DE/FR/ES/EO), Russian short/synthetic passive -> JA,
//!    and honest refusal of ambiguous Japanese Ichidan passive/potential (`見られる`).
//! 2. Seven-language daily-life & motion core (`uast:teach`, `uast:break`,
//!    `uast:fly`, `uast:jump`, `uast:head`, `uast:face`, `uast:year`, `uast:dream`).
//! 3. Wave 46 (+10 major living world languages -> **460 built-in languages**
//!    representing 170M+ speakers):
//!    `yue` (Cantonese), `nan` (Min Nan / Hokkien), `bar` (Bavarian),
//!    `luy` (Luyia), `kam` (Kamba), `nyn` (Nyankole), `ach` (Acoli),
//!    `kfy` (Kumaoni), `gbm` (Garhwali), `sdh` (Southern Kurdish).

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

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
fn japanese_passive_voice_and_agent_ni_unify_all_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English passive analysis lowers cleanly across ALL 6 targets including Japanese!
    let en_pass = SentenceAnalysis::read("The book is read by the child.", &en)
        .expect("reads en present passive");
    assert_eq!(
        en_pass.realize(&en, &ru, &[]).expect("en->ru"),
        "Книга читается ребёнком."
    );
    assert_eq!(
        en_pass.realize(&en, &de, &[]).expect("en->de"),
        "Das Buch wird von dem Kind gelesen."
    );
    assert_eq!(
        en_pass.realize(&en, &fr, &[]).expect("en->fr"),
        "Le livre est lu par l'enfant."
    );
    assert_eq!(
        en_pass.realize(&en, &es, &[]).expect("en->es"),
        "El libro es leído por el niño."
    );
    assert_eq!(
        en_pass.realize(&en, &eo, &[]).expect("en->eo"),
        "La libro estas legata de la infano."
    );
    assert_eq!(
        en_pass.realize(&en, &ja, &[]).expect("en->ja"),
        "本が子供に読まれる。"
    );

    // 2. Past passive English -> Japanese (and negated past passive -> Japanese!).
    assert_eq!(
        translate_one("en", "ja", "The book was read by the child."),
        "本が子供に読まれた。"
    );
    assert_eq!(
        translate_one("en", "ja", "The book was not read by the child."),
        "本が子供に読まれなかった。"
    );
    assert_eq!(
        translate_one("en", "ja", "The house is seen by the dog."),
        "家が犬に見られる。"
    );

    // 3. One Japanese Godan passive analysis (`読まれた` + agent `に`) lowers across targets!
    let ja_pass =
        SentenceAnalysis::read("本が子供に読まれた。", &ja).expect("reads ja past passive");
    assert_eq!(
        ja_pass.realize(&ja, &en, &[]).expect("ja->en"),
        "Book was read by child."
    );
    assert_eq!(
        ja_pass.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Книга читалась ребёнком."
    );
    assert_eq!(
        ja_pass.realize(&ja, &de, &[]).expect("ja->de"),
        "Buch wurde von Kind gelesen."
    );
    // Number-unmarked Japanese `本` honestly refuses French/Esperanto passive
    // participle number agreement (`était lu`/`étaient lus`, `legata`/`legataj`),
    // while singular-marked `その本` lowers cleanly across ALL 6 targets!
    assert!(ja_pass.realize(&ja, &fr, &[]).is_err());
    assert!(ja_pass.realize(&ja, &eo, &[]).is_err());
    let ja_sg_pass = SentenceAnalysis::read("その本が子供に読まれた。", &ja)
        .expect("reads ja singular past passive");
    assert_eq!(
        ja_sg_pass.realize(&ja, &en, &[]).expect("ja->en"),
        "That book was read by child."
    );
    assert_eq!(
        ja_sg_pass.realize(&ja, &ru, &[]).expect("ja->ru"),
        "Та книга читалась ребёнком."
    );
    assert_eq!(
        ja_sg_pass.realize(&ja, &de, &[]).expect("ja->de"),
        "Jenes Buch wurde von Kind gelesen."
    );
    assert_eq!(
        ja_sg_pass.realize(&ja, &fr, &[]).expect("ja->fr"),
        "Ce livre était lu par enfant."
    );
    assert_eq!(
        ja_sg_pass.realize(&ja, &es, &[]).expect("ja->es"),
        "Ese libro era leído por niño."
    );
    assert_eq!(
        ja_sg_pass.realize(&ja, &eo, &[]).expect("ja->eo"),
        "Tiu libro estis legata de infano."
    );

    // 4. Japanese passive -> Russian synthetic passive (`писалось`) and short
    //    passive participle (`была сломана`), plus Russian -> Japanese!
    assert_eq!(
        translate_one("ja", "ru", "手紙は友達に書かれた。"),
        "Письмо писалось другом."
    );
    assert_eq!(
        translate_one("ja", "ru", "この戸は犬に壊された。"),
        "Эта дверь была сломана собакой."
    );
    assert_eq!(
        translate_one("ru", "ja", "Книга читается ребёнком."),
        "本が子供に読まれる。"
    );
    assert_eq!(
        translate_one("ru", "ja", "Книга написана человеком."),
        "本が男に書かれる。"
    );
    assert_eq!(
        translate_one("ru", "ja", "Книга была написана человеком."),
        "本が男に書かれた。"
    );

    // 5. Honest refusal of genuinely ambiguous Japanese Ichidan `見られる` (passive vs potential).
    assert!(
        SentenceAnalysis::read("家が見られる。", &ja).is_err(),
        "ambiguous Japanese Ichidan 見られる (passive vs potential) must be refused honestly"
    );
}

#[test]
fn daily_life_and_motion_core_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // One English analysis (`break` passive!) lowers across ALL 6 targets including Japanese `壊された`.
    let broken = SentenceAnalysis::read("The door was broken by the dog.", &en)
        .expect("reads en break passive");
    assert_eq!(
        broken.realize(&en, &ru, &[]).expect("en->ru"),
        "Дверь была сломана собакой."
    );
    assert_eq!(
        broken.realize(&en, &de, &[]).expect("en->de"),
        "Die Tür wurde von dem Hund gebrochen."
    );
    assert_eq!(
        broken.realize(&en, &fr, &[]).expect("en->fr"),
        "La porte était cassée par le chien."
    );
    assert_eq!(
        broken.realize(&en, &es, &[]).expect("en->es"),
        "La puerta era rota por el perro."
    );
    assert_eq!(
        broken.realize(&en, &eo, &[]).expect("en->eo"),
        "La pordo estis rompata de la hundo."
    );
    assert_eq!(
        broken.realize(&en, &ja, &[]).expect("en->ja"),
        "戸が犬に壊された。"
    );

    // Motion verbs (`fly`, `jump`), `teach`, and nouns (`head`, `face`, `year`, `dream`).
    assert_eq!(
        translate_one("en", "ru", "The friend teaches the child."),
        "Друг учит ребёнка."
    );
    assert_eq!(
        translate_one("en", "de", "The child jumps in the garden."),
        "Das Kind springt im Garten."
    );
    assert_eq!(
        translate_one("en", "fr", "The year is long."),
        "L'an est long."
    );
    assert_eq!(
        translate_one("en", "ru", "The dreams are bright."),
        "Сны светлые."
    );
    assert_eq!(
        translate_one("en", "de", "The faces are warm."),
        "Die Gesichter sind warm."
    );
    assert_eq!(
        translate_one("en", "es", "The dream is long."),
        "El sueño es largo."
    );
    assert_eq!(
        translate_one("en", "eo", "The child jumps."),
        "La infano saltas."
    );
    assert_eq!(translate_one("ja", "en", "子供が跳ぶ。"), "Child jumps.");
    assert_eq!(translate_one("ja", "en", "夢は長い。"), "Dream is long.");
    assert_eq!(
        translate_one("en", "ja", "This house is big."),
        "この家が大きい。"
    );
}

#[test]
fn wave46_ten_major_living_languages_reach_460_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 460,
        "expected at least 460 built-in languages after Wave 46, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let store = PackStore::with_builtins();

    // Preserve Mandarin (`zh`) and German (`de`) detection baselines alongside `yue` and `bar`.
    assert_eq!(store.detect_language("狗看房子。"), Some(tag("zh")));
    assert_eq!(store.detect_language("Haus"), Some(tag("de")));

    struct WaveCase {
        code: &'static str,
        cop_aff: &'static str,
        cop_neg: &'static str,
        verb_see: &'static str,
        verb_read: &'static str,
        verb_neg_see: &'static str,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "yue",
            cop_aff: "Ukkei daai.",
            cop_neg: "Ukkei m̀h daai.",
            verb_see: "Gauzai tai ukkei.",
            verb_read: "Sailou duk syu.",
            verb_neg_see: "Gauzai m̀h tai ukkei.",
        },
        WaveCase {
            code: "nan",
            cop_aff: "Chhù tōa.",
            cop_neg: "Chhù m̄ tōa.",
            verb_see: "Káu khòaⁿ chhù.",
            verb_read: "Gíná tha̍k chheh.",
            verb_neg_see: "Káu m̄ khòaⁿ chhù.",
        },
        WaveCase {
            code: "bar",
            cop_aff: "Haisl groaß.",
            cop_neg: "Haisl ned groaß.",
            verb_see: "Hundl siagt haisl.",
            verb_read: "Kindl liast buach.",
            verb_neg_see: "Hundl ned siagt haisl.",
        },
        WaveCase {
            code: "luy",
            cop_aff: "Enju ekali.",
            cop_neg: "Enju tawe ekali.",
            verb_see: "Eshibwa elola enju.",
            verb_read: "Omwana asoma eshitabu.",
            verb_neg_see: "Eshibwa tawe elola enju.",
        },
        WaveCase {
            code: "kam",
            cop_aff: "Musyi mũnene.",
            cop_neg: "Musyi ti mũnene.",
            verb_see: "Ngitĩ yĩona musyi.",
            verb_read: "Kana kasoma ĩvuku.",
            verb_neg_see: "Ngitĩ ti yĩona musyi.",
        },
        WaveCase {
            code: "nyn",
            cop_aff: "Eka mpango.",
            cop_neg: "Eka tiri mpango.",
            verb_see: "Embwa ereeba eka.",
            verb_read: "Omwojo ashoma ekitabu.",
            verb_neg_see: "Embwa tiri ereeba eka.",
        },
        WaveCase {
            code: "ach",
            cop_aff: "Gang madit.",
            cop_neg: "Gang pe madit.",
            verb_see: "Gwok ngiyo gang.",
            verb_read: "Latin kwano buk.",
            verb_neg_see: "Gwok pe ngiyo gang.",
        },
        WaveCase {
            code: "kfy",
            cop_aff: "घौर ठुलो.",
            cop_neg: "घौर नाइ ठुलो.",
            verb_see: "कुकुर घौर देखूँ.",
            verb_read: "च्याल पोथी पढ़ूँ.",
            verb_neg_see: "कुकुर घौर नाइ देखूँ.",
        },
        WaveCase {
            code: "gbm",
            cop_aff: "कुड़ी बड़ु.",
            cop_neg: "कुड़ी नि बड़ु.",
            verb_see: "कुकुरो कुड़ी द्यखदु.",
            verb_read: "नौनू किताबु पढ़दु.",
            verb_neg_see: "कुकुरो कुड़ी नि द्यखदु.",
        },
        WaveCase {
            code: "sdh",
            cop_aff: "ماڵگ گەپ.",
            cop_neg: "ماڵگ نە گەپ.",
            verb_see: "سەگە ماڵگ دوینێ.",
            verb_read: "مناڵ کتاو خوەنێ.",
            verb_neg_see: "سەگە ماڵگ نە دوینێ.",
        },
    ];

    for case in cases {
        let lang = tag(case.code);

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
}
