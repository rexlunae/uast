//! Integration tests for Milestone 61 (510 built-in languages):
//! 1. Full 7-language existential clauses (`uast:exist`):
//!    - English: `There is a dog in the garden.`, `There are two dogs in the
//!      garden.`, `There was a book in the room.`, `There is not a dog in the garden.`
//!    - Russian: `В саду есть собака.`, `В комнате была книга.`,
//!      `В саду нет собаки.`, `В комнате не было книги.`
//!    - German: `Es gibt einen Hund im Garten.`, `Es gab ein Buch im Zimmer.`
//!    - French: `Il y a un chien dans le jardin.`, `Il y avait un livre dans la chambre.`
//!    - Spanish: `Hay un perro en el jardín.`, `Había un libro en la habitación.`
//!    - Esperanto: `Estas hundo en la ĝardeno.`, `Estis libro en la ĉambro.`
//!    - Japanese: `庭に犬がいる。`, `部屋に本があった。`, `庭に犬がいない。`
//! 2. Seven-language food & town core (`milk`, `meat`, `egg`, `cheese`,
//!    `butter`, `market`, `shop`, `boat`).
//! 3. Wave 51 (+10 major living world languages -> **510 built-in languages**):
//!    `toi` (Tonga Zambia), `nyo` (Nyoro), `mas` (Maasai), `gaa` (Ga),
//!    `kac` (Kachin/Jingpho), `brx` (Bodo), `grt` (Garo), `trp` (Kok Borok),
//!    `cnh` (Hakha Chin), `ndc` (Ndau).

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
fn existential_there_is_unifies_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English existential analysis (`There is a dog in the garden.`)
    //    lowers across ALL 6 other core languages!
    let en_exist =
        SentenceAnalysis::read("There is a dog in the garden.", &en).expect("reads en existential");
    assert_eq!(
        en_exist.realize(&en, &ru, &[]).expect("en->ru"),
        "В саду есть собака."
    );
    assert_eq!(
        en_exist.realize(&en, &de, &[]).expect("en->de"),
        "Es gibt einen Hund im Garten."
    );
    assert_eq!(
        en_exist.realize(&en, &fr, &[]).expect("en->fr"),
        "Il y a un chien dans le jardin."
    );
    assert_eq!(
        en_exist.realize(&en, &es, &[]).expect("en->es"),
        "Hay un perro en el jardín."
    );
    assert_eq!(
        en_exist.realize(&en, &eo, &[]).expect("en->eo"),
        "Estas hundo en la ĝardeno."
    );
    assert_eq!(
        en_exist.realize(&en, &ja, &[]).expect("en->ja"),
        "庭に犬がいる。"
    );

    // 2. Past tense & inanimate Japanese `ある` (`There was a book in the room.`).
    let en_past = SentenceAnalysis::read("There was a book in the room.", &en)
        .expect("reads en past existential");
    assert_eq!(
        en_past.realize(&en, &ru, &[]).expect("en->ru past"),
        "В комнате была книга."
    );
    assert_eq!(
        en_past.realize(&en, &de, &[]).expect("en->de past"),
        "Es gab ein Buch im Zimmer."
    );
    assert_eq!(
        en_past.realize(&en, &fr, &[]).expect("en->fr past"),
        "Il y avait un livre dans la chambre."
    );
    assert_eq!(
        en_past.realize(&en, &es, &[]).expect("en->es past"),
        "Había un libro en el cuarto."
    );
    assert_eq!(
        en_past.realize(&en, &eo, &[]).expect("en->eo past"),
        "Estis libro en la ĉambro."
    );
    assert_eq!(
        en_past.realize(&en, &ja, &[]).expect("en->ja past"),
        "部屋に本があった。"
    );

    // 3. Plural agreement (`There are two dogs in the garden.`) & negated
    //    existential (`There is not a dog in the garden.` -> Russian `нет` + Gen,
    //    Japanese `いない`).
    assert_eq!(
        translate_one("en", "ru", "There are two dogs in the garden."),
        "В саду есть две собаки."
    );
    assert_eq!(
        translate_one("en", "ru", "There is not a dog in the garden."),
        "В саду нет собаки."
    );
    assert_eq!(
        translate_one("en", "ja", "There is not a dog in the garden."),
        "庭に犬がいない。"
    );

    // 4. Reverse transfers from Russian (`В саду есть собака.`, `В саду нет собаки.`),
    //    German (`Es gibt einen Hund im Garten.`), French (`Il y a un chien dans le jardin.`),
    //    Spanish (`Hay un perro en el jardín.`), Esperanto (`Estas hundo en la ĝardeno.`),
    //    and Japanese (`庭に犬がいる。`).
    let ru_exist =
        SentenceAnalysis::read("В саду есть собака.", &ru).expect("reads ru existential");
    assert_eq!(
        ru_exist.realize(&ru, &en, &[]).expect("ru->en"),
        "There is dog in garden."
    );
    assert_eq!(
        ru_exist.realize(&ru, &ja, &[]).expect("ru->ja"),
        "庭に犬がいる。"
    );
    assert_eq!(
        translate_one("ru", "en", "В саду нет собаки."),
        "There is not dog in garden."
    );
    assert_eq!(
        translate_one("de", "en", "Es gibt einen Hund im Garten."),
        "There is a dog in the garden."
    );
    assert_eq!(
        translate_one("fr", "en", "Il y a un chien dans le jardin."),
        "There is a dog in the garden."
    );
    assert_eq!(
        translate_one("es", "en", "Hay un perro en el jardín."),
        "There is a dog in the garden."
    );
    assert_eq!(
        translate_one("eo", "en", "Estas hundo en la ĝardeno."),
        "There is dog in the garden."
    );
    assert_eq!(
        translate_one("ja", "en", "庭に犬がいる。"),
        "There is dog in garden."
    );
    assert_eq!(
        translate_one("ja", "ru", "庭に犬がいる。"),
        "В саду есть собака."
    );
}

