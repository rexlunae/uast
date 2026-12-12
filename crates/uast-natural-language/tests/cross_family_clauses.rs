use uast_core::{ConceptId, Inflection, LanguageTag, Lexeme, UPos};
use uast_natural_language::{Catalog, LanguagePack, PackMetadata, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_seed(text: &str, from: &str, into: &str) -> String {
    let from_tag = tag(from);
    let into_tag = tag(into);
    SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|err| panic!("failed to read {text:?} as {from}: {err}"))
        .realize(&from_tag, &into_tag, &[])
        .unwrap_or_else(|err| panic!("failed to realize {text:?} from {from} into {into}: {err}"))
}

#[test]
fn chinese_negation_modals_and_questions_lower_across_languages() {
    let zh = tag("zh");
    let en = tag("en");
    let ru = tag("ru");
    let ja = tag("ja");
    let id = tag("id");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");

    // 1. Negated transitive clause: one Chinese analysis -> multiple targets.
    let neg = SentenceAnalysis::read("我不喜欢猫。", &zh).expect("reads negated Chinese clause");
    assert_eq!(
        neg.realize(&zh, &en, &[]).expect("zh->en"),
        "I do not like cat."
    );
    assert_eq!(
        neg.realize(&zh, &id, &[]).expect("zh->id"),
        "Saya tidak suka kucing."
    );

    // 2. Negated modal clause: one Chinese analysis -> 7 target languages.
    let dog_modal =
        SentenceAnalysis::read("狗不能看房子。", &zh).expect("reads Chinese modal negation");
    assert_eq!(
        dog_modal.realize(&zh, &en, &[]).expect("zh->en dog modal"),
        "Dog can not see house."
    );
    assert_eq!(
        dog_modal.realize(&zh, &ru, &[]).expect("zh->ru dog modal"),
        "Собака не может видеть дом."
    );
    assert_eq!(
        dog_modal.realize(&zh, &de, &[]).expect("zh->de dog modal"),
        "Hund kann Haus nicht sehen."
    );
    assert_eq!(
        dog_modal.realize(&zh, &fr, &[]).expect("zh->fr dog modal"),
        "Chien ne peut pas voir maison."
    );
    assert_eq!(
        dog_modal.realize(&zh, &es, &[]).expect("zh->es dog modal"),
        "Perro no puede ver casa."
    );
    assert_eq!(
        dog_modal.realize(&zh, &ja, &[]).expect("zh->ja dog modal"),
        "犬が家を見られない。"
    );
    assert_eq!(
        dog_modal.realize(&zh, &id, &[]).expect("zh->id dog modal"),
        "Anjing tidak bisa melihat rumah."
    );

    // First-person modal negation across EN, RU, JA, ID.
    let modal = SentenceAnalysis::read("我不能读书。", &zh).expect("reads Chinese 1sg modal");
    assert_eq!(
        modal.realize(&zh, &en, &[]).expect("zh->en modal"),
        "I can not read book."
    );
    assert_eq!(
        modal.realize(&zh, &ru, &[]).expect("zh->ru modal"),
        "Я не могу читать книгу."
    );
    assert_eq!(
        modal.realize(&zh, &ja, &[]).expect("zh->ja modal"),
        "私が本を読めない。"
    );
    assert_eq!(
        modal.realize(&zh, &id, &[]).expect("zh->id modal"),
        "Saya tidak bisa membaca buku."
    );

    // 3. Polar question with sentence-final `吗`: zh -> en.
    let polar = SentenceAnalysis::read("我喜欢猫吗？", &zh).expect("reads Chinese polar question");
    assert_eq!(
        polar.realize(&zh, &en, &[]).expect("zh->en polar"),
        "Do I like cat?"
    );

    // 4. English/German/Japanese -> Chinese polar question inserts `吗`,
    //    while wh-questions omit `吗`.
    assert_eq!(
        translate_seed("Does the child read the book?", "en", "zh"),
        "孩子读书吗？"
    );
    assert_eq!(
        translate_seed("Why does the child not read the book?", "en", "zh"),
        "为什么孩子不读书？"
    );
    assert_eq!(
        translate_seed("The dog can not see the house.", "en", "zh"),
        "狗不能看房子。"
    );
    assert_eq!(
        translate_seed("Kann der Hund das Haus sehen?", "de", "zh"),
        "狗能看房子吗？"
    );
    assert_eq!(
        translate_seed("私は本を読めない。", "ja", "zh"),
        "我不能读书。"
    );

    // 5. Chinese wh-question and polar modal question into EN, DE, ID.
    let wh = SentenceAnalysis::read("为什么我不能读书？", &zh).expect("reads Chinese wh-question");
    assert_eq!(
        wh.realize(&zh, &en, &[]).expect("zh->en wh"),
        "Why can I not read book?"
    );
    assert_eq!(
        wh.realize(&zh, &id, &[]).expect("zh->id wh"),
        "Mengapa saya tidak bisa membaca buku?"
    );
    let polar_modal =
        SentenceAnalysis::read("狗能看房子吗？", &zh).expect("reads Chinese polar modal question");
    assert_eq!(
        polar_modal
            .realize(&zh, &en, &[])
            .expect("zh->en polar modal"),
        "Can dog see house?"
    );
    assert_eq!(
        polar_modal
            .realize(&zh, &de, &[])
            .expect("zh->de polar modal"),
        "Kann Hund Haus sehen?"
    );
    let wh_modal = SentenceAnalysis::read("为什么狗不能看房子？", &zh)
        .expect("reads Chinese wh-modal question");
    assert_eq!(
        wh_modal.realize(&zh, &de, &[]).expect("zh->de wh modal"),
        "Warum kann Hund Haus nicht sehen?"
    );

    // 6. Unknown Chinese words are refused honestly by LexiconMorphology.
    assert!(
        SentenceAnalysis::read("我喜欢龙。", &zh).is_err(),
        "unknown Chinese word must be refused"
    );
}

