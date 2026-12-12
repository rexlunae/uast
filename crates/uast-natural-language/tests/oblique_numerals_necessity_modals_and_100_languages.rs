//! Milestone 20 integration tests:
//! - Part A: Russian oblique numerals (`двух`, `двум`, `двумя`, `трёх`,
//!   `четырёх`, `пяти`, `пятью`), animate accusative resolution
//!   (`Собака видит двух детей.`, `Собака видит трёх детей.`, `Собака видит пять детей.`),
//!   and oblique numeral phrases (`в двух домах`, `с двумя собаками`).
//! - Part B: Deontic necessity modal (`uast:must_modal`: `must` / Russian
//!   gender-and-number agreeing `должен`/`должна`/`должны` / German `müssen`
//!   V2 & subordinate brackets / French `devoir` bipartite negation / Spanish
//!   `deber` / Esperanto `devi`).
//! - Part C: 10 Wave-10 built-in world languages bringing built-in profiles
//!   to **100 languages** (`tk`, `tt`, `mt`, `sm`, `haw`, `fj` VOS, `ny`, `ln`,
//!   `om`, `wo`).

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn russian_oblique_numerals_and_animate_accusative_cross_translate_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");

    // 1. Animate accusative paucal & 5+ numerals (`двух детей`, `трёх детей`,
    //    `пять детей`, `двух собак`), forward, reverse, and same-language round-trip.
    let two_children =
        SentenceAnalysis::read("The dog sees two children.", &en).expect("reads en two children");
    assert_eq!(
        two_children
            .realize(&en, &ru, &[])
            .expect("en->ru двух детей"),
        "Собака видит двух детей."
    );
    assert_eq!(
        two_children
            .realize(&en, &de, &[])
            .expect("en->de zwei Kinder"),
        "Der Hund sieht zwei Kinder."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees three children.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru трёх детей"),
        "Собака видит трёх детей."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees five children.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru пять детей"),
        "Собака видит пять детей."
    );
    let ru_two_children =
        SentenceAnalysis::read("Собака видит двух детей.", &ru).expect("reads ru двух детей");
    assert_eq!(
        ru_two_children
            .realize(&ru, &en, &[])
            .expect("ru->en двух детей"),
        "Dog sees two children."
    );
    assert_eq!(
        ru_two_children
            .realize(&ru, &ru, &[])
            .expect("ru->ru двух детей"),
        "Собака видит двух детей."
    );

    // 2. Oblique prepositional numeral phrases (`в двух домах`, `с двумя собаками`,
    //    `в пяти домах`), both directions.
    assert_eq!(
        SentenceAnalysis::read("The dog is in two houses.", &en)
            .expect("reads en in two houses")
            .realize(&en, &ru, &[])
            .expect("en->ru в двух домах"),
        "Собака в двух домах."
    );
    assert_eq!(
        SentenceAnalysis::read("The child reads the book in five houses.", &en)
            .expect("reads en in five houses")
            .realize(&en, &ru, &[])
            .expect("en->ru в пяти домах"),
        "Ребёнок читает книгу в пяти домах."
    );
    assert_eq!(
        SentenceAnalysis::read("The man sees the house with two dogs.", &en)
            .expect("reads en with two dogs")
            .realize(&en, &ru, &[])
            .expect("en->ru с двумя собаками"),
        "Человек видит дом с двумя собаками."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака в двух домах.", &ru)
            .expect("reads ru в двух домах")
            .realize(&ru, &en, &[])
            .expect("ru->en в двух домах"),
        "Dog is in two houses."
    );
    assert_eq!(
        SentenceAnalysis::read("Человек видит дом с двумя собаками.", &ru)
            .expect("reads ru с двумя собаками")
            .realize(&ru, &en, &[])
            .expect("ru->en с двумя собаками"),
        "Man sees house with two dogs."
    );

    // 3. Ungrammatical inanimate accusative `*два ребёнка` and case-mismatched
    //    oblique `*в два домах` are rejected honestly.
    assert!(
        SentenceAnalysis::read("Собака видит два ребёнка.", &ru).is_err(),
        "inanimate `два` must still be rejected for animate object `ребёнка`"
    );
    assert!(
        SentenceAnalysis::read("Собака в два домах.", &ru).is_err(),
        "nominative `два` must be rejected in locative `в ... домах`"
    );
}

