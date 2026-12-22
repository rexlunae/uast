//! Integration tests for Milestone 66 (560 built-in languages):
//! 1. Three-way progressive aspect (`Aspect=Prog`) adding full Spanish
//!    `estar + gerundio` (`VerbForm=Ger`: `El niño está leyendo el libro.`,
//!    `El niño estaba leyendo el libro.`, `El niño no está leyendo el libro.`,
//!    `Estoy leyendo el libro.`), unifying English `be + V-ing`, Spanish
//!    `estar + gerundio`, and Japanese `〜ている` through one shared semantic
//!    representation while still refusing silent aspect loss into German.
//! 2. Seven-language music, craft & tools core (`drum`, `flute`, `hammer`,
//!    `needle`, `thread`, `basket`, `candle`, `soap`).
//! 3. Wave 56 (+10 major living Americas languages -> **560 built-in
//!    languages**): `zap` (Zapotec), `mix` (Mixtec), `ote` (Mezquital Otomi),
//!    `maz` (Central Mazahua), `nhe` (Eastern Huasteca Nahuatl), `nhw` (Western
//!    Huasteca Nahuatl), `kwi` (Awa-Cuaiquer), `cof` (Tsafiki), `cbi`
//!    (Cha'palaa), `gnw` (Western Bolivian Guaraní).

use uast_core::{FeatureName, LanguageTag};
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
fn spanish_estar_gerundio_unifies_progressive_aspect_across_en_es_and_ja() {
    let en = tag("en");
    let es = tag("es");
    let ja = tag("ja");
    let de = tag("de");

    // 1. One English progressive analysis lowers cleanly into BOTH Spanish
    //    `estar + gerundio` AND Japanese `〜ている`!
    let en_prog = SentenceAnalysis::read("The child is reading the book.", &en)
        .expect("reads en present progressive");
    assert_eq!(
        en_prog.realize(&en, &es, &[]).expect("en->es pres prog"),
        "El niño está leyendo el libro."
    );
    assert_eq!(
        en_prog.realize(&en, &ja, &[]).expect("en->ja pres prog"),
        "子供が本を読んでいる。"
    );

    assert_eq!(
        translate_one("en", "es", "The child was reading the book."),
        "El niño estaba leyendo el libro."
    );
    assert_eq!(
        translate_one("en", "es", "The child is not reading the book."),
        "El niño no está leyendo el libro."
    );
    assert_eq!(
        translate_one("en", "es", "The dog is running."),
        "El perro está corriendo."
    );
    assert_eq!(
        translate_one("en", "es", "The child is eating the apple."),
        "El niño está comiendo la manzana."
    );
    assert_eq!(
        translate_one("en", "es", "I am reading the book."),
        "Yo estoy leyendo el libro."
    );

    // 2. One Spanish `estar + gerundio` analysis records `Aspect=Prog` and
    //    lowers cleanly into BOTH English AND Japanese, while honestly refusing
    //    German (which lacks grammaticalized progressive aspect).
    let es_prog =
        SentenceAnalysis::read("El niño está leyendo el libro.", &es).expect("reads es pres prog");
    let root = es_prog.analysis.root().expect("root");
    assert!(
        es_prog.analysis.words[root]
            .features
            .iter()
            .any(|f| f.name == FeatureName::ASPECT && f.values.iter().any(|v| v.as_str() == "Prog")),
        "Spanish estar + gerundio must record Aspect=Prog on the lexical verb"
    );
    assert_eq!(
        es_prog.realize(&es, &en, &[]).expect("es->en pres prog"),
        "The child is reading the book."
    );
    assert_eq!(
        es_prog.realize(&es, &ja, &[]).expect("es->ja pres prog"),
        "子供が本を読んでいる。"
    );
    assert!(
        es_prog.realize(&es, &de, &[]).is_err(),
        "Spanish progressive must not silently drop Aspect=Prog into German"
    );

    assert_eq!(
        translate_one("es", "en", "El niño estaba leyendo el libro."),
        "The child was reading the book."
    );
    assert_eq!(
        translate_one("es", "ja", "El niño no está leyendo el libro."),
        "子供が本を読んでいない。"
    );
    assert_eq!(
        translate_one("es", "en", "Yo estoy leyendo el libro."),
        "I am reading the book."
    );
    assert_eq!(
        translate_one("es", "ja", "Yo estoy leyendo el libro."),
        "私が本を読んでいる。"
    );
    assert_eq!(
        translate_one("es", "ja", "Estoy leyendo el libro."),
        "本を読んでいる。"
    );
    assert!(
        SentenceAnalysis::read("Estoy leyendo el libro.", &es)
            .expect("reads Spanish pro-drop progressive")
            .realize(&es, &en, &[])
            .is_err(),
        "pro-drop Spanish progressive must refuse English rather than invent a subject pronoun"
    );

    // 3. Japanese `〜ている` lowers directly into Spanish `estar + gerundio`!
    assert_eq!(
        translate_one("ja", "es", "子供が本を読んでいる。"),
        "Niño está leyendo libro."
    );
    assert_eq!(
        translate_one("ja", "es", "子供が本を読んでいた。"),
        "Niño estaba leyendo libro."
    );
    assert_eq!(
        translate_one("ja", "es", "子供が本を読んでいない。"),
        "Niño no está leyendo libro."
    );

    // 4. Ungrammatical Spanish `estar` + finite verb and bare gerund are refused.
    assert!(
        SentenceAnalysis::read("El niño está lee el libro.", &es).is_err(),
        "estar + finite verb must be refused"
    );
    assert!(
        SentenceAnalysis::read("El niño leyendo el libro.", &es).is_err(),
        "bare gerund without estar must be refused"
    );
}

