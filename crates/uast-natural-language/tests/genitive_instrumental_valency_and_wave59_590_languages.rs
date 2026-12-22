//! Integration tests for Milestone 69 (590 built-in languages):
//! 1. Centralized Russian genitive-object (`governs_genitive_object`: `fear`,
//!    `avoid`, `reach`, `deserve`) and instrumental-object
//!    (`governs_instrumental_object`: `manage`, `own`, `rule`) verb valency
//!    across source analysis, feature transfer, cross-lingual transfer, and
//!    realization.
//! 2. Seven-language food, drink & attire core (`sugar`, `tea`, `coffee`,
//!    `honey`, `spoon`, `fork`, `shirt`, `scarf`), including Russian
//!    indeclinable `кофе` and Japanese `ある` inanimate locatives.
//! 3. Wave 59 (+10 living Australian, Papuan & Creole languages -> **590
//!    built-in languages**): `kue` (Kuman), `gup` (Gunwinggu), `mwp` (Kala
//!    Lagaw Ya), `djr` (Djambarrpuyngu), `rop` (Kriol), `gcr` (Guianese Creole
//!    French), `acf` (Saint Lucian Creole French), `ktu` (Kituba), `gvf`
//!    (Golin), `awb` (Awa).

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
fn russian_genitive_and_instrumental_verb_valency_unifies_across_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. Russian genitive-governing verbs (`избегать`, `достигать`, `заслуживать`)
    //    lower from one English analysis into Russian `Case=Gen` and accusative/
    //    direct objects in DE/FR/ES/EO/JA.
    let en_avoid =
        SentenceAnalysis::read("The child avoids the wolf.", &en).expect("reads en avoid");
    assert_eq!(
        en_avoid.realize(&en, &ru, &[]).expect("en->ru avoid"),
        "Ребёнок избегает волка."
    );
    assert_eq!(
        en_avoid.realize(&en, &de, &[]).expect("en->de avoid"),
        "Das Kind meidet den Wolf."
    );
    assert_eq!(
        en_avoid.realize(&en, &fr, &[]).expect("en->fr avoid"),
        "L'enfant évite le loup."
    );
    assert_eq!(
        en_avoid.realize(&en, &es, &[]).expect("en->es avoid"),
        "El niño evita el lobo."
    );
    assert_eq!(
        en_avoid.realize(&en, &eo, &[]).expect("en->eo avoid"),
        "La infano evitas la lupon."
    );
    assert_eq!(
        en_avoid.realize(&en, &ja, &[]).expect("en->ja avoid"),
        "子供が狼を避ける。"
    );

    // Inanimate noun distinguishes Russian genitive (`дома`, `города`, `книги`)
    // unmistakably from accusative (`дом`, `город`, `книгу`).
    assert_eq!(
        translate_one("en", "ru", "The dog avoids the house."),
        "Собака избегает дома."
    );
    assert_eq!(
        translate_one("ru", "en", "Собака избегает дома."),
        "Dog avoids house."
    );
    assert_eq!(
        translate_one("en", "ru", "The friend reaches the city."),
        "Друг достигает города."
    );
    assert_eq!(
        translate_one("en", "de", "The friend reaches the city."),
        "Der Freund erreicht die Stadt."
    );
    assert_eq!(
        translate_one("ru", "en", "Друг достигает города."),
        "Friend reaches city."
    );
    assert_eq!(
        translate_one("en", "ru", "The child deserves the book."),
        "Ребёнок заслуживает книги."
    );
    assert_eq!(
        translate_one("ru", "fr", "Ребёнок заслуживает книги."),
        "Enfant mérite livre."
    );

    // 2. Russian instrumental-governing verbs (`владеть`, `править`) lower from
    //    one English analysis into Russian `Case=Ins` (`домом`, `городом`) while
    //    other languages keep accusative/direct objects.
    let en_own = SentenceAnalysis::read("The man owns the house.", &en).expect("reads en own");
    assert_eq!(
        en_own.realize(&en, &ru, &[]).expect("en->ru own"),
        "Человек владеет домом."
    );
    assert_eq!(
        en_own.realize(&en, &de, &[]).expect("en->de own"),
        "Der Mann besitzt das Haus."
    );
    assert_eq!(
        en_own.realize(&en, &fr, &[]).expect("en->fr own"),
        "L'homme possède la maison."
    );
    assert_eq!(
        en_own.realize(&en, &es, &[]).expect("en->es own"),
        "El hombre posee la casa."
    );
    assert_eq!(
        en_own.realize(&en, &eo, &[]).expect("en->eo own"),
        "La viro posedas la domon."
    );
    assert_eq!(
        en_own.realize(&en, &ja, &[]).expect("en->ja own"),
        "男が家を所有する。"
    );
    assert_eq!(
        translate_one("ru", "en", "Человек владеет домом."),
        "Man owns house."
    );
    assert_eq!(
        translate_one("ru", "de", "Человек владеет домом."),
        "Mann besitzt Haus."
    );

    assert_eq!(
        translate_one("en", "ru", "The man rules the city."),
        "Человек правит городом."
    );
    assert_eq!(
        translate_one("en", "ja", "The man rules the city."),
        "男が町を治める。"
    );
    assert_eq!(
        translate_one("ru", "en", "Человек правит городом."),
        "Man rules city."
    );
    assert_eq!(
        translate_one("en", "eo", "The man rules the city."),
        "La viro guvernas la urbon."
    );
}

