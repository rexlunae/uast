//! Deeper deterministic morphology, syntax parsing, and structural
//! realization: bare-predicate <-> verbal-predicate copula rules, article-less
//! target omission, cross-family negation, real Korean *josa* splitting, and
//! general affix morphological analysis.

use uast_core::{ConceptId, FeatureName, LanguageTag, MorphemeKind, UPos, UniversalRelation};
use uast_natural_language::{
    AffixMorphology, AffixRule, Catalog, Chunker, KoreanMorphology, LanguageProfile, Morphology,
    Piece, Realizer, SentenceAnalysis,
};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
}

#[test]
fn russian_and_verbal_predicate_languages_translate_copular_clauses_bidirectionally() {
    let en = tag("en");
    let es = tag("es");
    let de = tag("de");
    let ru = tag("ru");

    // Verbal + definite articles -> Russian bare predicate + no articles
    // (predicate adjective agrees in Russian gender, number, and case).
    assert_eq!(
        SentenceAnalysis::read("The book is big.", &en)
            .expect("reads English")
            .realize(&en, &ru, &[])
            .expect("en -> ru feminine"),
        "Книга большая."
    );
    assert_eq!(
        SentenceAnalysis::read("The house is big.", &en)
            .expect("reads English")
            .realize(&en, &ru, &[])
            .expect("en -> ru masculine"),
        "Дом большой."
    );
    assert_eq!(
        SentenceAnalysis::read("La casa es grande.", &es)
            .expect("reads Spanish")
            .realize(&es, &ru, &[])
            .expect("es -> ru"),
        "Дом большой."
    );
    assert_eq!(
        SentenceAnalysis::read("Das Haus ist groß.", &de)
            .expect("reads German")
            .realize(&de, &ru, &[])
            .expect("de -> ru"),
        "Дом большой."
    );

    // One Russian bare-predicate analysis lowered to English, Spanish, and
    // German, inserting each target's present copula without inventing an article.
    let from_ru = SentenceAnalysis::read("Дом большой.", &ru).expect("reads Russian");
    assert_eq!(
        from_ru.realize(&ru, &en, &[]).expect("ru -> en"),
        "House is big."
    );
    assert_eq!(
        from_ru.realize(&ru, &es, &[]).expect("ru -> es"),
        "Casa es grande."
    );
    assert_eq!(
        from_ru.realize(&ru, &de, &[]).expect("ru -> de"),
        "Haus ist groß."
    );
    assert_eq!(
        SentenceAnalysis::read("Книга большая.", &ru)
            .expect("reads Russian feminine")
            .realize(&ru, &en, &[])
            .expect("ru -> en"),
        "Book is big."
    );
}

#[test]
fn russian_verbal_clauses_handle_case_marking_and_article_omission() {
    let en = tag("en");
    let de = tag("de");
    let ru = tag("ru");

    assert_eq!(
        SentenceAnalysis::read("The dog sees the house.", &en)
            .expect("reads English")
            .realize(&en, &ru, &[])
            .expect("en -> ru"),
        "Собака видит дом."
    );
    assert_eq!(
        SentenceAnalysis::read("Der Hund sieht den Mann.", &de)
            .expect("reads German")
            .realize(&de, &ru, &[])
            .expect("de -> ru with Russian accusative"),
        "Собака видит человека."
    );
    let from_ru = SentenceAnalysis::read("Собака видит дом.", &ru).expect("reads Russian");
    assert_eq!(
        from_ru.realize(&ru, &en, &[]).expect("ru -> en"),
        "Dog sees house."
    );
    assert_eq!(
        from_ru.realize(&ru, &de, &[]).expect("ru -> de"),
        "Hund sieht Haus."
    );
}

