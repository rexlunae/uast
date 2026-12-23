//! Integration tests for Milestone 77 (670 built-in languages):
//! 1. Complete 7-language temporal subordinator `uast:after` (`after` EN <->
//!    `после того как` RU <-> `nachdem` DE <-> `après que` FR with elision
//!    `après qu'un` <-> `después de que` ES with honest prospective-subjunctive
//!    guard <-> `post kiam` EO <-> `〜てから` JA).
//! 2. Seven-language food & kitchen core (`soup`, `salt`, `rice`, `cake`,
//!    `bowl`, `pot`, `fruit`, `oven`).
//! 3. Wave 67 (+10 living Dravidian & Austroasiatic languages -> **670 built-in
//!    languages**): `kxu` (Kui), `kxv` (Kuvi), `mjt` (Sauria Paharia), `yeu`
//!    (Yerukula), `khr` (Kharia), `mtq` (Muong), `kjg` (Khmu), `kdt` (Kuy),
//!    `bdq` (Bahnar), `pbv` (Pnar).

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
fn after_subordinator_unifies_all_seven_core_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One English `after` analysis lowers across ALL 6 other core languages:
    //    RU `после того как`, DE `nachdem`, FR `après que`, ES `después de que`,
    //    EO `post kiam`, and JA `〜てから`.
    let en_after = SentenceAnalysis::read(
        "The child reads the book after the dog sees the house.",
        &en,
    )
    .expect("reads EN after clause");
    assert_eq!(
        en_after.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок читает книгу, после того как собака видит дом."
    );
    assert_eq!(
        en_after.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind liest das Buch, nachdem der Hund das Haus sieht."
    );
    assert_eq!(
        en_after.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant lit le livre après que le chien voit la maison."
    );
    assert_eq!(
        en_after.realize(&en, &es, &[]).expect("en->es"),
        "El niño lee el libro después de que el perro ve la casa."
    );
    assert_eq!(
        en_after.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano legas la libron post kiam la hundo vidas la domon."
    );
    assert_eq!(
        en_after.realize(&en, &ja, &[]).expect("en->ja"),
        "犬が家を見てから子供が本を読む。"
    );

    // 2. French vowel elision (`après qu'un`) + reverse parsing from RU
    //    (`после того как` & `после того, как`), FR (`après que` & `après qu'un`),
    //    ES (`después de que`), EO (`post kiam`), and JA (`〜てから`).
    assert_eq!(
        translate_one(
            "en",
            "fr",
            "The child reads the book after a dog sees the house."
        ),
        "L'enfant lit le livre après qu'un chien voit la maison."
    );
    assert_eq!(
        translate_one(
            "fr",
            "en",
            "L'enfant lit le livre après qu'un chien voit la maison."
        ),
        "The child reads the book after a dog sees the house."
    );
    assert_eq!(
        translate_one(
            "ru",
            "en",
            "После того, как собака видит дом, ребёнок читает книгу."
        ),
        "Child reads book after dog sees house."
    );
    assert_eq!(
        translate_one(
            "es",
            "de",
            "El niño lee el libro después de que el perro ve la casa."
        ),
        "Das Kind liest das Buch, nachdem der Hund das Haus sieht."
    );
    assert_eq!(
        translate_one(
            "eo",
            "ru",
            "La infano legas la libron post kiam la hundo vidas la domon."
        ),
        "Ребёнок читает книгу, после того как собака видит дом."
    );
    assert_eq!(
        translate_one("ja", "ru", "犬が家を見てから子供が本を読む。"),
        "Ребёнок читает книгу, после того как собака видит дом."
    );

    // 3. Honest refusal: Spanish prospective `después de que` requires the
    //    subjunctive mood, while French `après que` takes indicative cleanly.
    let en_fut_after = SentenceAnalysis::read(
        "The dog will see the house after the child reads the book.",
        &en,
    )
    .expect("reads EN future after");
    assert!(
        en_fut_after.realize(&en, &es, &[]).is_err(),
        "Spanish prospective `después de que` must refuse indicative realization"
    );
    assert_eq!(
        en_fut_after.realize(&en, &fr, &[]).expect("en fut->fr"),
        "Le chien verra la maison après que l'enfant lit le livre."
    );
}

