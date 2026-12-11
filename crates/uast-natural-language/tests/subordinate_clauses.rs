//! End-to-end tests for Milestone 7:
//! - Cross-lingual adverbial subordinate clauses (`Advcl` + `Mark`: `because`/`から`/`weil`,
//!   `when`/`と`/`wenn`, `if`/`なら`/`falls`, and Japanese `〜ずに` negative converb clauses)
//! - Japanese `na`-adjective copular predicates (`静かだ`/`静かだった`/`静かじゃない`/`静かではない`)
//! - Additive focus (`も` <-> `also`, preserving constituent focus without double case-marking)
//! - Bidirectional direct quotation parsing (`"..."` <-> `「...」と`)
//! - Japanese progressive aspect (`〜ている`/`〜てる`, `〜でいる`/`〜でる`, past/neg/polite)

use uast_core::{ConceptId, FeatureName, Inflection, LanguageTag, Lexeme, UPos, UniversalRelation};
use uast_natural_language::{LanguagePack, PackMetadata, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn lexeme(
    lang: &LanguageTag,
    headword: &str,
    upos: UPos,
    concept: &str,
    forms: &[(&str, &[&str])],
) -> Lexeme {
    Lexeme {
        headword: headword.to_string(),
        language: lang.clone(),
        upos: Some(upos),
        concepts: vec![concept.parse::<ConceptId>().expect("valid concept")],
        inflections: forms
            .iter()
            .map(|(form, feats)| Inflection {
                form: (*form).to_string(),
                features: feats
                    .iter()
                    .map(|f| f.parse().expect("valid feature"))
                    .collect(),
                dialect: None,
            })
            .collect(),
        ..Lexeme::default()
    }
}

fn quiet_and_say_store() -> PackStore {
    let ja = tag("ja");
    let en = tag("en");
    let de = tag("de");
    let es = tag("es");

    let mut ja_pack = LanguagePack::new(PackMetadata {
        name: "Milestone 7 Ja Pack".to_string(),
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
    ja_pack.catalog.lexicon.push(lexeme(
        &ja,
        "見る",
        UPos::Verb,
        "uast:see",
        &[("見る", &["Tense=Pres"])],
    ));
    ja_pack
        .catalog
        .lexicon
        .push(lexeme(&ja, "犬", UPos::Noun, "uast:dog", &[("犬", &[])]));
    ja_pack.catalog.lexicon.push(Lexeme {
        headword: "よ".to_string(),
        language: ja.clone(),
        upos: Some(UPos::Part),
        ..Lexeme::default()
    });

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "Milestone 7 En Pack".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "WordNet".to_string(),
        source: Some("Princeton WordNet".to_string()),
    });
    en_pack
        .import_omw_tab(
            "01009240-v\teng:lemma\tsay\n\
             01908923-a\teng:lemma\tquiet\n",
        )
        .expect("imports en omw");
    en_pack
        .import_unimorph(
            "say\tsay\tV;NFIN\n\
             say\tsays\tV;PRS;3;SG\n\
             say\tsaid\tV;PST\n\
             quiet\tquiet\tADJ\n",
        )
        .expect("imports en unimorph");

    let mut de_pack = LanguagePack::new(PackMetadata {
        name: "Milestone 7 De Pack".to_string(),
        language: de.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    de_pack.catalog.lexicon.push(lexeme(
        &de,
        "ruhig",
        UPos::Adj,
        "wn:01908923-a",
        &[("ruhig", &["Number=Sing"])],
    ));

    let mut es_pack = LanguagePack::new(PackMetadata {
        name: "Milestone 7 Es Pack".to_string(),
        language: es.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    es_pack.catalog.lexicon.push(lexeme(
        &es,
        "tranquilo",
        UPos::Adj,
        "wn:01908923-a",
        &[
            ("tranquilo", &["Gender=Masc", "Number=Sing"]),
            ("tranquila", &["Gender=Fem", "Number=Sing"]),
        ],
    ));

    let mut store = PackStore::with_builtins();
    store.add(ja_pack);
    store.add(en_pack);
    store.add(de_pack);
    store.add(es_pack);
    store
}

#[test]
fn japanese_na_adjective_predicates_cross_bidirectionally_with_tense_and_polarity() {
    let ja = tag("ja");
    let en = tag("en");
    let de = tag("de");
    let es = tag("es");
    let store = quiet_and_say_store();

    // 1. One Japanese `na`-adjective analysis lowers to English, German, and
    // Spanish without reparsing the source.
    let present = store
        .read_sentence("家は静かだ。", &ja)
        .expect("reads Japanese na-adj predicate");
    let root = present.analysis.root().expect("root");
    assert_eq!(present.analysis.words[root].lemma.as_deref(), Some("静か"));
    assert_eq!(present.analysis.words[root].upos, UPos::Adj);
    assert!(
        present
            .analysis
            .words
            .iter()
            .any(|w| w.head == Some(root) && w.relation.relation == UniversalRelation::Cop),
        "copula `だ` must attach as `cop` to na-adjective root"
    );
    assert_eq!(
        store
            .realize_analysis(&present, &ja, &en, &[])
            .expect("ja na-adj -> en"),
        "House is quiet."
    );
    assert_eq!(
        store
            .realize_analysis(&present, &ja, &de, &[])
            .expect("ja na-adj -> de"),
        "Haus ist ruhig."
    );
    assert_eq!(
        store
            .realize_analysis(&present, &ja, &es, &[])
            .expect("ja na-adj -> es"),
        "Casa es tranquila."
    );

    // 2. Past, negative (written & colloquial), past-negative, and polite question.
    assert_eq!(
        store
            .translate_sentence("家は静かだった。", &ja, &en, &[])
            .expect("ja na-adj past -> en"),
        "House was quiet."
    );
    assert_eq!(
        store
            .translate_sentence("家は静かじゃない。", &ja, &en, &[])
            .expect("ja na-adj colloquial neg -> en"),
        "House is not quiet."
    );
    assert_eq!(
        store
            .translate_sentence("家は静かではない。", &ja, &en, &[])
            .expect("ja na-adj written neg -> en"),
        "House is not quiet."
    );
    assert_eq!(
        store
            .translate_sentence("家は静かじゃなかった。", &ja, &en, &[])
            .expect("ja na-adj past neg -> en"),
        "House was not quiet."
    );
    assert_eq!(
        store
            .translate_sentence("家は静かですか？", &ja, &en, &[])
            .expect("ja na-adj question -> en"),
        "Is house quiet?"
    );

    // 3. Reverse direction (English -> Japanese `na`-adjective copula).
    assert_eq!(
        store
            .translate_sentence("The house is quiet.", &en, &ja, &[])
            .expect("en -> ja na-adj pres"),
        "家が静かだ。"
    );
    assert_eq!(
        store
            .translate_sentence("The house was quiet.", &en, &ja, &[])
            .expect("en -> ja na-adj past"),
        "家が静かだった。"
    );
    assert_eq!(
        store
            .translate_sentence("The house is not quiet.", &en, &ja, &[])
            .expect("en -> ja na-adj neg"),
        "家が静かではない。"
    );
    assert_eq!(
        store
            .translate_sentence("The house was not quiet.", &en, &ja, &[])
            .expect("en -> ja na-adj past neg"),
        "家が静かではなかった。"
    );
}

#[test]
fn subordinate_adverbial_clauses_transfer_across_verb_last_and_svo_languages() {
    let ja = tag("ja");
    let en = tag("en");
    let de = tag("de");
    let store = quiet_and_say_store();

    // 1. Japanese causal `から` -> English (`because`) and Japanese round-trip.
    let ja_because = SentenceAnalysis::read("子供は本を読むから、家は大きい。", &ja)
        .expect("reads Japanese causal subordinate clause");
    assert!(
        ja_because
            .analysis
            .words
            .iter()
            .any(|w| w.relation.relation == UniversalRelation::Advcl),
        "subordinate clause must attach as Advcl"
    );
    assert!(
        ja_because
            .analysis
            .words
            .iter()
            .any(|w| w.relation.relation == UniversalRelation::Mark),
        "subordinator `から` must attach as Mark"
    );
    assert_eq!(
        ja_because
            .realize(&ja, &en, &[])
            .expect("ja causal advcl -> en"),
        "House is big because child reads book."
    );

    // 2. Japanese bare i-adjective inside `Advcl` still receives English copula.
    let ja_adj_advcl = SentenceAnalysis::read("家は大きいから、子供は本を読む。", &ja)
        .expect("reads Japanese i-adj subordinate clause");
    assert_eq!(
        ja_adj_advcl
            .realize(&ja, &en, &[])
            .expect("ja i-adj advcl -> en"),
        "Child reads book because house is big."
    );

    // 3. Japanese temporal/conditional `と` and `なら`.
    assert_eq!(
        store
            .translate_sentence("子供は本を読むと、家は静かだ。", &ja, &en, &[])
            .expect("ja と advcl -> en"),
        "House is quiet when child reads book."
    );
    assert_eq!(
        SentenceAnalysis::read("家は大きいなら、子供は本を読む。", &ja)
            .expect("reads Japanese なら conditional clause")
            .realize(&ja, &en, &[])
            .expect("ja なら advcl -> en"),
        "Child reads book if house is big."
    );

    // 4. English trailing & leading subordinate clauses -> Japanese.
    assert_eq!(
        store
            .translate_sentence(
                "The child reads the book because the house is quiet.",
                &en,
                &ja,
                &[],
            )
            .expect("en trailing because -> ja"),
        "家が静かだから子供が本を読む。"
    );
    assert_eq!(
        store
            .translate_sentence(
                "Because the house is quiet, the child reads the book.",
                &en,
                &ja,
                &[],
            )
            .expect("en leading because -> ja"),
        "家が静かだから子供が本を読む。"
    );
    assert_eq!(
        store
            .translate_sentence(
                "When the house is quiet, the child reads the book.",
                &en,
                &ja,
                &[],
            )
            .expect("en leading when -> ja"),
        "家が静かだと子供が本を読む。"
    );

    // 5. German verb-final subordinate clauses (both verbal and copular)
    // cross bidirectionally with English, while rejecting case violations.
    let de_weil = SentenceAnalysis::read("Das Haus ist groß, weil der Hund den Mann sieht.", &de)
        .expect("reads German comma + weil subordinate clause");
    assert_eq!(
        de_weil.realize(&de, &en, &[]).expect("de weil -> en"),
        "The house is big because the dog sees the man."
    );
    let de_cop_weil =
        SentenceAnalysis::read("Der Hund sieht den Mann, weil das Haus groß ist.", &de)
            .expect("reads German copular verb-final subordinate clause");
    assert_eq!(
        de_cop_weil
            .realize(&de, &en, &[])
            .expect("de cop weil -> en"),
        "The dog sees the man because the house is big."
    );
    assert_eq!(
        SentenceAnalysis::read("The house is big because the dog sees the man.", &en)
            .expect("reads English verbal because")
            .realize(&en, &de, &[])
            .expect("en verbal because -> de"),
        "Das Haus ist groß weil der Hund den Mann sieht."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the man because the house is big.", &en)
            .expect("reads English copular because")
            .realize(&en, &de, &[])
            .expect("en copular because -> de"),
        "Der Hund sieht den Mann weil das Haus groß ist."
    );
    assert!(
        SentenceAnalysis::read("Das Haus ist groß, weil der Hund der Mann sieht.", &de).is_err(),
        "nominative object inside German subordinate clause must be refused"
    );

    // 6. Japanese negative converb clause (`読まずに`) attaches as `Advcl`.
    let ja_zuni = store
        .read_sentence("子供は本を読まずに、家を見る。", &ja)
        .expect("reads Japanese ずに negative converb clause");
    assert!(
        ja_zuni
            .analysis
            .words
            .iter()
            .any(|w| w.relation.relation == UniversalRelation::Advcl
                && w.lemma.as_deref() == Some("読む")
                && w.features.iter().any(|f| f.name == FeatureName::POLARITY)),
        "読まず must attach as negated Advcl"
    );

    // 7. Stray Japanese comma inside a clause (not at an Advcl boundary) is refused.
    assert!(
        SentenceAnalysis::read("子供は、本を読む。", &ja).is_err(),
        "stray comma after topic particle must be refused"
    );
}

#[test]
fn additive_focus_bidirectional_quotes_and_japanese_progressive_aspect() {
    let ja = tag("ja");
    let en = tag("en");
    let store = quiet_and_say_store();

    // 1. Additive focus `も` <-> `also` preserves which constituent is focused
    // and never inserts duplicate `が` alongside `も`.
    assert_eq!(
        SentenceAnalysis::read("私も本を読む。", &ja)
            .expect("reads ja 私も")
            .realize(&ja, &en, &[])
            .expect("ja 私も -> en"),
        "I also read book."
    );
    assert_eq!(
        SentenceAnalysis::read("私は本も読む。", &ja)
            .expect("reads ja 本も")
            .realize(&ja, &en, &[])
            .expect("ja 本も -> en"),
        "I read book also."
    );
    assert_eq!(
        SentenceAnalysis::read("I also read the book.", &en)
            .expect("reads en I also")
            .realize(&en, &ja, &[])
            .expect("en I also -> ja"),
        "私も本を読む。"
    );

    // 2. Bidirectional direct quotation (`"..."` <-> `「...」と`).
    assert_eq!(
        store
            .translate_sentence("子供は「家は静かだよ」と言う。", &ja, &en, &[])
            .expect("ja quoted na-adj -> en"),
        "Child says \"house is quiet\"."
    );
    assert_eq!(
        store
            .translate_sentence("The child says \"the house is quiet\".", &en, &ja, &[])
            .expect("en quoted clause -> ja"),
        "子供が「家が静かだ」と言う。"
    );
    assert_eq!(
        store
            .translate_sentence("The child says \"is the house quiet?\"", &en, &en, &[])
            .expect("en quoted question round-trip"),
        "The child says \"is the house quiet?\""
    );
    assert_eq!(
        store
            .translate_sentence(
                "The child says \"does the dog see the house?\"",
                &en,
                &ja,
                &[]
            )
            .expect("en quoted verbal question -> ja"),
        "子供が「犬が家を見るか？」と言う"
    );

    // 3. Japanese standard (`〜ている`/`〜でいる`) and colloquial contracted
    // (`〜てる`/`〜でる`) progressive aspect de-inflection and transfer.
    for (surface, expected_en) in [
        ("子供は本を読んでいる。", "Child reads book."),
        ("子供は本を読んでる。", "Child reads book."),
        ("子供は本を読んでいなかった。", "Child did not read book."),
        ("子供は本を読んでなかった。", "Child did not read book."),
    ] {
        let parsed = SentenceAnalysis::read(surface, &ja).expect(surface);
        let root = parsed.analysis.root().expect("root");
        assert!(
            parsed.analysis.words[root].features.iter().any(|f| {
                f.name.as_str() == "Aspect" && f.values.iter().any(|v| v.as_str() == "Prog")
            }),
            "{surface:?} must carry Aspect=Prog: {:?}",
            parsed.analysis.words[root].features
        );
        assert_eq!(
            parsed.realize(&ja, &en, &[]).expect(surface),
            expected_en,
            "failed on {surface:?}"
        );
    }
}
