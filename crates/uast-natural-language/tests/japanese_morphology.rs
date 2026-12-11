//! End-to-end tests for deterministic Japanese conjugation/de-inflection,
//! DP lattice segmentation, i-adjective predicates, adverbials, sentence-final
//! particles, cross-lingual negation / `do`-support / potential modality, and
//! Open Multilingual Wordnet (`import_omw_tab`) concept-pack ingestion.

use uast_core::{LanguageTag, UPos};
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
             01009240-v\tjpn:def\tto express in words\n\
             01908923-a\tjpn:lemma\t静か\n\
             00046287-r\tjpn:lemma\tゆっくり\n\
             06286395-n\tjpn:lemma\t言葉\n",
        )
        .expect("imports Japanese OMW tab");
    assert_eq!(ja_count, 4, "skips :def row and imports 4 lemma rows");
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