#[test]
fn negation_parses_and_lowers_across_english_spanish_german_and_russian() {
    let en = tag("en");
    let es = tag("es");
    let de = tag("de");
    let ru = tag("ru");

    // One English negated analysis lowered to Spanish, German, and Russian.
    let from_en = SentenceAnalysis::read("The house is not big.", &en).expect("reads negated en");
    assert!(from_en.analysis.words.iter().any(|word| {
        word.relation.relation == UniversalRelation::Advmod
            && word.concept.as_ref().map(ConceptId::as_str) == Some("uast:not")
            && word
                .features
                .iter()
                .any(|feature| feature.name == FeatureName::POLARITY)
    }));
    assert_eq!(
        from_en.realize(&en, &es, &[]).expect("en -> es"),
        "La casa no es grande."
    );
    assert_eq!(
        from_en.realize(&en, &de, &[]).expect("en -> de"),
        "Das Haus ist nicht groß."
    );
    assert_eq!(
        from_en.realize(&en, &ru, &[]).expect("en -> ru"),
        "Дом не большой."
    );

    // One Spanish negated analysis lowered to English, German, and Russian.
    let from_es = SentenceAnalysis::read("La casa no es grande.", &es).expect("reads negated es");
    assert_eq!(
        from_es.realize(&es, &en, &[]).expect("es -> en"),
        "The house is not big."
    );
    assert_eq!(
        from_es.realize(&es, &de, &[]).expect("es -> de"),
        "Das Haus ist nicht groß."
    );
    assert_eq!(
        from_es.realize(&es, &ru, &[]).expect("es -> ru"),
        "Дом не большой."
    );

    // One Russian negated bare predicate lowered to English, Spanish, and German.
    let from_ru = SentenceAnalysis::read("Дом не большой.", &ru).expect("reads negated ru");
    assert_eq!(
        from_ru.realize(&ru, &en, &[]).expect("ru -> en"),
        "House is not big."
    );
    assert_eq!(
        from_ru.realize(&ru, &es, &[]).expect("ru -> es"),
        "Casa no es grande."
    );
    assert_eq!(
        from_ru.realize(&ru, &de, &[]).expect("ru -> de"),
        "Haus ist nicht groß."
    );

    // Russian negated verbal clause round-trips cleanly.
    let ru_verb = SentenceAnalysis::read("Собака не видит дом.", &ru).expect("reads ru verb neg");
    let realized = Realizer::new(&Catalog::seed_russian())
        .realize(&ru_verb.analysis, &ru, &LanguageProfile::russian())
        .expect("realizes ru verb neg");
    assert_eq!(realized.text, "Собака не видит дом.");
}

#[test]
fn korean_morphology_splits_attached_josa_with_batchim_checking() {
    let ko = tag("ko");
    let catalog = Catalog::seed_korean();
    let profile = LanguageProfile::korean();
    let morphology = KoreanMorphology::new(&catalog, &profile.case_marking);

    // Real natural Korean spelling without artificial spaces before particles.
    let analysis = SentenceAnalysis::read("아이가 책을 읽는다.", &ko).expect("reads real Korean");
    let lemmas: Vec<Option<&str>> = analysis
        .analysis
        .words
        .iter()
        .map(|word| word.lemma.as_deref())
        .collect();
    assert_eq!(
        lemmas,
        vec![
            Some("아이"),
            Some("가"),
            Some("책"),
            Some("을"),
            Some("읽다"),
            None
        ]
    );
    assert!(
        analysis
            .analysis
            .words
            .iter()
            .any(|word| word.relation.relation == UniversalRelation::Nsubj
                && word.concept.as_ref().map(ConceptId::as_str) == Some("uast:child"))
    );
    assert!(
        analysis
            .analysis
            .words
            .iter()
            .any(|word| word.relation.relation == UniversalRelation::Obj
                && word.concept.as_ref().map(ConceptId::as_str) == Some("uast:book"))
    );
    // Lowering the same analysis into English omits core Korean case particles
    // (`가`/`을`) and reorders SOV -> SVO cleanly.
    let en_out = analysis
        .realize(&ko, &tag("en"), &[])
        .expect("realizes attached Korean into English");
    assert_eq!(en_out, "Child reads book.");

    // Wrong batchim allomorph (`책가` instead of `책이`) must NOT be split.
    let wrong = Piece {
        text: "책가".to_string(),
        span: uast_core::Span::new(0, "책가".len() as u64).unwrap(),
    };
    let units = morphology.words(&[wrong]);
    assert_eq!(units.len(), 1, "invalid batchim particle must not split");
    assert_eq!(units[0].form, "책가");
}

