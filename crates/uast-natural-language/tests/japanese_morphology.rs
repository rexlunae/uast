//! End-to-end tests for deterministic Japanese conjugation/de-inflection,
//! DP lattice segmentation, i-adjective predicates, adverbials, sentence-final
//! particles, cross-lingual negation / `do`-support / potential modality, and
//! Open Multilingual Wordnet (`import_omw_tab`) concept-pack ingestion.

use uast_core::{FeatureName, FeatureValue, LanguageTag, UPos};
use uast_natural_language::{LanguagePack, PackMetadata, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

#[test]
fn japanese_i_adjective_predicates_and_negation_lower_to_multiple_targets() {
    let ja = tag("ja");
    let en = tag("en");
    let es = tag("es");
    let de = tag("de");
    let ru = tag("ru");

    // 1. Plain present i-adjective predicate: 家は大きい。
    let present = SentenceAnalysis::read("家は大きい。", &ja).expect("reads Japanese i-adj clause");
    assert_eq!(
        present.realize(&ja, &en, &[]).expect("ja -> en"),
        "House is big."
    );
    assert_eq!(
        present.realize(&ja, &es, &[]).expect("ja -> es"),
        "Casa es grande."
    );
    assert_eq!(
        present.realize(&ja, &de, &[]).expect("ja -> de"),
        "Haus ist groß."
    );
    // Japanese carries no grammatical Number, while Russian predicate adjectives
    // require Number (`большой` vs `большие`); the realizer must refuse
    // honestly rather than inventing a singular/plural choice.
    assert!(
        present.realize(&ja, &ru, &[]).is_err(),
        "ja -> ru must refuse ambiguous Number rather than inventing one"
    );

    // 2. Inflectional negative i-adjective: 家は大きくない。
    let neg_pres =
        SentenceAnalysis::read("家は大きくない。", &ja).expect("reads negative i-adj clause");
    assert_eq!(
        neg_pres.realize(&ja, &en, &[]).expect("ja neg -> en"),
        "House is not big."
    );
    assert_eq!(
        neg_pres.realize(&ja, &es, &[]).expect("ja neg -> es"),
        "Casa no es grande."
    );
    assert_eq!(
        neg_pres.realize(&ja, &de, &[]).expect("ja neg -> de"),
        "Haus ist nicht groß."
    );

    // Reverse direction: Russian negative bare-adjective predicate (`Дом не большой.`)
    // lowers to Japanese inflectional i-adjective negation (`家が大きくない。`).
    let ru_neg =
        SentenceAnalysis::read("Дом не большой.", &ru).expect("reads Russian negative i-adj");
    assert_eq!(
        ru_neg.realize(&ru, &ja, &[]).expect("ru neg -> ja"),
        "家が大きくない。"
    );

    // 3. Past and past-negative i-adjective: 家は大きかった。 / 家は大きくなかった。
    let past = SentenceAnalysis::read("家は大きかった。", &ja).expect("reads past i-adj clause");
    assert_eq!(
        past.realize(&ja, &en, &[]).expect("ja past -> en"),
        "House was big."
    );
    let neg_past = SentenceAnalysis::read("家は大きくなかった。", &ja)
        .expect("reads past negative i-adj clause");
    assert_eq!(
        neg_past.realize(&ja, &en, &[]).expect("ja neg past -> en"),
        "House was not big."
    );
}

#[test]
fn japanese_verbal_negation_potential_and_english_do_support_cross_bidirectionally() {
    let ja = tag("ja");
    let en = tag("en");

    // 1. Japanese negative verb (`読まない` / `読まなかった`) -> English do-support.
    let ja_neg_pres =
        SentenceAnalysis::read("子供は本を読まない。", &ja).expect("reads Japanese negative verb");
    assert_eq!(
        ja_neg_pres
            .realize(&ja, &en, &[])
            .expect("ja -> en pres neg"),
        "Child does not read book."
    );

    let ja_neg_past = SentenceAnalysis::read("子供は本を読まなかった。", &ja)
        .expect("reads Japanese past negative verb");
    assert_eq!(
        ja_neg_past
            .realize(&ja, &en, &[])
            .expect("ja -> en past neg"),
        "Child did not read book."
    );

    // 2. Japanese potential (`読める` / `読めない`) -> English modal `can`.
    let ja_pot =
        SentenceAnalysis::read("子供は本を読める。", &ja).expect("reads Japanese potential verb");
    assert_eq!(
        ja_pot.realize(&ja, &en, &[]).expect("ja -> en potential"),
        "Child can read book."
    );

    let ja_pot_neg = SentenceAnalysis::read("子供は本を読めない。", &ja)
        .expect("reads Japanese negative potential verb");
    assert_eq!(
        ja_pot_neg
            .realize(&ja, &en, &[])
            .expect("ja -> en negative potential"),
        "Child can not read book."
    );

    // 3. English `do`-support (`The child does not read the book.`) -> Japanese
    // inflectional negation (`子供が本を読まない。`), dropping English `the` and
    // dummy `does`, folding `not` onto `読む`, and inserting Japanese `が`/`を`.
    let en_neg = SentenceAnalysis::read("The child does not read the book.", &en)
        .expect("reads English do-support negation");
    assert_eq!(
        en_neg.realize(&en, &ja, &[]).expect("en -> ja"),
        "子供が本を読まない。"
    );
}

#[test]
fn omw_tab_importer_links_japanese_adverbials_and_verbs_to_english_via_shared_synsets() {
    // Build open-license OMW packs for Japanese and English sharing WordNet
    // synset ConceptIds (`wn:...`), with zero pairwise bilingual mappings.
    let mut ja_pack = LanguagePack::new(PackMetadata {
        name: "OMW Japanese Sample".to_string(),
        language: tag("ja"),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: Some("Open Multilingual Wordnet".to_string()),
    });
    let ja_count = ja_pack
        .import_omw_tab(
            "# Open Multilingual Wordnet (Japanese)\n\
             01009240-v\tjpn:lemma\t言う\n\
             01009240-v\tjpn:def\t0\tto express in words\n\
             01009240-v\tjpn:exe\t0\t言葉を言う\n\
             01908923-a\tjpn:lemma\t静か\n\
             00046287-r\tjpn:lemma\tゆっくり\n\
             06286395-n\tjpn:lemma\t言葉\n",
        )
        .expect("imports Japanese OMW tab including 4-column indexed metadata rows");
    assert_eq!(
        ja_count, 4,
        "skips 4-column :def/:exe metadata rows and imports 4 lemma rows"
    );
    // Add sentence-final particle `よ` so discourse particle handling is exercised.
    ja_pack.catalog.lexicon.push(uast_core::Lexeme {
        headword: "よ".to_string(),
        language: tag("ja"),
        upos: Some(UPos::Part),
        ..uast_core::Lexeme::default()
    });

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "OMW English Sample".to_string(),
        language: tag("en"),
        version: "0.1.0".to_string(),
        license: "WordNet".to_string(),
        source: Some("Princeton WordNet".to_string()),
    });
    let en_count = en_pack
        .import_omw_tab(
            "01009240-v\teng:lemma\tsay\n\
             01908923-a\teng:lemma\tquietly\n\
             00046287-r\teng:lemma\tslowly\n\
             06286395-n\teng:lemma\tword\n",
        )
        .expect("imports English OMW tab");
    assert_eq!(en_count, 4);
    en_pack
        .import_unimorph(
            "word\tword\tN;SG\n\
             word\twords\tN;PL\n",
        )
        .expect("word inflections");

    // Malformed OMW rows are rejected clearly.
    assert!(ja_pack.import_omw_tab("bad-row-without-tabs").is_err());
    assert!(
        ja_pack
            .import_omw_tab("01009240-z\tjpn:lemma\t言う")
            .is_err()
    );

    let mut store = PackStore::with_builtins();
    store.add(ja_pack);
    store.add(en_pack);

    // Japanese Godan potential negative (`言えない`) + adverbial (`ゆっくり`) +
    // sentence-final discourse particle (`よ`) -> English via shared `wn:` concepts!
    let translated = store
        .translate_sentence(
            "子供はゆっくり言葉を言えないよ。",
            &tag("ja"),
            &tag("en"),
            &[],
        )
        .expect("translates OMW Japanese adverbial + potential negative + particle");
    assert_eq!(translated, "Child can not say word slowly.");

    // Japanese na-adjective + adverbial `に` (`静かに`) + potential negative
    // (`言えない`) + sentence-final particle (`よ`), even when ICU glues
    // `静`+`かに` and `言`+`えないよ` across word/particle boundaries!
    let translated_na_adv = store
        .translate_sentence(
            "子供は静かに言葉を言えないよ。",
            &tag("ja"),
            &tag("en"),
            &[],
        )
        .expect("translates Japanese na-adj+に adverbial + potential negative + particle");
    assert_eq!(translated_na_adv, "Child can not say word quietly.");
}

