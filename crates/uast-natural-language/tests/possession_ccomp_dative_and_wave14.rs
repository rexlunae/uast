use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn possession_bridges_russian_locative_existential_and_transitive_have_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English possession analysis lowers across all 6 targets, including
    //    Russian `у + Gen + есть + Nom`.
    let en_have =
        SentenceAnalysis::read("The dog has the house.", &en).expect("reads en dog has house");
    assert_eq!(
        en_have.realize(&en, &en, &[]).expect("en->en have"),
        "The dog has the house."
    );
    assert_eq!(
        en_have
            .realize(&en, &ru, &[])
            .expect("en->ru у собаки есть дом"),
        "У собаки есть дом."
    );
    assert_eq!(
        en_have.realize(&en, &de, &[]).expect("en->de hat"),
        "Der Hund hat das Haus."
    );
    assert_eq!(
        en_have.realize(&en, &fr, &[]).expect("en->fr a"),
        "Le chien a la maison."
    );
    assert_eq!(
        en_have.realize(&en, &es, &[]).expect("en->es tiene"),
        "El perro tiene la casa."
    );
    assert_eq!(
        en_have.realize(&en, &eo, &[]).expect("en->eo havas"),
        "La hundo havas la domon."
    );

    // 2. Present negation (`does not have` <-> Russian `у + Gen + нет + Gen`).
    let en_neg_have = SentenceAnalysis::read("The dog does not have the house.", &en)
        .expect("reads en does not have");
    assert_eq!(
        en_neg_have
            .realize(&en, &ru, &[])
            .expect("en->ru у собаки нет дома"),
        "У собаки нет дома."
    );
    assert_eq!(
        en_neg_have
            .realize(&en, &de, &[])
            .expect("en->de hat nicht"),
        "Der Hund hat das Haus nicht."
    );
    assert_eq!(
        en_neg_have.realize(&en, &fr, &[]).expect("en->fr n'a pas"),
        "Le chien n'a pas la maison."
    );
    assert_eq!(
        en_neg_have.realize(&en, &es, &[]).expect("en->es no tiene"),
        "El perro no tiene la casa."
    );
    assert_eq!(
        en_neg_have.realize(&en, &eo, &[]).expect("en->eo ne havas"),
        "La hundo ne havas la domon."
    );

    // 3. Past & future possession in Russian (affirmative agrees with Obj;
    //    negative uses impersonal `не было` / `не будет` + Gen).
    assert_eq!(
        SentenceAnalysis::read("The child had the book.", &en)
            .expect("reads en had book")
            .realize(&en, &ru, &[])
            .expect("en->ru была книга"),
        "У ребёнка была книга."
    );
    assert_eq!(
        SentenceAnalysis::read("The child did not have the book.", &en)
            .expect("reads en did not have book")
            .realize(&en, &ru, &[])
            .expect("en->ru не было книги"),
        "У ребёнка не было книги."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog had the houses.", &en)
            .expect("reads en had houses")
            .realize(&en, &ru, &[])
            .expect("en->ru были дома"),
        "У собаки были дома."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will have the house.", &en)
            .expect("reads en will have house")
            .realize(&en, &ru, &[])
            .expect("en->ru будет дом"),
        "У собаки будет дом."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will have the houses.", &en)
            .expect("reads en will have houses")
            .realize(&en, &ru, &[])
            .expect("en->ru будут дома"),
        "У собаки будут дома."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog will not have the house.", &en)
            .expect("reads en will not have house")
            .realize(&en, &ru, &[])
            .expect("en->ru не будет дома"),
        "У собаки не будет дома."
    );

    // 4. Pronominal possessors including Russian prepositional `н-` epenthesis
    //    (`у него`, `у неё`, `у них`) and counted genitive negation.
    assert_eq!(
        SentenceAnalysis::read("I have the book.", &en)
            .expect("reads en I have book")
            .realize(&en, &ru, &[])
            .expect("en->ru у меня есть книга"),
        "У меня есть книга."
    );
    assert_eq!(
        SentenceAnalysis::read("He has the house.", &en)
            .expect("reads en He has house")
            .realize(&en, &ru, &[])
            .expect("en->ru у него есть дом"),
        "У него есть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("She does not have the book.", &en)
            .expect("reads en She does not have book")
            .realize(&en, &ru, &[])
            .expect("en->ru у неё нет книги"),
        "У неё нет книги."
    );
    assert_eq!(
        SentenceAnalysis::read("They have the house.", &en)
            .expect("reads en They have house")
            .realize(&en, &ru, &[])
            .expect("en->ru у них есть дом"),
        "У них есть дом."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog does not have five houses.", &en)
            .expect("reads en does not have five houses")
            .realize(&en, &ru, &[])
            .expect("en->ru нет пяти домов"),
        "У собаки нет пяти домов."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog does not have two houses.", &en)
            .expect("reads en does not have two houses")
            .realize(&en, &ru, &[])
            .expect("en->ru нет двух домов"),
        "У собаки нет двух домов."
    );

    // 5. One Russian analysis lowers to multiple non-Russian targets + round-trips to RU.
    let ru_aff =
        SentenceAnalysis::read("У собаки есть дом.", &ru).expect("reads ru У собаки есть дом.");
    assert_eq!(
        ru_aff.realize(&ru, &ru, &[]).expect("ru->ru round-trip"),
        "У собаки есть дом."
    );
    assert_eq!(
        ru_aff.realize(&ru, &en, &[]).expect("ru->en"),
        "Dog has house."
    );
    assert_eq!(
        ru_aff.realize(&ru, &de, &[]).expect("ru->de"),
        "Hund hat Haus."
    );
    assert_eq!(
        ru_aff.realize(&ru, &fr, &[]).expect("ru->fr"),
        "Chien a maison."
    );
    assert_eq!(
        ru_aff.realize(&ru, &es, &[]).expect("ru->es"),
        "Perro tiene casa."
    );
    assert_eq!(
        ru_aff.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Hundo havas domon."
    );

    let ru_neg =
        SentenceAnalysis::read("У собаки нет дома.", &ru).expect("reads ru У собаки нет дома.");
    assert_eq!(
        ru_neg
            .realize(&ru, &ru, &[])
            .expect("ru->ru neg round-trip"),
        "У собаки нет дома."
    );
    assert_eq!(
        ru_neg.realize(&ru, &en, &[]).expect("ru->en neg"),
        "Dog does not have house."
    );
    assert_eq!(
        ru_neg.realize(&ru, &de, &[]).expect("ru->de neg"),
        "Hund hat Haus nicht."
    );
    assert_eq!(
        ru_neg.realize(&ru, &fr, &[]).expect("ru->fr neg"),
        "Chien n'a pas maison."
    );

    assert_eq!(
        SentenceAnalysis::read("У ребёнка была книга.", &ru)
            .expect("reads ru past aff")
            .realize(&ru, &en, &[])
            .expect("ru->en past aff"),
        "Child had book."
    );
    assert_eq!(
        SentenceAnalysis::read("У ребёнка не было книги.", &ru)
            .expect("reads ru past neg")
            .realize(&ru, &en, &[])
            .expect("ru->en past neg"),
        "Child did not have book."
    );
    assert_eq!(
        SentenceAnalysis::read("У него есть дом.", &ru)
            .expect("reads ru у него")
            .realize(&ru, &en, &[])
            .expect("ru->en у него"),
        "He has house."
    );
    assert_eq!(
        SentenceAnalysis::read("У меня нет книги.", &ru)
            .expect("reads ru у меня нет")
            .realize(&ru, &en, &[])
            .expect("ru->en у меня нет"),
        "I do not have book."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund hat das Haus.", &de)
            .expect("reads de hat")
            .realize(&de, &ru, &[])
            .expect("de->ru у собаки есть дом"),
        "У собаки есть дом."
    );

    // 6. Perfect-aspect `have`/`haben`/`avoir` auxiliaries stay disambiguated from lexical possession.
    assert_eq!(
        SentenceAnalysis::read("The dog has seen the house.", &en)
            .expect("reads en perfect")
            .realize(&en, &de, &[])
            .expect("en->de perfect"),
        "Der Hund hat das Haus gesehen."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund hat das Haus gesehen.", &de)
            .expect("reads de perfect")
            .realize(&de, &en, &[])
            .expect("de->en perfect"),
        "The dog has seen the house."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien a vu la maison.", &fr)
            .expect("reads fr perfect")
            .realize(&fr, &en, &[])
            .expect("fr->en perfect"),
        "The dog has seen the house."
    );

    // 7. Ungrammatical Russian possession forms are honestly refused.
    assert!(
        SentenceAnalysis::read("У собака есть дом.", &ru).is_err(),
        "`у` must reject nominative `собака`"
    );
    assert!(
        SentenceAnalysis::read("У собаки нет дом.", &ru).is_err(),
        "`нет` must require genitive `дома`, rejecting `дом`"
    );
    assert!(
        SentenceAnalysis::read("У ребёнка есть книгу.", &ru).is_err(),
        "affirmative `есть` must require nominative `книга`, rejecting accusative `книгу`"
    );
    assert!(
        SentenceAnalysis::read("У ребёнка был книга.", &ru).is_err(),
        "affirmative past `был` must agree in gender with feminine `книга`"
    );
    assert!(
        SentenceAnalysis::read("У его есть дом.", &ru).is_err(),
        "Russian 3sg pronoun after `у` must require `него`, rejecting `его`"
    );
    assert!(
        SentenceAnalysis::read("У собаки не есть дом.", &ru).is_err(),
        "Russian negated present possession must require `нет`, rejecting `не есть`"
    );
}