#[test]
fn indonesian_negation_modals_questions_and_subordination_lower_across_languages() {
    let id = tag("id");
    let en = tag("en");
    let ru = tag("ru");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let ja = tag("ja");
    let zh = tag("zh");

    // 1. Negated transitive clause.
    let see_neg = SentenceAnalysis::read("Anjing tidak melihat rumah.", &id)
        .expect("reads Indonesian negation");
    assert_eq!(
        see_neg.realize(&id, &en, &[]).expect("id->en"),
        "Dog does not see house."
    );
    assert_eq!(
        see_neg.realize(&id, &ru, &[]).expect("id->ru"),
        "Собака не видит дом."
    );
    assert_eq!(
        see_neg.realize(&id, &zh, &[]).expect("id->zh"),
        "狗不看房子。"
    );

    // 2. Negated modal clause: one Indonesian analysis -> 7 target languages.
    let modal = SentenceAnalysis::read("Anjing tidak bisa melihat rumah.", &id)
        .expect("reads Indonesian negated modal");
    assert_eq!(
        modal.realize(&id, &en, &[]).expect("id->en modal"),
        "Dog can not see house."
    );
    assert_eq!(
        modal.realize(&id, &ru, &[]).expect("id->ru modal"),
        "Собака не может видеть дом."
    );
    assert_eq!(
        modal.realize(&id, &de, &[]).expect("id->de modal"),
        "Hund kann Haus nicht sehen."
    );
    assert_eq!(
        modal.realize(&id, &fr, &[]).expect("id->fr modal"),
        "Chien ne peut pas voir maison."
    );
    assert_eq!(
        modal.realize(&id, &es, &[]).expect("id->es modal"),
        "Perro no puede ver casa."
    );
    assert_eq!(
        modal.realize(&id, &ja, &[]).expect("id->ja modal"),
        "犬が家を見られない。"
    );
    assert_eq!(
        modal.realize(&id, &zh, &[]).expect("id->zh modal"),
        "狗不能看房子。"
    );

    // 3. Wh-question in Indonesian.
    let wh = SentenceAnalysis::read("Mengapa anjing tidak bisa melihat rumah?", &id)
        .expect("reads Indonesian wh-question");
    assert_eq!(
        wh.realize(&id, &en, &[]).expect("id->en wh"),
        "Why can dog not see house?"
    );
    assert_eq!(
        wh.realize(&id, &zh, &[]).expect("id->zh wh"),
        "为什么狗不能看房子？"
    );

    // 4. Japanese/English -> Indonesian.
    assert_eq!(
        translate_seed("私は本を読めない。", "ja", "id"),
        "Saya tidak bisa membaca buku."
    );
    assert_eq!(
        translate_seed("Why does the dog not see the house?", "en", "id"),
        "Mengapa anjing tidak melihat rumah?"
    );
}

