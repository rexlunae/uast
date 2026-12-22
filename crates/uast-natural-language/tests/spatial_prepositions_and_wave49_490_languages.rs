//! Integration tests for Milestone 59:
//! 1. Cross-lingual spatial prepositions (`uast:under`, `uast:behind`,
//!    `uast:between`) across all six European core languages (EN/RU/DE/FR/ES/EO),
//!    including Russian instrumental case government (`под столом`, `за домом`,
//!    `между домами`), German dative government (`unter dem Tisch`, `hinter dem
//!    Haus`, `zwischen den Häusern`), and Spanish locative `estar` (`bajo`,
//!    `tras`, `entre`).
//! 2. Seven-language colors & materials core (`uast:red`, `uast:blue`,
//!    `uast:yellow`, `uast:black`, `uast:gold`, `uast:silver`, `uast:iron`,
//!    `uast:paper`), including Russian soft-stem `синий`/`синяя`/`синее`,
//!    Japanese productive i-adjective colors (`赤い`/`赤かった`/`青くない`),
//!    and French `l'or`/`l'argent`.
//! 3. Wave 49 (+10 major living world languages -> **490 built-in languages**
//!    representing 75M+ speakers):
//!    `tw` (Twi), `fuv` (Nigerian Fulfulde), `bci` (Baoulé), `lua` (Luba-Lulua),
//!    `vmw` (Makhuwa), `yao` (Yao), `kln` (Kalenjin), `bgq` (Bagri),
//!    `mup` (Malvi), `bhb` (Bhili).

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
fn spatial_prepositions_under_behind_between_transfer_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English analysis with `under` lowers across ALL 5 targets!
    let under =
        SentenceAnalysis::read("The dog sleeps under the tree.", &en).expect("reads en under");
    assert_eq!(
        under.realize(&en, &ru, &[]).expect("en->ru"),
        "Собака спит под деревом."
    );
    assert_eq!(
        under.realize(&en, &de, &[]).expect("en->de"),
        "Der Hund schläft unter dem Baum."
    );
    assert_eq!(
        under.realize(&en, &fr, &[]).expect("en->fr"),
        "Le chien dort sous l'arbre."
    );
    assert_eq!(
        under.realize(&en, &es, &[]).expect("en->es"),
        "El perro duerme bajo el árbol."
    );
    assert_eq!(
        under.realize(&en, &eo, &[]).expect("en->eo"),
        "La hundo dormas sub la arbo."
    );

    // 2. Copular `behind` & `between` trigger Russian instrumental, German dative,
    //    and Spanish locative `estar` (`está tras`, `está entre`, `está bajo`).
    let behind =
        SentenceAnalysis::read("The dog is behind the house.", &en).expect("reads en behind");
    assert_eq!(
        behind.realize(&en, &ru, &[]).expect("en->ru"),
        "Собака за домом."
    );
    assert_eq!(
        behind.realize(&en, &de, &[]).expect("en->de"),
        "Der Hund ist hinter dem Haus."
    );
    assert_eq!(
        behind.realize(&en, &fr, &[]).expect("en->fr"),
        "Le chien est derrière la maison."
    );
    assert_eq!(
        behind.realize(&en, &es, &[]).expect("en->es"),
        "El perro está tras la casa."
    );
    assert_eq!(
        behind.realize(&en, &eo, &[]).expect("en->eo"),
        "La hundo estas malantaŭ la domo."
    );

    let between =
        SentenceAnalysis::read("The tree is between the houses.", &en).expect("reads en between");
    assert_eq!(
        between.realize(&en, &ru, &[]).expect("en->ru"),
        "Дерево между домами."
    );
    assert_eq!(
        between.realize(&en, &de, &[]).expect("en->de"),
        "Der Baum ist zwischen den Häusern."
    );
    assert_eq!(
        between.realize(&en, &fr, &[]).expect("en->fr"),
        "L'arbre est entre les maisons."
    );
    assert_eq!(
        between.realize(&en, &es, &[]).expect("en->es"),
        "El árbol está entre las casas."
    );
    assert_eq!(
        between.realize(&en, &eo, &[]).expect("en->eo"),
        "La arbo estas inter la domoj."
    );

    // 3. Reverse transfers from Russian instrumental, German dative, and Spanish `bajo`/`tras`.
    assert_eq!(
        translate_one("ru", "en", "Собака спит под столом."),
        "Dog sleeps under table."
    );
    assert_eq!(
        translate_one("de", "ru", "Der Hund ist hinter dem Haus."),
        "Собака за домом."
    );
    assert_eq!(
        translate_one("es", "en", "El perro está bajo el árbol."),
        "The dog is under the tree."
    );
}

