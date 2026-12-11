//! End-to-end tests for Milestone 6: cross-lingual yes/no and wh-questions
//! (`Mood=Int`, `PronType=Int`, English subject-auxiliary inversion & `do`-support,
//! Japanese `か`/`？`), degree adverbials (`もっと静かに` <-> `more quietly`),
//! and direct quoted clauses (`「...」と言う` <-> `say "..."`).

use uast_core::{FeatureName, LanguageTag, UPos};
use uast_natural_language::{LanguagePack, PackMetadata, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn yes_no_and_wh_questions_transfer_bidirectionally_between_japanese_and_english() {
    let ja = tag("ja");
    let en = tag("en");
    let de = tag("de");

    // 1. Japanese yes/no question with `か。` (period, not question mark!) ->
    // English inverted `Does ...?` with question mark — never flattened into a
    // declarative statement.
    let ja_yn =
        SentenceAnalysis::read("子供は本を読むか。", &ja).expect("reads ja yes/no question");
    let root = &ja_yn.analysis.words[ja_yn.analysis.root().expect("root")];
    assert!(
        root.features
            .iter()
            .any(|f| f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Int")),
        "question root must carry Mood=Int: {:?}",
        root.features
    );
    assert_eq!(
        ja_yn.realize(&ja, &en, &[]).expect("ja yes/no -> en"),
        "Does child read book?"
    );

    // 2. Japanese i-adjective yes/no question -> English and German inverted copula.
    let ja_adj_q =
        SentenceAnalysis::read("家は大きいか。", &ja).expect("reads ja i-adj yes/no question");
    assert_eq!(
        ja_adj_q.realize(&ja, &en, &[]).expect("ja adj q -> en"),
        "Is house big?"
    );
    assert_eq!(
        ja_adj_q.realize(&ja, &de, &[]).expect("ja adj q -> de"),
        "Ist Haus groß?"
    );
    let ja_adj_neg_q = SentenceAnalysis::read("家は大きくないか？", &ja)
        .expect("reads ja negative i-adj question");
    assert_eq!(
        ja_adj_neg_q
            .realize(&ja, &en, &[])
            .expect("ja neg adj q -> en"),
        "Is house not big?"
    );

    // 3. Japanese wh-questions with negation and potential (`Mood=Int,Pot`) ->
    // English wh-fronting + subject-aux inversion.
    let ja_why_neg =
        SentenceAnalysis::read("なぜ子供は本を読まないか？", &ja).expect("reads ja wh neg q");
    assert_eq!(
        ja_why_neg
            .realize(&ja, &en, &[])
            .expect("ja wh neg q -> en"),
        "Why does child not read book?"
    );
    let ja_why_pot =
        SentenceAnalysis::read("なぜ子供は本を読めないか？", &ja).expect("reads ja wh pot q");
    assert_eq!(
        ja_why_pot
            .realize(&ja, &en, &[])
            .expect("ja wh pot q -> en"),
        "Why can child not read book?"
    );

    // Same analyzed Japanese wh-question lowers to multiple targets (en + de)
    // without reparsing the source.
    let ja_why_big = SentenceAnalysis::read("なぜ家は大きいか？", &ja).expect("reads ja why big q");
    assert_eq!(
        ja_why_big.realize(&ja, &en, &[]).expect("ja why big -> en"),
        "Why is house big?"
    );
    assert_eq!(
        ja_why_big.realize(&ja, &de, &[]).expect("ja why big -> de"),
        "Warum ist Haus groß?"
    );

    // 4. Reverse direction: English inverted yes/no & wh-questions -> Japanese
    // with `か？`.
    let en_yn = SentenceAnalysis::read("Does the child read the book?", &en)
        .expect("reads English yes/no question");
    assert_eq!(
        en_yn.realize(&en, &ja, &[]).expect("en yes/no -> ja"),
        "子供が本を読むか？"
    );
    let en_past_neg_yn = SentenceAnalysis::read("Did the child not read the book?", &en)
        .expect("reads English past neg yes/no question");
    assert_eq!(
        en_past_neg_yn
            .realize(&en, &ja, &[])
            .expect("en past neg yes/no -> ja"),
        "子供が本を読まなかったか？"
    );
    let en_wh = SentenceAnalysis::read("Why does the child not read the book?", &en)
        .expect("reads English wh neg question");
    assert_eq!(
        en_wh.realize(&en, &ja, &[]).expect("en wh neg -> ja"),
        "なぜ子供が本を読まないか？"
    );
}

#[test]
fn quoted_clauses_and_degree_adverbials_transfer_through_omw_concepts() {
    let ja = tag("ja");
    let en = tag("en");

    let mut ja_pack = LanguagePack::new(PackMetadata {
        name: "OMW Japanese Quotes Test".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: Some("Open Multilingual Wordnet".to_string()),
    });
    ja_pack
        .import_omw_tab(
            "01009240-v\tjpn:lemma\t言う\n\
             01908923-a\tjpn:lemma\t静か\n",
        )
        .expect("imports ja omw");
    ja_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "の".to_string(),
        language: ja.clone(),
        upos: Some(UPos::Part),
        ..uast_core::Lexeme::default()
    });

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "OMW English Quotes Test".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "WordNet".to_string(),
        source: Some("Princeton WordNet".to_string()),
    });
    en_pack
        .import_omw_tab(
            "01009240-v\teng:lemma\tsay\n\
             01908923-a\teng:lemma\tquietly\n",
        )
        .expect("imports en omw");
    en_pack
        .import_unimorph(
            "say\tsay\tV;NFIN\n\
             say\tsays\tV;PRS;3;SG\n\
             say\tsaid\tV;PST\n",
        )
        .expect("imports say unimorph");

    let mut store = PackStore::with_builtins();
    store.add(ja_pack);
    store.add(en_pack);

    // 1. Direct quoted clause `「家は大きい」と言う` -> English `"Child says \"house is big\"."`
    assert_eq!(
        store
            .translate_sentence("子供は「家は大きい」と言う。", &ja, &en, &[])
            .expect("translates Japanese quoted clause to English"),
        "Child says \"house is big\"."
    );

    // Same-language Japanese round-trip preserves `「...」と` around the quoted
    // clause, including inner question punctuation (`「家は大きいの？」と`).
    assert_eq!(
        store
            .translate_sentence("子供は「家は大きい」と言う。", &ja, &ja, &[])
            .expect("round-trips Japanese quoted clause"),
        "子供は「家は大きい」と言う。"
    );
    assert_eq!(
        store
            .translate_sentence("子供は「家は大きいの？」と言う。", &ja, &ja, &[])
            .expect("round-trips Japanese quoted question with inner punctuation"),
        "子供は「家は大きいの？」と言う。"
    );

    // 2. Combined wh-question + degree adverbial (`もっと静かに` -> `more quietly`)
    // + quoted clause (`「家は大きい」と`) + potential negative (`言えない`) +
    // sentence-final `の？`!
    assert_eq!(
        store
            .translate_sentence(
                "なぜ子供はもっと静かに「家は大きい」と言えないの？",
                &ja,
                &en,
                &[],
            )
            .expect("translates full wh + degree adverbial + quoted clause + potential neg"),
        "Why can child not say \"house is big\" more quietly?"
    );

    // 3. Direct quoted question at sentence end keeps `?` inside the closing
    // quote and suppresses the redundant trailing matrix period (`big?"`),
    // while preserving the matrix period when further words follow the quote
    // (`"is house big?" quietly.`).
    assert_eq!(
        store
            .translate_sentence("子供は「家は大きいか？」と言う。", &ja, &en, &[])
            .expect("translates quoted Japanese question to English"),
        "Child says \"is house big?\""
    );
    assert_eq!(
        store
            .translate_sentence("子供は静かに「家は大きいか？」と言う。", &ja, &en, &[])
            .expect("preserves matrix period when adverb follows quoted question"),
        "Child says \"is house big?\" quietly."
    );
}