#[test]
fn necessity_modal_must_cross_translates_with_russian_gender_and_v2_brackets() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English analysis lowers across all 6 languages: Russian feminine
    //    `должна` for `собака`, German V2 `muss ... sehen`, French `doit`,
    //    Spanish `debe`, Esperanto `devas`.
    let dog_must =
        SentenceAnalysis::read("The dog must see the house.", &en).expect("reads en must");
    assert_eq!(
        dog_must.realize(&en, &ru, &[]).expect("en->ru must fem"),
        "Собака должна видеть дом."
    );
    assert_eq!(
        dog_must.realize(&en, &de, &[]).expect("en->de must"),
        "Der Hund muss das Haus sehen."
    );
    assert_eq!(
        dog_must.realize(&en, &fr, &[]).expect("en->fr must"),
        "Le chien doit voir la maison."
    );
    assert_eq!(
        dog_must.realize(&en, &es, &[]).expect("en->es must"),
        "El perro debe ver la casa."
    );
    assert_eq!(
        dog_must.realize(&en, &eo, &[]).expect("en->eo must"),
        "La hundo devas vidi la domon."
    );

    // 2. Russian masculine `должен` and plural `должны` agreement.
    assert_eq!(
        SentenceAnalysis::read("The child must read the book.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru must masc"),
        "Ребёнок должен читать книгу."
    );
    assert_eq!(
        SentenceAnalysis::read("The children must read the books.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru must plur"),
        "Дети должны читать книги."
    );

    // 3. Negated necessity modal across Russian, German V2, and French `ne ... pas`.
    let neg_must =
        SentenceAnalysis::read("The dog must not see the house.", &en).expect("reads en must not");
    assert_eq!(
        neg_must.realize(&en, &ru, &[]).expect("en->ru must not"),
        "Собака не должна видеть дом."
    );
    assert_eq!(
        neg_must.realize(&en, &de, &[]).expect("en->de must not"),
        "Der Hund muss das Haus nicht sehen."
    );
    assert_eq!(
        neg_must.realize(&en, &fr, &[]).expect("en->fr must not"),
        "Le chien ne doit pas voir la maison."
    );

    // 4. Reverse from Russian `должна`, German subordinate `weil ... sehen muss`,
    //    French `ne doit pas`, Spanish `debe`, and Esperanto `devas`.
    assert_eq!(
        SentenceAnalysis::read("Собака должна видеть дом.", &ru)
            .expect("reads ru должна")
            .realize(&ru, &en, &[])
            .expect("ru->en должна"),
        "Dog must see house."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Haus ist groß, weil der Hund das Haus sehen muss.", &de)
            .expect("reads de subordinate muss")
            .realize(&de, &en, &[])
            .expect("de->en subordinate muss"),
        "The house is big because the dog must see the house."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien ne doit pas voir la maison.", &fr)
            .expect("reads fr ne doit pas")
            .realize(&fr, &en, &[])
            .expect("fr->en ne doit pas"),
        "The dog must not see the house."
    );
    assert_eq!(
        SentenceAnalysis::read("El perro debe ver la casa.", &es)
            .expect("reads es debe")
            .realize(&es, &ru, &[])
            .expect("es->ru debe"),
        "Собака должна видеть дом."
    );
}

