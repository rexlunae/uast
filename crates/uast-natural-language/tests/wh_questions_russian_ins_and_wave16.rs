use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(s: &str) -> LanguageTag {
    s.parse().expect("valid language tag")
}

#[test]
fn wh_subject_and_object_questions_cross_translate_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Single analysis of a subject `wh`-question lowers to 5 targets without reparsing.
    let en_who_sees =
        SentenceAnalysis::read("Who sees the house?", &en).expect("reads en Who sees the house?");
    assert_eq!(
        en_who_sees.realize(&en, &en, &[]).expect("en->en who sees"),
        "Who sees the house?"
    );
    assert_eq!(
        en_who_sees
            .realize(&en, &ru, &[])
            .expect("en->ru кто видит"),
        "Кто видит дом?"
    );
    assert_eq!(
        en_who_sees
            .realize(&en, &de, &[])
            .expect("en->de wer sieht"),
        "Wer sieht das Haus?"
    );
    assert_eq!(
        en_who_sees.realize(&en, &fr, &[]).expect("en->fr qui voit"),
        "Qui voit la maison?"
    );
    assert_eq!(
        en_who_sees.realize(&en, &es, &[]).expect("en->es quién ve"),
        "Quién ve la casa?"
    );
    assert_eq!(
        en_who_sees
            .realize(&en, &eo, &[])
            .expect("en->eo kiu vidas"),
        "Kiu vidas la domon?"
    );

    // 2. Copular, modal, and negated subject `wh`-questions keep English subject-first
    //    word order (no spurious `do`-support for affirmative subject `wh`, with `do`-support
    //    for negated subject `wh`).
    let en_who_big = SentenceAnalysis::read("Who is big?", &en).expect("reads en Who is big?");
    assert_eq!(en_who_big.realize(&en, &en, &[]).unwrap(), "Who is big?");
    assert_eq!(en_who_big.realize(&en, &ru, &[]).unwrap(), "Кто большой?");
    assert_eq!(en_who_big.realize(&en, &de, &[]).unwrap(), "Wer ist groß?");
    assert_eq!(en_who_big.realize(&en, &fr, &[]).unwrap(), "Qui est grand?");
    assert_eq!(
        en_who_big.realize(&en, &es, &[]).unwrap(),
        "Quién es grande?"
    );
    assert_eq!(
        en_who_big.realize(&en, &eo, &[]).unwrap(),
        "Kiu estas granda?"
    );

    let en_what_big = SentenceAnalysis::read("What is big?", &en).expect("reads en What is big?");
    assert_eq!(en_what_big.realize(&en, &ru, &[]).unwrap(), "Что большое?");
    assert_eq!(en_what_big.realize(&en, &de, &[]).unwrap(), "Was ist groß?");
    assert_eq!(
        en_what_big.realize(&en, &eo, &[]).unwrap(),
        "Kio estas granda?"
    );

    let en_who_can = SentenceAnalysis::read("Who can see the house?", &en)
        .expect("reads en Who can see the house?");
    assert_eq!(
        en_who_can.realize(&en, &en, &[]).unwrap(),
        "Who can see the house?"
    );
    assert_eq!(
        en_who_can.realize(&en, &ru, &[]).unwrap(),
        "Кто может видеть дом?"
    );
    assert_eq!(
        en_who_can.realize(&en, &de, &[]).unwrap(),
        "Wer kann das Haus sehen?"
    );

    let en_who_neg = SentenceAnalysis::read("Who does not see the house?", &en)
        .expect("reads en Who does not see the house?");
    assert_eq!(
        en_who_neg.realize(&en, &en, &[]).unwrap(),
        "Who does not see the house?"
    );
    assert_eq!(
        en_who_neg.realize(&en, &ru, &[]).unwrap(),
        "Кто не видит дом?"
    );

    // 3. Single analysis of an object `wh`-question (`What does the dog see?`,
    //    `Who does the dog see?`, `What can the dog see?`) lowers to all targets.
    let en_what_sees = SentenceAnalysis::read("What does the dog see?", &en)
        .expect("reads en What does the dog see?");
    assert_eq!(
        en_what_sees.realize(&en, &en, &[]).unwrap(),
        "What does the dog see?"
    );
    assert_eq!(
        en_what_sees.realize(&en, &ru, &[]).unwrap(),
        "Что собака видит?"
    );
    assert_eq!(
        en_what_sees.realize(&en, &de, &[]).unwrap(),
        "Was sieht der Hund?"
    );
    assert_eq!(
        en_what_sees.realize(&en, &fr, &[]).unwrap(),
        "Que voit le chien?"
    );
    assert_eq!(
        en_what_sees.realize(&en, &es, &[]).unwrap(),
        "Qué ve el perro?"
    );
    assert_eq!(
        en_what_sees.realize(&en, &eo, &[]).unwrap(),
        "Kion la hundo vidas?"
    );

    let en_who_obj = SentenceAnalysis::read("Who does the dog see?", &en)
        .expect("reads en Who does the dog see?");
    assert_eq!(
        en_who_obj.realize(&en, &ru, &[]).unwrap(),
        "Кого собака видит?"
    );
    assert_eq!(
        en_who_obj.realize(&en, &de, &[]).unwrap(),
        "Wen sieht der Hund?"
    );
    assert_eq!(
        en_who_obj.realize(&en, &es, &[]).unwrap(),
        "A quién ve el perro?"
    );
    assert_eq!(
        en_who_obj.realize(&en, &eo, &[]).unwrap(),
        "Kiun la hundo vidas?"
    );

    let en_what_can = SentenceAnalysis::read("What can the dog see?", &en)
        .expect("reads en What can the dog see?");
    assert_eq!(
        en_what_can.realize(&en, &en, &[]).unwrap(),
        "What can the dog see?"
    );
    assert_eq!(
        en_what_can.realize(&en, &de, &[]).unwrap(),
        "Was kann der Hund sehen?"
    );

    // 4. Reverse `wh`-question analyses across RU, DE, FR, ES, EO into EN.
    for (src, input, expected_en) in [
        (&ru, "Кто видит дом?", "Who sees house?"),
        (&ru, "Что большое?", "What is big?"),
        (&ru, "Кому нравится книга?", "Who likes book?"),
        (&ru, "У кого есть дом?", "Who has house?"),
        (&ru, "Что видит собака?", "What does dog see?"),
        (&ru, "Что собака видит?", "What does dog see?"),
        (&ru, "Кого видит собака?", "Who does dog see?"),
        (&ru, "Кому помогает ребёнок?", "Who does child help?"),
        (&de, "Wer sieht das Haus?", "Who sees the house?"),
        (&de, "Was sieht der Hund?", "What does the dog see?"),
        (&de, "Wen sieht der Hund?", "Who does the dog see?"),
        (&de, "Wem hilft das Kind?", "Who does the child help?"),
        (&de, "Was kann der Hund sehen?", "What can the dog see?"),
        (&de, "Wem kann das Kind helfen?", "Who can the child help?"),
        (&fr, "Qui voit la maison ?", "Who sees the house?"),
        (&fr, "Que voit le chien ?", "What does the dog see?"),
        (&es, "¿Quién ve la casa?", "Who sees the house?"),
        (&es, "¿Qué ve el perro?", "What does the dog see?"),
        (&es, "¿A quién ve el perro?", "Who does the dog see?"),
        (&eo, "Kiu vidas la domon?", "Who sees the house?"),
        (&eo, "Kion la hundo vidas?", "What does the dog see?"),
        (&eo, "Kiun la hundo vidas?", "Who does the dog see?"),
    ] {
        let out = SentenceAnalysis::read(input, src)
            .unwrap_or_else(|e| panic!("failed to read {src} {input:?}: {e}"))
            .realize(src, &en, &[])
            .unwrap_or_else(|e| panic!("failed {src}->en on {input:?}: {e}"));
        assert_eq!(out, expected_en, "{src}->en on {input:?}");
    }

    // 5. Ungrammatical duplicate object with fronted `wh`-object must be refused.
    assert!(
        SentenceAnalysis::read("What does the dog see the house?", &en).is_err(),
        "fronted `wh` object must reject an explicit duplicate direct object"
    );

    // 6. Review fixes: negative French/Spanish object `wh`-questions keep
    //    negators with the verb, plural verbs disambiguate object `wh`-questions
    //    (`Was sehen die Hunde?`, `Qui voient les chiens?`), French subject `what`
    //    is honestly refused instead of reversed, and Spanish `¿` stays before `Qué`.
    let en_what_neg = SentenceAnalysis::read("What does the dog not see?", &en)
        .expect("reads en What does the dog not see?");
    assert_eq!(
        en_what_neg
            .realize(&en, &fr, &[])
            .expect("en->fr Que ne voit pas le chien?"),
        "Que ne voit pas le chien?"
    );
    assert_eq!(
        en_what_neg
            .realize(&en, &es, &[])
            .expect("en->es Qué no ve el perro?"),
        "Qué no ve el perro?"
    );
    assert_eq!(
        SentenceAnalysis::read("Was sehen die Hunde?", &de)
            .expect("reads de Was sehen die Hunde?")
            .realize(&de, &en, &[])
            .expect("de->en What do the dogs see?"),
        "What do the dogs see?"
    );
    assert_eq!(
        SentenceAnalysis::read("Qui voient les chiens?", &fr)
            .expect("reads fr Qui voient les chiens?")
            .realize(&fr, &en, &[])
            .expect("fr->en Who do the dogs see?"),
        "Who do the dogs see?"
    );
    assert_eq!(
        SentenceAnalysis::read("Что видят собаки?", &ru)
            .expect("reads ru Что видят собаки?")
            .realize(&ru, &en, &[])
            .expect("ru->en What do dogs see?"),
        "What do dogs see?"
    );
    assert!(
        SentenceAnalysis::read("What sees the dog?", &en)
            .expect("reads en What sees the dog?")
            .realize(&en, &fr, &[])
            .is_err(),
        "French must refuse subject `what` (`qu'est-ce qui`) rather than reversing it to `Que voit le chien?`"
    );
    assert_eq!(
        SentenceAnalysis::read("¿Qué ve el perro?", &es)
            .expect("reads es ¿Qué ve el perro?")
            .realize(&es, &es, &[])
            .expect("es->es preserves opening ¿ before Qué"),
        "¿Qué ve el perro?"
    );
}