#[test]
fn colors_and_materials_core_transfer_across_seven_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    let red = SentenceAnalysis::read("The house is red.", &en).expect("reads en red");
    assert_eq!(red.realize(&en, &ru, &[]).expect("en->ru"), "Дом красный.");
    assert_eq!(
        red.realize(&en, &de, &[]).expect("en->de"),
        "Das Haus ist rot."
    );
    assert_eq!(
        red.realize(&en, &fr, &[]).expect("en->fr"),
        "La maison est rouge."
    );
    assert_eq!(
        red.realize(&en, &es, &[]).expect("en->es"),
        "La casa es roja."
    );
    assert_eq!(
        red.realize(&en, &eo, &[]).expect("en->eo"),
        "La domo estas ruĝa."
    );
    assert_eq!(red.realize(&en, &ja, &[]).expect("en->ja"), "家が赤い。");

    assert_eq!(translate_one("en", "ru", "The sky is blue."), "Небо синее.");
    assert_eq!(
        translate_one("en", "ja", "The sky was blue."),
        "空が青かった。"
    );
    assert_eq!(
        translate_one("en", "ja", "The dog is not black."),
        "犬が黒くない。"
    );
    assert_eq!(
        translate_one("en", "fr", "The gold is bright."),
        "L'or est clair."
    );
    assert_eq!(
        translate_one("en", "fr", "The silver is cold."),
        "L'argent est froid."
    );
    assert_eq!(
        translate_one("en", "ja", "The paper is in the room."),
        "紙が部屋にある。"
    );
    assert_eq!(translate_one("ja", "en", "空は青い。"), "Sky is blue.");
}

#[test]
fn wave49_ten_major_living_languages_reach_490_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 490,
        "expected at least 490 built-in languages after Wave 49, got {}",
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
            code: "tw",
            cop_aff: "Efie kese.",
            cop_neg: "Efie nnye kese.",
            verb_see: "Kraman hunu efie.",
            verb_read: "Abofra kan nwoma.",
            verb_neg_see: "Kraman nnye hunu efie.",
        },
        WaveCase {
            code: "fuv",
            cop_aff: "Saare mawdo.",
            cop_neg: "Saare walaa mawdo.",
            verb_see: "Rawandu yiyi saare.",
            verb_read: "Bingel jangi deftere.",
            verb_neg_see: "Rawandu walaa yiyi saare.",
        },
        WaveCase {
            code: "bci",
            cop_aff: "Sua kpli.",
            cop_neg: "Sua nman kpli.",
            verb_see: "Alua wun sua.",
            verb_read: "Bakan kengan fluwa.",
            verb_neg_see: "Alua nman wun sua.",
        },
        WaveCase {
            code: "lua",
            cop_aff: "Nzubu bunene.",
            cop_neg: "Nzubu ki bunene.",
            verb_see: "Mbua umona nzubu.",
            verb_read: "Muana ubala mukanda.",
            verb_neg_see: "Mbua ki umona nzubu.",
        },
        WaveCase {
            code: "vmw",
            cop_aff: "Enupa ulupale.",
            cop_neg: "Enupa khivo ulupale.",
            verb_see: "Mwalapwa onoona enupa.",
            verb_read: "Mwaana onasoma eliivuru.",
            verb_neg_see: "Mwalapwa khivo onoona enupa.",
        },
        WaveCase {
            code: "yao",
            cop_aff: "Nyuumba jikulungwa.",
            cop_neg: "Nyuumba ngana jikulungwa.",
            verb_see: "Mbwaa akuyiwona nyuumba.",
            verb_read: "Mwanache akuwalanga bukuu.",
            verb_neg_see: "Mbwaa ngana akuyiwona nyuumba.",
        },
        WaveCase {
            code: "kln",
            cop_aff: "Koot neoo.",
            cop_neg: "Koot mat neoo.",
            verb_see: "Sese keere koot.",
            verb_read: "Lakwet somae bukuit.",
            verb_neg_see: "Sese mat keere koot.",
        },
        WaveCase {
            code: "bgq",
            cop_aff: "घरो मोट्टो.",
            cop_neg: "घरो कोनीं मोट्टो.",
            verb_see: "कुकड़ो घरो देखैसै.",
            verb_read: "छोरो पोथियो पढ़ैसै.",
            verb_neg_see: "कुकड़ो घरो कोनीं देखैसै.",
        },
        WaveCase {
            code: "mup",
            cop_aff: "घरां मोठो.",
            cop_neg: "घरां नींहे मोठो.",
            verb_see: "कुतरियो घरां देखैहे.",
            verb_read: "छोरू किताबां पढ़ैहे.",
            verb_neg_see: "कुतरियो घरां नींहे देखैहे.",
        },
        WaveCase {
            code: "bhb",
            cop_aff: "घोर मोटु.",
            cop_neg: "घोर नथीं मोटु.",
            verb_see: "कुतरु घोर देखैछे.",
            verb_read: "पोरियो चोपड़ु वांचैछे.",
            verb_neg_see: "कुतरु घोर नथीं देखैछे.",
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