#[test]
fn arabic_vso_negation_and_wh_questions_lower_across_languages() {
    let ar = tag("ar");
    let en = tag("en");
    let ru = tag("ru");
    let zh = tag("zh");
    let id = tag("id");

    // 1. Arabic VSO negation with `لا`.
    let neg = SentenceAnalysis::read("لا يرى كلب بيت.", &ar).expect("reads Arabic VSO negation");
    assert_eq!(
        neg.realize(&ar, &en, &[]).expect("ar->en neg"),
        "Dog does not see house."
    );
    assert_eq!(
        neg.realize(&ar, &ru, &[]).expect("ar->ru neg"),
        "Собака не видит дом."
    );
    assert_eq!(
        neg.realize(&ar, &zh, &[]).expect("ar->zh neg"),
        "狗不看房子。"
    );
    assert_eq!(
        neg.realize(&ar, &id, &[]).expect("ar->id neg"),
        "Anjing tidak melihat rumah."
    );

    // 2. Arabic VSO wh-question with `لماذا` and Arabic question mark `؟`.
    let wh =
        SentenceAnalysis::read("لماذا لا يرى كلب بيت؟", &ar).expect("reads Arabic VSO wh-question");
    assert_eq!(
        wh.realize(&ar, &en, &[]).expect("ar->en wh"),
        "Why does dog not see house?"
    );
    assert_eq!(
        wh.realize(&ar, &ru, &[]).expect("ar->ru wh"),
        "Почему собака не видит дом?"
    );
    assert_eq!(
        wh.realize(&ar, &zh, &[]).expect("ar->zh wh"),
        "为什么狗不看房子？"
    );
    assert_eq!(
        wh.realize(&ar, &id, &[]).expect("ar->id wh"),
        "Mengapa anjing tidak melihat rumah?"
    );

    // 3. Lowering into Arabic VSO produces `؟`, VSO order, and proclitic `ال-`.
    assert_eq!(
        translate_seed("Why does the dog not see the house?", "en", "ar"),
        "لماذا لا يرى الكلب البيت؟"
    );

    // 4. Prefixed Arabic definite nouns (`الكلب`, `البيت`) are analyzed via
    //    `AffixMorphology` back to their root concepts across targets.
    let prefixed = SentenceAnalysis::read("لماذا لا يرى الكلب البيت؟", &ar)
        .expect("reads Arabic VSO wh-question with prefixed definite nouns");
    assert_eq!(
        prefixed.realize(&ar, &ru, &[]).expect("ar->ru prefixed"),
        "Почему собака не видит дом?"
    );
    assert_eq!(
        prefixed.realize(&ar, &zh, &[]).expect("ar->zh prefixed"),
        "为什么狗不看房子？"
    );
    assert_eq!(
        prefixed.realize(&ar, &en, &[]).expect("ar->en prefixed"),
        "Why does the dog not see the house?"
    );
    assert_eq!(
        prefixed
            .realize(&ar, &tag("de"), &[])
            .expect("ar->de prefixed"),
        "Warum sieht der Hund das Haus nicht?"
    );
    assert_eq!(
        prefixed
            .realize(&ar, &tag("fr"), &[])
            .expect("ar->fr prefixed"),
        "Pourquoi le chien ne voit pas la maison?"
    );
    let prefixed_decl = SentenceAnalysis::read("لا يرى الكلب البيت.", &ar)
        .expect("reads Arabic VSO declarative negation with prefixed definite nouns");
    assert_eq!(
        prefixed_decl
            .realize(&ar, &tag("es"), &[])
            .expect("ar->es prefixed"),
        "El perro no ve la casa."
    );
}

