use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn conditional_mood_cross_translates_across_en_ru_de_fr_es_and_eo() {
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let sw = tag("sw");

    // 1. One English conditional verbal analysis lowers to all 5 other languages.
    let en_cnd =
        SentenceAnalysis::read("The dog would see the house.", &en).expect("reads en would");
    assert_eq!(
        en_cnd.realize(&en, &ru, &[]).expect("en->ru would"),
        "Собака видела бы дом."
    );
    assert_eq!(
        en_cnd.realize(&en, &de, &[]).expect("en->de would"),
        "Der Hund würde das Haus sehen."
    );
    assert_eq!(
        en_cnd.realize(&en, &fr, &[]).expect("en->fr would"),
        "Le chien verrait la maison."
    );
    assert_eq!(
        en_cnd.realize(&en, &es, &[]).expect("en->es would"),
        "El perro vería la casa."
    );
    assert_eq!(
        en_cnd.realize(&en, &eo, &[]).expect("en->eo would"),
        "La hundo vidus la domon."
    );
    assert!(
        en_cnd.realize(&en, &sw, &[]).is_err(),
        "unsupported target Swahili must honestly refuse conditional mood"
    );

    // 2. Negated conditional across all 6 languages.
    let en_neg_cnd = SentenceAnalysis::read("The dog would not see the house.", &en)
        .expect("reads en would not");
    assert_eq!(
        en_neg_cnd.realize(&en, &ru, &[]).expect("en->ru would not"),
        "Собака не видела бы дом."
    );
    assert_eq!(
        en_neg_cnd.realize(&en, &de, &[]).expect("en->de would not"),
        "Der Hund würde das Haus nicht sehen."
    );
    assert_eq!(
        en_neg_cnd.realize(&en, &fr, &[]).expect("en->fr would not"),
        "Le chien ne verrait pas la maison."
    );
    assert_eq!(
        en_neg_cnd.realize(&en, &es, &[]).expect("en->es would not"),
        "El perro no vería la casa."
    );
    assert_eq!(
        en_neg_cnd.realize(&en, &eo, &[]).expect("en->eo would not"),
        "La hundo ne vidus la domon."
    );

    // 3. Copular and locative conditional (`would be` <-> `был бы` <-> `wäre` <-> `serait` <-> `sería`/`estaría` <-> `estus`).
    let en_cop_cnd =
        SentenceAnalysis::read("The house would be big.", &en).expect("reads en would be big");
    assert_eq!(
        en_cop_cnd.realize(&en, &ru, &[]).expect("en->ru would be"),
        "Дом был бы большой."
    );
    assert_eq!(
        en_cop_cnd.realize(&en, &de, &[]).expect("en->de would be"),
        "Das Haus wäre groß."
    );
    assert_eq!(
        en_cop_cnd.realize(&en, &fr, &[]).expect("en->fr would be"),
        "La maison serait grande."
    );
    assert_eq!(
        en_cop_cnd.realize(&en, &es, &[]).expect("en->es would be"),
        "La casa sería grande."
    );
    assert_eq!(
        en_cop_cnd.realize(&en, &eo, &[]).expect("en->eo would be"),
        "La domo estus granda."
    );

    let en_loc_cnd = SentenceAnalysis::read("The dog would be in the house.", &en)
        .expect("reads en would be in house");
    assert_eq!(
        en_loc_cnd.realize(&en, &ru, &[]).expect("en->ru loc cnd"),
        "Собака была бы в доме."
    );
    assert_eq!(
        en_loc_cnd.realize(&en, &de, &[]).expect("en->de loc cnd"),
        "Der Hund wäre im Haus."
    );
    assert_eq!(
        en_loc_cnd.realize(&en, &es, &[]).expect("en->es loc cnd"),
        "El perro estaría en la casa."
    );

    // 4. Reverse from Russian (`бы` post-verbal and pre-verbal), German (`würde`/`wäre`),
    //    French (`verrait`/`ne verrait pas`/`serait`), Spanish (`vería`/`estaría`), and Esperanto (`vidus`/`estus`).
    let ru_cnd = SentenceAnalysis::read("Собака видела бы дом.", &ru).expect("reads ru видела бы");
    assert_eq!(
        ru_cnd.realize(&ru, &en, &[]).expect("ru->en видела бы"),
        "Dog would see house."
    );
    assert_eq!(
        ru_cnd.realize(&ru, &fr, &[]).expect("ru->fr видела бы"),
        "Chien verrait maison."
    );
    assert_eq!(
        ru_cnd.realize(&ru, &eo, &[]).expect("ru->eo видела бы"),
        "Hundo vidus domon."
    );
    assert_eq!(
        ru_cnd.realize(&ru, &ru, &[]).expect("ru->ru видела бы"),
        "Собака видела бы дом."
    );
    assert_eq!(
        SentenceAnalysis::read("Собака бы видела дом.", &ru)
            .expect("reads ru pre-verbal бы")
            .realize(&ru, &en, &[])
            .expect("ru->en pre-verbal бы"),
        "Dog would see house."
    );
    assert_eq!(
        SentenceAnalysis::read("Дом был бы большой.", &ru)
            .expect("reads ru был бы")
            .realize(&ru, &en, &[])
            .expect("ru->en был бы"),
        "House would be big."
    );
    assert_eq!(
        SentenceAnalysis::read("Ребёнок читал бы книгу.", &ru)
            .expect("reads ru читал бы")
            .realize(&ru, &de, &[])
            .expect("ru->de читал бы"),
        "Kind würde Buch lesen."
    );

    assert_eq!(
        SentenceAnalysis::read("Der Hund würde das Haus sehen.", &de)
            .expect("reads de würde")
            .realize(&de, &en, &[])
            .expect("de->en würde"),
        "The dog would see the house."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Haus wäre groß.", &de)
            .expect("reads de wäre")
            .realize(&de, &ru, &[])
            .expect("de->ru wäre"),
        "Дом был бы большой."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Haus wäre groß.", &de)
            .expect("reads de wäre")
            .realize(&de, &en, &[])
            .expect("de->en wäre"),
        "The house would be big."
    );
    assert_eq!(
        SentenceAnalysis::read("Le chien ne verrait pas la maison.", &fr)
            .expect("reads fr ne verrait pas")
            .realize(&fr, &en, &[])
            .expect("fr->en ne verrait pas"),
        "The dog would not see the house."
    );
    assert_eq!(
        SentenceAnalysis::read("El perro vería la casa.", &es)
            .expect("reads es vería")
            .realize(&es, &ru, &[])
            .expect("es->ru vería"),
        "Собака видела бы дом."
    );
    assert_eq!(
        SentenceAnalysis::read("La hundo vidus la domon.", &eo)
            .expect("reads eo vidus")
            .realize(&eo, &en, &[])
            .expect("eo->en vidus"),
        "The dog would see the house."
    );

    // 5. Inverted conditional questions and grammatical rejections.
    assert_eq!(
        SentenceAnalysis::read("Would the dog see the house?", &en)
            .expect("reads en Would question")
            .realize(&en, &de, &[])
            .expect("en->de Would question"),
        "Würde der Hund das Haus sehen?"
    );
    assert_eq!(
        SentenceAnalysis::read("Würde der Hund das Haus sehen?", &de)
            .expect("reads de Würde question")
            .realize(&de, &en, &[])
            .expect("de->en Würde question"),
        "Would the dog see the house?"
    );
    for bad in [
        ("ru", "Собака видит бы дом."),
        ("ru", "Собака бы видит дом."),
        ("ru", "Собака бы видела бы дом."),
        ("en", "The dog would sees the house."),
        ("de", "Der Hund würde das Haus sieht."),
    ] {
        let lang = tag(bad.0);
        assert!(
            SentenceAnalysis::read(bad.1, &lang).is_err(),
            "expected {} to reject ungrammatical conditional {:?}",
            bad.0,
            bad.1
        );
    }

    // 6. Negated copular conditionals, Russian gender/number conditional copula,
    //    German subordinate `weil ... sehen würde`, 1sg/1pl conditionals, and
    //    honest refusal on genderless `I` into Russian or unsupported `sw`.
    let en_neg_cop_cnd =
        SentenceAnalysis::read("The house would not be big.", &en).expect("reads en would not be");
    assert_eq!(
        en_neg_cop_cnd
            .realize(&en, &ru, &[])
            .expect("en->ru neg cop cnd"),
        "Дом не был бы большой."
    );
    assert_eq!(
        en_neg_cop_cnd
            .realize(&en, &de, &[])
            .expect("en->de neg cop cnd"),
        "Das Haus wäre nicht groß."
    );
    assert_eq!(
        en_neg_cop_cnd
            .realize(&en, &fr, &[])
            .expect("en->fr neg cop cnd"),
        "La maison ne serait pas grande."
    );
    assert_eq!(
        en_neg_cop_cnd
            .realize(&en, &es, &[])
            .expect("en->es neg cop cnd"),
        "La casa no sería grande."
    );
    assert_eq!(
        en_neg_cop_cnd
            .realize(&en, &eo, &[])
            .expect("en->eo neg cop cnd"),
        "La domo ne estus granda."
    );
    assert_eq!(
        SentenceAnalysis::read("Дом не был бы большой.", &ru)
            .expect("reads ru neg cop cnd")
            .realize(&ru, &en, &[])
            .expect("ru->en neg cop cnd"),
        "House would not be big."
    );
    assert_eq!(
        SentenceAnalysis::read("The book would be big.", &en)
            .expect("reads en book would be")
            .realize(&en, &ru, &[])
            .expect("en->ru fem cop cnd"),
        "Книга была бы большая."
    );
    assert_eq!(
        SentenceAnalysis::read("The houses would be big.", &en)
            .expect("reads en houses would be")
            .realize(&en, &ru, &[])
            .expect("en->ru plur cop cnd"),
        "Дома были бы большие."
    );
    assert_eq!(
        SentenceAnalysis::read(
            "Das Haus ist groß, weil der Hund das Haus sehen würde.",
            &de
        )
        .expect("reads de subordinate würde")
        .realize(&de, &en, &[])
        .expect("de->en subordinate würde"),
        "The house is big because the dog would see the house."
    );
    let en_1sg = SentenceAnalysis::read("I would see the house.", &en).expect("reads en 1sg cnd");
    assert_eq!(
        en_1sg.realize(&en, &de, &[]).expect("en->de 1sg cnd"),
        "Ich würde das Haus sehen."
    );
    assert_eq!(
        en_1sg.realize(&en, &fr, &[]).expect("en->fr 1sg cnd"),
        "Je verrais la maison."
    );
    assert_eq!(
        en_1sg.realize(&en, &es, &[]).expect("en->es 1sg cnd"),
        "Yo vería la casa."
    );
    assert!(
        en_1sg.realize(&en, &ru, &[]).is_err(),
        "English genderless `I would see` must honestly refuse Russian past-gendered conditional"
    );
    let en_1pl = SentenceAnalysis::read("We would see the house.", &en).expect("reads en 1pl cnd");
    assert_eq!(
        en_1pl.realize(&en, &ru, &[]).expect("en->ru 1pl cnd"),
        "Мы видели бы дом."
    );
    assert_eq!(
        en_1pl.realize(&en, &de, &[]).expect("en->de 1pl cnd"),
        "Wir würden das Haus sehen."
    );
    assert_eq!(
        en_1pl.realize(&en, &fr, &[]).expect("en->fr 1pl cnd"),
        "Nous verrions la maison."
    );
    assert_eq!(
        en_1pl.realize(&en, &es, &[]).expect("en->es 1pl cnd"),
        "Nosotros veríamos la casa."
    );
    assert!(
        SentenceAnalysis::read("Le chien verrait la maison.", &fr)
            .expect("reads fr cnd")
            .realize(&fr, &sw, &[])
            .is_err(),
        "synthetic French conditional must be honestly refused for Swahili"
    );

    // 7. Synthetic conditional questions (`Mood=Cnd,Int`), conditional passive
    //    (`Le livre serait lu.` -> `The book would be read.`), Russian modal
    //    conditional (`Собака могла бы видеть дом.`), and Irish `ní fheiceann`.
    let fr_cnd_q = SentenceAnalysis::read("Le chien verrait la maison ?", &fr)
        .expect("reads fr conditional question");
    assert_eq!(
        fr_cnd_q.realize(&fr, &en, &[]).expect("fr->en cnd q"),
        "Would the dog see the house?"
    );
    assert_eq!(
        fr_cnd_q.realize(&fr, &es, &[]).expect("fr->es cnd q"),
        "El perro vería la casa?"
    );

    let fr_cnd_pass =
        SentenceAnalysis::read("Le livre serait lu.", &fr).expect("reads fr conditional passive");
    assert_eq!(
        fr_cnd_pass.realize(&fr, &en, &[]).expect("fr->en cnd pass"),
        "The book would be read."
    );
    let fr_cat = uast_natural_language::Catalog::seed_french();
    let en_cat = uast_natural_language::Catalog::seed_english();
    let hop_pass = uast_natural_language::Translator::new()
        .with_source_lexicon(&fr_cat)
        .with_lexicon(&en_cat)
        .in_profile(&fr, LanguageProfile::french())
        .in_profile(&en, LanguageProfile::english())
        .translate_recorded(&fr_cnd_pass.analysis, &fr, &en)
        .expect("fr->en cnd pass hop");
    let be_word = hop_pass
        .analysis
        .words
        .iter()
        .find(|w| w.lemma.as_deref() == Some("be"))
        .expect("be aux in passive conditional");
    assert!(
        be_word
            .features
            .iter()
            .any(|f| f.to_string() == "VerbForm=Inf"),
        "passive `be` under `would` should carry VerbForm=Inf, got {:?}",
        be_word.features
    );
    let read_word = hop_pass
        .analysis
        .words
        .iter()
        .find(|w| w.lemma.as_deref() == Some("read"))
        .expect("read verb in passive conditional");
    assert!(
        read_word
            .features
            .iter()
            .any(|f| f.to_string() == "VerbForm=Part")
            && read_word
                .features
                .iter()
                .any(|f| f.to_string() == "Voice=Pass"),
        "passive `read` under `would be` should keep VerbForm=Part and Voice=Pass, got {:?}",
        read_word.features
    );

    let en_cnd_q = SentenceAnalysis::read("Would the dog see the house?", &en)
        .expect("reads en conditional question");
    assert_eq!(
        en_cnd_q.realize(&en, &es, &[]).expect("en->es cnd q"),
        "El perro vería la casa?"
    );
    assert_eq!(
        en_cnd_q.realize(&en, &fr, &[]).expect("en->fr cnd q"),
        "Le chien verrait la maison?"
    );

    let ru_modal_cnd = SentenceAnalysis::read("Собака могла бы видеть дом.", &ru)
        .expect("reads ru modal conditional могла бы");
    assert_eq!(
        ru_modal_cnd
            .realize(&ru, &ru, &[])
            .expect("ru->ru могла бы round-trip"),
        "Собака могла бы видеть дом."
    );
    let ru_modal_cop_cnd = SentenceAnalysis::read("Собака могла бы быть в доме.", &ru)
        .expect("reads ru modal copular conditional могла бы быть");
    let ru_modal_cop_rt = ru_modal_cop_cnd
        .realize(&ru, &ru, &[])
        .expect("ru->ru могла бы быть round-trip");
    assert_eq!(ru_modal_cop_rt, "Собака могла бы быть в доме.");
    SentenceAnalysis::read(&ru_modal_cop_rt, &ru)
        .expect("re-parses realized ru modal copular conditional");
    assert!(
        ru_modal_cnd.realize(&ru, &fr, &[]).is_err(),
        "unsupported cross-target modal conditional should fail explicitly instead of producing an invalid tree"
    );

    let ga = tag("ga");
    assert_eq!(
        SentenceAnalysis::read("The dog does not see the house.", &en)
            .expect("reads en neg for ga")
            .realize(&en, &ga, &[])
            .expect("en->ga ní fheiceann"),
        "Ní fheiceann an madra an teach."
    );
}