#[test]
fn music_craft_and_tools_core_transfer_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The candle is on the table."),
        "Свеча на столе."
    );
    assert_eq!(
        translate_one("en", "de", "The hammer is in the basket."),
        "Der Hammer ist im Korb."
    );
    assert_eq!(
        translate_one("en", "fr", "The drum is big."),
        "Le tambour est grand."
    );
    assert_eq!(
        translate_one("en", "es", "The needle is on the floor."),
        "La aguja está sobre el suelo."
    );
    assert_eq!(
        translate_one("en", "eo", "The flute is on the chair."),
        "La fluto estas sur la seĝo."
    );
    assert_eq!(
        translate_one("en", "ja", "The soap is in the box."),
        "石鹸が箱にある。"
    );
    assert_eq!(
        translate_one("en", "ru", "The thread is white."),
        "Нить белая."
    );
}

#[test]
fn wave56_ten_major_living_languages_reach_560_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 560,
        "expected at least 560 built-in languages after Wave 56, got {}",
        languages.len()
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
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "zap",
            cop_aff: "Yoozap roozap.",
            cop_neg: "Yoozap quezap roozap.",
            verb_see: "Becozap ruuyazap yoozap.",
            verb_read: "Baduzap ruundazap libruzap.",
            verb_neg_see: "Becozap quezap ruuyazap yoozap.",
        },
        WaveCase {
            code: "mix",
            cop_aff: "Vehemix kahnux.",
            cop_neg: "Vehemix koomix kahnux.",
            verb_see: "Inamix xiniix vehemix.",
            verb_read: "Suchimix kaahvim tutumix.",
            verb_neg_see: "Inamix koomix xiniix vehemix.",
        },
        WaveCase {
            code: "ote",
            cop_aff: "Nguuote dängi.",
            cop_neg: "Nguuote hinaote dängi.",
            verb_see: "Tsyoote handiote nguuote.",
            verb_read: "Bätsi hetiote heemi.",
            verb_neg_see: "Tsyoote hinaote handiote nguuote.",
        },
        WaveCase {
            code: "maz",
            cop_aff: "Ngumü nojo.",
            cop_neg: "Ngumü jiyo nojo.",
            verb_see: "Dyoo jandü ngumü.",
            verb_read: "Tsike xörü xiskama.",
            verb_neg_see: "Dyoo jiyo jandü ngumü.",
        },
        WaveCase {
            code: "nhe",
            cop_aff: "Kalinhe ueyinhe.",
            cop_neg: "Kalinhe axkanhe ueyinhe.",
            verb_see: "Chichinhe ittanhe kalinhe.",
            verb_read: "Konetlnhe pouanhe amoxtlinhe.",
            verb_neg_see: "Chichinhe axkanhe ittanhe kalinhe.",
        },
        WaveCase {
            code: "nhw",
            cop_aff: "Kalinhw ueyinhw.",
            cop_neg: "Kalinhw axkanhw ueyinhw.",
            verb_see: "Chichinhw ittanhw kalinhw.",
            verb_read: "Okichpil pouanhw amatlnhw.",
            verb_neg_see: "Chichinhw axkanhw ittanhw kalinhw.",
        },
        WaveCase {
            code: "kwi",
            cop_aff: "Yalkwi paaskwi.",
            cop_neg: "Yalkwi shiikwi paaskwi.",
            verb_see: "Kwizha ishkwi yalkwi.",
            verb_read: "Paankwi liikwi kaltakwi.",
            verb_neg_see: "Kwizha shiikwi ishkwi yalkwi.",
        },
        WaveCase {
            code: "cof",
            cop_aff: "Yacof tenkacof.",
            cop_neg: "Yacof itocof tenkacof.",
            verb_see: "Shushu kinacof yacof.",
            verb_read: "Naocof liicof pilacof.",
            verb_neg_see: "Shushu itocof kinacof yacof.",
        },
        WaveCase {
            code: "cbi",
            cop_aff: "Yacbi baincbi.",
            cop_neg: "Yacbi jutyucbi baincbi.",
            verb_see: "Kuchacbi katacbi yacbi.",
            verb_read: "Naacbi liicbi pilacbi.",
            verb_neg_see: "Kuchacbi jutyucbi katacbi yacbi.",
        },
        WaveCase {
            code: "gnw",
            cop_aff: "Oognw tuichagnw.",
            cop_neg: "Oognw mbaetyi tuichagnw.",
            verb_see: "Yimbagnw oechagnw oognw.",
            verb_read: "Sambia omongeta tupaapire.",
            verb_neg_see: "Yimbagnw mbaetyi oechagnw oognw.",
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

        let en_cop_neg = SentenceAnalysis::read("The house is not big.", &en).expect("en cop neg");
        assert_eq!(
            en_cop_neg.realize(&en, &lang, &[]).expect("en->lang neg"),
            case.cop_neg
        );

        let a_cop_neg = SentenceAnalysis::read(case.cop_neg, &lang).expect("read neg");
        assert_eq!(
            a_cop_neg.realize(&lang, &en, &[]).expect("neg->en"),
            "House is not big."
        );

        let en_see = SentenceAnalysis::read("The dog sees the house.", &en).expect("en see");
        assert_eq!(
            en_see.realize(&en, &lang, &[]).expect("en->lang see"),
            case.verb_see
        );

        let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
        assert_eq!(
            en_read.realize(&en, &lang, &[]).expect("en->lang read"),
            case.verb_read
        );

        let en_neg_see =
            SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");
        assert_eq!(
            en_neg_see
                .realize(&en, &lang, &[])
                .expect("en->lang neg see"),
            case.verb_neg_see
        );

        let detected = store.detect_language(case.verb_see).unwrap_or_else(|| {
            panic!(
                "expected {} auto-detection for {:?}",
                case.code, case.verb_see
            )
        });
        assert_eq!(
            detected.as_str(),
            case.code,
            "auto-detection mismatch for {:?}",
            case.verb_see
        );
    }
}