#[test]
fn russian_instrumental_governing_verb_manage_cross_translates_honestly() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One analysis of `The man manages the house.` lowers to 5 targets,
    //    assigning Russian `Case=Ins` (`домом`) while keeping `Acc` elsewhere.
    let en_manage = SentenceAnalysis::read("The man manages the house.", &en)
        .expect("reads en The man manages the house.");
    assert_eq!(
        en_manage.realize(&en, &ru, &[]).unwrap(),
        "Человек управляет домом."
    );
    assert_eq!(
        en_manage.realize(&en, &de, &[]).unwrap(),
        "Der Mann leitet das Haus."
    );
    assert_eq!(
        en_manage.realize(&en, &fr, &[]).unwrap(),
        "L'homme dirige la maison."
    );
    assert_eq!(
        en_manage.realize(&en, &es, &[]).unwrap(),
        "El hombre dirige la casa."
    );
    assert_eq!(
        en_manage.realize(&en, &eo, &[]).unwrap(),
        "La viro regas la domon."
    );

    // 2. Russian instrumental numerals & `wh`-questions (`двумя домами`, `пятью домами`,
    //    `Кем управляет человек?`, `Чем управляет человек?`).
    assert_eq!(
        SentenceAnalysis::read("The man manages two houses.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .unwrap(),
        "Человек управляет двумя домами."
    );
    assert_eq!(
        SentenceAnalysis::read("The man manages five houses.", &en)
            .unwrap()
            .realize(&en, &ru, &[])
            .unwrap(),
        "Человек управляет пятью домами."
    );
    assert_eq!(
        SentenceAnalysis::read("Человек управляет домом.", &ru)
            .expect("reads ru Человек управляет домом.")
            .realize(&ru, &en, &[])
            .expect("ru->en управляет домом"),
        "Man manages house."
    );
    assert_eq!(
        SentenceAnalysis::read("Человек управляет домом.", &ru)
            .expect("reads ru Человек управляет домом.")
            .realize(&ru, &de, &[])
            .expect("ru->de управляет домом"),
        "Mann leitet Haus."
    );
    assert_eq!(
        SentenceAnalysis::read("Кем управляет человек?", &ru)
            .expect("reads ru Кем управляет человек?")
            .realize(&ru, &en, &[])
            .expect("ru->en Кем управляет человек?"),
        "Who does man manage?"
    );
    assert_eq!(
        SentenceAnalysis::read("Чем управляет человек?", &ru)
            .expect("reads ru Чем управляет человек?")
            .realize(&ru, &en, &[])
            .expect("ru->en Чем управляет человек?"),
        "What does man manage?"
    );
    assert_eq!(
        SentenceAnalysis::read("What does the man manage?", &en)
            .expect("reads en What does the man manage?")
            .realize(&en, &ru, &[])
            .expect("en->ru Чем человек управляет?"),
        "Чем человек управляет?"
    );

    // 3. Russian `управлять` must reject accusative objects (`*дом`, `*собаку`).
    assert!(
        SentenceAnalysis::read("Человек управляет дом.", &ru).is_err(),
        "Russian `управлять` must reject accusative `дом` and require instrumental `домом`"
    );
    assert!(
        SentenceAnalysis::read("Ребёнок управляет собаку.", &ru).is_err(),
        "Russian `управлять` must reject accusative `собаку` and require instrumental `собакой`"
    );
}

