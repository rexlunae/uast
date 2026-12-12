use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn indirect_polar_questions_bridge_russian_wackernagel_li_across_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let eo = tag("eo");

    // 1. One English indirect polar question analysis lowers across EN/RU/DE/EO
    //    (Russian fronted verb + Wackernagel `ли`, German verb-final `ob`, Esperanto `ĉu`).
    let en_ask = SentenceAnalysis::read("The child asks whether the dog sees the house.", &en)
        .expect("reads en ask whether");
    assert_eq!(
        en_ask.realize(&en, &en, &[]).expect("en->en ask whether"),
        "The child asks whether the dog sees the house."
    );
    assert_eq!(
        en_ask.realize(&en, &ru, &[]).expect("en->ru видит ли"),
        "Ребёнок спрашивает, видит ли собака дом."
    );
    assert_eq!(
        en_ask.realize(&en, &de, &[]).expect("en->de ob ... sieht"),
        "Das Kind fragt, ob der Hund das Haus sieht."
    );
    assert_eq!(
        en_ask.realize(&en, &eo, &[]).expect("en->eo ĉu"),
        "La infano demandas ĉu la hundo vidas la domon."
    );

    // 2. Copular adjectival indirect polar questions (present bare & past `был ли`).
    let en_ask_adj = SentenceAnalysis::read("The child asks whether the house is big.", &en)
        .expect("reads en ask whether adj");
    assert_eq!(
        en_ask_adj
            .realize(&en, &ru, &[])
            .expect("en->ru большой ли дом"),
        "Ребёнок спрашивает, большой ли дом."
    );
    assert_eq!(
        en_ask_adj
            .realize(&en, &de, &[])
            .expect("en->de ob das Haus groß ist"),
        "Das Kind fragt, ob das Haus groß ist."
    );
    assert_eq!(
        en_ask_adj
            .realize(&en, &eo, &[])
            .expect("en->eo ĉu la domo estas granda"),
        "La infano demandas ĉu la domo estas granda."
    );

    assert_eq!(
        SentenceAnalysis::read("The child asks whether the house was big.", &en)
            .expect("reads en ask whether past")
            .realize(&en, &ru, &[])
            .expect("en->ru был ли дом большой"),
        "Ребёнок спрашивает, был ли дом большой."
    );

    // 3. Reverse parsing of Russian Wackernagel `ли` (verbal, bare adj, past copular, negated)
    //    and German verb-final `ob` + Esperanto `ĉu`.
    let ru_li = SentenceAnalysis::read("Ребёнок спрашивает, видит ли собака дом.", &ru)
        .expect("reads ru видит ли");
    assert_eq!(
        ru_li.realize(&ru, &ru, &[]).expect("ru->ru round-trip"),
        "Ребёнок спрашивает, видит ли собака дом."
    );
    assert_eq!(
        ru_li.realize(&ru, &en, &[]).expect("ru->en"),
        "Child asks whether dog sees house."
    );
    assert_eq!(
        ru_li.realize(&ru, &de, &[]).expect("ru->de"),
        "Kind fragt, ob Hund Haus sieht."
    );
    assert_eq!(
        ru_li.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Infano demandas ĉu hundo vidas domon."
    );

    assert_eq!(
        SentenceAnalysis::read("Ребёнок спрашивает, большой ли дом.", &ru)
            .expect("reads ru большой ли дом")
            .realize(&ru, &en, &[])
            .expect("ru->en adj ли"),
        "Child asks whether house is big."
    );
    assert_eq!(
        SentenceAnalysis::read("Ребёнок спрашивает, был ли дом большой.", &ru)
            .expect("reads ru был ли дом большой")
            .realize(&ru, &en, &[])
            .expect("ru->en past cop ли"),
        "Child asks whether house was big."
    );
    assert_eq!(
        SentenceAnalysis::read("Ребёнок знает, не видит ли собака дом.", &ru)
            .expect("reads ru negated ли")
            .realize(&ru, &en, &[])
            .expect("ru->en negated ли"),
        "Child knows whether dog does not see house."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Kind fragt, ob der Hund das Haus sieht.", &de)
            .expect("reads de fragt, ob")
            .realize(&de, &ru, &[])
            .expect("de->ru видит ли"),
        "Ребёнок спрашивает, видит ли собака дом."
    );
    assert_eq!(
        SentenceAnalysis::read("La infano demandas ĉu la hundo vidas la domon.", &eo)
            .expect("reads eo demandas ĉu")
            .realize(&eo, &en, &[])
            .expect("eo->en"),
        "The child asks whether the dog sees the house."
    );
}