#[test]
fn food_and_town_core_transfer_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The milk is cold."),
        "Молоко холодное."
    );
    assert_eq!(
        translate_one("en", "de", "The cheese is in the shop."),
        "Der Käse ist im Laden."
    );
    assert_eq!(
        translate_one("en", "fr", "There is a boat on the river."),
        "Il y a un bateau sur la rivière."
    );
    assert_eq!(
        translate_one("en", "es", "The market is big."),
        "El mercado es grande."
    );
    assert_eq!(
        translate_one("en", "eo", "The child eats the egg."),
        "La infano manĝas la ovon."
    );
    assert_eq!(
        translate_one("en", "ja", "There is cheese in the shop."),
        "店にチーズがある。"
    );
}

#[test]
fn wave51_ten_major_living_languages_reach_510_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 510,
        "expected at least 510 built-in languages after Wave 51, got {}",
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
            code: "toi",
            cop_aff: "Ŋanda mpati.",
            cop_neg: "Ŋanda takwe mpati.",
            verb_see: "Mubwa ulabona ŋanda.",
            verb_read: "Mwanaa ulabala bbuku.",
            verb_neg_see: "Mubwa takwe ulabona ŋanda.",
        },
        WaveCase {
            code: "nyo",
            cop_aff: "Enjuu nkooto.",
            cop_neg: "Enjuu tirii nkooto.",
            verb_see: "Embwaa narora enjuu.",
            verb_read: "Omwanaa nasoma ekitaboa.",
            verb_neg_see: "Embwaa tirii narora enjuu.",
        },
        WaveCase {
            code: "mas",
            cop_aff: "Enkaji sapuk.",
            cop_neg: "Enkaji mme sapuk.",
            verb_see: "Oldia edol enkaji.",
            verb_read: "Enkerai esoma embuku.",
            verb_neg_see: "Oldia mme edol enkaji.",
        },
        WaveCase {
            code: "gaa",
            cop_aff: "Shia agbo.",
            cop_neg: "Shia jeee agbo.",
            verb_see: "Gbee enaa shia.",
            verb_read: "Gbeke kane wolo.",
            verb_neg_see: "Gbee jeee enaa shia.",
        },
        WaveCase {
            code: "kac",
            cop_aff: "Nta kaba.",
            cop_neg: "Nta nrai kaba.",
            verb_see: "Gwi nta muai.",
            verb_read: "Maai laika hti.",
            verb_neg_see: "Gwi nta nrai muai.",
        },
        WaveCase {
            code: "brx",
            cop_aff: "नख गेदेर.",
            cop_neg: "नख नङा गेदेर.",
            verb_see: "सैमा नख नुयो.",
            verb_read: "गथ बिजाब फरायो.",
            verb_neg_see: "सैमा नख नङा नुयो.",
        },
        WaveCase {
            code: "grt",
            cop_aff: "Nok dalgipa.",
            cop_neg: "Nok dongja dalgipa.",
            verb_see: "Achak nok nika.",
            verb_read: "Biisa kiitap poraia.",
            verb_neg_see: "Achak nok dongja nika.",
        },
        WaveCase {
            code: "trp",
            cop_aff: "Noktrp kotora.",
            cop_neg: "Noktrp yaak kotora.",
            verb_see: "Sui noktrp nugwi.",
            verb_read: "Chera bijab pori.",
            verb_neg_see: "Sui noktrp yaak nugwi.",
        },
        WaveCase {
            code: "cnh",
            cop_aff: "Innpi ngan.",
            cop_neg: "Innpi losi ngan.",
            verb_see: "Uico innpi hmuh.",
            verb_read: "Ngakchia cauk rel.",
            verb_neg_see: "Uico innpi losi hmuh.",
        },
        WaveCase {
            code: "ndc",
            cop_aff: "Mhatso guru.",
            cop_neg: "Mhatso asina guru.",
            verb_see: "Imbwao unoona mhatso.",
            verb_read: "Mwanand unoverenga bhukund.",
            verb_neg_see: "Imbwao asina unoona mhatso.",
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

        let a_see = SentenceAnalysis::read(case.verb_see, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.verb_see));
        assert_eq!(
            a_see.realize(&lang, &en, &[]).expect("see->en"),
            "Dog sees house."
        );

        let en_see = SentenceAnalysis::read("The dog sees the house.", &en).expect("en see");
        assert_eq!(
            en_see.realize(&en, &lang, &[]).expect("en->lang see"),
            case.verb_see
        );

        let a_read = SentenceAnalysis::read(case.verb_read, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.verb_read));
        assert_eq!(
            a_read.realize(&lang, &en, &[]).expect("read->en"),
            "Child reads book."
        );

        let en_neg_see =
            SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");
        assert_eq!(
            en_neg_see
                .realize(&en, &lang, &[])
                .expect("en->lang neg see"),
            case.verb_neg_see
        );

        let detected = store.detect_language(case.verb_see);
        assert_eq!(
            detected.as_ref().map(|t| t.as_str()),
            Some(case.code),
            "expected {} detection for {:?}",
            case.code,
            case.verb_see
        );
    }
}