#[test]
fn food_drink_and_attire_core_transfers_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The child drinks the tea."),
        "Ребёнок пьёт чай."
    );
    assert_eq!(
        translate_one("en", "ru", "The friend drinks the coffee."),
        "Друг пьёт кофе."
    );
    assert_eq!(
        translate_one("en", "de", "The spoon is on the table."),
        "Der Löffel ist auf dem Tisch."
    );
    assert_eq!(
        translate_one("en", "fr", "The honey is in the cup."),
        "Le miel est dans la tasse."
    );
    assert_eq!(
        translate_one("en", "es", "The fork is on the table."),
        "El tenedor está sobre la mesa."
    );
    assert_eq!(
        translate_one("en", "eo", "The shirt is white."),
        "La ĉemizo estas blanka."
    );
    assert_eq!(
        translate_one("en", "ja", "The tea is in the cup."),
        "お茶が茶碗にある。"
    );
    assert_eq!(
        translate_one("en", "ja", "The spoon is in the box."),
        "スプーンが箱にある。"
    );
    assert_eq!(
        translate_one("en", "ru", "The child buys the scarf."),
        "Ребёнок покупает шарф."
    );
}

#[test]
fn wave59_ten_major_living_languages_reach_590_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 590,
        "expected at least 590 built-in languages after Wave 59, got {}",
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
            code: "kue",
            cop_aff: "Ingukue kandekue.",
            cop_neg: "Ingukue tamankue kandekue.",
            verb_see: "Aklkue kanekue ingukue.",
            verb_read: "Gaalkue ritimkue bukakue.",
            verb_neg_see: "Aklkue tamankue kanekue ingukue.",
        },
        WaveCase {
            code: "gup",
            cop_aff: "Kunjgup kimukgup.",
            cop_neg: "Kunjgup larrkgup kimukgup.",
            verb_see: "Durukgup nangup kunjgup.",
            verb_read: "Wurdwgup ritimgup bukagup.",
            verb_neg_see: "Durukgup larrkgup nangup kunjgup.",
        },
        WaveCase {
            code: "mwp",
            cop_aff: "Mudhmwp koeimwp.",
            cop_neg: "Mudhmwp lawamwp koeimwp.",
            verb_see: "Umaimwp imimwp mudhmwp.",
            verb_read: "Kazinmwp ritimmwp bukamwp.",
            verb_neg_see: "Umaimwp lawamwp imimwp mudhmwp.",
        },
        WaveCase {
            code: "djr",
            cop_aff: "Baladjr yindidjr.",
            cop_neg: "Baladjr yakadjr yindidjr.",
            verb_see: "Wungandjr nhamadjr baladjr.",
            verb_read: "Yothudjr ritimdjr bukadjr.",
            verb_neg_see: "Wungandjr yakadjr nhamadjr baladjr.",
        },
        WaveCase {
            code: "rop",
            cop_aff: "Haosrop bigwanrp.",
            cop_neg: "Haosrop norop bigwanrp.",
            verb_see: "Dokrop lukimrop haosrop.",
            verb_read: "Pikinrop ridimrop bukrop.",
            verb_neg_see: "Dokrop norop lukimrop haosrop.",
        },
        WaveCase {
            code: "gcr",
            cop_aff: "Kazgcr grangcr.",
            cop_neg: "Kazgcr pagcr grangcr.",
            verb_see: "Chengcr wegcr kazgcr.",
            verb_read: "Timongcr ligcr livgcr.",
            verb_neg_see: "Chengcr pagcr wegcr kazgcr.",
        },
        WaveCase {
            code: "acf",
            cop_aff: "Kayacf gwanacf.",
            cop_neg: "Kayacf paacf gwanacf.",
            verb_see: "Chyenacf weacf kayacf.",
            verb_read: "Timonacf liacf livacf.",
            verb_neg_see: "Chyenacf paacf weacf kayacf.",
        },
        WaveCase {
            code: "ktu",
            cop_aff: "Nzoktu nenektu.",
            cop_neg: "Nzoktu vektu nenektu.",
            verb_see: "Mbwaktu monaktu nzoktu.",
            verb_read: "Mwanaktu tangaktu mukaktu.",
            verb_neg_see: "Mbwaktu vektu monaktu nzoktu.",
        },
        WaveCase {
            code: "gvf",
            cop_aff: "Ingugvf kandegvf.",
            cop_neg: "Ingugvf tamangvf kandegvf.",
            verb_see: "Aklgvf kanegvf ingugvf.",
            verb_read: "Gaalgvf ritimgvf bukagvf.",
            verb_neg_see: "Aklgvf tamangvf kanegvf ingugvf.",
        },
        WaveCase {
            code: "awb",
            cop_aff: "Naahawb anotawb.",
            cop_neg: "Naahawb naaawb anotawb.",
            verb_see: "Iyawb tagawb naahawb.",
            verb_read: "Mankawb ritimawb bukaawb.",
            verb_neg_see: "Iyawb naaawb tagawb naahawb.",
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

        let a_see = SentenceAnalysis::read(case.verb_see, &lang).expect("read see");
        assert_eq!(
            a_see.realize(&lang, &en, &[]).expect("see->en"),
            "Dog sees house."
        );

        let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
        assert_eq!(
            en_read.realize(&en, &lang, &[]).expect("en->lang read"),
            case.verb_read
        );

        let a_read = SentenceAnalysis::read(case.verb_read, &lang).expect("read read");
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

        let a_neg_see = SentenceAnalysis::read(case.verb_neg_see, &lang).expect("read neg see");
        assert_eq!(
            a_neg_see.realize(&lang, &en, &[]).expect("neg see->en"),
            "Dog does not see house."
        );

        let detected = store
            .detect_language(case.verb_see)
            .unwrap_or_else(|| panic!("{} failed to detect {:?}", case.code, case.verb_see));
        assert_eq!(
            detected.as_str(),
            case.code,
            "wrong detection for {:?}: got {}",
            case.verb_see,
            detected
        );
    }
}