#[test]
fn complement_clauses_and_dative_governing_help_cross_translate_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English `know that <clause>` analysis lowers across all 6 languages
    //    (including Russian comma `, что` and German verb-final `, dass ... sieht`).
    let en_know = SentenceAnalysis::read("The child knows that the dog sees the house.", &en)
        .expect("reads en know that");
    assert_eq!(
        en_know.realize(&en, &en, &[]).expect("en->en know that"),
        "The child knows that the dog sees the house."
    );
    assert_eq!(
        en_know.realize(&en, &ru, &[]).expect("en->ru знает, что"),
        "Ребёнок знает, что собака видит дом."
    );
    assert_eq!(
        en_know.realize(&en, &de, &[]).expect("en->de weiß, dass"),
        "Das Kind weiß, dass der Hund das Haus sieht."
    );
    assert_eq!(
        en_know.realize(&en, &fr, &[]).expect("en->fr sait que"),
        "L'enfant sait que le chien voit la maison."
    );
    assert_eq!(
        en_know.realize(&en, &es, &[]).expect("en->es sabe que"),
        "El niño sabe que el perro ve la casa."
    );
    assert_eq!(
        en_know.realize(&en, &eo, &[]).expect("en->eo scias ke"),
        "La infano scias ke la hundo vidas la domon."
    );

    // 2. Copular complement clause (`think that the house is big`).
    let en_think = SentenceAnalysis::read("The dog thinks that the house is big.", &en)
        .expect("reads en think that");
    assert_eq!(
        en_think.realize(&en, &ru, &[]).expect("en->ru думает, что"),
        "Собака думает, что дом большой."
    );
    assert_eq!(
        en_think.realize(&en, &de, &[]).expect("en->de denkt, dass"),
        "Der Hund denkt, dass das Haus groß ist."
    );
    assert_eq!(
        en_think.realize(&en, &fr, &[]).expect("en->fr pense que"),
        "Le chien pense que la maison est grande."
    );
    assert_eq!(
        en_think.realize(&en, &es, &[]).expect("en->es piensa que"),
        "El perro piensa que la casa es grande."
    );
    assert_eq!(
        en_think.realize(&en, &eo, &[]).expect("en->eo pensas ke"),
        "La hundo pensas ke la domo estas granda."
    );

    // 3. Reverse parsing of `Ccomp` from RU, German verb-final (`dass ... sieht` / `dass ... ist`), FR, ES, EO.
    assert_eq!(
        SentenceAnalysis::read("Ребёнок знает, что собака видит дом.", &ru)
            .expect("reads ru знает, что")
            .realize(&ru, &en, &[])
            .expect("ru->en know that"),
        "Child knows that dog sees house."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Kind weiß, dass der Hund das Haus sieht.", &de)
            .expect("reads de weiß, dass")
            .realize(&de, &en, &[])
            .expect("de->en know that"),
        "The child knows that the dog sees the house."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund denkt, dass das Haus groß ist.", &de)
            .expect("reads de denkt, dass ... ist")
            .realize(&de, &en, &[])
            .expect("de->en think that"),
        "The dog thinks that the house is big."
    );
    assert_eq!(
        SentenceAnalysis::read("L'enfant sait que le chien voit la maison.", &fr)
            .expect("reads fr sait que")
            .realize(&fr, &en, &[])
            .expect("fr->en know that"),
        "The child knows that the dog sees the house."
    );
    assert_eq!(
        SentenceAnalysis::read("El niño sabe que el perro ve la casa.", &es)
            .expect("reads es sabe que")
            .realize(&es, &en, &[])
            .expect("es->en know that"),
        "The child knows that the dog sees the house."
    );
    assert_eq!(
        SentenceAnalysis::read("La infano scias ke la hundo vidas la domon.", &eo)
            .expect("reads eo scias ke")
            .realize(&eo, &en, &[])
            .expect("eo->en know that"),
        "The child knows that the dog sees the house."
    );

    // 4. Cross-lingual dative-governing `help` (`помогать + Dat` in RU, `helfen + Dat` in DE,
    //    direct object in EN/FR/ES/EO).
    let en_help =
        SentenceAnalysis::read("The child helps the dog.", &en).expect("reads en child helps dog");
    assert_eq!(
        en_help
            .realize(&en, &ru, &[])
            .expect("en->ru помогает собаке"),
        "Ребёнок помогает собаке."
    );
    assert_eq!(
        en_help
            .realize(&en, &de, &[])
            .expect("en->de hilft dem Hund"),
        "Das Kind hilft dem Hund."
    );
    assert_eq!(
        en_help
            .realize(&en, &fr, &[])
            .expect("en->fr aide le chien"),
        "L'enfant aide le chien."
    );
    assert_eq!(
        en_help
            .realize(&en, &es, &[])
            .expect("en->es ayuda el perro"),
        "El niño ayuda el perro."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog helps the child.", &en)
            .expect("reads en dog helps child")
            .realize(&en, &es, &[])
            .expect("en->es ayuda al niño"),
        "El perro ayuda al niño."
    );
    assert_eq!(
        en_help.realize(&en, &eo, &[]).expect("en->eo helpas"),
        "La infano helpas la hundon."
    );
    assert_eq!(
        SentenceAnalysis::read("The child helps two dogs.", &en)
            .expect("reads en helps two dogs")
            .realize(&en, &ru, &[])
            .expect("en->ru помогает двум собакам"),
        "Ребёнок помогает двум собакам."
    );

    assert_eq!(
        SentenceAnalysis::read("Ребёнок помогает собаке.", &ru)
            .expect("reads ru помогает собаке")
            .realize(&ru, &de, &[])
            .expect("ru->de hilft Hund"),
        "Kind hilft Hund."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Kind hilft dem Hund.", &de)
            .expect("reads de hilft dem Hund")
            .realize(&de, &en, &[])
            .expect("de->en helps dog"),
        "The child helps the dog."
    );
    assert!(
        SentenceAnalysis::read("Ребёнок помогает собаку.", &ru).is_err(),
        "Russian `помогать` must reject accusative `собаку` and require dative `собаке`"
    );
    assert!(
        SentenceAnalysis::read("Das Kind hilft den Hund.", &de).is_err(),
        "German `helfen` must reject accusative `den Hund` and require dative `dem Hund`"
    );
}

