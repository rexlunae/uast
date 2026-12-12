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
    let ru = tag("ru");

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
    de_pack.catalog.lexicon.push(lexeme(
        &de,
        "sagen",
        UPos::Verb,
        "wn:01009240-v",
        &[
            ("sagt", &["Number=Sing", "Person=3", "Tense=Pres"]),
            ("sagen", &["Number=Plur", "Person=3", "Tense=Pres"]),
        ],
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

    let mut ru_pack = LanguagePack::new(PackMetadata {
        name: "Milestone 7 Ru Pack".to_string(),
        language: ru.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ru_pack.catalog.lexicon.push(lexeme(
        &ru,
        "тихий",
        UPos::Adj,
        "wn:01908923-a",
        &[
            ("тихий", &["Gender=Masc", "Number=Sing", "Case=Nom"]),
            ("тихая", &["Gender=Fem", "Number=Sing", "Case=Nom"]),
            ("тихое", &["Gender=Neut", "Number=Sing", "Case=Nom"]),
            ("тихие", &["Number=Plur", "Case=Nom"]),
        ],
    ));

    let mut store = PackStore::with_builtins();
    store.add(ja_pack);
    store.add(en_pack);
    store.add(de_pack);
    store.add(es_pack);
    store.add(ru_pack);
    store
}

#[test]
fn japanese_na_adjective_predicates_cross_bidirectionally_with_tense_and_polarity() {
    let ja = tag("ja");
    let en = tag("en");
    let de = tag("de");
    let es = tag("es");
    let ru = tag("ru");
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
    // Dropping Japanese present copula `じゃない` into bare-predicate Russian
    // must still preserve clause negation via `не` (and Russian subject gender
    // agreement on the predicate adjective).
    assert_eq!(
        store
            .translate_sentence("猫は静かじゃない。", &ja, &ru, &[])
            .expect("ja na-adj colloquial neg -> ru masc"),
        "Кот не тихий."
    );
    // `собака` now carries both singular (`собака`) and plural (`собаки`)
    // paradigms, so numberless Japanese `犬` honestly refuses to guess number
    // in Russian, while singular English `The dog is not quiet.` lowers to
    // feminine singular `Собака не тихая.`.
    assert!(
        store
            .translate_sentence("犬は静かじゃない。", &ja, &ru, &[])
            .is_err(),
        "numberless Japanese `犬` must not guess singular vs plural for Russian `собака`/`собаки`"
    );
    assert_eq!(
        store
            .translate_sentence("The dog is not quiet.", &en, &ru, &[])
            .expect("en singular fem neg -> ru fem"),
        "Собака не тихая."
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
    // Bare Japanese `na`-adjective before `なら` (`静かなら`) crosses bidirectionally
    // without emitting ungrammatical `*静かだなら`.
    assert_eq!(
        store
            .translate_sentence("家が静かなら、子供が本を読む。", &ja, &en, &[])
            .expect("ja bare na-adj なら -> en"),
        "Child reads book if house is quiet."
    );
    assert_eq!(
        store
            .translate_sentence(
                "The child reads the book if the house is quiet.",
                &en,
                &ja,
                &[]
            )
            .expect("en if na-adj -> ja"),
        "家が静かなら子供が本を読む。"
    );
    assert_eq!(
        store
            .translate_sentence(
                "The child reads the book if the house was quiet.",
                &en,
                &ja,
                &[]
            )
            .expect("en if past na-adj -> ja"),
        "家が静かだったなら子供が本を読む。"
    );
    assert_eq!(
        store
            .translate_sentence(
                "The child reads the book if the house is not quiet.",
                &en,
                &ja,
                &[]
            )
            .expect("en if negated na-adj -> ja"),
        "家が静かではないなら子供が本を読む。"
    );
    // `if` after a polar-question-embedding verb without an object (`I know if ...`)
    // is refused, while valid objectless conditionals (`I read if ...`) and
    // unambiguous German `falls` conditionals succeed.
    assert!(
        SentenceAnalysis::read("I know if the house is big.", &en).is_err(),
        "ambiguous embedded-question `if` after polar-complement verb must be refused"
    );
    assert_eq!(
        store
            .translate_sentence("I read if the house is quiet.", &en, &ja, &[])
            .expect("objectless read + if conditional succeeds"),
        "家が静かなら私が読む。"
    );
    let de_falls_en = SentenceAnalysis::read("Der Hund sieht, falls das Haus groß ist.", &de)
        .expect("German unambiguous falls conditional succeeds")
        .realize(&de, &en, &[])
        .expect("de falls -> en");
    assert_eq!(de_falls_en, "If the house is big, the dog sees.");
    assert!(
        SentenceAnalysis::read(&de_falls_en, &en).is_ok(),
        "fronted English conditional from German `falls` must remain unambiguous on re-parse"
    );
    // Trailing `if` after a direct-quoted complement (`says "..." if ...`) is
    // unambiguous because the quote already satisfies `say`'s complement.
    let quote_then_if = store
        .read_sentence(
            "The child says \"the house is quiet\" if the dog sees the man.",
            &en,
        )
        .expect("trailing `if` after quoted complement must succeed");
    assert!(
        quote_then_if
            .analysis
            .words
            .iter()
            .any(|w| w.relation.relation == UniversalRelation::Advcl),
        "trailing `if` after direct quote must attach as Advcl"
    );
    // Pack-defined transitive verb outside built-in list (`confirm`) + trailing
    // `if` without an object must still be refused conservatively.
    let mut en_confirm = LanguagePack::new(PackMetadata {
        name: "Confirm En".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    let mut confirm_lex = lexeme(
        &en,
        "confirm",
        UPos::Verb,
        "wn:00665886-v",
        &[("confirm", &["Tense=Pres"])],
    );
    confirm_lex.valency = uast_core::Valency::Transitive;
    en_confirm.catalog.lexicon.push(confirm_lex);
    let mut confirm_store = PackStore::with_builtins();
    confirm_store.add(en_confirm);
    assert!(
        confirm_store
            .read_sentence("I confirm if the house is big.", &en)
            .is_err(),
        "pack-defined transitive verb `confirm` + bare `if` must be refused as ambiguous"
    );
    // Forms-only UniMorph verb (`leave`) without polar-complement licensing
    // succeeds as a valid conditional, while CoNLL-U `wonder` learned with
    // `ccomp` complements is never misclassified as intransitive and is refused.
    let mut en_leave_wonder = LanguagePack::new(PackMetadata {
        name: "LeaveWonder En".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_leave_wonder
        .import_unimorph("leave\tleave\tV;PRS\n")
        .expect("imports forms-only leave");
    en_leave_wonder
        .import_conllu(
            "1\tI\tI\tPRON\t_\tCase=Nom|Number=Sing|Person=1\t2\tnsubj\t_\t_\n\
             2\twonder\twonder\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n\
             3\tif\tif\tSCONJ\t_\t_\t5\tmark\t_\t_\n\
             4\tit\tit\tPRON\t_\tCase=Nom|Number=Sing|Person=3\t5\tnsubj\t_\t_\n\
             5\truns\trun\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t2\tccomp\t_\t_\n\n\
             1\tI\tI\tPRON\t_\tCase=Nom|Number=Sing|Person=1\t2\tnsubj\t_\t_\n\
             2\twonder\twonder\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n\
             3\tif\tif\tSCONJ\t_\t_\t5\tmark\t_\t_\n\
             4\tit\tit\tPRON\t_\tCase=Nom|Number=Sing|Person=3\t5\tnsubj\t_\t_\n\
             5\truns\trun\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t2\tccomp\t_\t_\n\n\
             1\tI\tI\tPRON\t_\tCase=Nom|Number=Sing|Person=1\t2\tnsubj\t_\t_\n\
             2\twonder\twonder\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n\
             3\tif\tif\tSCONJ\t_\t_\t5\tmark\t_\t_\n\
             4\tit\tit\tPRON\t_\tCase=Nom|Number=Sing|Person=3\t5\tnsubj\t_\t_\n\
             5\truns\trun\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t2\tccomp\t_\t_\n",
        )
        .expect("imports wonder with ccomp");
    let mut lw_store = PackStore::with_builtins();
    lw_store.add(en_leave_wonder);
    assert!(
        lw_store
            .read_sentence("I leave if the house is big.", &en)
            .is_ok(),
        "forms-only `leave` + conditional `if` must succeed"
    );
    assert!(
        lw_store
            .read_sentence("I wonder if the house is big.", &en)
            .is_err(),
        "CoNLL-U `wonder` with ccomp complements must be refused as ambiguous"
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
        "Das Haus ist groß, weil der Hund den Mann sieht."
    );
    assert_eq!(
        SentenceAnalysis::read("The dog sees the man because the house is big.", &en)
            .expect("reads English copular because")
            .realize(&en, &de, &[])
            .expect("en copular because -> de"),
        "Der Hund sieht den Mann, weil das Haus groß ist."
    );
    // Fronted German V2 subordinate clause (`Weil ..., sieht ...`) including
    // direct quotations inside either the fronted subordinate or V2 matrix clause.
    let de_fronted_weil = SentenceAnalysis::read(
        "Weil der Hund den Mann sieht, sieht der Mann den Hund.",
        &de,
    )
    .expect("reads fronted German V2 weil clause");
    assert_eq!(
        de_fronted_weil
            .realize(&de, &en, &[])
            .expect("fronted German weil -> en"),
        "The man sees the dog because the dog sees the man."
    );
    assert_eq!(
        store
            .translate_sentence(
                "Weil das Haus groß ist, sagt der Hund \"das Haus ist ruhig\".",
                &de,
                &en,
                &[],
            )
            .expect("fronted German weil with matrix quote -> en"),
        "The dog says \"the house is quiet\" because the house is big."
    );
    let de_sub_quote = store
        .read_sentence(
            "Weil der Hund \"das Haus ist ruhig\" sagt, sieht der Mann den Hund.",
            &de,
        )
        .expect("fronted German weil with subordinate quote");
    let de_sub_ccomp = de_sub_quote
        .analysis
        .words
        .iter()
        .find(|w| w.relation.relation == UniversalRelation::Ccomp)
        .expect("quoted ccomp in fronted German weil");
    assert_eq!(
        de_sub_ccomp
            .head
            .and_then(|h| de_sub_quote.analysis.words[h].lemma.as_deref()),
        Some("sagen"),
        "quote inside fronted German subordinate clause must attach to `sagen`"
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
    let de = tag("de");
    let store = quiet_and_say_store();

    // 1. Additive focus `も` <-> `also` preserves which constituent is focused,
    // assigns `Obj` (not `Obl`) to a second `も`-marked argument of a transitive
    // verb, refuses ambiguous lone `も`-arguments before transitive verbs, and
    // never inserts duplicate `が` alongside `も`.
    assert_eq!(
        SentenceAnalysis::read("私も本を読む。", &ja)
            .expect("reads ja 私も")
            .realize(&ja, &en, &[])
            .expect("ja 私も -> en"),
        "I also read book."
    );
    let obj_also = SentenceAnalysis::read("私は本も読む。", &ja).expect("reads ja 本も");
    assert!(
        obj_also
            .analysis
            .words
            .iter()
            .any(|w| w.lemma.as_deref() == Some("本")
                && w.relation.relation == UniversalRelation::Obj),
        "本も after a subject before transitive 読む must attach as Obj, not Obl: {:?}",
        obj_also.analysis.words
    );
    assert_eq!(
        obj_also.realize(&ja, &en, &[]).expect("ja 本も -> en"),
        "I read book also."
    );
    assert!(
        SentenceAnalysis::read("本も読む。", &ja).is_err(),
        "lone も-marked argument before transitive verb is ambiguous between subject and object"
    );
    assert_eq!(
        SentenceAnalysis::read("家も大きい。", &ja)
            .expect("reads ja 家も大きい")
            .realize(&ja, &en, &[])
            .expect("ja 家も大きい -> en"),
        "House also is big."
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
    // Direct quote inside leading AND trailing subordinate clauses attaches to
    // the clause-local reporting verb (`says`), not the matrix verb (`read`/`sees`).
    let leading_sub_quote = store
        .read_sentence(
            "Because the child says \"the house is quiet\", I read the book.",
            &en,
        )
        .expect("reads quote inside leading subordinate clause");
    let leading_ccomp = leading_sub_quote
        .analysis
        .words
        .iter()
        .find(|w| w.relation.relation == UniversalRelation::Ccomp)
        .expect("quoted ccomp");
    assert_eq!(
        leading_ccomp
            .head
            .and_then(|h| leading_sub_quote.analysis.words[h].lemma.as_deref()),
        Some("say"),
        "quote inside leading subordinate clause must attach to `say`"
    );
    assert_eq!(
        store
            .realize_analysis(&leading_sub_quote, &en, &ja, &[])
            .expect("en leading sub quote -> ja"),
        "子供が「家が静かだ」と言うから私が本を読む。"
    );
    let trailing_sub_quote = store
        .read_sentence(
            "The dog sees the man because the child says \"the house is quiet\".",
            &en,
        )
        .expect("reads quote inside trailing subordinate clause");
    let trailing_ccomp = trailing_sub_quote
        .analysis
        .words
        .iter()
        .find(|w| w.relation.relation == UniversalRelation::Ccomp)
        .expect("quoted ccomp");
    assert_eq!(
        trailing_ccomp
            .head
            .and_then(|h| trailing_sub_quote.analysis.words[h].lemma.as_deref()),
        Some("say"),
        "quote inside trailing subordinate clause must attach to `say`, not `see`"
    );
    // Direct quote after an oblique NP carrying a relative clause (`Acl`) must
    // attach to the clause-level reporting verb (`say`), never the nested
    // relative-clause verb (`buy`).
    let rel_clause_quote = store
        .read_sentence(
            "The child says on the book which the man bought \"the house is quiet\".",
            &en,
        )
        .expect("reads quote after NP with relative clause");
    let rel_ccomp = rel_clause_quote
        .analysis
        .words
        .iter()
        .find(|w| w.relation.relation == UniversalRelation::Ccomp)
        .expect("quoted ccomp");
    assert_eq!(
        rel_ccomp
            .head
            .and_then(|h| rel_clause_quote.analysis.words[h].lemma.as_deref()),
        Some("say"),
        "quote must attach to clause-level `say`, not relative-clause `buy`"
    );
    // Conversely, when the relative-clause verb itself is the speaker directly
    // introducing the quote (`The book which says "the house is quiet" is big.`),
    // the quote attaches to that relative-clause `say`.
    let rel_speaker_quote = store
        .read_sentence("The book which says \"the house is quiet\" is big.", &en)
        .expect("reads quote governed by relative-clause speaker");
    let rel_speaker_ccomp = rel_speaker_quote
        .analysis
        .words
        .iter()
        .find(|w| w.relation.relation == UniversalRelation::Ccomp)
        .expect("quoted ccomp on relative-clause speaker");
    assert_eq!(
        rel_speaker_ccomp
            .head
            .and_then(|h| rel_speaker_quote.analysis.words[h].lemma.as_deref()),
        Some("say"),
        "quote introduced by relative-clause `says` must attach to `say`"
    );
    // An intransitive relative-clause verb (`ran`) immediately before a quote
    // must NOT steal the quotation from the matrix reporting verb (`says`).
    let rel_intrans_quote = store
        .read_sentence(
            "The child says on the dog which ran \"the house is big\".",
            &en,
        )
        .expect("reads matrix quote after intransitive relative clause");
    let rel_intrans_ccomp = rel_intrans_quote
        .analysis
        .words
        .iter()
        .find(|w| w.relation.relation == UniversalRelation::Ccomp)
        .expect("quoted ccomp");
    assert_eq!(
        rel_intrans_ccomp
            .head
            .and_then(|h| rel_intrans_quote.analysis.words[h].lemma.as_deref()),
        Some("say"),
        "intransitive relative verb `ran` must not capture quote from matrix `say`"
    );
    // Bare participles cannot head an independent finite sentence without an auxiliary.
    assert!(
        SentenceAnalysis::read("The child running.", &en).is_err(),
        "bare participle `running` must not pass as a finite clause"
    );
    assert!(
        SentenceAnalysis::read("The cat sitting.", &en).is_err(),
        "bare participle `sitting` must not pass as a finite clause"
    );

    // 3. Japanese standard (`〜ている`/`〜でいる`) and colloquial contracted
    // (`〜てる`/`〜でる`) progressive aspect de-inflection and transfer:
    // lowers to English progressive (`be` + verified `-ing` participle) and
    // refuses targets or verbs that lack a verified progressive form.
    for (surface, expected_en) in [
        ("子供は本を読んでいる。", "Child is reading book."),
        ("子供は本を読んでる。", "Child is reading book."),
        (
            "子供は本を読んでいなかった。",
            "Child was not reading book.",
        ),
        ("子供は本を読んでなかった。", "Child was not reading book."),
        ("子供は本を読んでいるか？", "Is child reading book?"),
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
    let ja_prog = SentenceAnalysis::read("子供は本を読んでいる。", &ja).expect("ja prog");
    assert!(
        ja_prog.realize(&ja, &de, &[]).is_err(),
        "progressive aspect must not be silently dropped when lowering into German"
    );
    // An English pack verb (`swim`) without a listed present participle must
    // be refused rather than fabricating misspelled `*swiming`; once UniMorph
    // supplies `swimming`, progressive lowering succeeds cleanly.
    let mut ja_swim = LanguagePack::new(PackMetadata {
        name: "Swim Ja".to_string(),
        language: ja.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    ja_swim
        .import_omw_tab("01960911-v\tjpn:lemma\t泳ぐ\n")
        .expect("imports 泳ぐ");
    let mut en_swim_uninflected = LanguagePack::new(PackMetadata {
        name: "Swim En".to_string(),
        language: en.clone(),
        version: "0.1.0".to_string(),
        license: "MIT".to_string(),
        source: None,
    });
    en_swim_uninflected
        .import_omw_tab("01960911-v\teng:lemma\tswim\n")
        .expect("imports swim");
    let mut swim_store = PackStore::with_builtins();
    swim_store.add(ja_swim);
    swim_store.add(en_swim_uninflected.clone());
    assert!(
        swim_store
            .translate_sentence("子供は泳いでいる。", &ja, &en, &[])
            .is_err(),
        "unlisted English participle for `swim` must be refused instead of emitting `*swiming`"
    );
    en_swim_uninflected
        .import_unimorph("swim\tswimming\tV;V.PTCP;PRS\n")
        .expect("imports swimming");
    swim_store.add(en_swim_uninflected);
    assert_eq!(
        swim_store
            .translate_sentence("子供は泳いでいる。", &ja, &en, &[])
            .expect("swim with UniMorph participle succeeds"),
        "Child is swimming."
    );
}