#[test]
fn affix_morphology_analyzes_arabic_definite_prefix_and_english_productive_suffixes() {
    // 1. Arabic `ال-` prefix stripping on `البيت` (al-bayt = the house).
    let ar = tag("ar");
    let ar_catalog = Catalog::seed_arabic();
    let ar_profile = LanguageProfile::arabic();
    let ar_morph = AffixMorphology::from_profile(ar.clone(), &ar_catalog, &ar_profile)
        .with_prefix(AffixRule::prefix(&[UPos::Noun], "ال", &["Definite=Def"]));

    let chunker = Chunker::new(&ar_catalog, &ar_profile);
    let analysis = chunker
        .analyse_with("يقرأ البيت.", &ar, &ar_morph)
        .expect("analyzes Arabic clause with prefixed noun");
    let house = analysis
        .words
        .iter()
        .find(|w| w.form == "البيت")
        .expect("finds prefixed noun");
    assert_eq!(house.lemma.as_deref(), Some("بيت"));
    assert_eq!(
        house.concept.as_ref().map(ConceptId::as_str),
        Some("uast:house")
    );
    assert!(
        house
            .features
            .iter()
            .any(|feature| feature.to_string() == "Definite=Def")
    );
    assert!(
        house
            .morphemes
            .iter()
            .any(|m| m.kind == MorphemeKind::Prefix && m.form == "ال")
    );

    // 2. English productive plural `-s` stripping on `dogs` in a full clause
    // (only singular `dog` is listed in `seed_english`).
    let en = tag("en");
    let en_catalog = Catalog::seed_english();
    let en_profile = LanguageProfile::english();
    let en_morph = AffixMorphology::from_profile(en.clone(), &en_catalog, &en_profile);
    let en_chunker = Chunker::new(&en_catalog, &en_profile);
    let clause = en_chunker
        .analyse_with("The dogs are big.", &en, &en_morph)
        .expect("analyzes English clause with productive plural");
    let dogs = clause
        .words
        .iter()
        .find(|w| w.form == "dogs")
        .expect("finds plural noun");
    assert_eq!(dogs.lemma.as_deref(), Some("dog"));
    assert_eq!(
        dogs.concept.as_ref().map(ConceptId::as_str),
        Some("uast:dog")
    );
    assert!(
        dogs.features
            .iter()
            .any(|feature| feature.to_string() == "Number=Plur")
    );
    assert!(
        dogs.morphemes
            .iter()
            .any(|m| m.kind == MorphemeKind::Suffix && m.form == "s")
    );

    // 3. Isolated prefixed Arabic word (`البيت`) passes `WordUnits::check`
    // (Prefix before Root in surface order) AND `SentenceAnalysis::read_with_morphology`
    // even when `ال` is not listed as a standalone lexicon word.
    let single_piece = Piece {
        text: "البيت".to_string(),
        span: uast_core::Span::new(0, "البيت".len() as u64).unwrap(),
    };
    let units = ar_morph.words(&[single_piece]);
    assert_eq!(units.len(), 1);
    units[0]
        .check()
        .expect("prefix precedes root in surface order");
    assert_eq!(units[0].morphemes[0].kind, MorphemeKind::Prefix);
    assert_eq!(units[0].morphemes[1].kind, MorphemeKind::Root);

    let mut ar_stem_only = ar_catalog.clone();
    ar_stem_only.lexicon.retain(|e| e.headword != "ال");
    let ar_stem_morph = AffixMorphology::from_profile(ar.clone(), &ar_stem_only, &ar_profile)
        .with_prefix(AffixRule::prefix(&[UPos::Noun], "ال", &["Definite=Def"]));
    let isolated = SentenceAnalysis::read_with_morphology(
        "البيت",
        uast_natural_language::LanguageResources {
            language: &ar,
            catalog: &ar_stem_only,
            profile: &ar_profile,
        },
        &ar_stem_morph,
    )
    .expect("reads isolated prefixed Arabic noun");
    assert_eq!(isolated.analysis.words[0].lemma.as_deref(), Some("بيت"));
    assert_eq!(
        isolated.analysis.words[0].morphemes[0].kind,
        MorphemeKind::Prefix
    );
    assert_eq!(
        isolated.analysis.words[0].morphemes[1].kind,
        MorphemeKind::Root
    );
}

