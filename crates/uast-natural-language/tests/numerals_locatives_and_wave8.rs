//! Milestone 18 integration tests:
//! - Part A: Cardinal numerals (`two`/`three`/`four`/`five`) and Russian
//!   numeral-governed genitive agreement (`два дома`, `две книги`, `пять домов`,
//!   `пять книг`, `Два дома большие.`, animate accusative refusal, and gender/case
//!   mismatch rejection).
//! - Part B: Locative prepositions (`in` / `в + Case=Loc` / German `im` fusion /
//!   `dans` / `en`) across verbal clauses and locative copular clauses, including
//!   Spanish `estar` (`El perro está en la casa.`) vs. `ser`.

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn cardinal_numerals_and_russian_paucal_genitive_cross_translate_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English analysis with `two` lowers across all targets, triggering
    //    Russian masculine paucal `два дома` (`Case=Gen, Number=Sing`).
    let two_houses =
        SentenceAnalysis::read("The dog sees two houses.", &en).expect("reads en two houses");
    assert_eq!(
        two_houses
            .realize(&en, &ru, &[])
            .expect("en->ru two houses"),
        "Собака видит два дома."
    );
    assert_eq!(
        two_houses
            .realize(&en, &de, &[])
            .expect("en->de two houses"),
        "Der Hund sieht zwei Häuser."
    );
    assert_eq!(
        two_houses
            .realize(&en, &fr, &[])
            .expect("en->fr two houses"),
        "Le chien voit deux maisons."
    );
    assert_eq!(
        two_houses
            .realize(&en, &es, &[])
            .expect("en->es two houses"),
        "El perro ve dos casas."
    );
    assert_eq!(
        two_houses
            .realize(&en, &eo, &[])
            .expect("en->eo two houses"),
        "La hundo vidas du domojn."
    );

    // 2. Feminine paucal `две книги`, `три`/`четыре`, and `пять` + genitive plural.
    assert_eq!(
        SentenceAnalysis::read("The dog sees two books.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru fem two books"),
        "Собака видит две книги."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees three houses.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru three houses"),
        "Собака видит три дома."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees four books.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru four books"),
        "Собака видит четыре книги."
    );
    let five_books =
        SentenceAnalysis::read("The dog sees five books.", &en).expect("reads en five books");
    assert_eq!(
        five_books
            .realize(&en, &ru, &[])
            .expect("en->ru five books"),
        "Собака видит пять книг."
    );
    assert_eq!(
        five_books
            .realize(&en, &de, &[])
            .expect("en->de five books"),
        "Der Hund sieht fünf Bücher."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees five houses.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru five houses"),
        "Собака видит пять домов."
    );

    // 3. Subject paucal & plural-genitive predicates still agree in plural (`большие`).
    let two_big = SentenceAnalysis::read("Two houses are big.", &en).expect("reads two big");
    assert_eq!(
        two_big.realize(&en, &ru, &[]).expect("en->ru two big"),
        "Два дома большие."
    );
    assert_eq!(
        SentenceAnalysis::read("Five houses are big.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .expect("en->ru five big"),
        "Пять домов большие."
    );

    // 4. Reverse from Russian paucal & genitive-plural NPs across targets.
    let ru_two = SentenceAnalysis::read("Собака видит два дома.", &ru).expect("reads ru два дома");
    assert_eq!(
        ru_two.realize(&ru, &en, &[]).expect("ru->en два дома"),
        "Dog sees two houses."
    );
    assert_eq!(
        ru_two.realize(&ru, &de, &[]).expect("ru->de два дома"),
        "Hund sieht zwei Häuser."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака видит две книги.", &ru)
            .expect("reads ru две книги")
            .realize(&ru, &en, &[])
            .expect("ru->en две книги"),
        "Dog sees two books."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака видит пять домов.", &ru)
            .expect("reads ru пять домов")
            .realize(&ru, &en, &[])
            .expect("ru->en пять домов"),
        "Dog sees five houses."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака видит пять книг.", &ru)
            .expect("reads ru пять книг")
            .realize(&ru, &en, &[])
            .expect("ru->en пять книг"),
        "Dog sees five books."
    );
    assert_eq!(
        SentenceAnalysis::read("Два дома большие.", &ru)
            .expect("reads ru Два дома большие")
            .realize(&ru, &en, &[])
            .expect("ru->en Два дома большие"),
        "Two houses are big."
    );
    assert_eq!(
        SentenceAnalysis::read("Пять домов большие.", &ru)
            .expect("reads ru Пять домов большие")
            .realize(&ru, &en, &[])
            .expect("ru->en Пять домов большие"),
        "Five houses are big."
    );
    assert_eq!(
        SentenceAnalysis::read("Два ребёнка видят дом.", &ru)
            .expect("reads ru Два ребёнка видят дом")
            .realize(&ru, &en, &[])
            .expect("ru->en Два ребёнка видят дом"),
        "Two children see house."
    );
    // Same-language Russian paucal round-trip preserves genitive singular `дома`
    // (must NOT drift to genitive plural `*два домов`).
    assert_eq!(
        ru_two.realize(&ru, &ru, &[]).expect("ru->ru два дома"),
        "Собака видит два дома."
    );
    // Counted Russian noun phrases with attributive adjectives (`два больших дома`):
    // both realization and parsing handle plural genitive `больших` + singular genitive `дома`.
    assert_eq!(
        SentenceAnalysis::read("The dog sees two big houses.", &en)
            .expect("reads en two big houses")
            .realize(&en, &ru, &[])
            .expect("en->ru два больших дома"),
        "Собака видит два больших дома."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees two biggest houses.", &en)
            .expect("reads en two biggest houses")
            .realize(&en, &ru, &[])
            .expect("en->ru два самых больших дома"),
        "Собака видит два самых больших дома."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака видит два больших дома.", &ru)
            .expect("reads ru два больших дома")
            .realize(&ru, &en, &[])
            .expect("ru->en два больших дома"),
        "Dog sees two big houses."
    );

    // 5. Linguistic honesty: reject Russian numeral gender/case mismatches and
    //    refuse animate accusative paucal until oblique numeral forms are seeded.
    assert!(
        SentenceAnalysis::read("Собака видит две дома.", &ru).is_err(),
        "feminine `две` must reject masculine `дома`"
    );
    assert!(
        SentenceAnalysis::read("Собака видит два книги.", &ru).is_err(),
        "masculine `два` must reject feminine `книги`"
    );
    assert!(
        SentenceAnalysis::read("Собака видит пять дом.", &ru).is_err(),
        "`пять` must reject nominative/accusative `дом`"
    );
    assert!(
        SentenceAnalysis::read("Собака видит два ребёнка.", &ru).is_err(),
        "Russian animate accusative `два ребёнка` must be rejected by the parser as well as the realizer"
    );
    assert!(
        SentenceAnalysis::read("The dog sees two children.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .is_err(),
        "Russian animate accusative with `два` requires genitive `двух детей`, not `*два ребёнка`"
    );
}

#[test]
fn locative_prepositions_german_im_fusion_and_spanish_estar_cross_translate() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Locative copular clause (`The dog is in the house.`) across all 6 languages:
    //    Russian bare `Case=Loc`, German `im` (`in`+`dem`) fusion, French `dans`,
    //    Spanish `estar` (`está`, never `*es`), Esperanto `en`.
    let loc_cop =
        SentenceAnalysis::read("The dog is in the house.", &en).expect("reads en locative cop");
    assert_eq!(
        loc_cop.realize(&en, &ru, &[]).expect("en->ru loc cop"),
        "Собака в доме."
    );
    assert_eq!(
        loc_cop.realize(&en, &de, &[]).expect("en->de loc cop"),
        "Der Hund ist im Haus."
    );
    assert_eq!(
        loc_cop.realize(&en, &fr, &[]).expect("en->fr loc cop"),
        "Le chien est dans la maison."
    );
    assert_eq!(
        loc_cop.realize(&en, &es, &[]).expect("en->es loc cop"),
        "El perro está en la casa."
    );
    assert_eq!(
        loc_cop.realize(&en, &eo, &[]).expect("en->eo loc cop"),
        "La hundo estas en la domo."
    );

    // 2. Reverse from Russian bare locative, German `im`, French `dans`, Spanish `estar`.
    let ru_loc = SentenceAnalysis::read("Собака в доме.", &ru).expect("reads ru bare loc");
    assert_eq!(
        ru_loc.realize(&ru, &en, &[]).expect("ru->en loc"),
        "Dog is in house."
    );
    assert_eq!(
        ru_loc.realize(&ru, &es, &[]).expect("ru->es loc estar"),
        "Perro está en casa."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund ist im Haus.", &de)
            .expect("reads de im fusion")
            .realize(&de, &en, &[])
            .expect("de->en loc"),
        "The dog is in the house."
    );
    // German dative (`im Haus`) must NOT leak into Russian locative (`в доме`, not `*в дому`).
    assert_eq!(
        SentenceAnalysis::read("Der Hund ist im Haus.", &de)
            .expect("reads de im fusion")
            .realize(&de, &ru, &[])
            .expect("de->ru loc"),
        "Собака в доме."
    );
    // Modal + infinitive `estar` (`puede estar en la casa`) parses cleanly.
    assert_eq!(
        SentenceAnalysis::read("El perro puede estar en la casa.", &es)
            .expect("reads es modal estar")
            .realize(&es, &en, &[])
            .expect("es->en modal estar"),
        "The dog can be in the house."
    );
    // Accompaniment (`with`) takes Spanish `estar` (`está con`), while
    // possessive `de` predicates keep Spanish `ser` (`es`), never `estar`.
    assert_eq!(
        SentenceAnalysis::read("The dog is with the man.", &en)
            .expect("reads en accompaniment predicate")
            .realize(&en, &es, &[])
            .expect("en->es accompaniment estar con"),
        "El perro está con el hombre."
    );
    let pt = tag("pt");
    assert_eq!(
        SentenceAnalysis::read("O livro é de um homem.", &pt)
            .expect("reads pt possessive de predicate")
            .realize(&pt, &es, &[])
            .expect("pt->es possessive ser de"),
        "El libro es de un hombre."
    );
    assert_eq!(
        SentenceAnalysis::read("El perro está en la casa.", &es)
            .expect("reads es estar loc")
            .realize(&es, &en, &[])
            .expect("es->en estar loc"),
        "The dog is in the house."
    );
    assert_eq!(
        SentenceAnalysis::read("El perro está en la casa.", &es)
            .expect("reads es estar loc")
            .realize(&es, &ru, &[])
            .expect("es->ru estar loc"),
        "Собака в доме."
    );

    // 3. Locative oblique in verbal clauses (`The child reads the book in the house.`).
    let verbal_loc = SentenceAnalysis::read("The child reads the book in the house.", &en)
        .expect("reads en verbal loc");
    assert_eq!(
        verbal_loc
            .realize(&en, &ru, &[])
            .expect("en->ru verbal loc"),
        "Ребёнок читает книгу в доме."
    );
    assert_eq!(
        verbal_loc
            .realize(&en, &de, &[])
            .expect("en->de verbal loc"),
        "Das Kind liest das Buch im Haus."
    );
    assert_eq!(
        verbal_loc
            .realize(&en, &fr, &[])
            .expect("en->fr verbal loc"),
        "L'enfant lit le livre dans la maison."
    );
    assert_eq!(
        verbal_loc
            .realize(&en, &es, &[])
            .expect("en->es verbal loc"),
        "El niño lee el libro en la casa."
    );
    assert_eq!(
        verbal_loc
            .realize(&en, &eo, &[])
            .expect("en->eo verbal loc"),
        "La infano legas la libron en la domo."
    );
    assert_eq!(
        SentenceAnalysis::read("Ребёнок читает книгу в доме.", &ru)
            .expect("reads ru verbal loc")
            .realize(&ru, &en, &[])
            .expect("ru->en verbal loc"),
        "Child reads book in house."
    );
}