#[test]
fn japanese_multiline_quoted_question_lowers_through_pack() {
    let mut ja_pack = LanguagePack::new(PackMetadata {
        name: "test-ja".to_string(),
        language: tag("ja"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ja_pack.catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            Lexeme {
                language: tag("ja"),
                headword: "言う".to_string(),
                upos: Some(UPos::Verb),
                inflections: vec![],
                spellings: vec![],
                concepts: vec![ConceptId::new("uast", "say").unwrap()],
                frequency: 0,
                valency: uast_core::Valency::Transitive,
            },
            Lexeme {
                language: tag("ja"),
                headword: "好き".to_string(),
                upos: Some(UPos::Adj),
                inflections: vec![],
                spellings: vec![],
                concepts: vec![ConceptId::new("uast", "fond").unwrap()],
                frequency: 0,
                valency: uast_core::Valency::Unknown,
            },
            Lexeme {
                language: tag("ja"),
                headword: "静か".to_string(),
                upos: Some(UPos::Adj),
                inflections: vec![Inflection {
                    form: "静かに".to_string(),
                    features: vec![],
                    dialect: None,
                }],
                spellings: vec![],
                concepts: vec![ConceptId::new("uast", "quiet").unwrap()],
                frequency: 0,
                valency: uast_core::Valency::Unknown,
            },
        ],
    };
    let mut zh_pack = LanguagePack::new(PackMetadata {
        name: "test-zh".to_string(),
        language: tag("zh"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    zh_pack.catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![Lexeme {
            language: tag("zh"),
            headword: "说".to_string(),
            upos: Some(UPos::Verb),
            inflections: vec![],
            spellings: vec![],
            concepts: vec![ConceptId::new("uast", "say").unwrap()],
            frequency: 0,
            valency: uast_core::Valency::Transitive,
        }],
    };
    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "test-en".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack.catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![Lexeme {
            language: tag("en"),
            headword: "say".to_string(),
            upos: Some(UPos::Verb),
            inflections: vec![
                Inflection {
                    form: "say".to_string(),
                    features: vec!["VerbForm=Inf".parse().unwrap()],
                    dialect: None,
                },
                Inflection {
                    form: "say".to_string(),
                    features: vec!["Tense=Pres".parse().unwrap()],
                    dialect: None,
                },
                Inflection {
                    form: "says".to_string(),
                    features: vec![
                        "Number=Sing".parse().unwrap(),
                        "Person=3".parse().unwrap(),
                        "Tense=Pres".parse().unwrap(),
                    ],
                    dialect: None,
                },
                Inflection {
                    form: "said".to_string(),
                    features: vec!["Tense=Past".parse().unwrap()],
                    dialect: None,
                },
            ],
            spellings: vec![],
            concepts: vec![ConceptId::new("uast", "say").unwrap()],
            frequency: 0,
            valency: uast_core::Valency::Transitive,
        }],
    };
    let mut store = PackStore::with_builtins();
    store.add(ja_pack);
    store.add(zh_pack);
    store.add(en_pack);

    // Check ASCII `?` and `の?` on a potential-negative quoted question.
    let analysis = store
        .read_sentence("なぜ私は「家は大きい」と言えないの?", &tag("ja"))
        .expect("reads Japanese quoted potential-negative question with の?");
    assert_eq!(
        store
            .realize_analysis(&analysis, &tag("ja"), &tag("en"), &[])
            .expect("ja->en"),
        "Why can I not say \"house is big\"?"
    );
    assert_eq!(
        store
            .realize_analysis(&analysis, &tag("ja"), &tag("zh"), &[])
            .expect("ja->zh"),
        "为什么我不能说「房子是大」？"
    );
}

#[test]
fn milestone_10_review_regressions_are_covered() {
    let zh = tag("zh");
    let id = tag("id");
    let ar = tag("ar");
    let en = tag("en");

    // 1. Post-modal negation (`能不看`, `bisa tidak melihat`) scopes over the
    //    complement verb rather than the modal; refuse honestly rather than
    //    flipping the meaning into pre-modal negation (`不能看`).
    assert!(
        SentenceAnalysis::read("狗能不看房子吗？", &zh).is_err(),
        "Chinese complement-scope post-modal negation must be refused"
    );
    assert!(
        SentenceAnalysis::read("Anjing bisa tidak melihat rumah.", &id).is_err(),
        "Indonesian complement-scope post-modal negation must be refused"
    );

    // 2. Arabic same-language round trip preserves bound `ال-` on prefix-derived
    //    definite nouns (`لا يرى الكلب البيت.` -> `لا يرى الكلب البيت.`).
    let ar_clause =
        SentenceAnalysis::read("لا يرى الكلب البيت.", &ar).expect("reads Arabic definite clause");
    assert_eq!(
        ar_clause.realize(&ar, &ar, &[]).expect("ar->ar round trip"),
        "لا يرى الكلب البيت."
    );

    // 3. Japanese wh-question with `か` lowered into Chinese drops `吗`,
    //    while polar `か` keeps `吗`.
    assert_eq!(
        translate_seed("なぜ子供は本を読めないか？", "ja", "zh"),
        "为什么孩子不能读书？"
    );
    assert_eq!(
        translate_seed("子供は本を読むか？", "ja", "zh"),
        "孩子读书吗？"
    );

    // 4. Unpunctuated Chinese polar questions (`我喜欢猫吗`, `我能读书吗`)
    //    lower cleanly into Indonesian and Russian with target `?`.
    assert_eq!(
        translate_seed("我喜欢猫吗", "zh", "id"),
        "Saya suka kucing?"
    );
    assert_eq!(
        translate_seed("我能读书吗", "zh", "ru"),
        "Я могу читать книгу?"
    );

    // 5. Morphology routes (`LexiconMorphology` for Chinese) preserve direct
    //    quotations (`我说 "我喜欢猫"。` and `我说「我喜欢猫吗？」`) with
    //    inner question punctuation intact.
    let mut zh_pack = LanguagePack::new(PackMetadata {
        name: "test-zh-quote".to_string(),
        language: zh.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    zh_pack.catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![Lexeme {
            language: zh.clone(),
            headword: "说".to_string(),
            upos: Some(UPos::Verb),
            inflections: vec![],
            spellings: vec![],
            concepts: vec![ConceptId::new("uast", "say").unwrap()],
            frequency: 0,
            valency: uast_core::Valency::Transitive,
        }],
    };
    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "test-en-quote".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack.catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![Lexeme {
            language: en.clone(),
            headword: "say".to_string(),
            upos: Some(UPos::Verb),
            inflections: vec![
                Inflection {
                    form: "say".to_string(),
                    features: vec!["Tense=Pres".parse().unwrap()],
                    dialect: None,
                },
                Inflection {
                    form: "say".to_string(),
                    features: vec![
                        "Number=Sing".parse().unwrap(),
                        "Person=1".parse().unwrap(),
                        "Tense=Pres".parse().unwrap(),
                    ],
                    dialect: None,
                },
                Inflection {
                    form: "says".to_string(),
                    features: vec![
                        "Number=Sing".parse().unwrap(),
                        "Person=3".parse().unwrap(),
                        "Tense=Pres".parse().unwrap(),
                    ],
                    dialect: None,
                },
            ],
            spellings: vec![],
            concepts: vec![ConceptId::new("uast", "say").unwrap()],
            frequency: 0,
            valency: uast_core::Valency::Transitive,
        }],
    };
    let mut store = PackStore::with_builtins();
    store.add(zh_pack);
    store.add(en_pack);

    let quoted_decl = store
        .read_sentence("我说 \"我喜欢猫\"。", &zh)
        .expect("reads Chinese direct quote through LexiconMorphology");
    assert_eq!(
        store
            .realize_analysis(&quoted_decl, &zh, &en, &[])
            .expect("zh quote -> en"),
        "I say \"I like cat\"."
    );
    let quoted_q = store
        .read_sentence("我说「我喜欢猫吗？」", &zh)
        .expect("reads Chinese direct quoted question through LexiconMorphology");
    assert_eq!(
        store
            .realize_analysis(&quoted_q, &zh, &en, &[])
            .expect("zh quoted question -> en"),
        "I say \"do I like cat?\""
    );
}