#[test]
fn engine_review_regressions_english_do_support_spanish_null_subject_korean_particles_and_missing_copula()
 {
    let en = tag("en");
    let es = tag("es");
    let ru = tag("ru");
    let ko = tag("ko");

    // 1. Russian negated lexical verb (`Собака не видит дом.`) into English
    // realizes with English do-support (`Dog does not see house.`), and still
    // refuses if a custom English catalog lacks `do`.
    let ru_neg_verb =
        SentenceAnalysis::read("Собака не видит дом.", &ru).expect("reads Russian verbal negation");
    assert_eq!(
        ru_neg_verb
            .realize(&ru, &en, &[])
            .expect("English verbal negation uses do-support"),
        "Dog does not see house."
    );
    let mut en_no_do = Catalog::seed_english();
    en_no_do.lexicon.retain(|entry| entry.headword != "do");
    let ru_profile = LanguageProfile::russian();
    let en_profile = LanguageProfile::english();
    assert!(
        ru_neg_verb
            .realize_with_language_data(
                uast_natural_language::LanguageResources {
                    language: &ru,
                    catalog: &Catalog::seed_russian(),
                    profile: &ru_profile,
                },
                uast_natural_language::LanguageResources {
                    language: &en,
                    catalog: &en_no_do,
                    profile: &en_profile,
                },
                &[],
            )
            .is_err(),
        "must still refuse English verbal negation when target catalog lacks do-support"
    );

    // 2. Spanish null-subject negated clause (`No duerme.`, `No es grande.`) parses cleanly.
    let es_null_verb =
        SentenceAnalysis::read("No duerme.", &es).expect("reads Spanish null-subject negation");
    assert!(
        es_null_verb
            .analysis
            .words
            .iter()
            .any(|w| w.relation.relation == UniversalRelation::Advmod
                && w.lemma.as_deref() == Some("no"))
    );
    let es_null_cop = SentenceAnalysis::read("No es grande.", &es)
        .expect("reads Spanish null-subject copular negation");
    assert!(
        es_null_cop
            .analysis
            .words
            .iter()
            .any(|w| w.relation.relation == UniversalRelation::Advmod
                && w.lemma.as_deref() == Some("no"))
    );

    // 3. Korean `이` and `를` attached josa allomorphs analyze cleanly (not just `가`/`을`),
    // and regional `ko-KR` packs split attached particles too.
    let ko_alt = SentenceAnalysis::read("책이 아이를 읽는다.", &ko)
        .expect("reads Korean 이 and 를 allomorphs");
    let lemmas: Vec<Option<&str>> = ko_alt
        .analysis
        .words
        .iter()
        .map(|w| w.lemma.as_deref())
        .collect();
    assert_eq!(
        lemmas,
        vec![
            Some("책"),
            Some("이"),
            Some("아이"),
            Some("를"),
            Some("읽다"),
            None
        ]
    );

    let mut ko_kr_pack =
        uast_natural_language::LanguagePack::new(uast_natural_language::PackMetadata {
            name: "Korean Regional".to_string(),
            language: tag("ko-KR"),
            version: "0.1.0".to_string(),
            license: "MIT".to_string(),
            source: None,
        });
    ko_kr_pack
        .import_unimorph("고양이\t고양이\tN;SG\n")
        .expect("regional Korean noun");
    let mut store = uast_natural_language::PackStore::with_builtins();
    store.add(ko_kr_pack);
    let regional = store
        .read_sentence("고양이가 책을 읽는다.", &tag("ko-KR"))
        .expect("regional ko-KR stem splits attached particle");
    assert_eq!(regional.analysis.words[0].lemma.as_deref(), Some("고양이"));

    // 4. Bare Russian predicate into a verbal-predicate target pack lacking
    // any copula binding must fail rather than returning a bare predicate.
    let mut no_cop_pack =
        uast_natural_language::LanguagePack::new(uast_natural_language::PackMetadata {
            name: "Copula-less Verbal Target".to_string(),
            language: tag("it"),
            version: "0.1.0".to_string(),
            license: "MIT".to_string(),
            source: None,
        })
        .with_profile(LanguageProfile::spanish());
    no_cop_pack
        .import_unimorph("dimora\tdimora\tN;FEM;SG\nvasto\tvasta\tADJ;FEM;SG\n")
        .expect("unimorph");
    no_cop_pack
        .import_concept_tsv("dimora\tuast:house\tNOUN\nvasto\tuast:big\tADJ\n")
        .expect("concepts");
    store.add(no_cop_pack);
    assert!(
        store
            .translate_sentence("Дом большой.", &ru, &tag("it"), &[])
            .is_err(),
        "verbal-predicate target without copula binding must fail rather than leave bare predicate"
    );
}