#[test]
fn wave10_world_languages_bring_builtin_profiles_to_100() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert_eq!(languages.len(), 100, "expected 100 built-in languages");

    let cases: &[(&str, &str, &str, &str)] = &[
        // Turkmen (tk) — Turkic Latin SOV with `däl` negation & Acc `-i`/`-y`.
        ("tk", "The house is big.", "Öý uly.", "House is big."),
        (
            "tk",
            "The house is not big.",
            "Öý uly däl.",
            "House is not big.",
        ),
        (
            "tk",
            "The dog sees the house.",
            "It öýi görýär.",
            "Dog sees house.",
        ),
        // Tatar (tt) — Turkic Cyrillic SOV with `түгел` negation & Acc `-не`/`-ны`.
        ("tt", "The house is big.", "Өй зур.", "House is big."),
        (
            "tt",
            "The house is not big.",
            "Өй зур түгел.",
            "House is not big.",
        ),
        (
            "tt",
            "The dog sees the house.",
            "Эт өйне күрә.",
            "Dog sees house.",
        ),
        // Maltese (mt) — Semitic Latin SVO with `mhux` negation.
        ("mt", "The house is big.", "Dar kbira.", "House is big."),
        (
            "mt",
            "The house is not big.",
            "Dar mhux kbira.",
            "House is not big.",
        ),
        (
            "mt",
            "The dog sees the house.",
            "Kelb jara dar.",
            "Dog sees house.",
        ),
        // Samoan (sm) — Polynesian VSO with `le` article & `lē` negation.
        (
            "sm",
            "The house is big.",
            "Tele le fale.",
            "The house is big.",
        ),
        (
            "sm",
            "The house is not big.",
            "Lē tele le fale.",
            "The house is not big.",
        ),
        (
            "sm",
            "The dog sees the house.",
            "Vaai le taifau le fale.",
            "The dog sees the house.",
        ),
        // Tongan (to) — Polynesian VSO with `he` article, macrons, and `ʻikai` negation.
        (
            "to",
            "The house is big.",
            "Lahi he fale.",
            "The house is big.",
        ),
        (
            "to",
            "The house is not big.",
            "ʻikai lahi he fale.",
            "The house is not big.",
        ),
        (
            "to",
            "The dog sees the house.",
            "Sio he kulī he fale.",
            "The dog sees the house.",
        ),
        // Fijian (fj) — Austronesian VOS (`Raica na vale na koli.`).
        (
            "fj",
            "The house is big.",
            "Levu na vale.",
            "The house is big.",
        ),
        (
            "fj",
            "The house is not big.",
            "Sega levu na vale.",
            "The house is not big.",
        ),
        (
            "fj",
            "The dog sees the house.",
            "Raica na vale na koli.",
            "The dog sees the house.",
        ),
        // Chichewa (ny) — Bantu SVO with synthetic tense prefixes.
        (
            "ny",
            "The house is big.",
            "Nyumba yaikulu.",
            "House is big.",
        ),
        (
            "ny",
            "The dog sees the house.",
            "Galu amaona nyumba.",
            "Dog sees house.",
        ),
        // Lingala (ln) — Bantu SVO with `ezali` copula.
        (
            "ln",
            "The house is big.",
            "Ndako ezali monene.",
            "House is big.",
        ),
        (
            "ln",
            "The dog sees the house.",
            "Mbwa amoni ndako.",
            "Dog sees house.",
        ),
        // Oromo (om) — Cushitic SOV with `dha` copula & fused negative `miti`.
        (
            "om",
            "The house is big.",
            "Mana guddaa dha.",
            "House is big.",
        ),
        (
            "om",
            "The house is not big.",
            "Mana guddaa miti.",
            "House is not big.",
        ),
        (
            "om",
            "The dog sees the house.",
            "Saree mana arga.",
            "Dog sees house.",
        ),
        // Wolof (wo) — Niger-Congo SVO with post-nominal definite `gi` & `du` negation.
        (
            "wo",
            "The house is big.",
            "Kër gi mag.",
            "The house is big.",
        ),
        (
            "wo",
            "The house is not big.",
            "Kër gi du mag.",
            "The house is not big.",
        ),
        (
            "wo",
            "The dog sees the house.",
            "Xaj gi gis kër gi.",
            "The dog sees the house.",
        ),
    ];

    for &(code, english_in, target_expected, english_back) in cases {
        let lang = tag(code);
        let forward = SentenceAnalysis::read(english_in, &en)
            .unwrap_or_else(|e| panic!("failed to read {english_in:?}: {e}"))
            .realize(&en, &lang, &[])
            .unwrap_or_else(|e| panic!("failed en -> {code} on {english_in:?}: {e}"));
        assert_eq!(forward, target_expected, "en -> {code} on {english_in:?}");

        let reverse = SentenceAnalysis::read(target_expected, &lang)
            .unwrap_or_else(|e| panic!("failed to read {code} {target_expected:?}: {e}"))
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("failed {code} -> en on {target_expected:?}: {e}"));
        assert_eq!(reverse, english_back, "{code} -> en on {target_expected:?}");
    }

    // Script & lexical detection across all 10 Wave-10 languages (100 built-ins total!).
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("Öý uly däl.", "tk"),
        ("Өй зур түгел.", "tt"),
        ("Kelb jara dar.", "mt"),
        ("Vaai le taifau le fale.", "sm"),
        ("Sio he kulī he fale.", "to"),
        ("Raica na vale na koli.", "fj"),
        ("Galu amaona nyumba.", "ny"),
        ("Ndako ezali monene.", "ln"),
        ("Mana guddaa miti.", "om"),
        ("Xaj gi gis kër gi.", "wo"),
    ] {
        let detected = store
            .detect_language(sample)
            .unwrap_or_else(|| panic!("expected detection for {sample:?} ({expected})"));
        assert_eq!(
            detected.as_str(),
            expected,
            "wrong detection for {sample:?}"
        );
    }
}
