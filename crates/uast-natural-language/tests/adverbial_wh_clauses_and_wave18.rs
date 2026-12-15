use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn direct_and_indirect_locative_where_and_adverbial_wh_clauses_transfer_across_six_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Direct locative copular `Where is the house?` from ONE analysis lowers
    //    to all 6 languages (Russian drops present copula; Spanish selects `estar`).
    let en_where_is =
        SentenceAnalysis::read("Where is the house?", &en).expect("reads en Where is the house?");
    assert_eq!(
        en_where_is.realize(&en, &en, &[]).unwrap(),
        "Where is the house?"
    );
    assert_eq!(en_where_is.realize(&en, &ru, &[]).unwrap(), "Где дом?");
    assert_eq!(
        en_where_is.realize(&en, &de, &[]).unwrap(),
        "Wo ist das Haus?"
    );
    assert_eq!(
        en_where_is.realize(&en, &fr, &[]).unwrap(),
        "Où est la maison?"
    );
    assert_eq!(
        en_where_is.realize(&en, &es, &[]).unwrap(),
        "Dónde está la casa?"
    );
    assert_eq!(
        en_where_is.realize(&en, &eo, &[]).unwrap(),
        "Kie estas la domo?"
    );

    // Past tense keeps Russian `был` and Spanish `estaba`, and plural subjects agree.
    let en_where_was =
        SentenceAnalysis::read("Where was the house?", &en).expect("reads en Where was the house?");
    assert_eq!(en_where_was.realize(&en, &ru, &[]).unwrap(), "Где был дом?");
    assert_eq!(
        en_where_was.realize(&en, &de, &[]).unwrap(),
        "Wo war das Haus?"
    );
    assert_eq!(
        en_where_was.realize(&en, &es, &[]).unwrap(),
        "Dónde estaba la casa?"
    );

    let en_where_pl = SentenceAnalysis::read("Where are the houses?", &en)
        .expect("reads en Where are the houses?");
    assert_eq!(en_where_pl.realize(&en, &ru, &[]).unwrap(), "Где дома?");
    assert_eq!(
        en_where_pl.realize(&en, &de, &[]).unwrap(),
        "Wo sind die Häuser?"
    );
    assert_eq!(
        en_where_pl.realize(&en, &fr, &[]).unwrap(),
        "Où sont les maisons?"
    );
    assert_eq!(
        en_where_pl.realize(&en, &es, &[]).unwrap(),
        "Dónde están las casas?"
    );
    assert_eq!(
        en_where_pl.realize(&en, &eo, &[]).unwrap(),
        "Kie estas la domoj?"
    );

    let en_knows_where_pl = SentenceAnalysis::read("The child knows where the houses are.", &en)
        .expect("reads en The child knows where the houses are.");
    assert_eq!(
        en_knows_where_pl.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, wo die Häuser sind."
    );
    assert_eq!(
        en_knows_where_pl.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, где дома."
    );
    assert_eq!(
        en_knows_where_pl.realize(&en, &es, &[]).unwrap(),
        "El niño sabe dónde están las casas."
    );

    // Negated & modal indirect adverbial `wh`-clauses.
    let en_why_neg =
        SentenceAnalysis::read("The child knows why the dog does not see the house.", &en)
            .expect("reads negated indirect why");
    assert_eq!(
        en_why_neg.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, почему собака не видит дом."
    );
    assert_eq!(
        en_why_neg.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, warum der Hund das Haus nicht sieht."
    );
    assert_eq!(
        en_why_neg.realize(&en, &fr, &[]).unwrap(),
        "L'enfant sait pourquoi le chien ne voit pas la maison."
    );

    let en_how_modal =
        SentenceAnalysis::read("The child knows how the dog can read the book.", &en)
            .expect("reads modal indirect how");
    assert_eq!(
        en_how_modal.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, wie der Hund das Buch lesen kann."
    );
    assert_eq!(
        en_how_modal.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, как собака может читать книгу."
    );

    // 2. Indirect locative copular `The child knows where the house is.`
    let en_knows_where = SentenceAnalysis::read("The child knows where the house is.", &en)
        .expect("reads en The child knows where the house is.");
    assert_eq!(
        en_knows_where.realize(&en, &en, &[]).unwrap(),
        "The child knows where the house is."
    );
    assert_eq!(
        en_knows_where.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, где дом."
    );
    assert_eq!(
        en_knows_where.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, wo das Haus ist."
    );
    assert_eq!(
        en_knows_where.realize(&en, &fr, &[]).unwrap(),
        "L'enfant sait où est la maison."
    );
    assert_eq!(
        en_knows_where.realize(&en, &es, &[]).unwrap(),
        "El niño sabe dónde está la casa."
    );
    assert_eq!(
        en_knows_where.realize(&en, &eo, &[]).unwrap(),
        "La infano scias kie la domo estas."
    );

    // 3. Indirect adverbial `wh`-complement clauses (`why`, `where`, `when`, `how`)
    //    across verbal & copular embedded clauses.
    let en_why_sees = SentenceAnalysis::read("The child knows why the dog sees the house.", &en)
        .expect("reads en The child knows why the dog sees the house.");
    assert_eq!(
        en_why_sees.realize(&en, &en, &[]).unwrap(),
        "The child knows why the dog sees the house."
    );
    assert_eq!(
        en_why_sees.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, почему собака видит дом."
    );
    assert_eq!(
        en_why_sees.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, warum der Hund das Haus sieht."
    );
    assert_eq!(
        en_why_sees.realize(&en, &fr, &[]).unwrap(),
        "L'enfant sait pourquoi le chien voit la maison."
    );
    assert_eq!(
        en_why_sees.realize(&en, &eo, &[]).unwrap(),
        "La infano scias kial la hundo vidas la domon."
    );

    let en_why_big = SentenceAnalysis::read("The child asks why the house is big.", &en)
        .expect("reads en The child asks why the house is big.");
    assert_eq!(
        en_why_big.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок спрашивает, почему дом большой."
    );
    assert_eq!(
        en_why_big.realize(&en, &de, &[]).unwrap(),
        "Das Kind fragt, warum das Haus groß ist."
    );
    assert_eq!(
        en_why_big.realize(&en, &fr, &[]).unwrap(),
        "L'enfant demande pourquoi la maison est grande."
    );
    assert_eq!(
        en_why_big.realize(&en, &eo, &[]).unwrap(),
        "La infano demandas kial la domo estas granda."
    );

    // 4. `when` disambiguation: indirect question after `ask`/`know` uses German
    //    `wann` & Spanish `cuándo`, while temporal `Advcl` keeps German `wenn`!
    let en_ask_when = SentenceAnalysis::read("The child asks when the dog reads the book.", &en)
        .expect("reads en The child asks when the dog reads the book.");
    assert_eq!(
        en_ask_when.realize(&en, &de, &[]).unwrap(),
        "Das Kind fragt, wann der Hund das Buch liest."
    );
    assert_eq!(
        en_ask_when.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок спрашивает, когда собака читает книгу."
    );
    assert_eq!(
        en_ask_when.realize(&en, &es, &[]).unwrap(),
        "El niño pregunta cuándo el perro lee el libro."
    );
    assert_eq!(
        en_ask_when.realize(&en, &fr, &[]).unwrap(),
        "L'enfant demande quand le chien lit le livre."
    );
    assert_eq!(
        en_ask_when.realize(&en, &eo, &[]).unwrap(),
        "La infano demandas kiam la hundo legas la libron."
    );

    let en_temporal_when =
        SentenceAnalysis::read("The dog sees the house when the child reads the book.", &en)
            .expect("reads temporal when clause");
    assert_eq!(
        en_temporal_when.realize(&en, &de, &[]).unwrap(),
        "Der Hund sieht das Haus, wenn das Kind das Buch liest."
    );

    let en_how_reads = SentenceAnalysis::read("The child knows how the dog reads the book.", &en)
        .expect("reads en The child knows how the dog reads the book.");
    assert_eq!(
        en_how_reads.realize(&en, &ru, &[]).unwrap(),
        "Ребёнок знает, как собака читает книгу."
    );
    assert_eq!(
        en_how_reads.realize(&en, &de, &[]).unwrap(),
        "Das Kind weiß, wie der Hund das Buch liest."
    );
    assert_eq!(
        en_how_reads.realize(&en, &fr, &[]).unwrap(),
        "L'enfant sait comment le chien lit le livre."
    );
    assert_eq!(
        en_how_reads.realize(&en, &es, &[]).unwrap(),
        "El niño sabe cómo el perro lee el libro."
    );
    assert_eq!(
        en_how_reads.realize(&en, &eo, &[]).unwrap(),
        "La infano scias kiel la hundo legas la libron."
    );

    // 5. Reverse parsing across all 6 languages + nested German `dass` + `wo`.
    let reverse_cases: &[(&str, &str, &str, &str)] = &[
        ("ru", "Где дом?", "en", "Where is house?"),
        ("ru", "Где дом?", "es", "Dónde está casa?"),
        ("ru", "Где был дом?", "en", "Where was house?"),
        ("de", "Wo ist das Haus?", "ru", "Где дом?"),
        ("fr", "Où est la maison?", "en", "Where is the house?"),
        ("es", "¿Dónde está la casa?", "en", "Where is the house?"),
        ("eo", "Kie estas la domo?", "ru", "Где дом?"),
        (
            "ru",
            "Ребёнок знает, где дом.",
            "de",
            "Kind weiß, wo Haus ist.",
        ),
        (
            "ru",
            "Ребёнок знает, почему собака видит дом.",
            "en",
            "Child knows why dog sees house.",
        ),
        (
            "ru",
            "Ребёнок спрашивает, когда собака читает книгу.",
            "de",
            "Kind fragt, wann Hund Buch liest.",
        ),
        (
            "de",
            "Das Kind weiß, wo das Haus ist.",
            "en",
            "The child knows where the house is.",
        ),
        (
            "de",
            "Das Kind weiß, warum der Hund das Haus sieht.",
            "ru",
            "Ребёнок знает, почему собака видит дом.",
        ),
        (
            "de",
            "Das Kind weiß, dass der Mann weiß, wo das Haus ist.",
            "en",
            "The child knows that the man knows where the house is.",
        ),
        (
            "fr",
            "L'enfant sait où est la maison.",
            "en",
            "The child knows where the house is.",
        ),
        (
            "fr",
            "L'enfant sait quand le chien lit le livre.",
            "de",
            "Das Kind weiß, wann der Hund das Buch liest.",
        ),
        (
            "es",
            "El niño sabe dónde está la casa.",
            "ru",
            "Ребёнок знает, где дом.",
        ),
        (
            "es",
            "El niño sabe cuándo el perro lee el libro.",
            "en",
            "The child knows when the dog reads the book.",
        ),
        (
            "es",
            "El niño sabe cómo el perro lee el libro.",
            "en",
            "The child knows how the dog reads the book.",
        ),
        (
            "eo",
            "La infano scias kie la domo estas.",
            "en",
            "The child knows where the house is.",
        ),
        (
            "eo",
            "La infano scias kial la hundo vidas la domon.",
            "en",
            "The child knows why the dog sees the house.",
        ),
    ];

    for (from_code, source, to_code, expected) in reverse_cases {
        let from = tag(from_code);
        let to = tag(to_code);
        let analysis = SentenceAnalysis::read(source, &from)
            .unwrap_or_else(|err| panic!("failed to read {from_code} {source:?}: {err}"));
        let realized = analysis.realize(&from, &to, &[]).unwrap_or_else(|err| {
            panic!("failed to realize {from_code}->{to_code} {source:?}: {err}")
        });
        assert_eq!(realized, *expected, "{from_code}->{to_code} for {source:?}");
    }
}