#[test]
fn wave8_world_languages_bring_builtin_profiles_to_80() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 80,
        "expected at least 80 built-in languages, found {}",
        languages.len()
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Yoruba (yo) — Niger-Congo SVO with tone-marked Latin, `kò` neg, `yóò` fut, `lè` modal.
        ("yo", "The house is big.", "Ilé jẹ́ ńlá.", "House is big."),
        (
            "yo",
            "The dog will see the house.",
            "Ajá yóò rí ilé.",
            "Dog will see house.",
        ),
        (
            "yo",
            "The child can read the book.",
            "Ọmọ lè kà ìwé.",
            "Child can read book.",
        ),
        // Igbo (ig) — Niger-Congo SVO with subdot Latin, copula `bụ`, synthetic `-rụ` past.
        ("ig", "The house is big.", "Ụlọ bụ ukwu.", "House is big."),
        (
            "ig",
            "The dog saw the house.",
            "Nkịta hụrụ ụlọ.",
            "Dog saw house.",
        ),
        (
            "ig",
            "The child read the book.",
            "Nwatakịrị gụrụ akwụkwọ.",
            "Child read book.",
        ),
        // Zulu (zu) — Bantu SVO with class-9 concords & synthetic pres/past/fut verbs.
        ("zu", "The house is big.", "Indlu inkulu.", "House is big."),
        (
            "zu",
            "The dog sees the house.",
            "Inja ibona indlu.",
            "Dog sees house.",
        ),
        (
            "zu",
            "The dog will see the house.",
            "Inja izobona indlu.",
            "Dog will see house.",
        ),
        // Somali (so) — Cushitic SOV with suffixed definite `-ga` & clause-final copula `yahay`.
        (
            "so",
            "The house is big.",
            "Guriga weyn yahay.",
            "The house is big.",
        ),
        (
            "so",
            "The dog sees the house.",
            "Eyga guriga arkaa.",
            "The dog sees the house.",
        ),
        (
            "so",
            "The child read the book.",
            "Ilmaha buugga akhriyey.",
            "The child read the book.",
        ),
        // Mongolian (mn) — Mongolic Cyrillic SOV, bare predicates, post-predicate `биш`, Acc `-г`.
        ("mn", "The house is big.", "Байшин том.", "House is big."),
        (
            "mn",
            "The house is not big.",
            "Байшин том биш.",
            "House is not big.",
        ),
        (
            "mn",
            "The dog sees the house.",
            "Нохой байшинг хардаг.",
            "Dog sees house.",
        ),
        // Kyrgyz (ky) — Turkic Cyrillic SOV, bare predicates, `эмес`, Acc `-дү`/`-ти`.
        ("ky", "The house is big.", "Үй чоң.", "House is big."),
        (
            "ky",
            "The house is not big.",
            "Үй чоң эмес.",
            "House is not big.",
        ),
        (
            "ky",
            "The dog sees the house.",
            "Ит үйдү көрөт.",
            "Dog sees house.",
        ),
        // Tajik (tg) — Iranian Cyrillic SOV, Acc `-ро`, copula `аст` / fused negative `нест`.
        (
            "tg",
            "The house is big.",
            "Хона калон аст.",
            "House is big.",
        ),
        (
            "tg",
            "The house is not big.",
            "Хона калон нест.",
            "House is not big.",
        ),
        (
            "tg",
            "The dog sees the house.",
            "Саг хонаро мебинад.",
            "Dog sees house.",
        ),
        // Pashto (ps) — Eastern Iranian Perso-Arabic SOV ending in `۔`.
        ("ps", "The house is big.", "کور لوی دی۔", "House is big."),
        (
            "ps",
            "The dog sees the house.",
            "سپی کور ویني۔",
            "Dog sees house.",
        ),
        // Odia (or) — Indo-Aryan Odia-script SOV ending in `।`, fused negative copula `ନୁହେଁ`.
        ("or", "The house is big.", "ଘର ବଡ଼ ଅଟେ।", "House is big."),
        (
            "or",
            "The house is not big.",
            "ଘର ବଡ଼ ନୁହେଁ।",
            "House is not big.",
        ),
        (
            "or",
            "The dog sees the house.",
            "କୁକୁର ଘର ଦେଖେ।",
            "Dog sees house.",
        ),
        // Cebuano (ceb) — Austronesian VSO with `ang`/`sa` determiners & `dili` negation.
        (
            "ceb",
            "The house is big.",
            "Dako ang balay.",
            "The house is big.",
        ),
        (
            "ceb",
            "The house is not big.",
            "Dili dako ang balay.",
            "The house is not big.",
        ),
        (
            "ceb",
            "The dog sees the house.",
            "Nagakita ang iro sa balay.",
            "The dog sees the house.",
        ),
        (
            "ceb",
            "The dog saw the house.",
            "Nakakita ang iro sa balay.",
            "The dog saw the house.",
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

    // Script & lexical detection across all 10 Wave-8 languages (including
    // Cyrillic disambiguation across mn/ky/tg and Perso-Arabic ps).
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("Ilé jẹ́ ńlá.", "yo"),
        ("Ụlọ bụ ukwu.", "ig"),
        ("Indlu inkulu.", "zu"),
        ("Guriga weyn yahay.", "so"),
        ("Байшин том.", "mn"),
        ("Үй чоң.", "ky"),
        ("Хона калон аст.", "tg"),
        ("کور لوی دی۔", "ps"),
        ("ଘର ବଡ଼ ଅଟେ।", "or"),
        ("Dako ang balay.", "ceb"),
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
