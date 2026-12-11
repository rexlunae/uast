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
}
