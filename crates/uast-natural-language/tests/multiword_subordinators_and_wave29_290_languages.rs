use uast_core::{LanguageTag, WritingSystem};
use uast_natural_language::{Catalog, LanguageProfile, PackStore, Realizer, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_one(from: &str, to: &str, text: &str) -> String {
    let from_tag = tag(from);
    let to_tag = tag(to);
    let analysis = SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|e| panic!("read({from}, {text:?}) failed: {e}"));
    analysis
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|e| panic!("realize({from}->{to}, {text:?}) failed: {e}"))
}

#[test]
fn multiword_subordinators_potomu_chto_parce_que_and_pendant_que_unify_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. One English `because` analysis lowers to modern Russian `потому что` and
    //    modern French `parce que` (alongside DE `weil`, ES `porque`, EO `ĉar`).
    let en_because =
        SentenceAnalysis::read("The child reads the book because the house is big.", &en)
            .expect("reads English because");
    assert_eq!(
        en_because.realize(&en, &ru, &[]).expect("en->ru"),
        "Ребёнок читает книгу, потому что дом большой."
    );
    assert_eq!(
        en_because.realize(&en, &fr, &[]).expect("en->fr"),
        "L'enfant lit le livre parce que la maison est grande."
    );
    assert_eq!(
        en_because.realize(&en, &de, &[]).expect("en->de"),
        "Das Kind liest das Buch, weil das Haus groß ist."
    );
    assert_eq!(
        en_because.realize(&en, &es, &[]).expect("en->es"),
        "El niño lee el libro porque la casa es grande."
    );
    assert_eq!(
        en_because.realize(&en, &eo, &[]).expect("en->eo"),
        "La infano legas la libron ĉar la domo estas granda."
    );

    // 2. French vowel elision (`parce qu'un`, `pendant qu'un`) in both realization
    //    and parsing, while consonant-initial `l'enfant` stays `parce que l'enfant`.
    assert_eq!(
        translate_one(
            "en",
            "fr",
            "The dog sees the house because a child reads the book."
        ),
        "Le chien voit la maison parce qu'un enfant lit le livre."
    );
    assert_eq!(
        translate_one(
            "fr",
            "en",
            "Le chien voit la maison parce qu'un enfant lit le livre."
        ),
        "The dog sees the house because a child reads the book."
    );
    assert_eq!(
        translate_one(
            "fr",
            "en",
            "Parce qu'un enfant lit le livre, le chien voit la maison."
        ),
        "The dog sees the house because a child reads the book."
    );
    // Uppercase French elisions with both straight (`'`) and curly (`’`) apostrophes.
    assert_eq!(
        translate_one(
            "fr",
            "en",
            "PARCE QU'UN ENFANT LIT LE LIVRE, LE CHIEN VOIT LA MAISON."
        ),
        "The dog sees the house because a child reads the book."
    );
    assert_eq!(
        translate_one(
            "fr",
            "en",
            "PARCE QU\u{2019}UN ENFANT LIT LE LIVRE, LE CHIEN VOIT LA MAISON."
        ),
        "The dog sees the house because a child reads the book."
    );
    // French `parce qu'un` realization aligns the span of `un` strictly to `qu'un`,
    // not including the separate `parce` token.
    let fr_elided_analysis = SentenceAnalysis::read(
        "Le chien voit la maison parce qu'un enfant lit le livre.",
        &fr,
    )
    .expect("reads French parce qu'un");
    let fr_catalog = Catalog::seed_for(&fr).expect("fr catalog");
    let fr_profile = LanguageProfile::french();
    let realized = Realizer::new(&fr_catalog)
        .realize(&fr_elided_analysis.analysis, &fr, &fr_profile)
        .expect("realizes French parce qu'un");
    assert_eq!(
        realized.text,
        "Le chien voit la maison parce qu'un enfant lit le livre."
    );
    let un_idx = fr_elided_analysis
        .analysis
        .words
        .iter()
        .position(|w| w.lemma.as_deref() == Some("un"))
        .expect("un word");
    let un_span = realized.spans[un_idx];
    assert_eq!(
        &realized.text[un_span.start as usize..un_span.end as usize],
        "qu'un",
        "span of `un` must cover `qu'un`, not `parce qu'un`"
    );
    let mwt = realized
        .multiword_tokens
        .iter()
        .find(|m| m.last == un_idx)
        .expect("multiword token covering parce qu'un");
    assert_eq!(
        mwt.form, "parce qu'un",
        "MultiwordToken covering both syntactic words must preserve full `parce qu'un` text"
    );
    let mwt_span = mwt.span.expect("multiword token span");
    assert_eq!(
        &realized.text[mwt_span.start as usize..mwt_span.end as usize],
        "parce qu'un",
        "MultiwordToken span must cover all bytes of `parce qu'un`"
    );
    assert_eq!(
        translate_one(
            "en",
            "fr",
            "The dog sees the house because the child reads the book."
        ),
        "Le chien voit la maison parce que l'enfant lit le livre."
    );

    // 3. Reverse parsing of Russian `потому что` (trailing & fronted) + literary `ибо`,
    //    and French `parce que` (trailing & fronted) + literary `car`.
    let ru_potomu = SentenceAnalysis::read("Потому что дом большой, ребёнок читает книгу.", &ru)
        .expect("reads fronted Russian потому что");
    assert_eq!(
        ru_potomu.realize(&ru, &en, &[]).expect("ru->en"),
        "Child reads book because house is big."
    );
    assert_eq!(
        ru_potomu.realize(&ru, &fr, &[]).expect("ru->fr"),
        "Enfant lit livre parce que maison est grande."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок читает книгу, потому что дом большой."),
        "Child reads book because house is big."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок читает книгу, ибо дом большой."),
        "Child reads book because house is big."
    );
    assert_eq!(
        translate_one(
            "fr",
            "ru",
            "Parce que la maison est grande, l'enfant lit le livre."
        ),
        "Ребёнок читает книгу, потому что дом большой."
    );
    assert_eq!(
        translate_one(
            "fr",
            "en",
            "L'enfant lit le livre car la maison est grande."
        ),
        "The child reads the book because the house is big."
    );

    // 4. French temporal `pendant que` unifies `uast:while` across all 6 core languages
    //    (trailing, fronted, and vowel-elided `pendant qu'un`).
    let fr_pendant = SentenceAnalysis::read(
        "Pendant que le chien voit la maison, l'enfant lit le livre.",
        &fr,
    )
    .expect("reads fronted French pendant que");
    assert_eq!(
        fr_pendant.realize(&fr, &en, &[]).expect("fr->en"),
        "The child reads the book while the dog sees the house."
    );
    assert_eq!(
        fr_pendant.realize(&fr, &ru, &[]).expect("fr->ru"),
        "Ребёнок читает книгу, пока собака видит дом."
    );
    assert_eq!(
        fr_pendant.realize(&fr, &de, &[]).expect("fr->de"),
        "Das Kind liest das Buch, während der Hund das Haus sieht."
    );
    assert_eq!(
        fr_pendant.realize(&fr, &es, &[]).expect("fr->es"),
        "El niño lee el libro mientras el perro ve la casa."
    );
    assert_eq!(
        fr_pendant.realize(&fr, &eo, &[]).expect("fr->eo"),
        "La infano legas la libron dum la hundo vidas la domon."
    );
    assert_eq!(
        translate_one(
            "es",
            "fr",
            "El niño lee el libro mientras un perro ve la casa."
        ),
        "L'enfant lit le livre pendant qu'un chien voit la maison."
    );
    assert_eq!(
        translate_one(
            "fr",
            "es",
            "L'enfant lit le livre pendant qu'un chien voit la maison."
        ),
        "El niño lee el libro mientras un perro ve la casa."
    );
    assert_eq!(
        translate_one("ru", "fr", "Ребёнок читает книгу, пока собака видит дом."),
        "Enfant lit livre pendant que chien voit maison."
    );

    // 5. Semantic precision preserved: contrastive `whereas` and ambiguous `en` `while`
    //    refuse temporal-only French `pendant que`, and negated `pendant que ... ne ... pas`
    //    still refuses Russian `пока не`.
    let en_whereas =
        SentenceAnalysis::read("Whereas the house is big, the child reads the book.", &en)
            .expect("reads whereas");
    assert!(
        en_whereas.realize(&en, &fr, &[]).is_err(),
        "contrastive `whereas` must not realize as temporal-only French `pendant que`"
    );
    let en_ambig = SentenceAnalysis::read(
        "The child reads the book, while the dog sees the house.",
        &en,
    )
    .expect("reads ambiguous while");
    assert!(
        en_ambig.realize(&en, &fr, &[]).is_err(),
        "ambiguous English `while` must refuse temporal-only French `pendant que`"
    );
    let fr_neg_pendant = SentenceAnalysis::read(
        "L'enfant lit le livre pendant que le chien ne voit pas la maison.",
        &fr,
    )
    .expect("reads negated French pendant que");
    assert_eq!(
        fr_neg_pendant.realize(&fr, &en, &[]).expect("fr neg->en"),
        "The child reads the book while the dog does not see the house."
    );
    assert!(
        fr_neg_pendant.realize(&fr, &ru, &[]).is_err(),
        "negated French `pendant que` must still refuse Russian `пока не`"
    );
}