#[test]
fn wave14_world_languages_bring_builtin_profiles_to_140() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 140,
        "expected at least 140 built-in languages, got {}",
        languages.len()
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Asturian (ast) — Ibero-Romance SVO with `el`/`la`, `ye`, `nun`.
        (
            "ast",
            "The house is big.",
            "La casa ye grande.",
            "The house is big.",
        ),
        (
            "ast",
            "The house is not big.",
            "La casa nun ye grande.",
            "The house is not big.",
        ),
        (
            "ast",
            "The dog sees the house.",
            "El perru ve la casa.",
            "The dog sees the house.",
        ),
        // Upper Sorbian (hsb) — West Slavic SVO with `je`/`njeje` and accusative.
        (
            "hsb",
            "The house is big.",
            "Chěža je wulka.",
            "House is big.",
        ),
        (
            "hsb",
            "The house is not big.",
            "Chěža njeje wulka.",
            "House is not big.",
        ),
        (
            "hsb",
            "The dog sees the house.",
            "Pos widźi chěžu.",
            "Dog sees house.",
        ),
        // Tetum (tet) — Austronesian SVO with bare predicates & `la`.
        ("tet", "The house is big.", "Uma boot.", "House is big."),
        (
            "tet",
            "The house is not big.",
            "Uma la boot.",
            "House is not big.",
        ),
        (
            "tet",
            "The dog sees the house.",
            "Asu haree uma.",
            "Dog sees house.",
        ),
        // Bemba (bem) — Bantu SVO with noun-class concord & `te`.
        (
            "bem",
            "The house is big.",
            "Iŋanda ikalamba.",
            "House is big.",
        ),
        (
            "bem",
            "The house is not big.",
            "Iŋanda te ikalamba.",
            "House is not big.",
        ),
        (
            "bem",
            "The dog sees the house.",
            "Imbwa imona iŋanda.",
            "Dog sees house.",
        ),
        (
            "bem",
            "The child reads the book.",
            "Umwana abelenga icitabo.",
            "Child reads book.",
        ),
        // Tumbuka (tum) — Bantu SVO with noun-class concord & post-predicate `yayi`.
        (
            "tum",
            "The house is big.",
            "Nyumba njikuru.",
            "House is big.",
        ),
        (
            "tum",
            "The house is not big.",
            "Nyumba njikuru yayi.",
            "House is not big.",
        ),
        (
            "tum",
            "The dog sees the house.",
            "Ntcheŵe yikuwona nyumba.",
            "Dog sees house.",
        ),
        (
            "tum",
            "The child reads the book.",
            "Mwana wakuŵazga buku.",
            "Child reads book.",
        ),
        // Uyghur (ug) — Turkic Arabic-script SOV with `-نى`, `ئەمەس`, synthetic verbal negation.
        ("ug", "The house is big.", "ئۆي چوڭ.", "House is big."),
        (
            "ug",
            "The house is not big.",
            "ئۆي چوڭ ئەمەس.",
            "House is not big.",
        ),
        (
            "ug",
            "The dog sees the house.",
            "ئىت ئۆينى كۆرىدۇ.",
            "Dog sees house.",
        ),
        (
            "ug",
            "The dog does not see the house.",
            "ئىت ئۆينى كۆرمەيدۇ.",
            "Dog does not see house.",
        ),
        // Chechen (ce) — Nakh-Dagestanian Cyrillic SOV with `ду`/`дац`, dative `га`, ergative `деша`.
        ("ce", "The house is big.", "Цӏа доккха ду.", "House is big."),
        (
            "ce",
            "The house is not big.",
            "Цӏа доккха дац.",
            "House is not big.",
        ),
        (
            "ce",
            "The dog sees the house.",
            "Жӏаьлина цӏа го.",
            "Dog sees house.",
        ),
        (
            "ce",
            "The child reads the book.",
            "Беро книга йоьшу.",
            "Child reads book.",
        ),
        // Abkhaz (ab) — Northwest Caucasian Cyrillic SOV with synthetic stative & verbal negation.
        ("ab", "The house is big.", "Аҩны дууп.", "House is big."),
        (
            "ab",
            "The house is not big.",
            "Аҩны дуӡам.",
            "House is not big.",
        ),
        (
            "ab",
            "The dog sees the house.",
            "Ала аҩны абоит.",
            "Dog sees house.",
        ),
        (
            "ab",
            "The dog does not see the house.",
            "Ала аҩны абом.",
            "Dog does not see house.",
        ),
        // Tuvan (tyv) — Siberian Turkic Cyrillic SOV with `-ны`, `эвес`, synthetic verbal negation.
        ("tyv", "The house is big.", "Бажың улуг.", "House is big."),
        (
            "tyv",
            "The house is not big.",
            "Бажың улуг эвес.",
            "House is not big.",
        ),
        (
            "tyv",
            "The dog sees the house.",
            "Ыт бажыңны көөр.",
            "Dog sees house.",
        ),
        (
            "tyv",
            "The dog does not see the house.",
            "Ыт бажыңны көрбес.",
            "Dog does not see house.",
        ),
        // Erzya (myv) — Mordvinic Uralic Cyrillic SVO with suffixal definite declension & `аволь`.
        (
            "myv",
            "The house is big.",
            "Кудось покш.",
            "The house is big.",
        ),
        (
            "myv",
            "The house is not big.",
            "Кудось аволь покш.",
            "The house is not big.",
        ),
        (
            "myv",
            "The dog sees the house.",
            "Кискась неи кудонть.",
            "The dog sees the house.",
        ),
        (
            "myv",
            "The child reads the book.",
            "Эйкакшось ловны книганть.",
            "The child reads the book.",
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

    // Lexical & script detection across all 10 Wave-14 languages (140 built-ins!).
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("El perru ve la casa.", "ast"),
        ("Chěža njeje wulka.", "hsb"),
        ("Asu haree uma.", "tet"),
        ("Imbwa imona iŋanda.", "bem"),
        ("Ntcheŵe yikuwona nyumba.", "tum"),
        ("ئىت ئۆينى كۆرىدۇ.", "ug"),
        ("Жӏаьлина цӏа го.", "ce"),
        ("Ала аҩны абоит.", "ab"),
        ("Ыт бажыңны көөр.", "tyv"),
        ("Кискась неи кудонть.", "myv"),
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

#[test]
fn review_fixes_possession_nested_ccomp_dative_modal_and_bantu_class() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let bem = tag("bem");
    let tum = tag("tum");

    // 1. Locative `у` on an oblique (`Собака видит ребёнка у дома.`) must not
    //    be silently dropped when translating out of Russian.
    let ru_loc_u = SentenceAnalysis::read("Собака видит ребёнка у дома.", &ru)
        .expect("reads ru Собака видит ребёнка у дома.");
    assert_eq!(
        ru_loc_u
            .realize(&ru, &ru, &[])
            .expect("ru->ru preserves locative у"),
        "Собака видит ребёнка у дома."
    );
    assert!(
        ru_loc_u.realize(&ru, &en, &[]).is_err(),
        "locative `у дома` must refuse translation into English rather than silently dropping `у`"
    );

    // 2. Nested German `dass` complements attach the inner clause to the inner
    //    verb (`denkt`), not to the outer matrix verb (`weiß`).
    let de_nested = SentenceAnalysis::read(
        "Das Kind weiß, dass der Hund denkt, dass das Haus groß ist.",
        &de,
    )
    .expect("reads nested German dass clauses");
    let weiss_idx = de_nested
        .analysis
        .words
        .iter()
        .position(|w| w.lemma.as_deref() == Some("wissen"))
        .expect("wissen node");
    let denkt_idx = de_nested
        .analysis
        .words
        .iter()
        .position(|w| w.lemma.as_deref() == Some("denken"))
        .expect("denken node");
    let gross_idx = de_nested
        .analysis
        .words
        .iter()
        .position(|w| w.lemma.as_deref() == Some("groß"))
        .expect("groß node");
    assert_eq!(de_nested.analysis.words[denkt_idx].head, Some(weiss_idx));
    assert_eq!(
        de_nested.analysis.words[denkt_idx].relation.relation,
        uast_core::UniversalRelation::Ccomp
    );
    assert_eq!(de_nested.analysis.words[gross_idx].head, Some(denkt_idx));
    assert_eq!(
        de_nested.analysis.words[gross_idx].relation.relation,
        uast_core::UniversalRelation::Ccomp
    );
    assert_eq!(
        de_nested
            .realize(&de, &en, &[])
            .expect("de->en nested dass"),
        "The child knows that the dog thinks that the house is big."
    );
    assert_eq!(
        de_nested
            .realize(&de, &ru, &[])
            .expect("de->ru nested dass"),
        "Ребёнок знает, что собака думает, что дом большой."
    );

    // 3. Controlled / modal infinitival possession uses Russian `иметь` + Acc
    //    (`Ребёнок хочет иметь книгу.`), never malformed `*хочет быть книга`.
    let en_want_have = SentenceAnalysis::read("The child wants to have the book.", &en)
        .expect("reads en wants to have");
    assert_eq!(
        en_want_have
            .realize(&en, &ru, &[])
            .expect("en->ru wants to have -> иметь книгу"),
        "Ребёнок хочет иметь книгу."
    );
    assert_eq!(
        SentenceAnalysis::read("Ребёнок хочет иметь книгу.", &ru)
            .expect("reads ru хочет иметь книгу")
            .realize(&ru, &en, &[])
            .expect("ru->en хочет иметь книгу"),
        "Child wants to have book."
    );
    assert_eq!(
        SentenceAnalysis::read("The child can have the book.", &en)
            .expect("reads en can have")
            .realize(&en, &ru, &[])
            .expect("en->ru can have -> может иметь книгу"),
        "Ребёнок может иметь книгу."
    );

    // 4. Russian affirmative possession counts (`два ребёнка`, `будут пять домов`).
    assert_eq!(
        SentenceAnalysis::read("У него есть два ребёнка.", &ru)
            .expect("reads ru У него есть два ребёнка.")
            .realize(&ru, &en, &[])
            .expect("ru->en два ребёнка"),
        "He has two children."
    );
    assert_eq!(
        SentenceAnalysis::read("У него есть два ребёнка.", &ru)
            .expect("reads ru У него есть два ребёнка.")
            .realize(&ru, &ru, &[])
            .expect("ru->ru два ребёнка"),
        "У него есть два ребёнка."
    );
    assert_eq!(
        SentenceAnalysis::read("У него будут пять домов.", &ru)
            .expect("reads ru У него будут пять домов.")
            .realize(&ru, &en, &[])
            .expect("ru->en будут пять домов"),
        "He will have five houses."
    );

    // 5. Shared `у` across coordinated possessors (`У собаки и ребёнка есть дом.`).
    assert_eq!(
        SentenceAnalysis::read("У собаки и ребёнка есть дом.", &ru)
            .expect("reads ru coordinated possessors")
            .realize(&ru, &en, &[])
            .expect("ru->en coordinated possessors"),
        "Dog and child have house."
    );

    // 6. Russian possession completes full clause tail (coordination & `почему`).
    assert_eq!(
        SentenceAnalysis::read("У ребёнка есть книга, но собака видит дом.", &ru)
            .expect("reads ru possession + coordination")
            .realize(&ru, &en, &[])
            .expect("ru->en possession + coordination"),
        "Child has book, but dog sees house."
    );
    assert_eq!(
        SentenceAnalysis::read("Почему у него есть дом?", &ru)
            .expect("reads ru Почему у него есть дом?")
            .realize(&ru, &en, &[])
            .expect("ru->en Почему у него есть дом?"),
        "Why does he have house?"
    );

    // 7. German modal clauses accept dative `helfen` (`Das Kind kann dem Hund helfen.`).
    assert_eq!(
        SentenceAnalysis::read("Das Kind kann dem Hund helfen.", &de)
            .expect("reads de kann dem Hund helfen")
            .realize(&de, &en, &[])
            .expect("de->en kann dem Hund helfen"),
        "The child can help the dog."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Kind kann dem Hund helfen.", &de)
            .expect("reads de kann dem Hund helfen")
            .realize(&de, &ru, &[])
            .expect("de->ru kann dem Hund helfen"),
        "Ребёнок может помогать собаке."
    );

    // 8. Cross-Bantu translation derives target lexical `NounClass` rather than
    //    restoring the source noun's class (`bem` Bantu7 `icitabo` <-> `tum` Bantu5 `buku`).
    assert_eq!(
        SentenceAnalysis::read("Umwana abelenga icitabo.", &bem)
            .expect("reads bem Umwana abelenga icitabo.")
            .realize(&bem, &tum, &[])
            .expect("bem->tum Umwana abelenga icitabo."),
        "Mwana wakuŵazga buku."
    );
    assert_eq!(
        SentenceAnalysis::read("Mwana wakuŵazga buku.", &tum)
            .expect("reads tum Mwana wakuŵazga buku.")
            .realize(&tum, &bem, &[])
            .expect("tum->bem Mwana wakuŵazga buku."),
        "Umwana abelenga icitabo."
    );
}
