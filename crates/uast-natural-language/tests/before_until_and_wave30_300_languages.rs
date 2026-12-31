use uast_core::{LanguageTag, WritingSystem};
use uast_natural_language::{
    Catalog, LanguageProfile, PackStore, Realizer, SentenceAnalysis, Translator,
};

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
fn temporal_before_and_until_with_russian_poka_ne_transfer_across_languages() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");

    // 1. Temporal `before` (`uast:before`) lowers from one English analysis to
    //    Russian `до того как`, German `bevor`, and Esperanto `antaŭ ol`, while
    //    honestly refusing French/Spanish (whose `avant que`/`antes de que` require subjunctive).
    let en_before = SentenceAnalysis::read(
        "The child reads the book before the dog sees the house.",
        &en,
    )
    .expect("reads English before");
    assert_eq!(
        en_before.realize(&en, &ru, &[]).expect("en->ru before"),
        "Ребёнок читает книгу, до того как собака видит дом."
    );
    assert_eq!(
        en_before.realize(&en, &de, &[]).expect("en->de before"),
        "Das Kind liest das Buch, bevor der Hund das Haus sieht."
    );
    assert_eq!(
        en_before.realize(&en, &eo, &[]).expect("en->eo before"),
        "La infano legas la libron antaŭ ol la hundo vidas la domon."
    );
    assert!(
        en_before.realize(&en, &fr, &[]).is_err(),
        "French `avant que` requires subjunctive and must refuse honestly"
    );
    assert!(
        en_before.realize(&en, &es, &[]).is_err(),
        "Spanish `antes de que` requires subjunctive and must refuse honestly"
    );

    // Fronted & trailing reverse parsing for `before` across EN, RU (`до того как`), DE (`bevor` + V2), EO (`antaŭ ol`).
    assert_eq!(
        translate_one(
            "ru",
            "en",
            "До того как собака видит дом, ребёнок читает книгу."
        ),
        "Child reads book before dog sees house."
    );
    assert_eq!(
        translate_one(
            "ru",
            "de",
            "Ребёнок читает книгу, до того как собака видит дом."
        ),
        "Kind liest Buch, bevor Hund Haus sieht."
    );
    // Russian `до того, как` with an internal comma splits the compound
    // conjunction without breaking the clause boundary.
    assert_eq!(
        translate_one(
            "ru",
            "en",
            "Ребёнок читает книгу до того, как собака видит дом."
        ),
        "Child reads book before dog sees house."
    );
    assert_eq!(
        translate_one(
            "ru",
            "en",
            "До того, как собака видит дом, ребёнок читает книгу."
        ),
        "Child reads book before dog sees house."
    );
    assert_eq!(
        translate_one(
            "de",
            "ru",
            "Bevor der Hund das Haus sieht, liest das Kind das Buch."
        ),
        "Ребёнок читает книгу, до того как собака видит дом."
    );
    assert_eq!(
        translate_one(
            "eo",
            "en",
            "Antaŭ ol la hundo vidas la domon, la infano legas la libron."
        ),
        "The child reads the book before the dog sees the house."
    );

    // 2. Temporal `until` (`uast:until`) lowers from one English analysis to
    //    Russian perfective `пока ... не`, German `bis`, Spanish `hasta que`,
    //    and Esperanto `ĝis`, while honestly refusing French (`jusqu'à ce que`
    //    requires subjunctive).
    let en_until = SentenceAnalysis::read(
        "The child reads the book until the dog sees the house.",
        &en,
    )
    .expect("reads English until");
    assert_eq!(
        en_until.realize(&en, &ru, &[]).expect("en->ru until"),
        "Ребёнок читает книгу, пока собака не увидит дом."
    );
    // Explicit caller overrides for `until` are honored before built-in Russian
    // `пока ... не` lowering: replacing `пока` skips expletive `не`, while
    // retaining `пока` keeps `пока ... не`.
    assert_eq!(
        en_until
            .realize(
                &en,
                &ru,
                &[("until".to_string(), "до того как".to_string())]
            )
            .expect("en->ru until override to до того как"),
        "Ребёнок читает книгу, до того как собака видит дом."
    );
    assert_eq!(
        en_until
            .realize(&en, &ru, &[("until".to_string(), "пока".to_string())])
            .expect("en->ru until override keeping пока"),
        "Ребёнок читает книгу, пока собака не увидит дом."
    );
    // Recorded multi-hop EN -> RU -> EN (without reparsing) preserves `uast:until`
    // and expletive `uast:until_neg_expl`, never drifting into "while ... not".
    let en_cat = Catalog::seed_english();
    let ru_cat = Catalog::seed_russian();
    let en_prof = LanguageProfile::english();
    let ru_prof = LanguageProfile::russian();
    let hop_ru = Translator::new()
        .with_source_lexicon(&en_cat)
        .with_lexicon(&ru_cat)
        .in_profile(&en, en_prof.clone())
        .in_profile(&ru, ru_prof.clone())
        .translate_recorded(&en_until.analysis, &en, &ru)
        .expect("en->ru recorded hop");
    let hop_en = Translator::new()
        .with_source_lexicon(&ru_cat)
        .with_lexicon(&en_cat)
        .in_profile(&ru, ru_prof)
        .in_profile(&en, en_prof.clone())
        .translate_recorded(&hop_ru.analysis, &ru, &en)
        .expect("ru->en recorded hop");
    let realized_hop_en = Realizer::new(&en_cat)
        .realize(&hop_en.analysis, &en, &en_prof)
        .expect("realizes en->ru->en hop");
    assert_eq!(
        realized_hop_en.text,
        "Child reads book until dog sees house."
    );
    // Past-tense recorded multi-hop EN -> RU -> EN preserves simple past
    // (`until dog saw house`), rather than turning into present perfect (`has seen`).
    let en_past_until =
        SentenceAnalysis::read("The child read the book until the dog saw the house.", &en)
            .expect("reads past English until");
    let hop_ru_past = Translator::new()
        .with_source_lexicon(&en_cat)
        .with_lexicon(&ru_cat)
        .in_profile(&en, en_prof.clone())
        .in_profile(&ru, LanguageProfile::russian())
        .translate_recorded(&en_past_until.analysis, &en, &ru)
        .expect("en->ru past until recorded hop");
    let realized_ru_past = Realizer::new(&ru_cat)
        .realize(&hop_ru_past.analysis, &ru, &LanguageProfile::russian())
        .expect("realizes en->ru past until");
    assert_eq!(
        realized_ru_past.text,
        "Ребёнок читал книгу, пока собака не увидела дом."
    );
    let hop_en_past = Translator::new()
        .with_source_lexicon(&ru_cat)
        .with_lexicon(&en_cat)
        .in_profile(&ru, LanguageProfile::russian())
        .in_profile(&en, en_prof.clone())
        .translate_recorded(&hop_ru_past.analysis, &ru, &en)
        .expect("ru->en past until recorded hop");
    let realized_hop_en_past = Realizer::new(&en_cat)
        .realize(&hop_en_past.analysis, &en, &en_prof)
        .expect("realizes en->ru->en past until hop");
    assert_eq!(
        realized_hop_en_past.text,
        "Child read book until dog saw house."
    );
    // Standalone Russian perfective future (`Собака увидит дом.`, `Tense=Fut,
    // Aspect=Perf`) translates cleanly as future across targets without
    // collapsing into a nonpast completive error.
    let ru_perf_fut = SentenceAnalysis::read("Собака увидит дом.", &ru)
        .expect("reads standalone Russian perfective future");
    assert_eq!(
        ru_perf_fut.realize(&ru, &en, &[]).expect("ru perf fut->en"),
        "Dog will see house."
    );
    assert_eq!(
        ru_perf_fut.realize(&ru, &de, &[]).expect("ru perf fut->de"),
        "Hund wird Haus sehen."
    );
    assert_eq!(
        ru_perf_fut.realize(&ru, &fr, &[]).expect("ru perf fut->fr"),
        "Chien verra maison."
    );
    assert_eq!(
        ru_perf_fut.realize(&ru, &es, &[]).expect("ru perf fut->es"),
        "Perro verá casa."
    );
    assert_eq!(
        ru_perf_fut.realize(&ru, &eo, &[]).expect("ru perf fut->eo"),
        "Hundo vidos domon."
    );
    assert_eq!(
        en_until.realize(&en, &de, &[]).expect("en->de until"),
        "Das Kind liest das Buch, bis der Hund das Haus sieht."
    );
    assert_eq!(
        en_until.realize(&en, &es, &[]).expect("en->es until"),
        "El niño lee el libro hasta que el perro ve la casa."
    );
    assert_eq!(
        en_until.realize(&en, &eo, &[]).expect("en->eo until"),
        "La infano legas la libron ĝis la hundo vidas la domon."
    );
    assert!(
        en_until.realize(&en, &fr, &[]).is_err(),
        "French `jusqu'à ce que` requires subjunctive and must refuse honestly"
    );
    // Spanish prospective `hasta que` (imperative / future matrix) requires the
    // subjunctive mood and must refuse honestly until Spanish subjunctive is modeled.
    let en_imp_until = SentenceAnalysis::read("Until the dog sees the house, read the book!", &en)
        .expect("reads imperative until");
    assert!(
        en_imp_until.realize(&en, &es, &[]).is_err(),
        "Spanish imperative + `hasta que` requires subjunctive and must refuse honestly"
    );
    let en_fut_until = SentenceAnalysis::read(
        "The child will read the book until the dog sees the house.",
        &en,
    )
    .expect("reads future until");
    assert!(
        en_fut_until.realize(&en, &es, &[]).is_err(),
        "Spanish future + `hasta que` requires subjunctive and must refuse honestly"
    );
    let en_must_until = SentenceAnalysis::read(
        "The child must read the book until the dog sees the house.",
        &en,
    )
    .expect("reads obligation modal until");
    assert!(
        en_must_until.realize(&en, &es, &[]).is_err(),
        "Spanish obligation modal + `hasta que` requires subjunctive and must refuse honestly"
    );

    // 3. One Russian perfective `пока ... не` analysis lowers to EN `until`,
    //    DE `bis`, ES `hasta que`, EO `ĝis`, and round-trips to RU `пока ... не`.
    let ru_poka_ne =
        SentenceAnalysis::read("Пока собака не увидит дом, ребёнок читает книгу.", &ru)
            .expect("reads fronted Russian perfective пока ... не as until");
    assert_eq!(
        ru_poka_ne.realize(&ru, &en, &[]).expect("ru->en until"),
        "Child reads book until dog sees house."
    );
    assert_eq!(
        ru_poka_ne.realize(&ru, &de, &[]).expect("ru->de until"),
        "Kind liest Buch, bis Hund Haus sieht."
    );
    assert_eq!(
        ru_poka_ne.realize(&ru, &es, &[]).expect("ru->es until"),
        "Niño lee libro hasta que perro ve casa."
    );
    assert_eq!(
        ru_poka_ne.realize(&ru, &eo, &[]).expect("ru->eo until"),
        "Infano legas libron ĝis hundo vidas domon."
    );
    assert_eq!(
        ru_poka_ne.realize(&ru, &ru, &[]).expect("ru->ru until"),
        "Ребёнок читает книгу, пока собака не увидит дом."
    );
    // Imperfective Russian `пока ... не` (`читает` is imperfective) preserves
    // literal negation ("while ... not ...") rather than dropping it to `until`.
    let ru_impf_poka_ne =
        SentenceAnalysis::read("Пока ребёнок не читает книгу, собака видит дом.", &ru)
            .expect("reads imperfective Russian пока ... не as negated while");
    assert_eq!(
        ru_impf_poka_ne
            .realize(&ru, &en, &[])
            .expect("ru impf пока не -> en"),
        "Dog sees house while child does not read book."
    );
    assert_eq!(
        ru_impf_poka_ne
            .realize(&ru, &de, &[])
            .expect("ru impf пока не -> de"),
        "Hund sieht Haus, während Kind Buch nicht liest."
    );

    // 4. Reverse parsing from German `bis` (+ V2), Spanish `hasta que`, and Esperanto `ĝis`.
    assert_eq!(
        translate_one(
            "de",
            "ru",
            "Bis der Hund das Haus sieht, liest das Kind das Buch."
        ),
        "Ребёнок читает книгу, пока собака не увидит дом."
    );
    assert_eq!(
        translate_one(
            "es",
            "ru",
            "Hasta que el perro ve la casa, el niño lee el libro."
        ),
        "Ребёнок читает книгу, пока собака не увидит дом."
    );
    assert_eq!(
        translate_one(
            "eo",
            "en",
            "Ĝis la hundo vidas la domon, la infano legas la libron."
        ),
        "The child reads the book until the dog sees the house."
    );

    // 5. Honest refusal: negated `until` (`until the dog does not see`) cannot stack
    //    double negation on Russian `пока не`, while DE/ES/EO realize it cleanly.
    let en_neg_until = SentenceAnalysis::read(
        "The child reads the book until the dog does not see the house.",
        &en,
    )
    .expect("reads negated until");
    assert!(
        en_neg_until.realize(&en, &ru, &[]).is_err(),
        "negated `until` cannot stack double negation on Russian `пока не`"
    );
    assert_eq!(
        en_neg_until
            .realize(&en, &de, &[])
            .expect("en neg until->de"),
        "Das Kind liest das Buch, bis der Hund das Haus nicht sieht."
    );
    assert_eq!(
        en_neg_until
            .realize(&en, &es, &[])
            .expect("en neg until->es"),
        "El niño lee el libro hasta que el perro no ve la casa."
    );
}