#[test]
fn english_inverted_copular_adjective_questions_and_german_verb_first_questions() {
    let en = tag("en");
    let de = tag("de");
    let es = tag("es");

    // 1. Unmodified affirmative, negated, and prenominal-adjective English
    // copular questions parse and transfer cleanly.
    let en_adj = SentenceAnalysis::read("Is the house big?", &en)
        .expect("reads English affirmative copular adjective question");
    assert_eq!(
        en_adj.realize(&en, &en, &[]).expect("en adj q -> en"),
        "Is the house big?"
    );
    assert_eq!(
        en_adj.realize(&en, &de, &[]).expect("en adj q -> de"),
        "Ist das Haus groß?"
    );

    let en_neg_adj = SentenceAnalysis::read("Is the house not big?", &en)
        .expect("reads English negated copular adjective question");
    assert_eq!(
        en_neg_adj
            .realize(&en, &en, &[])
            .expect("en neg adj q -> en"),
        "Is the house not big?"
    );
    assert_eq!(
        en_neg_adj
            .realize(&en, &de, &[])
            .expect("en neg adj q -> de"),
        "Ist das Haus nicht groß?"
    );

    let en_prenominal = SentenceAnalysis::read("Is the big house white?", &en)
        .expect("reads English copular question with prenominal adjective");
    assert_eq!(
        en_prenominal
            .realize(&en, &en, &[])
            .expect("en prenominal adj q -> en"),
        "Is the big house white?"
    );
    assert_eq!(
        en_prenominal
            .realize(&en, &es, &[])
            .expect("en prenominal adj q -> es"),
        "La casa grande es blanca?"
    );

    // 2. German finite lexical-verb polar questions front the verb (V1), while
    // wh-questions keep V2.
    let en_polar_man = SentenceAnalysis::read("Does the dog see the man?", &en)
        .expect("reads English polar lexical question");
    assert_eq!(
        en_polar_man
            .realize(&en, &de, &[])
            .expect("en polar lexical -> de"),
        "Sieht der Hund den Mann?"
    );
    let en_polar_house = SentenceAnalysis::read("Does the dog see the house?", &en)
        .expect("reads English polar lexical house question");
    assert_eq!(
        en_polar_house
            .realize(&en, &de, &[])
            .expect("en polar house -> de"),
        "Sieht der Hund das Haus?"
    );
    let en_wh_man = SentenceAnalysis::read("Why does the dog see the man?", &en)
        .expect("reads English wh lexical question");
    assert_eq!(
        en_wh_man
            .realize(&en, &de, &[])
            .expect("en wh lexical -> de"),
        "Warum sieht der Hund den Mann?"
    );
}