#[test]
fn russian_dative_experiencer_psych_verb_like_cross_translates_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let eo = tag("eo");

    // 1. One English `like` analysis lowers across RU (`нравиться` + Dat exp + Nom stim),
    //    DE (`mögen`), FR (`aimer`), EO (`ŝati`).
    let en_like = SentenceAnalysis::read("The child likes the book.", &en)
        .expect("reads en child likes book");
    assert_eq!(
        en_like
            .realize(&en, &ru, &[])
            .expect("en->ru Ребёнку нравится книга"),
        "Ребёнку нравится книга."
    );
    assert_eq!(
        en_like.realize(&en, &de, &[]).expect("en->de mag"),
        "Das Kind mag das Buch."
    );
    assert_eq!(
        en_like.realize(&en, &fr, &[]).expect("en->fr aime"),
        "L'enfant aime le livre."
    );
    assert_eq!(
        en_like.realize(&en, &eo, &[]).expect("en->eo ŝatas"),
        "La infano ŝatas la libron."
    );

    // 2. Stimulus-driven agreement in Russian (`нравятся книги`, `нравился дом`,
    //    `нравилась книга`, negated `не нравится`, pronominal `Мне нравится`).
    assert_eq!(
        SentenceAnalysis::read("I like the books.", &en)
            .expect("reads en I like books")
            .realize(&en, &ru, &[])
            .expect("en->ru Мне нравятся книги"),
        "Мне нравятся книги."
    );
    assert_eq!(
        SentenceAnalysis::read("The child does not like the book.", &en)
            .expect("reads en does not like")
            .realize(&en, &ru, &[])
            .expect("en->ru не нравится"),
        "Ребёнку не нравится книга."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog liked the house.", &en)
            .expect("reads en dog liked house")
            .realize(&en, &ru, &[])
            .expect("en->ru нравился дом"),
        "Собаке нравился дом."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog liked the book.", &en)
            .expect("reads en dog liked book")
            .realize(&en, &ru, &[])
            .expect("en->ru нравилась книга"),
        "Собаке нравилась книга."
    );

    // 3. One Russian analysis lowers to multiple targets + round-trips to RU.
    let ru_like =
        SentenceAnalysis::read("Ребёнку нравится книга.", &ru).expect("reads ru нравится");
    assert_eq!(
        ru_like.realize(&ru, &ru, &[]).expect("ru->ru round-trip"),
        "Ребёнку нравится книга."
    );
    assert_eq!(
        ru_like.realize(&ru, &en, &[]).expect("ru->en"),
        "Child likes book."
    );
    assert_eq!(
        ru_like.realize(&ru, &de, &[]).expect("ru->de"),
        "Kind mag Buch."
    );
    assert_eq!(
        ru_like.realize(&ru, &fr, &[]).expect("ru->fr"),
        "Enfant aime livre."
    );
    assert_eq!(
        ru_like.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Infano ŝatas libron."
    );
    assert_eq!(
        SentenceAnalysis::read("Мне нравятся книги.", &ru)
            .expect("reads ru Мне нравятся книги")
            .realize(&ru, &en, &[])
            .expect("ru->en I like books"),
        "I like books."
    );
    assert_eq!(
        SentenceAnalysis::read("Собаке нравилась книга.", &ru)
            .expect("reads ru past fem")
            .realize(&ru, &en, &[])
            .expect("ru->en dog liked book"),
        "Dog liked book."
    );

    // 4. Ungrammatical case / agreement on Russian `нравиться` is honestly rejected.
    assert!(
        SentenceAnalysis::read("Ребёнок нравится книгу.", &ru).is_err(),
        "Russian `нравиться` must reject nominative experiencer + accusative stimulus"
    );
    assert!(
        SentenceAnalysis::read("Ребёнку нравятся книга.", &ru).is_err(),
        "Russian plural `нравятся` must reject singular stimulus `книга`"
    );
    assert!(
        SentenceAnalysis::read("Собаке нравился книга.", &ru).is_err(),
        "Russian masculine `нравился` must reject feminine stimulus `книга`"
    );
}