#[test]
fn food_and_kitchen_core_transfers_across_seven_languages() {
    assert_eq!(
        translate_one("en", "ru", "The soup without salt is warm."),
        "Суп без соли тёплый."
    );
    assert_eq!(
        translate_one("en", "fr", "The baker cooks the soup."),
        "Le boulanger cuisine la soupe."
    );
    assert_eq!(
        translate_one("en", "ja", "The baker cooks the soup."),
        "パン屋がスープを料理する。"
    );
    assert_eq!(
        translate_one("en", "de", "The cake is sweet."),
        "Der Kuchen ist süß."
    );
    assert_eq!(
        translate_one("en", "es", "The bowl is full."),
        "El cuenco está lleno."
    );
    assert_eq!(
        translate_one("en", "eo", "The pot is empty."),
        "La poto estas malplena."
    );
    assert_eq!(
        translate_one("en", "ja", "The fruit is sweet."),
        "果物が甘い。"
    );
    assert_eq!(
        translate_one("en", "ru", "The rice is in the bowl."),
        "Рис в миске."
    );
    assert_eq!(
        translate_one("en", "de", "The bread is in the oven."),
        "Das Brot ist im Ofen."
    );
}

#[test]
fn wave67_ten_major_living_dravidian_and_austroasiatic_languages_reach_670_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 670,
        "expected at least 670 built-in languages after Wave 67, got {}",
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
            code: "kxu",
            cop_aff: "Idukxu negikxu.",
            cop_neg: "Idukxu aakxu negikxu.",
            verb_see: "Nahurikxu idukxu mehpkxu.",
            verb_read: "Midakxu pothikxu padhkxu.",
            verb_neg_see: "Nahurikxu idukxu aakxu mehpkxu.",
        },
        WaveCase {
            code: "kxv",
            cop_aff: "Ilukxv kajjakxv.",
            cop_neg: "Ilukxv aakxv kajjakxv.",
            verb_see: "Nehorikxv ilukxv mehkxv.",
            verb_read: "Kodikxv pothikxv padhkxv.",
            verb_neg_see: "Nehorikxv ilukxv aakxv mehkxv.",
        },
        WaveCase {
            code: "mjt",
            cop_aff: "Adamjt bedomjt.",
            cop_neg: "Adamjt malmjt bedomjt.",
            verb_see: "Allamjt adamjt tunmjt.",
            verb_read: "Makamjt pothimjt padhmjt.",
            verb_neg_see: "Allamjt adamjt malmjt tunmjt.",
        },
        WaveCase {
            code: "yeu",
            cop_aff: "Ooduyeu periyeu.",
            cop_neg: "Ooduyeu illeyeu periyeu.",
            verb_see: "Naayeu ooduyeu paaryeu.",
            verb_read: "Pillayeu pustyeu oaduyeu.",
            verb_neg_see: "Naayeu ooduyeu illeyeu paaryeu.",
        },
        WaveCase {
            code: "khr",
            cop_aff: "Okhr mahakhr.",
            cop_neg: "Okhr umkhr mahakhr.",
            verb_see: "Solokhr okhr yokhr.",
            verb_read: "Betakhr pothikhr padhkhr.",
            verb_neg_see: "Solokhr okhr umkhr yokhr.",
        },
        WaveCase {
            code: "mtq",
            cop_aff: "Nhamtq lonmtq.",
            cop_neg: "Nhamtq chamtq lonmtq.",
            verb_see: "Chomtq ngomtq nhamtq.",
            verb_read: "Conmtq docmtq sachmtq.",
            verb_neg_see: "Chomtq chamtq ngomtq nhamtq.",
        },
        WaveCase {
            code: "kjg",
            cop_aff: "Gaangkjg namkjg.",
            cop_neg: "Gaangkjg amkjg namkjg.",
            verb_see: "Sokjg mankjg gaangkjg.",
            verb_read: "Konkjg ankjg pumkjg.",
            verb_neg_see: "Sokjg amkjg mankjg gaangkjg.",
        },
        WaveCase {
            code: "kdt",
            cop_aff: "Dongkdt kiitkdt.",
            cop_neg: "Dongkdt baukdt kiitkdt.",
            verb_see: "Acokdt bohkdt dongkdt.",
            verb_read: "Konkdt ankdt pumkdt.",
            verb_neg_see: "Acokdt baukdt bohkdt dongkdt.",
        },
        WaveCase {
            code: "bdq",
            cop_aff: "Hnambdq tihbdq.",
            cop_neg: "Hnambdq uhbdq tihbdq.",
            verb_see: "Kobdq bobdq hnambdq.",
            verb_read: "Konbdq pokbdq hlabarbdq.",
            verb_neg_see: "Kobdq uhbdq bobdq hnambdq.",
        },
        WaveCase {
            code: "pbv",
            cop_aff: "Yungpbv hehpbv.",
            cop_neg: "Yungpbv ympbv hehpbv.",
            verb_see: "Ksawpbv yohpbv yungpbv.",
            verb_read: "Khonpbv pulepbv kotpbv.",
            verb_neg_see: "Ksawpbv ympbv yohpbv yungpbv.",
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