#[test]
fn japanese_questions_preserve_question_force_in_mandarin_and_enforce_english_subjects_and_agreement()
 {
    let ja = tag("ja");
    let en = tag("en");
    let zh = tag("zh");

    // 1. Japanese `か。` -> Mandarin (`zh`) normalizes `。` to `？` after
    // dropping `か`, rather than flattening the question into a statement.
    let ja_adj_q =
        SentenceAnalysis::read("家は大きいか。", &ja).expect("reads Japanese か。 question");
    let zh_text = ja_adj_q.realize(&ja, &zh, &[]).expect("ja か。 -> zh");
    assert!(
        zh_text.ends_with('？'),
        "Mandarin translation of Japanese か。 question must end in ？, got {zh_text:?}"
    );
    assert!(
        !zh_text.contains('か'),
        "Japanese か must not leak into Mandarin: {zh_text:?}"
    );

    // 2. Subjectless Japanese clauses must NOT produce subjectless English
    // inverted questions or modal/do-support fragments (`Does read book?`).
    for subjectless in [
        "本を読むか。",
        "本を読めるか。",
        "本を読まない。",
        "本を読める。",
        "大きいか。",
    ] {
        let parsed = SentenceAnalysis::read(subjectless, &ja).expect(subjectless);
        assert!(
            parsed.realize(&ja, &en, &[]).is_err(),
            "{subjectless:?} has no subject and must be refused for English"
        );
    }

    // 3. First-person and third-person subjects choose the right English
    // auxiliary/copula agreement (`Do I ...?` / `Am I ...?` / `Does child ...?`).
    let ja_1sg = SentenceAnalysis::read("私は本を読むか。", &ja).expect("reads ja 1sg question");
    assert_eq!(
        ja_1sg.realize(&ja, &en, &[]).expect("ja 1sg -> en"),
        "Do I read book?"
    );
    let ja_1sg_adj =
        SentenceAnalysis::read("私は大きいか。", &ja).expect("reads ja 1sg adj question");
    assert_eq!(
        ja_1sg_adj.realize(&ja, &en, &[]).expect("ja 1sg adj -> en"),
        "Am I big?"
    );
    let ja_1sg_decl =
        SentenceAnalysis::read("私は大きい。", &ja).expect("reads ja 1sg adj declarative");
    assert_eq!(
        ja_1sg_decl
            .realize(&ja, &en, &[])
            .expect("ja 1sg decl -> en"),
        "I am big."
    );
    let ja_3sg = SentenceAnalysis::read("子供は本を読むか。", &ja).expect("reads ja 3sg question");
    assert_eq!(
        ja_3sg.realize(&ja, &en, &[]).expect("ja 3sg -> en"),
        "Does child read book?"
    );

    // 4. Even when a source pack omits Person/Number on `私`, resolving the
    // target pronoun `I`'s intrinsic lexical features still chooses `Do`.
    let mut ja_featureless_pron = LanguagePack::new(PackMetadata {
        name: "Featureless Japanese Pronoun".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ja_featureless_pron.catalog.lexicon.push(uast_core::Lexeme {
        headword: "僕".to_string(),
        language: ja.clone(),
        upos: Some(UPos::Pron),
        concepts: vec!["uast:i".parse().expect("uast:i")],
        inflections: vec![uast_core::Inflection {
            form: "僕".to_string(),
            features: Vec::new(),
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    let mut store = PackStore::with_builtins();
    store.add(ja_featureless_pron);
    assert_eq!(
        store
            .translate_sentence("僕は本を読むか。", &ja, &en, &[])
            .expect("resolves intrinsic target features on I"),
        "Do I read book?"
    );

    // 5. A genuinely unknown pronoun subject (no Person/Number in either source
    // or target lexeme) must refuse present-tense English do-support honestly
    // instead of guessing third-person `Does`.
    let unknown_concept: uast_core::ConceptId = "uast:test_unknown_pron".parse().unwrap();
    let mut ja_unknown = LanguagePack::new(PackMetadata {
        name: "Unknown Ja Pron".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ja_unknown.catalog.lexicon.push(uast_core::Lexeme {
        headword: "あれら".to_string(),
        language: ja.clone(),
        upos: Some(UPos::Pron),
        concepts: vec![unknown_concept.clone()],
        inflections: vec![uast_core::Inflection {
            form: "あれら".to_string(),
            features: Vec::new(),
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    let mut en_unknown = LanguagePack::new(PackMetadata {
        name: "Unknown En Pron".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_unknown.catalog.lexicon.push(uast_core::Lexeme {
        headword: "zorp".to_string(),
        language: en.clone(),
        upos: Some(UPos::Pron),
        concepts: vec![unknown_concept],
        inflections: vec![uast_core::Inflection {
            form: "zorp".to_string(),
            features: Vec::new(),
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    let mut unknown_store = PackStore::with_builtins();
    unknown_store.add(ja_unknown);
    unknown_store.add(en_unknown);
    assert!(
        unknown_store
            .translate_sentence("あれらは本を読むか。", &ja, &en, &[])
            .is_err(),
        "pronoun with unknown person/number must not default to third-person Does"
    );
}

#[test]
fn second_person_copula_and_do_support_and_postpositive_subject_adjectives() {
    let ja = tag("ja");
    let en = tag("en");
    let de = tag("de");
    let you_concept: uast_core::ConceptId = "uast:you".parse().unwrap();

    // 1. Singular second-person subject (`あなた` -> `you`) selects `Are`/`Were`,
    // never third-person `Is`/`Was`, AND `Do you see the man?` -> German
    // selects second-person `Siehst du den Mann?`, never first-person `Sehe`.
    let mut ja_pack = LanguagePack::new(PackMetadata {
        name: "Ja 2sg Test".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ja_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "あなた".to_string(),
        language: ja.clone(),
        upos: Some(UPos::Pron),
        concepts: vec![you_concept.clone()],
        inflections: vec![uast_core::Inflection {
            form: "あなた".to_string(),
            features: vec!["Number=Sing".parse().unwrap(), "Person=2".parse().unwrap()],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "En 2sg + Postpositive Adj Test".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "you".to_string(),
        language: en.clone(),
        upos: Some(UPos::Pron),
        concepts: vec![you_concept.clone()],
        inflections: vec![uast_core::Inflection {
            form: "you".to_string(),
            features: vec![
                "Case=Nom".parse().unwrap(),
                "Number=Sing".parse().unwrap(),
                "Person=2".parse().unwrap(),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    en_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "present".to_string(),
        language: en.clone(),
        upos: Some(UPos::Adj),
        inflections: vec![uast_core::Inflection {
            form: "present".to_string(),
            features: Vec::new(),
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });

    let mut de_pack = LanguagePack::new(PackMetadata {
        name: "De 2sg + 1sg Test".to_string(),
        language: de.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    de_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "du".to_string(),
        language: de.clone(),
        upos: Some(UPos::Pron),
        concepts: vec![you_concept],
        inflections: vec![uast_core::Inflection {
            form: "du".to_string(),
            features: vec![
                "Case=Nom".parse().unwrap(),
                "Number=Sing".parse().unwrap(),
                "Person=2".parse().unwrap(),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    de_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "ich".to_string(),
        language: de.clone(),
        upos: Some(UPos::Pron),
        concepts: vec!["uast:i".parse().unwrap()],
        inflections: vec![uast_core::Inflection {
            form: "ich".to_string(),
            features: vec![
                "Case=Nom".parse().unwrap(),
                "Number=Sing".parse().unwrap(),
                "Person=1".parse().unwrap(),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    de_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "sehen".to_string(),
        language: de.clone(),
        upos: Some(UPos::Verb),
        concepts: vec!["uast:see".parse().unwrap()],
        inflections: vec![
            uast_core::Inflection {
                form: "sehe".to_string(),
                features: vec![
                    "Number=Sing".parse().unwrap(),
                    "Person=1".parse().unwrap(),
                    "Tense=Pres".parse().unwrap(),
                ],
                dialect: None,
            },
            uast_core::Inflection {
                form: "siehst".to_string(),
                features: vec![
                    "Number=Sing".parse().unwrap(),
                    "Person=2".parse().unwrap(),
                    "Tense=Pres".parse().unwrap(),
                ],
                dialect: None,
            },
            uast_core::Inflection {
                form: "sieht".to_string(),
                features: vec![
                    "Number=Sing".parse().unwrap(),
                    "Person=3".parse().unwrap(),
                    "Tense=Pres".parse().unwrap(),
                ],
                dialect: None,
            },
        ],
        ..uast_core::Lexeme::default()
    });

    let mut store = PackStore::with_builtins();
    store.add(ja_pack);
    store.add(en_pack);
    store.add(de_pack);

    // Singular `you` bare predicates (present and past):
    assert_eq!(
        store
            .translate_sentence("あなたは大きいか。", &ja, &en, &[])
            .expect("ja 2sg pres -> en"),
        "Are you big?"
    );
    assert_eq!(
        store
            .translate_sentence("あなたは大きかったか。", &ja, &en, &[])
            .expect("ja 2sg past -> en"),
        "Were you big?"
    );

    // Distinct 1st vs 2nd person German forms from English `Do` questions:
    assert_eq!(
        store
            .translate_sentence("Do you see the man?", &en, &de, &[])
            .expect("en 2sg do -> de"),
        "Siehst du den Mann?"
    );
    assert_eq!(
        store
            .translate_sentence("Do I see the man?", &en, &de, &[])
            .expect("en 1sg do -> de"),
        "Sehe ich den Mann?"
    );

    // Postpositive adjective on the subject in a modal question does not split
    // the subject from the lexical verb predicate:
    let modal_postpositive = store
        .read_sentence("Can the child present read the book?", &en)
        .expect("reads modal question with postpositive subject adjective");
    let root_idx = modal_postpositive.analysis.root().expect("root");
    assert_eq!(
        modal_postpositive.analysis.words[root_idx].lemma.as_deref(),
        Some("read"),
        "verb `read` must remain the clause root, not postpositive `present`"
    );

    // Conversely, in a copular question (`Is the child busy reading the book?`),
    // `busy` is the predicate adjective (NOT a modifier of `child`), so the
    // unsupported participial complement `reading the book` is refused rather
    // than silently reanalyzing `reading` as the root.
    let mut cop_adj_pack = LanguagePack::new(PackMetadata {
        name: "Cop Adj Test".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    cop_adj_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "busy".to_string(),
        language: en.clone(),
        upos: Some(UPos::Adj),
        inflections: vec![uast_core::Inflection {
            form: "busy".to_string(),
            features: Vec::new(),
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    cop_adj_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "reading".to_string(),
        language: en.clone(),
        upos: Some(UPos::Verb),
        inflections: vec![uast_core::Inflection {
            form: "reading".to_string(),
            features: Vec::new(),
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    store.add(cop_adj_pack);
    assert!(
        store
            .read_sentence("Is the child busy reading the book?", &en)
            .is_err(),
        "copular question must not swallow predicate `busy` into `child` to promote `reading`"
    );
}

#[test]
fn coordinated_subjects_elided_period_tokens_and_spanish_quote_periods() {
    use uast_core::DependencyAnalysis;
    use uast_natural_language::{Catalog, LanguageProfile, Realizer};

    let en = tag("en");
    let de = tag("de");
    let es = tag("es");
    let ru = tag("ru");
    let you_concept: uast_core::ConceptId = "uast:you".parse().unwrap();

    // 1. Coordinated subjects (`Do the man and the dog see the house?` and
    // 3-part chained `Do the man and the dog and you see the house?`) traverse
    // the full `Conj` subtree and choose plural 3rd (`Sehen`) vs plural 2nd (`Seht`).
    let mut en_coord = LanguagePack::new(PackMetadata {
        name: "English Coord Pron Test".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_coord.catalog.lexicon.push(uast_core::Lexeme {
        headword: "you".to_string(),
        language: en.clone(),
        upos: Some(UPos::Pron),
        concepts: vec![you_concept.clone()],
        inflections: vec![uast_core::Inflection {
            form: "you".to_string(),
            features: vec![
                "Case=Nom".parse().unwrap(),
                "Number=Sing".parse().unwrap(),
                "Person=2".parse().unwrap(),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    let mut de_coord = LanguagePack::new(PackMetadata {
        name: "German Coord Test".to_string(),
        language: de.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    de_coord.catalog.lexicon.push(uast_core::Lexeme {
        headword: "du".to_string(),
        language: de.clone(),
        upos: Some(UPos::Pron),
        concepts: vec![you_concept],
        inflections: vec![uast_core::Inflection {
            form: "du".to_string(),
            features: vec![
                "Case=Nom".parse().unwrap(),
                "Number=Sing".parse().unwrap(),
                "Person=2".parse().unwrap(),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    de_coord.catalog.lexicon.push(uast_core::Lexeme {
        headword: "und".to_string(),
        language: de.clone(),
        upos: Some(UPos::Cconj),
        concepts: vec!["uast:and".parse().unwrap()],
        inflections: vec![uast_core::Inflection {
            form: "und".to_string(),
            features: Vec::new(),
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    de_coord.catalog.lexicon.push(uast_core::Lexeme {
        headword: "sehen".to_string(),
        language: de.clone(),
        upos: Some(UPos::Verb),
        concepts: vec!["uast:see".parse().unwrap()],
        inflections: vec![
            uast_core::Inflection {
                form: "sieht".to_string(),
                features: vec![
                    "Number=Sing".parse().unwrap(),
                    "Person=3".parse().unwrap(),
                    "Tense=Pres".parse().unwrap(),
                ],
                dialect: None,
            },
            uast_core::Inflection {
                form: "seht".to_string(),
                features: vec![
                    "Number=Plur".parse().unwrap(),
                    "Person=2".parse().unwrap(),
                    "Tense=Pres".parse().unwrap(),
                ],
                dialect: None,
            },
            uast_core::Inflection {
                form: "sehen".to_string(),
                features: vec![
                    "Number=Plur".parse().unwrap(),
                    "Person=3".parse().unwrap(),
                    "Tense=Pres".parse().unwrap(),
                ],
                dialect: None,
            },
        ],
        ..uast_core::Lexeme::default()
    });
    let mut store = PackStore::with_builtins();
    store.add(en_coord);
    store.add(de_coord);
    assert_eq!(
        store
            .translate_sentence("Do the man and the dog see the house?", &en, &de, &[])
            .expect("translates coordinated subject question to German"),
        "Sehen der Mann und der Hund das Haus?"
    );
    assert_eq!(
        store
            .translate_sentence(
                "Do the man and the dog and you see the house?",
                &en,
                &de,
                &[]
            )
            .expect(
                "translates 3-part coordinated subject question with 2nd-person final conjunct"
            ),
        "Seht der Mann und der Hund und du das Haus?"
    );

    // 2. When English absorbs the trailing matrix period after a quoted `?`,
    // `Realized::words()` yields no empty token at the end.
    let en_quote_tree = DependencyAnalysis::from_conllu(
        "1\tChild\tchild\tNOUN\t_\tNumber=Sing\t2\tnsubj\t_\t_\n\
         2\tsays\tsay\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n\
         3\t\"\t\"\tPUNCT\t_\tPunctSide=Ini\t6\tpunct\t_\t_\n\
         4\tis\tbe\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t6\tcop\t_\t_\n\
         5\thouse\thouse\tNOUN\t_\tNumber=Sing\t6\tnsubj\t_\t_\n\
         6\tbig\tbig\tADJ\t_\tMood=Int|Number=Sing\t2\tccomp\t_\t_\n\
         7\t?\t?\tPUNCT\t_\t_\t6\tpunct\t_\t_\n\
         8\t\"\t\"\tPUNCT\t_\tPunctSide=Fin\t6\tpunct\t_\t_\n\
         9\t.\t.\tPUNCT\t_\t_\t2\tpunct\t_\t_\n",
    )
    .expect("valid English quote tree");
    let mut en_cat = Catalog::seed_english();
    en_cat.lexicon.push(uast_core::Lexeme {
        headword: "say".to_string(),
        language: en.clone(),
        upos: Some(UPos::Verb),
        inflections: vec![uast_core::Inflection {
            form: "says".to_string(),
            features: vec![
                "Number=Sing".parse().unwrap(),
                "Person=3".parse().unwrap(),
                "Tense=Pres".parse().unwrap(),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    let realized_en = Realizer::new(&en_cat)
        .realize(&en_quote_tree, &en, &LanguageProfile::english())
        .expect("realizes English quoted question");
    assert_eq!(realized_en.text, "Child says \"is house big?\"");
    assert_eq!(
        realized_en.spans.len(),
        en_quote_tree.words.len(),
        "alignment spans must preserve 1-to-1 length with input analysis words"
    );
    let en_tokens: Vec<&str> = realized_en.words().collect();
    assert!(
        en_tokens.iter().all(|tok| !tok.is_empty()),
        "elided period must not leave an empty token in Realized::words(): {en_tokens:?}"
    );
    assert_eq!(en_tokens.last().copied(), Some("\""));

    // 3. Russian absorbs the outer period after a quoted question (`«Ты придёшь?»`),
    // while preserving 1-to-1 span alignment.
    let ru_quote_tree = DependencyAnalysis::from_conllu(
        "1\tОна\tона\tPRON\t_\t_\t2\tnsubj\t_\t_\n\
         2\tспросила\tспросить\tVERB\t_\tTense=Past\t0\troot\t_\t_\n\
         3\t«\t«\tPUNCT\t_\tPunctSide=Ini\t5\tpunct\t_\t_\n\
         4\tТы\tты\tPRON\t_\t_\t5\tnsubj\t_\t_\n\
         5\tпридёшь\tприйти\tVERB\t_\tMood=Int|Tense=Pres\t2\tccomp\t_\t_\n\
         6\t?\t?\tPUNCT\t_\t_\t5\tpunct\t_\t_\n\
         7\t»\t»\tPUNCT\t_\tPunctSide=Fin\t5\tpunct\t_\t_\n\
         8\t.\t.\tPUNCT\t_\t_\t2\tpunct\t_\t_\n",
    )
    .expect("valid Russian quote tree");
    let mut ru_cat = Catalog::seed_russian();
    for (hw, upos, form, feats) in [
        ("она", UPos::Pron, "она", vec![]),
        ("спросить", UPos::Verb, "спросила", vec!["Tense=Past"]),
        ("ты", UPos::Pron, "ты", vec![]),
        ("прийти", UPos::Verb, "придёшь", vec!["Tense=Pres"]),
    ] {
        ru_cat.lexicon.push(uast_core::Lexeme {
            headword: hw.to_string(),
            language: ru.clone(),
            upos: Some(upos),
            inflections: vec![uast_core::Inflection {
                form: form.to_string(),
                features: feats.into_iter().map(|f| f.parse().unwrap()).collect(),
                dialect: None,
            }],
            ..uast_core::Lexeme::default()
        });
    }
    let realized_ru = Realizer::new(&ru_cat)
        .realize(&ru_quote_tree, &ru, &LanguageProfile::russian())
        .expect("realizes Russian quoted question");
    assert!(
        realized_ru.text.ends_with("?»"),
        "Russian must absorb outer period after quoted question, got {:?}",
        realized_ru.text
    );
    assert_eq!(realized_ru.spans.len(), ru_quote_tree.words.len());
    assert!(realized_ru.words().all(|tok| !tok.is_empty()));

    // A quoted symbol (not a `ccomp` clause, e.g. `Напишите знак «?».`) keeps
    // its outer sentence period even when the profile absorbs periods after
    // direct quoted speech.
    let ru_symbol_tree = DependencyAnalysis::from_conllu(
        "1\tНапишите\tнаписать\tVERB\t_\tMood=Imp\t0\troot\t_\t_\n\
         2\tзнак\tзнак\tNOUN\t_\tCase=Acc|Number=Sing\t1\tobj\t_\t_\n\
         3\t«\t«\tPUNCT\t_\tPunctSide=Ini\t4\tpunct\t_\t_\n\
         4\t?\t_\tPUNCT\t_\t_\t2\tappos\t_\t_\n\
         5\t»\t»\tPUNCT\t_\tPunctSide=Fin\t4\tpunct\t_\t_\n\
         6\t.\t.\tPUNCT\t_\t_\t1\tpunct\t_\t_\n",
    )
    .expect("valid Russian quoted-symbol tree");
    for (hw, upos, form, feats) in [
        ("написать", UPos::Verb, "напишите", vec!["Mood=Imp"]),
        ("знак", UPos::Noun, "знак", vec!["Case=Acc", "Number=Sing"]),
    ] {
        ru_cat.lexicon.push(uast_core::Lexeme {
            headword: hw.to_string(),
            language: ru.clone(),
            upos: Some(upos),
            inflections: vec![uast_core::Inflection {
                form: form.to_string(),
                features: feats.into_iter().map(|f| f.parse().unwrap()).collect(),
                dialect: None,
            }],
            ..uast_core::Lexeme::default()
        });
    }
    let realized_ru_symbol = Realizer::new(&ru_cat)
        .realize(&ru_symbol_tree, &ru, &LanguageProfile::russian())
        .expect("realizes Russian quoted symbol");
    assert!(
        realized_ru_symbol.text.ends_with("»."),
        "quoted symbol must keep outer sentence period, got {:?}",
        realized_ru_symbol.text
    );

    // 4. Spanish preserves the outer matrix period after a quoted question
    // (`«... ?».`), unlike English and Russian.
    let es_quote_tree = DependencyAnalysis::from_conllu(
        "1\tElla\tella\tPRON\t_\t_\t2\tnsubj\t_\t_\n\
         2\tpreguntó\tpreguntar\tVERB\t_\tTense=Past\t0\troot\t_\t_\n\
         3\t«\t«\tPUNCT\t_\tPunctSide=Ini\t5\tpunct\t_\t_\n\
         4\t¿\t¿\tPUNCT\t_\tPunctSide=Ini\t5\tpunct\t_\t_\n\
         5\tVienes\tvenir\tVERB\t_\tMood=Int|Tense=Pres\t2\tccomp\t_\t_\n\
         6\t?\t?\tPUNCT\t_\t_\t5\tpunct\t_\t_\n\
         7\t»\t»\tPUNCT\t_\tPunctSide=Fin\t5\tpunct\t_\t_\n\
         8\t.\t.\tPUNCT\t_\t_\t2\tpunct\t_\t_\n",
    )
    .expect("valid Spanish quote tree");
    let mut es_cat = Catalog::seed_spanish();
    for (hw, upos, form, feats) in [
        ("ella", UPos::Pron, "ella", vec![]),
        ("preguntar", UPos::Verb, "preguntó", vec!["Tense=Past"]),
        ("venir", UPos::Verb, "vienes", vec!["Tense=Pres"]),
    ] {
        es_cat.lexicon.push(uast_core::Lexeme {
            headword: hw.to_string(),
            language: es.clone(),
            upos: Some(upos),
            inflections: vec![uast_core::Inflection {
                form: form.to_string(),
                features: feats.into_iter().map(|f| f.parse().unwrap()).collect(),
                dialect: None,
            }],
            ..uast_core::Lexeme::default()
        });
    }
    let realized_es = Realizer::new(&es_cat)
        .realize(&es_quote_tree, &es, &LanguageProfile::spanish())
        .expect("realizes Spanish quoted question");
    assert!(
        realized_es.text.ends_with("?\".") || realized_es.text.ends_with("?»."),
        "Spanish must preserve outer period after closing quotation mark, got {:?}",
        realized_es.text
    );
}