#[test]
fn wave16_world_languages_bring_builtin_profiles_to_160() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 160,
        "expected at least 160 built-in languages, got {}",
        languages.len()
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Venetian (vec) — Venetan Romance SVO with `el`/`la`, `xe`, `no`.
        (
            "vec",
            "The house is big.",
            "La casa xe granda.",
            "The house is big.",
        ),
        (
            "vec",
            "The house is not big.",
            "La casa no xe granda.",
            "The house is not big.",
        ),
        (
            "vec",
            "The dog sees the house.",
            "El can vede la casa.",
            "The dog sees the house.",
        ),
        // Walloon (wa) — Oïl Romance SVO with `li`, `est`, post-verbal `nén`.
        (
            "wa",
            "The house is big.",
            "Li måjhon est grande.",
            "The house is big.",
        ),
        (
            "wa",
            "The house is not big.",
            "Li måjhon est nén grande.",
            "The house is not big.",
        ),
        (
            "wa",
            "The dog sees the house.",
            "Li tchén voet li måjhon.",
            "The dog sees the house.",
        ),
        // Silesian (szl) — West Slavic SVO with `je`, `niy`, accusative `chałpã`.
        (
            "szl",
            "The house is big.",
            "Chałpa je wielgŏ.",
            "House is big.",
        ),
        (
            "szl",
            "The house is not big.",
            "Chałpa niy je wielgŏ.",
            "House is not big.",
        ),
        (
            "szl",
            "The dog sees the house.",
            "Pies widzi chałpã.",
            "Dog sees house.",
        ),
        // Rusyn (rue) — East Slavic Cyrillic SVO with `є`, `не`, accusative `хыжу`.
        (
            "rue",
            "The house is big.",
            "Хыжа є велика.",
            "House is big.",
        ),
        (
            "rue",
            "The house is not big.",
            "Хыжа не є велика.",
            "House is not big.",
        ),
        (
            "rue",
            "The dog sees the house.",
            "Пес видить хыжу.",
            "Dog sees house.",
        ),
        // Avar (av) — Nakh-Dagestanian Cyrillic SOV (`буго`/`гьечӏо`, experiencer/ergative).
        (
            "av",
            "The house is big.",
            "Рукъ кӏудияб буго.",
            "House is big.",
        ),
        (
            "av",
            "The house is not big.",
            "Рукъ кӏудияб гьечӏо.",
            "House is not big.",
        ),
        (
            "av",
            "The dog sees the house.",
            "Гьвеялда рукъ бихьула.",
            "Dog sees house.",
        ),
        (
            "av",
            "The child reads the book.",
            "Лъимаца тӏехь цӏалула.",
            "Child reads book.",
        ),
        // Lezghian (lez) — Nakh-Dagestanian Cyrillic SOV (`я`/`туш`, experiencer/ergative).
        (
            "lez",
            "The house is big.",
            "Кӏвал чӏехи я.",
            "House is big.",
        ),
        (
            "lez",
            "The house is not big.",
            "Кӏвал чӏехи туш.",
            "House is not big.",
        ),
        (
            "lez",
            "The dog sees the house.",
            "Кицӏиз кӏвал аквазва.",
            "Dog sees house.",
        ),
        (
            "lez",
            "The child reads the book.",
            "Аялди ктаб кӏелзава.",
            "Child reads book.",
        ),
        // Ingush (inh) — Nakh-Dagestanian Cyrillic SOV (`да`/`дац`, experiencer/ergative).
        (
            "inh",
            "The house is big.",
            "Цӏа доккха да.",
            "House is big.",
        ),
        (
            "inh",
            "The house is not big.",
            "Цӏа доккха дац.",
            "House is not big.",
        ),
        (
            "inh",
            "The dog sees the house.",
            "Жӏаьлена цӏа гу.",
            "Dog sees house.",
        ),
        (
            "inh",
            "The child reads the book.",
            "Беро книжка еш.",
            "Child reads book.",
        ),
        // Karakalpak (kaa) — Kipchak Turkic Latin SOV (`emes` & synthetic `kórmeydi`).
        ("kaa", "The house is big.", "Úy úlken.", "House is big."),
        (
            "kaa",
            "The house is not big.",
            "Úy úlken emes.",
            "House is not big.",
        ),
        (
            "kaa",
            "The dog sees the house.",
            "Iyt úydi kóredi.",
            "Dog sees house.",
        ),
        (
            "kaa",
            "The dog does not see the house.",
            "Iyt úydi kórmeydi.",
            "Dog does not see house.",
        ),
        // Gagauz (gag) — Oghuz Turkic Latin SOV (`diil` & synthetic `görmez`).
        ("gag", "The house is big.", "Ev büük.", "House is big."),
        (
            "gag",
            "The house is not big.",
            "Ev büük diil.",
            "House is not big.",
        ),
        (
            "gag",
            "The dog sees the house.",
            "Köpek evi görer.",
            "Dog sees house.",
        ),
        (
            "gag",
            "The dog does not see the house.",
            "Köpek evi görmez.",
            "Dog does not see house.",
        ),
        // Dhivehi / Maldivian (dv) — Indo-Aryan Thaana-script SOV (`ނޫން`).
        ("dv", "The house is big.", "ގެ ބޮޑު.", "House is big."),
        (
            "dv",
            "The house is not big.",
            "ގެ ބޮޑު ނޫން.",
            "House is not big.",
        ),
        (
            "dv",
            "The dog sees the house.",
            "ކުއްތާ ގެ ދެކޭ.",
            "Dog sees house.",
        ),
        (
            "dv",
            "The child reads the book.",
            "ކުއްޖާ ފޮތް ކިޔާ.",
            "Child reads book.",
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

    // Lexical & script detection across all 10 Wave-16 languages (160 built-ins!).
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("La casa xe granda.", "vec"),
        ("Li tchén voet li måjhon.", "wa"),
        ("Chałpa niy je wielgŏ.", "szl"),
        ("Пес видить хыжу.", "rue"),
        ("Гьвеялда рукъ бихьула.", "av"),
        ("Кицӏиз кӏвал аквазва.", "lez"),
        ("Жӏаьлена цӏа гу.", "inh"),
        ("Iyt úydi kóredi.", "kaa"),
        ("Köpek evi görer.", "gag"),
        ("ކުއްތާ ގެ ދެކޭ.", "dv"),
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