#[test]
fn wave30_ten_languages_reach_300_builtins_and_48_world_scripts() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 300,
        "expected at least 300 built-in languages after Wave 30, got {}",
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
            code: "sga",
            cop_aff: "ᚔᚄ ᚈᚓᚉ ᚋᚐᚏ.",
            cop_neg: "ᚅᚔ ᚔᚄ ᚈᚓᚉ ᚋᚐᚏ.",
            verb_see: "ᚉᚔ ᚉᚒ ᚈᚓᚉ.",
            verb_read: "ᚂᚓᚌᚐᚔᚇ ᚋᚐᚉ ᚂᚓᚁᚑᚏ.",
            verb_neg_see: "ᚅᚔ ᚉᚔ ᚉᚒ ᚈᚓᚉ.",
            expected_script: WritingSystem::Ogham,
        },
        WaveCase {
            code: "peo",
            cop_aff: "𐎻𐎡𐎰 𐎺𐏀𐎼𐎣.",
            cop_neg: "𐎻𐎡𐎰 𐎴𐎡𐎹 𐎺𐏀𐎼𐎣.",
            verb_see: "𐎿𐎱𐎣 𐎻𐎡𐎰𐎶 𐎺𐎡𐎴𐎫𐎡𐎹.",
            verb_read: "𐎱𐎢𐏂 𐎮𐎡𐎱𐎡𐎶 𐎱𐎫𐎡𐎱𐎼𐎿𐎫𐎡𐎹.",
            verb_neg_see: "𐎿𐎱𐎣 𐎻𐎡𐎰𐎶 𐎴𐎡𐎹 𐎺𐎡𐎴𐎫𐎡𐎹.",
            expected_script: WritingSystem::OldPersian,
        },
        WaveCase {
            code: "nso",
            cop_aff: "Ngwako ke mogolo.",
            cop_neg: "Ngwako ga ke mogolo.",
            verb_see: "Mpša bona ngwako.",
            verb_read: "Ngwana bala puku.",
            verb_neg_see: "Mpša ga bona ngwako.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "hmn",
            cop_aff: "Tsev loj.",
            cop_neg: "Tsev tsis loj.",
            verb_see: "Dev pom tsev.",
            verb_read: "Menyuam nyeem ntawv.",
            verb_neg_see: "Dev tsis pom tsev.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "guc",
            cop_aff: "Miichi mülou.",
            cop_neg: "Miichi nnojo mülou.",
            verb_see: "Erü erüin miichi.",
            verb_read: "Jintüi ashajeerüin karalouta.",
            verb_neg_see: "Erü nnojo erüin miichi.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "shp",
            cop_aff: "Shobo ani.",
            cop_neg: "Shobo aniyama.",
            verb_see: "Ochiti shobo oinai.",
            verb_read: "Bake kirika yoiai.",
            verb_neg_see: "Ochiti shobo oinyamaai.",
            expected_script: WritingSystem::Latin,
        },
        WaveCase {
            code: "mzn",
            cop_aff: "سره گت هسه.",
            cop_neg: "سره گت نیه.",
            verb_see: "اسبه سره وینه.",
            verb_read: "وچه کتاو خونده.",
            verb_neg_see: "اسبه سره نوینه.",
            expected_script: WritingSystem::Arabic,
        },
        WaveCase {
            code: "glk",
            cop_aff: "خؤنه پیلله ایسه.",
            cop_neg: "خؤنه پیلله نییه.",
            verb_see: "سگ خؤنه دینه.",
            verb_read: "زأک کیتاب خؤندنه.",
            verb_neg_see: "سگ خؤنه ندینه.",
            expected_script: WritingSystem::Arabic,
        },
        WaveCase {
            code: "nio",
            cop_aff: "Маа аныка.",
            cop_neg: "Маа нинти аныка.",
            verb_see: "Баӈ маам кондютю.",
            verb_read: "Нюо туйбуом туйбутю.",
            verb_neg_see: "Баӈ маам нинти кондю.",
            expected_script: WritingSystem::Cyrillic,
        },
        WaveCase {
            code: "eve",
            cop_aff: "Дюу эгдэн.",
            cop_neg: "Дюу эсни эгдэн.",
            verb_see: "Ӈэн дюув иттэн.",
            verb_read: "Куӈа дукувунма таӈран.",
            verb_neg_see: "Ӈэн дюув эсни иттэ.",
            expected_script: WritingSystem::Cyrillic,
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

    // Ogham is stated for Old Irish alone in the catalogue, and FF-2 discounts a
    // script by how many catalogue languages claim it with no hard-coded
    // shared-script list: a script with one claimant decides that language on
    // script and orthography (555_556, FF-6) and a script with several decides
    // nothing.
    let sample = "ᚁᚂᚃᚄ ᚆᚇᚈ.";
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

    // Synthetic Khakas verbal negation expands connegative auxiliaries in Nganasan & Even.
    assert_eq!(
        translate_one("kjh", "nio", "Адай ибні кӧрбинче."),
        "Баӈ маам нинти кондю."
    );
    assert_eq!(
        translate_one("kjh", "eve", "Адай ибні кӧрбинче."),
        "Ӈэн дюув эсни иттэ."
    );

    // Bare nominal predicates & accusative object guard on new SOV languages.
    for &(code, nom_sent) in &[
        ("peo", "𐎶𐎼𐎫𐎡𐎹 𐎱𐎢𐏂."),
        ("shp", "Joni bake."),
        ("nio", "Куодюму нюо."),
        ("eve", "Бэй куӈа."),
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
        SentenceAnalysis::read("𐎶𐎼𐎫𐎡𐎹 𐎱𐎢𐏂𐎶.", &tag("peo")).is_err(),
        "Old Persian accusative object must not be read as a bare nominal predicate"
    );
    // Old Persian native word divider (`𐏐`, U+103D0) separates words cleanly
    // alongside ordinary whitespace and preserves original byte spans.
    let peo_divider = "𐎿𐎱𐎣\u{103D0}𐎻𐎡𐎰𐎶\u{103D0}𐎺𐎡𐎴𐎫𐎡𐎹.";
    let peo_div_analysis = SentenceAnalysis::read(peo_divider, &tag("peo"))
        .expect("reads Old Persian with native U+103D0 word divider");
    assert_eq!(
        peo_div_analysis
            .realize(&tag("peo"), &en, &[])
            .expect("peo divider -> en"),
        "Dog sees house."
    );
    let peo_div_spans: Vec<&str> = peo_div_analysis
        .analysis
        .words
        .iter()
        .filter_map(|w| {
            w.span
                .map(|s| &peo_divider[s.start as usize..s.end as usize])
        })
        .collect();
    assert_eq!(peo_div_spans, vec!["𐎿𐎱𐎣", "𐎻𐎡𐎰𐎶", "𐎺𐎡𐎴𐎫𐎡𐎹", "."]);
    assert_eq!(
        translate_one("peo", "en", "𐎻𐎡𐎰\u{103D0}𐎴𐎡𐎹\u{103D0}𐎺𐏀𐎼𐎣."),
        "House is not big."
    );
    assert_eq!(
        store.detect_language(peo_divider),
        Some(tag("peo")),
        "Old Persian sentence with native word divider auto-detects as peo"
    );
    assert!(
        SentenceAnalysis::read("Бэй куӈав.", &tag("eve")).is_err(),
        "Even accusative object must not be read as a bare nominal predicate"
    );
}