#[test]
fn wave29_ten_languages_reach_290_builtins_and_46_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 290,
        "expected at least 290 built-in languages after Wave 29, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let catalog = Catalog::builtin();
    let store = PackStore::with_builtins();

    struct WaveCase {
        code: &'static str,
        cop_aff: &'static str,
        cop_neg: &'static str,
        verb_see: &'static str,
        verb_read: &'static str,
        verb_neg_see: &'static str,
        expected_script: WritingSystem,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "non",
            cop_aff: "ᚼᚢᛋ ᛁᛦ ᛘᛁᚴᛁᛏ.",
            cop_neg: "ᚼᚢᛋ ᛁᛦ ᛅᛁᚴᛁ ᛘᛁᚴᛁᛏ.",
            verb_see: "ᚼᚢᚾᛏᛦ ᛋᛁᛦ ᚼᚢᛋ.",
            verb_read: "ᛒᛅᚱᚾ ᛚᛁᛋᛦ ᛒᚢᚴ.",
            verb_neg_see: "ᚼᚢᚾᛏᛦ ᛋᛁᛦ ᛅᛁᚴᛁ ᚼᚢᛋ.",
            expected_script: WritingSystem::Runic,
        },
        WaveCase {
            code: "cu",
            cop_aff: "Ⰴⱁⰿⱏ ⰵⱄⱅⱐ ⰲⰵⰾⰹⰽⱏ.",
            cop_neg: "Ⰴⱁⰿⱏ ⱀⰵ ⰵⱄⱅⱐ ⰲⰵⰾⰹⰽⱏ.",
            verb_see: "Ⱂⱐⱄⱏ ⰲⰹⰴⰹⱅⱐ ⰴⱁⰿⱏ.",
            verb_read: "Ⱁⱅⱃⱁⰽⱏ ⱍⱐⱅⰵⱅⱐ ⰽⱀⰹⰳⱘ.",
            verb_neg_see: "Ⱂⱐⱄⱏ ⱀⰵ ⰲⰹⰴⰹⱅⱐ ⰴⱁⰿⱏ.",
            expected_script: WritingSystem::Glagolitic,
        },
        WaveCase {
            code: "yrk",
            cop_aff: "Мяд ӈарка.",
            cop_neg: "Мяд ни ӈарка.",
            verb_see: "Вэнеко мядам манэӈа.",
            verb_read: "Ӈацекы толаӈговам толаби.",
            verb_neg_see: "Вэнеко мядам ни манэ.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "sel",
            cop_aff: "Мат вэргы.",
            cop_neg: "Мат ашша вэргы.",
            verb_see: "Канак матп контыӈа.",
            verb_read: "Ия нэкырп нэкырыӈа.",
            verb_neg_see: "Канак матп ашша контыӈа.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "evn",
            cop_aff: "Дю хэгды.",
            cop_neg: "Дю эвки хэгды.",
            verb_see: "Ӈинакин дюва ичэрэн.",
            verb_read: "Куӈакан дуктувунма таӈдяран.",
            verb_neg_see: "Ӈинакин дюва эвки ичэрэ.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "lud",
            cop_aff: "Perti on suri.",
            cop_neg: "Perti ei ole suri.",
            verb_see: "Koir nägöu pertid.",
            verb_read: "Laps lugöu knigad.",
            verb_neg_see: "Koir ei näge pertid.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "kpy",
            cop_aff: "Яяӈа нымэйӈыӄин.",
            cop_neg: "Яяӈа эмэйӈыкэ.",
            verb_see: "Ыттъын яяӈа кулгʼуӈ.",
            verb_read: "Ӄмик калекал кукалеткоӈ.",
            verb_neg_see: "Ыттъын яяӈа элгʼукэ.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "jam",
            cop_aff: "Yaad big.",
            cop_neg: "Yaad no big.",
            verb_see: "Daag si yaad.",
            verb_read: "Pikni riid buk.",
            verb_neg_see: "Daag no si yaad.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "mfe",
            cop_aff: "Lakaz gran.",
            cop_neg: "Lakaz pa gran.",
            verb_see: "Lisien gete lakaz.",
            verb_read: "Zanfan lir liv.",
            verb_neg_see: "Lisien pa gete lakaz.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "crs",
            cop_aff: "Lakaz gro.",
            cop_neg: "Lakaz pa gro.",
            verb_see: "Lisyen vwar lakaz.",
            verb_read: "Marmay lir liv.",
            verb_neg_see: "Lisyen pa vwar lakaz.",
            expected_script: WritingSystem::Latin,
        },
    ];

    let en_cop_aff = SentenceAnalysis::read("The house is big.", &en).expect("en cop aff");
    let en_cop_neg = SentenceAnalysis::read("The house is not big.", &en).expect("en cop neg");
    let en_see = SentenceAnalysis::read("The dog sees the house.", &en).expect("en see");
    let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
    let en_neg_see =
        SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");

    for case in cases {
        let code = case.code;
        let lang = tag(code);

        assert_eq!(
            en_cop_aff
                .realize(&en, &lang, &[])
                .unwrap_or_else(|e| panic!("en -> {code} cop_aff failed: {e}")),
            case.cop_aff,
            "en -> {code} copular affirmative"
        );
        assert_eq!(
            en_cop_neg
                .realize(&en, &lang, &[])
                .unwrap_or_else(|e| panic!("en -> {code} cop_neg failed: {e}")),
            case.cop_neg,
            "en -> {code} copular negative"
        );
        assert_eq!(
            en_see
                .realize(&en, &lang, &[])
                .unwrap_or_else(|e| panic!("en -> {code} see failed: {e}")),
            case.verb_see,
            "en -> {code} verb see"
        );
        assert_eq!(
            en_read
                .realize(&en, &lang, &[])
                .unwrap_or_else(|e| panic!("en -> {code} read failed: {e}")),
            case.verb_read,
            "en -> {code} verb read"
        );
        assert_eq!(
            en_neg_see
                .realize(&en, &lang, &[])
                .unwrap_or_else(|e| panic!("en -> {code} neg see failed: {e}")),
            case.verb_neg_see,
            "en -> {code} verb negative see"
        );

        let analyzed_cop = SentenceAnalysis::read(case.cop_aff, &lang)
            .unwrap_or_else(|e| panic!("read({code}, {:?}) failed: {e}", case.cop_aff));
        let en_back = analyzed_cop
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("{code} -> en copular failed: {e}"));
        assert!(
            matches!(en_back.as_str(), "The house is big." | "House is big."),
            "{code} -> en copular was {en_back:?}"
        );
        assert_eq!(
            analyzed_cop
                .realize(&lang, &zh, &[])
                .unwrap_or_else(|e| panic!("{code} -> zh copular failed: {e}")),
            "房子是大。",
            "{code} -> zh copular"
        );

        let analyzed_see = SentenceAnalysis::read(case.verb_see, &lang)
            .unwrap_or_else(|e| panic!("read({code}, {:?}) failed: {e}", case.verb_see));
        let en_see_back = analyzed_see
            .realize(&lang, &en, &[])
            .unwrap_or_else(|e| panic!("{code} -> en see failed: {e}"));
        assert!(
            matches!(
                en_see_back.as_str(),
                "The dog sees the house." | "Dog sees house."
            ),
            "{code} -> en see was {en_see_back:?}"
        );
        assert_eq!(
            analyzed_see
                .realize(&lang, &zh, &[])
                .unwrap_or_else(|e| panic!("{code} -> zh see failed: {e}")),
            "狗看房子。",
            "{code} -> zh see"
        );

        let detected = store
            .detect_language(case.verb_see)
            .unwrap_or_else(|| panic!("expected detection for {:?} ({code})", case.verb_see));
        assert_eq!(
            detected.as_str(),
            code,
            "auto-detect failed for {code} on {:?}: got {:?}",
            case.verb_see,
            detected
        );
        let record = catalog
            .languages
            .iter()
            .find(|r| r.code.as_str() == code)
            .unwrap_or_else(|| panic!("missing language record for {code}"));
        assert_eq!(
            record.scripts.first().map(|s| &s.system),
            Some(&case.expected_script),
            "{code} writing system"
        );
    }

    // Runic (Old Norse/Old English/Proto-Germanic) and Glagolitic (OCS/Croatian) are shared
    // historical scripts: the graded fit discounts each by its catalogue claimants
    // (FF-2) and decides only a script one language claims.
    // FF-2/FF-6: the graded fit discounts a script by how many catalogue
    // languages claim it and holds no hard-coded shared-script list, so
    // unmatched text in a script with one claimant decides that language on
    // script and orthography (555_556) and a script with several decides
    // nothing.
    let sample = "ᚠᚢᚦᚬᚱᚴ ᚼᚾᛁᛅᛋ.";
    let script = WritingSystem::of(sample.chars().next().expect("non-empty sample"))
        .expect("the sample's script");
    let claimants: Vec<_> = catalog
        .languages
        .iter()
        .filter(|language| language.scripts.iter().any(|s| s.system == script))
        .map(|language| language.code.clone())
        .collect();
    assert_eq!(
        store.detect_language(sample),
        (claimants.len() == 1).then(|| claimants[0].clone()),
        "graded detection of {script:?} text {sample:?}, claimants {claimants:?}"
    );
    // FF-2/FF-6: the graded fit discounts a script by how many catalogue
    // languages claim it and holds no hard-coded shared-script list, so
    // unmatched text in a script with one claimant decides that language on
    // script and orthography (555_556) and a script with several decides
    // nothing.
    let sample = "Ⰰⰱⰲⰳ ⰴⰵⰶⰷ.";
    let script = WritingSystem::of(sample.chars().next().expect("non-empty sample"))
        .expect("the sample's script");
    let claimants: Vec<_> = catalog
        .languages
        .iter()
        .filter(|language| language.scripts.iter().any(|s| s.system == script))
        .map(|language| language.code.clone())
        .collect();
    assert_eq!(
        store.detect_language(sample),
        (claimants.len() == 1).then(|| claimants[0].clone()),
        "graded detection of {script:?} text {sample:?}, claimants {claimants:?}"
    );

    // Ludian past negative copular connegative (`ei olnu`) and synthetic Khakas verbal
    // negation expansion into Ludian, Tundra Nenets, and Evenki connegatives.
    assert_eq!(
        translate_one("en", "lud", "The house was not big."),
        "Perti ei olnu suri."
    );
    assert_eq!(
        translate_one("kjh", "lud", "Адай ибні кӧрбинче."),
        "Koir ei näge pertid."
    );
    assert_eq!(
        translate_one("kjh", "yrk", "Адай ибні кӧрбинче."),
        "Вэнеко мядам ни манэ."
    );
    assert_eq!(
        translate_one("kjh", "evn", "Адай ибні кӧрбинче."),
        "Ӈинакин дюва эвки ичэрэ."
    );

    // Bare nominal predicates & accusative guard across the new bare-predicate SOV languages.
    for &(code, nom_sent) in &[
        ("yrk", "Хасава ӈацекы."),
        ("sel", "Кум ия."),
        ("evn", "Бэе куӈакан."),
        ("kpy", "Ӄлавол ӄмик."),
    ] {
        assert_eq!(
            translate_one("en", code, "The man is a child."),
            nom_sent,
            "en -> {code} bare nominal predicate"
        );
        assert!(
            matches!(
                translate_one(code, "en", nom_sent).as_str(),
                "The man is a child." | "Man is child." | "The man is the child."
            ),
            "{code} -> en bare nominal round-trip failed for {nom_sent:?}"
        );
    }
    assert!(
        SentenceAnalysis::read("Хасава ӈацекым.", &tag("yrk")).is_err(),
        "Tundra Nenets accusative object must not be read as a bare nominal predicate"
    );
    assert!(
        SentenceAnalysis::read("Бэе куӈаканма.", &tag("evn")).is_err(),
        "Evenki accusative object must not be read as a bare nominal predicate"
    );
    // Negative clauses round-trip cleanly across Runic, Glagolitic, Finnic, Samoyedic, and Tungusic.
    // Old Norse distinguishes neuter (`hús er mikit/lítit`) from masculine (`hundr er mikill`).
    assert_eq!(
        translate_one("en", "non", "The dog is big."),
        "ᚼᚢᚾᛏᛦ ᛁᛦ ᛘᛁᚴᛁᛚ."
    );
    assert_eq!(translate_one("non", "en", "ᚼᚢᚾᛏᛦ ᛁᛦ ᛘᛁᚴᛁᛚ."), "Dog is big.");
    assert_eq!(translate_one("jam", "non", "Yaad likl."), "ᚼᚢᛋ ᛁᛦ ᛚᛁᛏᛁᛏ.");
    assert_eq!(translate_one("non", "jam", "ᚼᚢᛋ ᛁᛦ ᛚᛁᛏᛁᛏ."), "Yaad likl.");
    assert_eq!(translate_one("jam", "non", "Daag likl."), "ᚼᚢᚾᛏᛦ ᛁᛦ ᛚᛁᛏᛁᛚ.");
    for &(code, neg_sent) in &[
        ("non", "ᚼᚢᚾᛏᛦ ᛋᛁᛦ ᛅᛁᚴᛁ ᚼᚢᛋ."),
        ("cu", "Ⱂⱐⱄⱏ ⱀⰵ ⰲⰹⰴⰹⱅⱐ ⰴⱁⰿⱏ."),
        ("yrk", "Вэнеко мядам ни манэ."),
        ("evn", "Ӈинакин дюва эвки ичэрэ."),
        ("lud", "Koir ei näge pertid."),
    ] {
        assert_eq!(
            translate_one(code, "en", neg_sent),
            "Dog does not see house.",
            "{code} negative verbal round-trip"
        );
    }
}