#[test]
fn wave15_world_languages_bring_builtin_profiles_to_150() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert_eq!(languages.len(), 150, "expected 150 built-in languages");

    let cases: &[(&str, &str, &str, &str)] = &[
        // Aragonese (an) — Ibero-Romance SVO with `o`/`a`, `ye`, `no`.
        (
            "an",
            "The house is big.",
            "A casa ye gran.",
            "The house is big.",
        ),
        (
            "an",
            "The house is not big.",
            "A casa no ye gran.",
            "The house is not big.",
        ),
        (
            "an",
            "The dog sees the house.",
            "O can veye a casa.",
            "The dog sees the house.",
        ),
        // Sicilian (scn) — Italo-Dalmatian Romance SVO with `u`/`a`, `è`, `nun`.
        (
            "scn",
            "The house is big.",
            "A casa è granni.",
            "The house is big.",
        ),
        (
            "scn",
            "The house is not big.",
            "A casa nun è granni.",
            "The house is not big.",
        ),
        (
            "scn",
            "The dog sees the house.",
            "U cani vidi a casa.",
            "The dog sees the house.",
        ),
        // Lower Sorbian (dsb) — West Slavic SVO with `jo`/`njejo` and accusative.
        (
            "dsb",
            "The house is big.",
            "Wjaža jo wjelika.",
            "House is big.",
        ),
        (
            "dsb",
            "The house is not big.",
            "Wjaža njejo wjelika.",
            "House is not big.",
        ),
        (
            "dsb",
            "The dog sees the house.",
            "Pjas wiźi wjažu.",
            "Dog sees house.",
        ),
        // Kashubian (csb) — West Slavic SVO with `je`, `nie`, accusative `ksążkã`.
        (
            "csb",
            "The house is big.",
            "Chëcz je wiôlgô.",
            "House is big.",
        ),
        (
            "csb",
            "The house is not big.",
            "Chëcz nie je wiôlgô.",
            "House is not big.",
        ),
        (
            "csb",
            "The child reads the book.",
            "Dzecko czëtô ksążkã.",
            "Child reads book.",
        ),
        // Karelian (krl) — Finnic Uralic SVO with `on` / connegative `ei ole`.
        (
            "krl",
            "The house is big.",
            "Kodi on suuri.",
            "House is big.",
        ),
        (
            "krl",
            "The house is not big.",
            "Kodi ei ole suuri.",
            "House is not big.",
        ),
        (
            "krl",
            "The dog sees the house.",
            "Koiru nägöy kodii.",
            "Dog sees house.",
        ),
        // Moksha (mdf) — Mordvinic Uralic Cyrillic SVO with suffixal definite declension.
        (
            "mdf",
            "The house is big.",
            "Кудсь оцю.",
            "The house is big.",
        ),
        (
            "mdf",
            "The house is not big.",
            "Кудсь аф оцю.",
            "The house is not big.",
        ),
        (
            "mdf",
            "The dog sees the house.",
            "Пинесь няйсы кудть.",
            "The dog sees the house.",
        ),
        // Kalmyk (xal) — Mongolic Cyrillic SOV with bare predicates & `биш`.
        ("xal", "The house is big.", "Гер ик.", "House is big."),
        (
            "xal",
            "The house is not big.",
            "Гер ик биш.",
            "House is not big.",
        ),
        (
            "xal",
            "The dog sees the house.",
            "Ноха гер үзнә.",
            "Dog sees house.",
        ),
        // Southern Altai (alt) — Turkic Cyrillic SOV with `эмес` & synthetic verbal negation.
        ("alt", "The house is big.", "Тура јаан.", "House is big."),
        (
            "alt",
            "The house is not big.",
            "Тура јаан эмес.",
            "House is not big.",
        ),
        (
            "alt",
            "The dog sees the house.",
            "Ийт тураны кӧрӧт.",
            "Dog sees house.",
        ),
        (
            "alt",
            "The dog does not see the house.",
            "Ийт тураны кӧрбӧйт.",
            "Dog does not see house.",
        ),
        // Sango (sg) — Ubangian Niger-Congo SVO with copula `ayeke` & clause-final `pepe`.
        ("sg", "The house is big.", "Da ayeke kota.", "House is big."),
        (
            "sg",
            "The house is not big.",
            "Da ayeke kota pepe.",
            "House is not big.",
        ),
        (
            "sg",
            "The dog sees the house.",
            "Mbo abaa da.",
            "Dog sees house.",
        ),
        // Waray (war) — Philippine Austronesian VSO with `an`/`han` markers & `diri`.
        (
            "war",
            "The house is big.",
            "Dako an balay.",
            "The house is big.",
        ),
        (
            "war",
            "The house is not big.",
            "Diri dako an balay.",
            "The house is not big.",
        ),
        (
            "war",
            "The dog sees the house.",
            "Nakakita an ayam han balay.",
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

    // Lexical & script detection across all 10 Wave-15 languages (150 built-ins!).
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("O can veye a casa.", "an"),
        ("U cani vidi a casa.", "scn"),
        ("Wjaža njejo wjelika.", "dsb"),
        ("Dzecko czëtô ksążkã.", "csb"),
        ("Koiru nägöy kodii.", "krl"),
        ("Пинесь няйсы кудть.", "mdf"),
        ("Ноха гер үзнә.", "xal"),
        ("Ийт тураны кӧрӧт.", "alt"),
        ("Da ayeke kota pepe.", "sg"),
        ("Nakakita an ayam han balay.", "war"),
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