#[test]
fn wave11_world_languages_bring_builtin_profiles_to_110() {
    let en = tag("en");
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 110,
        "expected at least 110 built-in languages, got {}",
        languages.len()
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        // Sardinian (sc) — Romance SVO with `su`/`sa` articles and `est`/`no`.
        (
            "sc",
            "The house is big.",
            "Sa domo est manna.",
            "The house is big.",
        ),
        (
            "sc",
            "The house is not big.",
            "Sa domo no est manna.",
            "The house is not big.",
        ),
        (
            "sc",
            "The dog sees the house.",
            "Su cane bidet sa domo.",
            "The dog sees the house.",
        ),
        (
            "sc",
            "The child reads the book.",
            "Su pitzinnu leghet su libru.",
            "The child reads the book.",
        ),
        // West Frisian (fy) — West Germanic SVO with `de`/`it` and `is`/`net`.
        (
            "fy",
            "The house is big.",
            "It hûs is grut.",
            "The house is big.",
        ),
        (
            "fy",
            "The house is not big.",
            "It hûs is net grut.",
            "The house is not big.",
        ),
        (
            "fy",
            "The dog sees the house.",
            "De hûn sjocht it hûs.",
            "The dog sees the house.",
        ),
        // Faroese (fo) — North Germanic SVO with three-gender adjectives and `er`/`ikki`.
        ("fo", "The house is big.", "Hús er stórt.", "House is big."),
        (
            "fo",
            "The house is not big.",
            "Hús er ikki stórt.",
            "House is not big.",
        ),
        (
            "fo",
            "The dog sees the house.",
            "Hundur sær hús.",
            "Dog sees house.",
        ),
        // Occitan (oc) — Romance SVO with elided `l'ostal`/`l'enfant` and `es`/`pas`.
        (
            "oc",
            "The house is big.",
            "L'ostal es grand.",
            "The house is big.",
        ),
        (
            "oc",
            "The house is not big.",
            "L'ostal es pas grand.",
            "The house is not big.",
        ),
        (
            "oc",
            "The dog sees the house.",
            "Lo can vei l'ostal.",
            "The dog sees the house.",
        ),
        (
            "oc",
            "The child reads the book.",
            "L'enfant legís lo libre.",
            "The child reads the book.",
        ),
        // Breton (br) — Brythonic Celtic SVO with `zo` affirmative vs `n'eo ket` negative copula.
        ("br", "The house is big.", "Ti zo bras.", "House is big."),
        (
            "br",
            "The house is not big.",
            "Ti n'eo ket bras.",
            "House is not big.",
        ),
        (
            "br",
            "The dog sees the house.",
            "Ki gwel ti.",
            "Dog sees house.",
        ),
        // Bashkir (ba) — Turkic Cyrillic SOV with `ҙур`, `өйҙө`, and `түгел`.
        ("ba", "The house is big.", "Өй ҙур.", "House is big."),
        (
            "ba",
            "The house is not big.",
            "Өй ҙур түгел.",
            "House is not big.",
        ),
        (
            "ba",
            "The dog sees the house.",
            "Эт өйҙө күрә.",
            "Dog sees house.",
        ),
        // Chuvash (cv) — Oghur Turkic Cyrillic SOV with `ӑ`/`ӗ`/`ӳ` and `мар`.
        ("cv", "The house is big.", "Пӳрт пысӑк.", "House is big."),
        (
            "cv",
            "The house is not big.",
            "Пӳрт пысӑк мар.",
            "House is not big.",
        ),
        (
            "cv",
            "The dog sees the house.",
            "Йытӑ пӳрте курать.",
            "Dog sees house.",
        ),
        // Luganda (lg) — Bantu SVO with noun-class agreement (`eraba` cl.9 vs `alaba` cl.1).
        (
            "lg",
            "The house is big.",
            "Ennyumba nnene.",
            "House is big.",
        ),
        (
            "lg",
            "The house is not big.",
            "Ennyumba si nnene.",
            "House is not big.",
        ),
        (
            "lg",
            "The dog sees the house.",
            "Embwa eraba ennyumba.",
            "Dog sees house.",
        ),
        (
            "lg",
            "The child sees the house.",
            "Omwana alaba ennyumba.",
            "Child sees house.",
        ),
        (
            "lg",
            "The dog sees the big house.",
            "Embwa eraba ennyumba nnene.",
            "Dog sees big house.",
        ),
        // Kalaallisut (kl) — Eskimo-Aleut SOV with ergative transitive subjects & polysynthetic negation.
        ("kl", "The house is big.", "Illu angivoq.", "House is big."),
        ("kl", "The dog is big.", "Qimmeq angivoq.", "Dog is big."),
        (
            "kl",
            "The house is not big.",
            "Illu anginngilaq.",
            "House is not big.",
        ),
        (
            "kl",
            "The dog sees the house.",
            "Qimmip illu takuaa.",
            "Dog sees house.",
        ),
        (
            "kl",
            "The dog does not see the house.",
            "Qimmip illu takunngilaa.",
            "Dog does not see house.",
        ),
        // Aymara (ay) — Aymaran SOV with bare predicates & `janiw` negation.
        ("ay", "The house is big.", "Uta jach'a.", "House is big."),
        (
            "ay",
            "The house is not big.",
            "Uta janiw jach'a.",
            "House is not big.",
        ),
        (
            "ay",
            "The dog sees the house.",
            "Anu uta uñji.",
            "Dog sees house.",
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

    // Lexical & script detection across all 10 Wave-11 languages (110 built-ins!).
    let store = PackStore::with_builtins();
    for (sample, expected) in [
        ("Su cane bidet sa domo.", "sc"),
        ("De hûn sjocht it hûs.", "fy"),
        ("Hús er ikki stórt.", "fo"),
        ("Lo can vei l'ostal.", "oc"),
        ("Ti n'eo ket bras.", "br"),
        ("Эт өйҙө күрә.", "ba"),
        ("Пӳрт пысӑк мар.", "cv"),
        ("Embwa eraba ennyumba.", "lg"),
        ("Qimmip illu takuaa.", "kl"),
        ("Anu uta uñji.", "ay"),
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

    // Luganda rejects wrong noun-class verb agreement and refuses missing class forms.
    let lg = tag("lg");
    assert!(
        SentenceAnalysis::read("Embwa alaba ennyumba.", &lg).is_err(),
        "Luganda class-9 `embwa` must reject class-1 verb `alaba`"
    );
    assert!(
        SentenceAnalysis::read("The dog reads the book.", &en)
            .unwrap()
            .realize(&en, &lg, &[])
            .is_err(),
        "Luganda should refuse missing class-9 form of `okusoma`"
    );

    // Kalaallisut rejects absolutive subject on transitive verb and ergative on intransitive,
    // while accepting ergative subjects on transitive verbs with an implicit object (`Qimmip takuaa.`).
    let kl = tag("kl");
    assert!(
        SentenceAnalysis::read("Qimmeq illu takuaa.", &kl).is_err(),
        "Kalaallisut transitive verb must require ergative `qimmip`, not absolutive `qimmeq`"
    );
    let kl_implicit_obj = SentenceAnalysis::read("Qimmip takuaa.", &kl).expect(
        "Kalaallisut ergative subject on transitive verb with implicit object should parse",
    );
    assert_eq!(
        kl_implicit_obj.analysis.words[0].relation.relation,
        uast_core::UniversalRelation::Nsubj,
        "ergative `Qimmip` in `Qimmip takuaa.` must be Nsubj"
    );
    assert_eq!(
        kl_implicit_obj
            .realize(&kl, &kl, &[])
            .expect("kl->kl Qimmip takuaa round-trip"),
        "Qimmip takuaa."
    );
    let kl_implicit_subj = SentenceAnalysis::read("Qimmeq takuaa.", &kl)
        .expect("Kalaallisut absolutive object with dropped subject should parse");
    assert_eq!(
        kl_implicit_subj.analysis.words[0].relation.relation,
        uast_core::UniversalRelation::Obj,
        "absolutive `Qimmeq` in `Qimmeq takuaa.` must be Obj, not Nsubj"
    );
    assert!(
        SentenceAnalysis::read("Qimmip angivoq.", &kl).is_err(),
        "Kalaallisut intransitive predicate must require absolutive `qimmeq`, not ergative `qimmip`"
    );
}