#[test]
fn wave18_world_languages_bring_builtin_profiles_to_180() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 180,
        "expected at least 180 built-in languages, got {}",
        languages.len()
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Tibetan (bo) — Sino-Tibetan Tibetan-script SOV (24th world script!), ergative `ཁྱིས་`, shad `།`.
        ("bo", "The house is big.", "ཁང་པ་ཆེན་པོ་རེད།", "House is big."),
        (
            "bo",
            "The house is not big.",
            "ཁང་པ་ཆེན་པོ་མ་རེད།",
            "House is not big.",
        ),
        ("bo", "The dog is big.", "ཁྱི་ཆེན་པོ་རེད།", "Dog is big."),
        (
            "bo",
            "The dog sees the house.",
            "ཁྱིས་ཁང་པ་མཐོང།",
            "Dog sees house.",
        ),
        // Iloko (ilo) — Philippine Austronesian VSO with `ti` and `saan`.
        (
            "ilo",
            "The house is big.",
            "Dakkel ti balay.",
            "The house is big.",
        ),
        (
            "ilo",
            "The house is not big.",
            "Saan dakkel ti balay.",
            "The house is not big.",
        ),
        (
            "ilo",
            "The dog sees the house.",
            "Makakita ti aso ti balay.",
            "The dog sees the house.",
        ),
        // Bikol (bik) — Philippine Austronesian VSO with `an`/`nin` and `dai`.
        (
            "bik",
            "The house is big.",
            "Dakula an harong.",
            "The house is big.",
        ),
        (
            "bik",
            "The house is not big.",
            "Dai dakula an harong.",
            "The house is not big.",
        ),
        (
            "bik",
            "The dog sees the house.",
            "Nakahiling an ayam nin harong.",
            "The dog sees the house.",
        ),
        // Pangasinan (pag) — Philippine Austronesian VSO with `say`/`na` and `ag`.
        (
            "pag",
            "The house is big.",
            "Baleg say abong.",
            "The house is big.",
        ),
        (
            "pag",
            "The house is not big.",
            "Ag baleg say abong.",
            "The house is not big.",
        ),
        (
            "pag",
            "The dog sees the house.",
            "Makanengneng say aso na abong.",
            "The dog sees the house.",
        ),
        // Madurese (mad) — Malayo-Sumbawan Austronesian SVO with bare predicates & `benni`.
        ("mad", "The house is big.", "Roma raja.", "House is big."),
        (
            "mad",
            "The house is not big.",
            "Roma benni raja.",
            "House is not big.",
        ),
        (
            "mad",
            "The dog sees the house.",
            "Patek nangale roma.",
            "Dog sees house.",
        ),
        // Friulian (fur) — Rhaeto-Romance SVO with `il`/`la`, `je`, `no`.
        (
            "fur",
            "The house is big.",
            "La cjase je grande.",
            "The house is big.",
        ),
        (
            "fur",
            "The house is not big.",
            "La cjase no je grande.",
            "The house is not big.",
        ),
        (
            "fur",
            "The dog sees the house.",
            "Il cjan viôt la cjase.",
            "The dog sees the house.",
        ),
        // Piedmontese (pms) — Gallo-Italic Romance SVO with `ël`/`la`, `é`, post-verbal `nen`.
        (
            "pms",
            "The house is big.",
            "La ca é granda.",
            "The house is big.",
        ),
        (
            "pms",
            "The house is not big.",
            "La ca é nen granda.",
            "The house is not big.",
        ),
        (
            "pms",
            "The dog sees the house.",
            "Ël can vëd la ca.",
            "The dog sees the house.",
        ),
        // Lombard (lmo) — Gallo-Italic Romance SVO with `el`/`la`, `è`, post-verbal `minga`.
        (
            "lmo",
            "The house is big.",
            "La cà è granda.",
            "The house is big.",
        ),
        (
            "lmo",
            "The house is not big.",
            "La cà è minga granda.",
            "The house is not big.",
        ),
        (
            "lmo",
            "The dog sees the house.",
            "El can ved la cà.",
            "The dog sees the house.",
        ),
        // Bambara (bm) — Mande Niger-Congo SOV with `ka`/`man` qualitative copula.
        ("bm", "The house is big.", "So ka bon.", "House is big."),
        (
            "bm",
            "The house is not big.",
            "So man bon.",
            "House is not big.",
        ),
        (
            "bm",
            "The dog sees the house.",
            "Wulu so ye.",
            "Dog sees house.",
        ),
        // Tsonga (ts) — Southern Bantu SVO with `i`/`ahi` copula.
        (
            "ts",
            "The house is big.",
            "Yindlu i yikulu.",
            "House is big.",
        ),
        (
            "ts",
            "The house is not big.",
            "Yindlu ahi yikulu.",
            "House is not big.",
        ),
        (
            "ts",
            "The dog sees the house.",
            "Mbyana yivona yindlu.",
            "Dog sees house.",
        ),
    ];

    for (code, en_source, target_expected, back_to_en_expected) in cases {
        let lang = tag(code);
        let en_analysis = SentenceAnalysis::read(en_source, &en)
            .unwrap_or_else(|err| panic!("failed to read en {en_source:?}: {err}"));
        let realized = en_analysis
            .realize(&en, &lang, &[])
            .unwrap_or_else(|err| panic!("failed to realize en->{code} for {en_source:?}: {err}"));
        assert_eq!(realized, *target_expected, "en->{code} for {en_source:?}");

        let target_analysis = SentenceAnalysis::read(&realized, &lang)
            .unwrap_or_else(|err| panic!("failed to read {code} {realized:?}: {err}"));
        let round_trip = target_analysis
            .realize(&lang, &en, &[])
            .unwrap_or_else(|err| panic!("failed to realize {code}->en for {realized:?}: {err}"));
        assert_eq!(
            round_trip, *back_to_en_expected,
            "{code}->en for {realized:?}"
        );
    }

    // Auto-detection for all 10 Wave-18 languages (including 24th world script: Tibetan!).
    let store = PackStore::with_builtins();
    for (expected_code, sample) in [
        ("bo", "ཁྱིས་ཁང་པ་མཐོང།"),
        ("ilo", "Makakita ti aso ti balay."),
        ("bik", "Nakahiling an ayam nin harong."),
        ("pag", "Makanengneng say aso na abong."),
        ("mad", "Patek nangale roma."),
        ("fur", "Il cjan viôt la cjase."),
        ("pms", "Ël can vëd la ca."),
        ("lmo", "El can ved la cà."),
        ("bm", "Wulu so ye."),
        ("ts", "Mbyana yivona yindlu."),
    ] {
        let detected = store
            .detect_language(sample)
            .unwrap_or_else(|| panic!("expected detection for {sample:?} ({expected_code})"));
        assert_eq!(
            detected.as_str(),
            expected_code,
            "expected {sample:?} to auto-detect as {expected_code}, got {:?}",
            detected
        );
    }

    // Regression: intransitive `run` + `when` parses as temporal `Advcl` (`uast:when_sconj`),
    // NOT an indirect interrogative `Ccomp` (`uast:when`).
    let ran_when = SentenceAnalysis::read("The child ran when the dog saw the house.", &en)
        .expect("reads temporal when after intransitive ran");
    let saw_word = ran_when
        .analysis
        .words
        .iter()
        .find(|w| w.form == "saw")
        .expect("saw token");
    assert_eq!(
        saw_word.relation.relation,
        uast_core::UniversalRelation::Advcl,
        "`saw` after `ran when` must attach as Advcl, not Ccomp"
    );
    let when_word = ran_when
        .analysis
        .words
        .iter()
        .find(|w| w.form == "when")
        .expect("when token");
    assert_eq!(
        when_word.concept.as_ref().map(|c| c.as_str()),
        Some("uast:when_sconj"),
        "`when` after `ran` must carry temporal `uast:when_sconj`"
    );

    // Regression: Tibetan subject-only transitive `The dog saw.` keeps ergative
    // `ཁྱིས་` so round-tripping preserves `dog` as subject (never swapping to object).
    let bo = tag("bo");
    let dog_saw = SentenceAnalysis::read("The dog saw.", &en).expect("reads en The dog saw.");
    let bo_dog_saw = dog_saw.realize(&en, &bo, &[]).expect("en->bo The dog saw.");
    assert_eq!(bo_dog_saw, "ཁྱིས་མཐོང་སོང།");
    let back = SentenceAnalysis::read(&bo_dog_saw, &bo)
        .expect("reads bo ཁྱིས་མཐོང་སོང།")
        .realize(&bo, &en, &[])
        .expect("bo->en ཁྱིས་མཐོང་སོང།");
    assert_eq!(back, "Dog saw.");
}
