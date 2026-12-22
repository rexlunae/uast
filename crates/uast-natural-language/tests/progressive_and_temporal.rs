//! End-to-end tests for Milestone 8:
//! - Productive reverse `SuffixRule` de-inflection with irregular-override guards
//! - Bidirectional English <-> Japanese progressive aspect (`be + V-ing` <-> `〜ている`)
//! - Temporal `〜てから` <-> `after` / `nachdem`
//! - Comitative `と` <-> `with` (distinct from `AとB` coordination)
//! - Negative converb `〜ずに` <-> `without V-ing`
//! - Change-of-state `〜になる` <-> `become` / `werden` (adjectival & nominal `Xcomp`)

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

fn milestone8_store() -> PackStore {
    let ja = tag("ja");
    let en = tag("en");
    let de = tag("de");

    let mut ja_pack = LanguagePack::new(PackMetadata {
        name: "Milestone 8 Ja Pack".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: Some("Open Multilingual Wordnet".to_string()),
    });
    ja_pack
        .import_omw_tab("01908923-a\tjpn:lemma\t静か\n")
        .expect("imports ja omw");
    ja_pack.catalog.lexicon.push(lexeme(
        &ja,
        "見る",
        UPos::Verb,
        "uast:see",
        &[("見る", &["Tense=Pres"])],
    ));
    ja_pack.catalog.lexicon.push(lexeme(
        &ja,
        "走る",
        UPos::Verb,
        "uast:run",
        &[("走る", &["Tense=Pres"])],
    ));
    ja_pack
        .catalog
        .lexicon
        .push(lexeme(&ja, "犬", UPos::Noun, "uast:dog", &[("犬", &[])]));
    ja_pack
        .catalog
        .lexicon
        .push(lexeme(&ja, "男", UPos::Noun, "uast:man", &[("男", &[])]));

    let mut en_pack = LanguagePack::new(PackMetadata {
        name: "Milestone 8 En Pack".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "WordNet".to_string(),
        source: Some("Princeton WordNet".to_string()),
    });
    en_pack
        .import_omw_tab("01908923-a\teng:lemma\tquiet\n")
        .expect("imports en omw");
    en_pack
        .import_unimorph(
            "quiet\tquiet\tADJ\n\
             mouse\tmouse\tN;SG\n\
             mouse\tmice\tN;PL\n",
        )
        .expect("imports en unimorph");

    let mut de_pack = LanguagePack::new(PackMetadata {
        name: "Milestone 8 De Pack".to_string(),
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
    de_pack.catalog.lexicon.push(lexeme(
        &de,
        "Kind",
        UPos::Noun,
        "uast:child",
        &[("Kind", &["Gender=Neut", "Number=Sing"])],
    ));
    de_pack.catalog.lexicon.push(lexeme(
        &de,
        "Buch",
        UPos::Noun,
        "uast:book",
        &[("Buch", &["Gender=Neut", "Number=Sing"])],
    ));
    de_pack.catalog.lexicon.push(lexeme(
        &de,
        "lesen",
        UPos::Verb,
        "uast:read",
        &[
            ("liest", &["Number=Sing", "Person=3", "Tense=Pres"]),
            ("lesen", &["Number=Plur", "Person=3", "Tense=Pres"]),
        ],
    ));

    let mut store = PackStore::with_builtins();
    store.add(ja_pack);
    store.add(en_pack);
    store.add(de_pack);
    store
}

#[test]
fn reverse_suffix_rules_and_bidirectional_progressive_aspect() {
    let en = tag("en");
    let ja = tag("ja");
    let de = tag("de");
    let store = milestone8_store();

    // 1. Productive reverse `SuffixRule` de-inflection recognizes regular
    // English plurals (`houses`, `books`) without explicit plural entries,
    // while irregular overrides block non-words (`*childs`, `*siting`).
    let plural_en = store
        .read_sentence("The houses are big.", &en)
        .expect("reads regular English plural via reverse suffix rule");
    assert_eq!(
        store
            .realize_analysis(&plural_en, &en, &en, &[])
            .expect("en plural round-trip"),
        "The houses are big."
    );
    assert!(
        store
            .read_sentence("The mouses read the book.", &en)
            .is_err(),
        "irregular plural `mice` must block regularized `*mouses`"
    );
    assert_eq!(
        store
            .translate_sentence("The mice read the book.", &en, &en, &[])
            .expect("irregular plural `mice` round-trips without regularizing to `*mouses`"),
        "The mice read the book."
    );
    assert!(
        store.read_sentence("The cat is siting.", &en).is_err(),
        "irregular participle `sitting` must block regularized `*siting`"
    );

    // 2. Bidirectional English <-> Japanese progressive aspect (`Aspect=Prog`).
    let en_prog = SentenceAnalysis::read("The child is reading the book.", &en)
        .expect("reads English present progressive");
    let root = en_prog.analysis.root().expect("root");
    assert!(
        en_prog.analysis.words[root]
            .features
            .iter()
            .any(|f| f.name == FeatureName::ASPECT && f.values.iter().any(|v| v.as_str() == "Prog")),
        "English progressive must record Aspect=Prog on the lexical verb"
    );
    assert_eq!(
        en_prog.realize(&en, &en, &[]).expect("en prog round-trip"),
        "The child is reading the book."
    );
    assert_eq!(
        en_prog.realize(&en, &ja, &[]).expect("en prog -> ja"),
        "子供が本を読んでいる。"
    );
    assert_eq!(
        SentenceAnalysis::read("The child was not reading the book.", &en)
            .expect("reads English past negative progressive")
            .realize(&en, &ja, &[])
            .expect("en past neg prog -> ja"),
        "子供が本を読んでいなかった。"
    );
    assert_eq!(
        SentenceAnalysis::read("Is the child reading the book?", &en)
            .expect("reads English interrogative progressive")
            .realize(&en, &ja, &[])
            .expect("en int prog -> ja"),
        "子供が本を読んでいるか？"
    );
    assert_eq!(
        SentenceAnalysis::read("I am reading the book.", &en)
            .expect("reads English 1sg progressive")
            .realize(&en, &ja, &[])
            .expect("en 1sg prog -> ja"),
        "私が本を読んでいる。"
    );
    // Refusals: ungrammatical `be` + finite verb, wrong subject-aux agreement,
    // bare participle, and lowering progressive into non-progressive German.
    assert!(
        SentenceAnalysis::read("The child is reads the book.", &en).is_err(),
        "be + finite 3sg verb must be refused"
    );
    assert!(
        SentenceAnalysis::read("The child is read the book.", &en).is_err(),
        "be + bare infinitive must be refused"
    );
    assert!(
        SentenceAnalysis::read("The child are reading the book.", &en).is_err(),
        "subject-auxiliary disagreement must be refused"
    );
    assert!(
        SentenceAnalysis::read("The child reading the book.", &en).is_err(),
        "bare participle without auxiliary must be refused"
    );
    assert!(
        en_prog.realize(&en, &de, &[]).is_err(),
        "English progressive must not silently drop Aspect=Prog in German"
    );
}

#[test]
fn temporal_after_comitative_with_and_negative_converb_without() {
    let en = tag("en");
    let ja = tag("ja");
    let de = tag("de");
    let store = milestone8_store();

    // 1. Temporal `〜てから` <-> `after` / `nachdem`: one Japanese analysis
    // realizes to Japanese (round-trip), English, and German without reparsing.
    let ja_after = store
        .read_sentence("子供は本を読んでから、家は静かだ。", &ja)
        .expect("reads Japanese 〜てから temporal clause");
    assert_eq!(
        store
            .realize_analysis(&ja_after, &ja, &ja, &[])
            .expect("ja 〜てから round-trip"),
        "子供は本を読んでから家は静かだ。"
    );
    assert_eq!(
        store
            .realize_analysis(&ja_after, &ja, &en, &[])
            .expect("ja 〜てから -> en"),
        "House is quiet after child reads book."
    );
    assert_eq!(
        store
            .realize_analysis(&ja_after, &ja, &de, &[])
            .expect("ja 〜てから -> de"),
        "Haus ist ruhig, nachdem Kind Buch liest."
    );
    // Past matrix copula (`静かだった`) propagates Tense=Past onto the `after` verb (`saw`).
    assert_eq!(
        store
            .translate_sentence("子供は家を見てから、家は静かだった。", &ja, &en, &[])
            .expect("ja 〜てから with past matrix copula -> en"),
        "House was quiet after child saw house."
    );
    // Sentence-initial converb `走ってから` is temporal (`after running`), while
    // finite `走るから` stays causal (`because`); subjectless Japanese `〜てから`
    // lowers to English `after + V-ing` and refuses subject-requiring German.
    assert_eq!(
        store
            .translate_sentence("走ってから、子供は本を読む。", &ja, &en, &[])
            .expect("sentence-initial ja 走ってから -> en after running"),
        "Child reads book after running."
    );
    assert_eq!(
        store
            .translate_sentence("本を読んでから、子供は家を見る。", &ja, &en, &[])
            .expect("subjectless ja 〜てから -> en after V-ing"),
        "Child sees house after reading book."
    );
    assert!(
        store
            .translate_sentence("本を読んでから、子供は家を見る。", &ja, &de, &[])
            .is_err(),
        "subjectless temporal clause must not emit subjectless German `nachdem`"
    );
    assert_eq!(
        store
            .translate_sentence(
                "After reading the book, the child sees the house.",
                &en,
                &ja,
                &[]
            )
            .expect("en leading after V-ing -> ja"),
        "本を読んでから子供が家を見る。"
    );
    assert_eq!(
        store
            .translate_sentence(
                "The child sees the house after reading the book.",
                &en,
                &ja,
                &[]
            )
            .expect("en trailing after V-ing -> ja"),
        "本を読んでから子供が家を見る。"
    );
    assert_eq!(
        store
            .translate_sentence(
                "After the child reads the book, the house is quiet.",
                &en,
                &ja,
                &[],
            )
            .expect("en leading after -> ja"),
        "子供が本を読んでから家が静かだ。"
    );
    assert_eq!(
        store
            .translate_sentence(
                "The house is quiet after the child reads the book.",
                &en,
                &ja,
                &[],
            )
            .expect("en trailing after -> ja"),
        "子供が本を読んでから家が静かだ。"
    );
    assert_eq!(
        store
            .translate_sentence(
                "Das Haus ist ruhig, nachdem der Hund den Mann sieht.",
                &de,
                &en,
                &[],
            )
            .expect("de nachdem -> en"),
        "The house is quiet after the dog sees the man."
    );
    assert_eq!(
        store
            .translate_sentence(
                "Das Haus ist ruhig, nachdem der Hund den Mann sieht.",
                &de,
                &ja,
                &[],
            )
            .expect("de nachdem -> ja"),
        "犬が男を見てから家が静かだ。"
    );
    // Subjectless English `after V-ing` cannot lower to a subject-requiring
    // finite German `nachdem` clause without fabricating an omitted subject.
    assert!(
        store
            .translate_sentence(
                "The man sees the house after seeing the dog.",
                &en,
                &de,
                &[],
            )
            .is_err(),
        "subjectless English `after seeing` must not emit a subjectless German `nachdem` clause"
    );
    // Subjectless Japanese `〜てから` with a stative/copular matrix clause
    // (`家は静かだった`) does not establish that the matrix subject performed
    // the action, so we refuse rather than fabricating `House was quiet after running.`
    assert!(
        store
            .translate_sentence("走ってから、家は静かだった。", &ja, &en, &[])
            .is_err(),
        "subjectless `〜てから` with a stative matrix clause must not assign an inanimate actor"
    );

    // 2. Comitative `と` <-> `with` / German `mit` with target adposition case
    // (`with me` Acc in English, `mit dem Hund` / `mit den Hunden` Dat in German).
    assert_eq!(
        store
            .translate_sentence("子供は犬と走る。", &ja, &en, &[])
            .expect("ja comitative と -> en"),
        "Child runs with dog."
    );
    assert_eq!(
        store
            .translate_sentence("子供は本を私と読む。", &ja, &en, &[])
            .expect("ja comitative 私と -> en accusative `with me`"),
        "Child reads book with me."
    );
    assert_eq!(
        SentenceAnalysis::read("The man sees the house with the dog.", &en)
            .expect("reads en with NP")
            .realize(&en, &de, &[])
            .expect("en with -> de dative `mit dem Hund`"),
        "Der Mann sieht das Haus mit dem Hund."
    );
    assert_eq!(
        SentenceAnalysis::read("The man sees the house with the dogs.", &en)
            .expect("reads en with plural NP")
            .realize(&en, &de, &[])
            .expect("en with plural -> de dative plural `mit den Hunden`"),
        "Der Mann sieht das Haus mit den Hunden."
    );
    // Seeded German `Buch` now lists dative plural `Büchern`.
    assert_eq!(
        store
            .translate_sentence("The man sees the house with the books.", &en, &de, &[])
            .expect("en with books -> de dative plural `mit den Büchern`"),
        "Der Mann sieht das Haus mit den Büchern."
    );
    // Seeded German `Baum` now lists dative plural `Bäumen`.
    assert_eq!(
        store
            .translate_sentence("The man sees the house with the trees.", &en, &de, &[])
            .expect("en with trees -> de dative plural `mit den Bäumen`"),
        "Der Mann sieht das Haus mit den Bäumen."
    );
    // A German noun without an explicit dative plural inflection (`Stein` in a
    // pack) must still be refused rather than falling back to the generic
    // nominative `+e` suffix rule (`*mit den Steine`).
    let mut no_dat_plur_store = milestone8_store();
    let mut en_stone = LanguagePack::new(PackMetadata {
        name: "EN Stone".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_stone
        .import_concept_tsv("stone\tuast:stone\tNOUN\n")
        .expect("en stone");
    let mut de_stone = LanguagePack::new(PackMetadata {
        name: "DE Stone No Dat Plur".to_string(),
        language: de.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    de_stone.catalog.lexicon.push(uast_core::Lexeme {
        headword: "Stein".to_string(),
        language: de.clone(),
        upos: Some(uast_core::UPos::Noun),
        concepts: vec!["uast:stone".parse().unwrap()],
        inflections: vec![uast_core::Inflection {
            form: "Stein".to_string(),
            features: vec![
                "Gender=Masc".parse().unwrap(),
                "Number=Sing".parse().unwrap(),
                "Case=Acc,Dat,Nom".parse().unwrap(),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    });
    no_dat_plur_store.add(en_stone);
    no_dat_plur_store.add(de_stone);
    assert!(
        no_dat_plur_store
            .translate_sentence("The man sees the house with the stones.", &en, &de, &[])
            .is_err(),
        "German plural noun without dative plural form must not emit uninflected `*mit den Steine`"
    );
    assert_eq!(
        store
            .translate_sentence("The child runs with the dog.", &en, &ja, &[])
            .expect("en with -> ja"),
        "子供が犬と走る。"
    );

    // 3. Negative converb `〜ずに` <-> English `without V-ing`.
    assert_eq!(
        store
            .translate_sentence("本を読まずに、子供は家を見る。", &ja, &en, &[])
            .expect("ja ずに -> en without V-ing"),
        "Child sees house without reading book."
    );
    assert_eq!(
        store
            .translate_sentence(
                "The child sees the house without reading the book.",
                &en,
                &ja,
                &[],
            )
            .expect("en trailing without V-ing -> ja"),
        "本を読まずに子供が家を見る。"
    );
    assert_eq!(
        store
            .translate_sentence(
                "Without reading the book, the child sees the house.",
                &en,
                &ja,
                &[],
            )
            .expect("en leading without V-ing -> ja"),
        "本を読まずに子供が家を見る。"
    );
}

#[test]
fn change_of_state_become_and_colloquial_completive() {
    let en = tag("en");
    let ja = tag("ja");
    let de = tag("de");
    let store = milestone8_store();

    // 1. One Japanese change-of-state analysis lowers to English and German.
    let ja_become = store
        .read_sentence("家は静かになる。", &ja)
        .expect("reads Japanese 静かになる");
    assert!(
        ja_become
            .analysis
            .words
            .iter()
            .any(|w| w.lemma.as_deref() == Some("静か")
                && w.relation.relation == UniversalRelation::Xcomp),
        "静か before なる must attach as Xcomp"
    );
    assert_eq!(
        store
            .realize_analysis(&ja_become, &ja, &en, &[])
            .expect("ja become -> en"),
        "House becomes quiet."
    );
    assert_eq!(
        store
            .realize_analysis(&ja_become, &ja, &de, &[])
            .expect("ja become -> de"),
        "Haus wird ruhig."
    );

    // 2. Reverse & cross-lingual: English / German -> Japanese (present & past,
    // adjectival & nominal complements, and inside German subordinate clauses).
    let en_become = store
        .read_sentence("The house becomes quiet.", &en)
        .expect("reads English becomes quiet");
    assert_eq!(
        store
            .realize_analysis(&en_become, &en, &ja, &[])
            .expect("en become -> ja"),
        "家が静かになる。"
    );
    assert_eq!(
        store
            .realize_analysis(&en_become, &en, &de, &[])
            .expect("en become -> de"),
        "Das Haus wird ruhig."
    );
    assert_eq!(
        store
            .translate_sentence("The house became quiet.", &en, &ja, &[])
            .expect("en past became -> ja"),
        "家が静かになった。"
    );
    // Resultative Japanese i-adjective `〜く` (`大きくなる`) crosses bidirectionally.
    assert_eq!(
        SentenceAnalysis::read("The house becomes big.", &en)
            .expect("reads English becomes big")
            .realize(&en, &ja, &[])
            .expect("en becomes big -> ja 大きくなる"),
        "家が大きくなる。"
    );
    let ja_big_become =
        SentenceAnalysis::read("家は大きくなる。", &ja).expect("reads Japanese 大きくなる");
    assert_eq!(
        ja_big_become
            .realize(&ja, &en, &[])
            .expect("ja 大きくなる -> en"),
        "House becomes big."
    );
    assert_eq!(
        ja_big_become
            .realize(&ja, &de, &[])
            .expect("ja 大きくなる -> de"),
        "Haus wird groß."
    );
    assert_eq!(
        store
            .translate_sentence("The child becomes the dog.", &en, &ja, &[])
            .expect("en nominal become -> ja"),
        "子供が犬になる。"
    );
    assert_eq!(
        store
            .translate_sentence("子供は犬になる。", &ja, &en, &[])
            .expect("ja nominal become -> en"),
        "Child becomes dog."
    );
    assert_eq!(
        store
            .translate_sentence(
                "Weil das Haus ruhig wird, sieht der Hund den Mann.",
                &de,
                &en,
                &[],
            )
            .expect("fronted German weil + werden -> en"),
        "The dog sees the man because the house becomes quiet."
    );

    // 3. Colloquial Japanese completive `〜ちゃう` (`静かになっちゃう！`)
    // preserves `なる` + `Aspect=Perf` + `Xcomp` (`静か`).
    let ja_chau = store
        .read_sentence("家は静かになっちゃう！", &ja)
        .expect("reads colloquial Japanese なっちゃう");
    let root = ja_chau.analysis.root().expect("root");
    assert_eq!(ja_chau.analysis.words[root].lemma.as_deref(), Some("なる"));
    assert!(
        ja_chau.analysis.words[root].features.iter().any(|f| {
            f.name == FeatureName::ASPECT && f.values.iter().any(|v| v.as_str() == "Perf")
        }),
        "なっちゃう must record Aspect=Perf"
    );
}