#[test]
fn review_regressions_interrogative_ambiguity_existential_punctuation_and_infinitive() {
    let ja = tag("ja");
    let en = tag("en");

    // 1. Japanese question particle `か` preserves interrogative force into an
    // English yes/no question (`子供は本を読むか。` -> `"Does child read book?"`),
    // never silently flattening into a declarative statement.
    let mut ja_pack = LanguagePack::new(PackMetadata {
        name: "Japanese Review Test Pack".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    for (word, upos) in [("の", UPos::Part), ("食べる", UPos::Verb)] {
        ja_pack.catalog.lexicon.push(uast_core::Lexeme {
            headword: word.to_string(),
            language: ja.clone(),
            upos: Some(upos),
            ..uast_core::Lexeme::default()
        });
    }
    let mut store = PackStore::with_builtins();
    store.add(ja_pack);
    assert_eq!(
        store
            .translate_sentence("子供は本を読むか。", &ja, &en, &[])
            .expect("question particle `か` lowers to an English yes/no question"),
        "Does child read book?"
    );

    // 2. Ichidan `食べられる` is ambiguous between potential (`Mood=Pot`) and
    // passive (`Voice=Pass`), so analysis must report ambiguity rather than
    // silently committing to potential.
    let err = store
        .read_sentence("子供は食べられる。", &ja)
        .expect_err("ambiguous Ichidan potential/passive must be refused");
    assert!(
        err.to_string().contains("ambiguous"),
        "expected ambiguity error for 食べられる, got: {err}"
    );
    // Unambiguous Godan passive (`読まれない`) parses cleanly with `Voice=Pass`.
    let passive = SentenceAnalysis::read("本は読まれない。", &ja)
        .expect("unambiguous Godan negative passive reads");
    let root = &passive.analysis.words[passive.analysis.root().expect("root")];
    assert_eq!(root.lemma.as_deref(), Some("読む"));
    assert!(
        root.features
            .iter()
            .any(|f| f.name == FeatureName::VOICE && f.values.iter().any(|v| v.as_str() == "Pass")),
        "expected Voice=Pass on 読まれない, got {:?}",
        root.features
    );

    // 3. Negative existential `なかった` recovers `ある` (`Polarity=Neg|Tense=Past`).
    let neg_exist =
        SentenceAnalysis::read("本がなかった。", &ja).expect("reads Japanese negative existential");
    let exist_root = &neg_exist.analysis.words[neg_exist.analysis.root().expect("root")];
    assert_eq!(exist_root.lemma.as_deref(), Some("ある"));
    assert!(
        exist_root
            .features
            .iter()
            .any(|f| f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past")),
        "expected Tense=Past on なかった, got {:?}",
        exist_root.features
    );
    assert!(
        exist_root.features.iter().any(
            |f| f.name == FeatureName::POLARITY && f.values.iter().any(|v| v.as_str() == "Neg")
        ),
        "expected Polarity=Neg on なかった, got {:?}",
        exist_root.features
    );

    // 4. Japanese sentence-final particle `の` stays before terminal `。` on
    // same-language realization (`家は大きいの。`, never `家は大きい。の`).
    let ja_final = SentenceAnalysis::read("家は大きいの。", &ja)
        .expect("reads Japanese i-adj with sentence-final の");
    assert_eq!(
        ja_final.realize(&ja, &ja, &[]).expect("ja -> ja roundtrip"),
        "家は大きいの。"
    );

    // 5. English `did not read` assigns `Tense=Past` to `did` and `VerbForm=Inf`
    // (with no finite `Tense`) to `read`, rejects finite `did not reads`, and
    // lowers past negation to Japanese `子供が本を読まなかった。`.
    let en_past_neg = SentenceAnalysis::read("The child did not read the book.", &en)
        .expect("reads English past do-support negation");
    let did = en_past_neg
        .analysis
        .words
        .iter()
        .find(|w| w.form == "did")
        .expect("did");
    let read = en_past_neg
        .analysis
        .words
        .iter()
        .find(|w| w.form == "read")
        .expect("read");
    assert!(
        did.features
            .iter()
            .any(|f| f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past")),
        "did must carry Tense=Past: {:?}",
        did.features
    );
    assert!(
        read.features
            .iter()
            .any(|f| f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::INF)),
        "governed read must carry VerbForm=Inf: {:?}",
        read.features
    );
    assert!(
        !read.features.iter().any(|f| f.name == FeatureName::TENSE),
        "governed bare infinitive read must not carry finite Tense: {:?}",
        read.features
    );
    assert!(
        SentenceAnalysis::read("The child did not reads the book.", &en).is_err(),
        "English `did` must reject finite `reads`"
    );
    assert_eq!(
        en_past_neg
            .realize(&en, &ja, &[])
            .expect("en past neg -> ja"),
        "子供が本を読まなかった。"
    );

    // 6. Tiered PackStore precedence: a higher-precedence tier (tier 0, freq 10)
    // outranks a lower-precedence tier (tier 1, freq 20) for the same concept
    // while retaining lower-tier vocabulary for concepts absent from tier 0.
    let mut ja_tier = LanguagePack::new(PackMetadata {
        name: "JA Tiered".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ja_tier
        .import_omw_tab(
            "01009240-v\tjpn:lemma\t言う\n\
             01908923-a\tjpn:lemma\t静か\n\
             06286395-n\tjpn:lemma\t言葉\n",
        )
        .expect("ja omw");
    let mut en_lower = LanguagePack::new(PackMetadata {
        name: "EN Lower Tier".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_lower
        .import_omw_tab(
            "01009240-v\teng:lemma\tsay\n\
             01908923-a\teng:lemma\tquietly\n\
             06286395-n\teng:lemma\tword\n",
        )
        .expect("en lower omw");
    en_lower
        .import_unimorph("word\tword\tN;SG\nword\twords\tN;PL\n")
        .expect("word unimorph");
    for lexeme in &mut en_lower.catalog.lexicon {
        if lexeme.headword == "quietly" {
            lexeme.frequency = 20;
        }
    }
    let mut en_higher = LanguagePack::new(PackMetadata {
        name: "EN Higher Tier".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_higher
        .import_omw_tab("01908923-a\teng:lemma\tsoftly\n")
        .expect("en higher omw");
    for lexeme in &mut en_higher.catalog.lexicon {
        if lexeme.headword == "softly" {
            lexeme.frequency = 10;
        }
    }
    let mut tiered = PackStore::with_builtins();
    tiered.add_in_tier(0, en_higher);
    tiered.add_in_tier(1, ja_tier);
    tiered.add_in_tier(1, en_lower);
    assert_eq!(
        tiered
            .translate_sentence("子供は静かに言葉を言えない。", &ja, &en, &[])
            .expect("tiered translation"),
        "Child can not say word softly."
    );

    // 7. Same-tier dialect vs base packs share one tier rank so corpus
    // frequency decides between distinct synonyms (`en-GB` `softly` freq 10 vs
    // `en` `quietly` freq 20 both in tier 0 -> `quietly`).
    let en_gb = tag("en-GB");
    let mut en_gb_pack = LanguagePack::new(PackMetadata {
        name: "EN-GB Same Tier".to_string(),
        language: en_gb.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_gb_pack
        .import_omw_tab("01908923-a\teng:lemma\tsoftly\n")
        .expect("en-gb omw");
    for lexeme in &mut en_gb_pack.catalog.lexicon {
        if lexeme.headword == "softly" {
            lexeme.frequency = 10;
        }
    }
    let mut same_tier = PackStore::with_builtins();
    same_tier.add_in_tier(0, en_gb_pack);
    same_tier.add_in_tier(0, {
        let mut p = LanguagePack::new(PackMetadata {
            name: "EN Base Same Tier".to_string(),
            language: en.clone(),
            version: "0.1.0".to_string(),
            license: "MIT".to_string(),
            source: None,
        });
        p.import_omw_tab(
            "01009240-v\teng:lemma\tsay\n\
             01908923-a\teng:lemma\tquietly\n\
             06286395-n\teng:lemma\tword\n",
        )
        .expect("en base omw");
        p.import_unimorph("word\tword\tN;SG\nword\twords\tN;PL\n")
            .expect("word unimorph");
        for lexeme in &mut p.catalog.lexicon {
            if lexeme.headword == "quietly" {
                lexeme.frequency = 20;
            }
        }
        p
    });
    same_tier.add_in_tier(0, {
        let mut p = LanguagePack::new(PackMetadata {
            name: "JA Same Tier".to_string(),
            language: ja.clone(),
            version: "0.1.0".to_string(),
            license: "MIT".to_string(),
            source: None,
        });
        p.import_omw_tab(
            "01009240-v\tjpn:lemma\t言う\n\
             01908923-a\tjpn:lemma\t静か\n\
             06286395-n\tjpn:lemma\t言葉\n",
        )
        .expect("ja omw");
        p
    });
    assert_eq!(
        same_tier
            .translate_sentence("子供は静かに言葉を言えない。", &ja, &en_gb, &[])
            .expect("same-tier dialect vs base uses frequency"),
        "Child can not say word quietly."
    );

    // 8. Listed English alternate infinitive spelling (`analyze` with
    // `VerbForm=Inf` under headword `analyse`) is accepted after `did`.
    let mut en_spelling = LanguagePack::new(PackMetadata {
        name: "EN Alternate Infinitive".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_spelling.catalog.lexicon.push(uast_core::Lexeme {
        headword: "analyse".to_string(),
        language: en.clone(),
        upos: Some(UPos::Verb),
        inflections: vec![uast_core::Inflection {
            form: "analyze".to_string(),
            features: vec!["VerbForm=Inf".parse().expect("VerbForm=Inf")],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    let mut spelling_store = PackStore::with_builtins();
    spelling_store.add(en_spelling);
    let analysed = spelling_store
        .read_sentence("The child did not analyze the book.", &en)
        .expect("accepts listed alternate bare infinitive spelling after did");
    let verb = analysed
        .analysis
        .words
        .iter()
        .find(|w| w.form == "analyze")
        .expect("analyze");
    assert_eq!(verb.lemma.as_deref(), Some("analyse"));
    assert!(
        verb.features
            .iter()
            .any(|f| f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::INF)),
        "analyze must carry VerbForm=Inf: {:?}",
        verb.features
    );

    // 9. Orthographic variants of the same Japanese adjective sense (`いい` and
    // `よい` both bound to the same WordNet concept) canonicalize cleanly
    // instead of raising a false ambiguity error on `家はよかった。`.
    let mut ja_good = LanguagePack::new(PackMetadata {
        name: "JA Good Variants".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ja_good
        .import_omw_tab(
            "01123148-a\tjpn:lemma\tいい\n\
             01123148-a\tjpn:lemma\tよい\n",
        )
        .expect("ja good omw");
    let mut en_good = LanguagePack::new(PackMetadata {
        name: "EN Good".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_good
        .import_omw_tab("01123148-a\teng:lemma\tgood\n")
        .expect("en good omw");
    let mut good_store = PackStore::with_builtins();
    good_store.add(ja_good);
    good_store.add(en_good);
    assert_eq!(
        good_store
            .translate_sentence("家はよかった。", &ja, &en, &[])
            .expect("いい/よい variants of same sense do not falsely trigger ambiguity"),
        "House was good."
    );

    // 10. `よい` / `いい` irregular forms preserve their `よ` stem and suffix
    // morpheme boundary (`0..3` root, `3..15` suffix `くなくて`).
    let mut yoi_catalog = uast_natural_language::Catalog::default();
    yoi_catalog.lexicon.push(uast_core::Lexeme {
        headword: "よい".to_string(),
        language: ja.clone(),
        upos: Some(UPos::Adj),
        ..uast_core::Lexeme::default()
    });
    let yoi_morph = uast_natural_language::JapaneseMorphology::new(
        &yoi_catalog,
        &uast_natural_language::LanguageProfile::japanese().case_marking,
    );
    let piece = uast_natural_language::Piece {
        text: "よくなくて".to_string(),
        span: uast_core::Span::new(0, "よくなくて".len() as u64).expect("span"),
    };
    let units = yoi_morph.read(&[piece]);
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].morphemes.len(), 2);
    assert_eq!(units[0].morphemes[0].form, "よい");
    assert_eq!(units[0].morphemes[0].segments.len(), 1);
    assert_eq!(units[0].morphemes[0].segments[0], 0..3);
    assert_eq!(units[0].morphemes[1].form, "くなくて");
    assert_eq!(units[0].morphemes[1].segments.len(), 1);
    assert_eq!(units[0].morphemes[1].segments[0], 3..15);
}
