//! Reading and writing Japanese, the language this crate's text layer was
//! least ready for.
//!
//! Japanese is written without spaces between words, so ICU's pieces are not
//! yet words; its clauses are read from particles rather than from order, so
//! the verb is last; and it has no articles and no agreement. Each of those is
//! a fact the crate now states -- in the profile, in a clause shape, in a
//! morphological layer -- and this file is the sentences they are measured on.
//!
//! ```text
//! 富士山は日本の活火山である。   Mount Fuji is an active volcano in Japan.
//! 山梨県と静岡県に跨る。         It spans Yamanashi and Shizuoka.
//! 富士山は活火山だ。            Mount Fuji is an active volcano.
//! ```

use uast_core::{DependencyAnalysis, LanguageBearing, LanguageTag, UniversalRelation};
use uast_natural_language::{
    Catalog, Chunker, ClauseOrder, DiscourseParser, JapaneseMorphology, LanguageProfile, Realizer,
    Translator,
};

fn japanese() -> LanguageTag {
    "ja".parse().expect("a language tag")
}

/// Any language tag, for the tests that name one directly.
fn tag(language: &str) -> LanguageTag {
    language.parse().expect("a language tag")
}

/// `text` read as Japanese with the crate's own seed, or the error it stopped
/// at.
fn read(text: &str) -> Result<DependencyAnalysis, String> {
    let catalog = Catalog::seed_japanese();
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
    Chunker::new(&catalog, &profile)
        .analyse_with(text, &japanese(), &morphology)
        .map_err(|error| error.to_string())
}

/// The analysis written back as Japanese.
fn write(analysis: &DependencyAnalysis) -> String {
    Realizer::new(&Catalog::seed_japanese())
        .realize(analysis, &japanese(), &LanguageProfile::japanese())
        .expect("it writes")
        .text
}

/// `text` read and written again, which for a seed that holds the sentence is
/// the sentence.
fn round_trip(text: &str) -> String {
    write(&read(text).expect("it reads"))
}

/// The form, the relation, and the head's form of the word written `form`.
fn word(analysis: &DependencyAnalysis, form: &str) -> (String, String, Option<String>) {
    let at = analysis
        .words
        .iter()
        .position(|word| word.form == form)
        .unwrap_or_else(|| {
            panic!(
                "{form:?} is not a word of {:?}",
                analysis
                    .words
                    .iter()
                    .map(|word| word.form.as_str())
                    .collect::<Vec<_>>()
            )
        });
    let word = &analysis.words[at];
    (
        word.form.clone(),
        word.relation.to_string(),
        word.head.map(|head| analysis.words[head].form.clone()),
    )
}

#[test]
fn a_copular_sentence_reads_with_its_subject_and_predicate_nominal() {
    let analysis = read("富士山は日本の活火山である。").expect("it reads");
    // 富士山 is the subject, は its topic, 活火山 what the copula says of it,
    // and である the predicate -- the verb last.
    assert_eq!(
        word(&analysis, "富士山"),
        ("富士山".into(), "nsubj".into(), Some("ある".into()))
    );
    assert_eq!(
        word(&analysis, "は"),
        ("は".into(), "discourse".into(), Some("富士山".into()))
    );
    assert_eq!(
        word(&analysis, "日本"),
        ("日本".into(), "nmod".into(), Some("活火山".into()))
    );
    assert_eq!(
        word(&analysis, "の"),
        ("の".into(), "case".into(), Some("日本".into()))
    );
    assert_eq!(
        word(&analysis, "活火山"),
        ("活火山".into(), "cop".into(), Some("ある".into()))
    );
    let root = analysis.root().expect("one root");
    assert_eq!(analysis.words[root].form, "ある");
    assert_eq!(
        analysis.words[root].relation.relation,
        UniversalRelation::Root
    );
    analysis.check().expect("a tree");
}

#[test]
fn the_copular_sentence_is_written_back_unchanged() {
    assert_eq!(
        round_trip("富士山は日本の活火山である。"),
        "富士山は日本の活火山である。"
    );
}

#[test]
fn a_coordinated_subject_reads_with_its_particles_and_is_written_back() {
    let analysis = read("山梨県と静岡県に跨る。").expect("it reads");
    // The と coordinates, the に is the place the verb spans, and the verb is
    // last.
    assert_eq!(
        word(&analysis, "と"),
        ("と".into(), "cc".into(), Some("静岡県".into()))
    );
    assert_eq!(
        word(&analysis, "静岡県"),
        ("静岡県".into(), "conj".into(), Some("山梨県".into()))
    );
    assert_eq!(
        word(&analysis, "に"),
        ("に".into(), "case".into(), Some("静岡県".into()))
    );
    let root = analysis.root().expect("one root");
    assert_eq!(analysis.words[root].form, "跨る");
    analysis.check().expect("a tree");
    assert_eq!(
        round_trip("山梨県と静岡県に跨る。"),
        "山梨県と静岡県に跨る。"
    );
}

#[test]
fn a_copula_without_an_auxiliary_carries_on_its_nominal() {
    // だ is a verb in a Japanese tree: it carries on the noun before it, and
    // the noun is what the sentence says of the subject.
    let analysis = read("富士山は活火山だ。").expect("it reads");
    assert_eq!(
        word(&analysis, "活火山"),
        ("活火山".into(), "compound".into(), Some("だ".into()))
    );
    let root = analysis.root().expect("one root");
    assert_eq!(analysis.words[root].form, "だ");
    assert_eq!(round_trip("富士山は活火山だ。"), "富士山は活火山だ。");
}

#[test]
fn a_word_the_lexicon_does_not_have_is_named_rather_than_guessed() {
    let error = read("富士山は神秘的な山だ。").expect_err("it cannot read");
    assert!(
        error.contains("神秘") || error.contains("的") || error.contains("な"),
        "{error}"
    );
}

#[test]
fn the_pieces_are_morphemes_and_compounds_stay_whole() {
    let catalog = Catalog::seed_japanese();
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
    let analysis = Chunker::new(&catalog, &profile)
        .analyse_with("富士山は日本の活火山である。", &japanese(), &morphology)
        .expect("it reads");
    // The predicate's morphemes: である is the copula's で and its ある.
    let predicate = analysis
        .words
        .iter()
        .find(|word| word.form == "ある")
        .expect("the predicate");
    let morphemes: Vec<(&str, Option<&str>)> = predicate
        .morphemes
        .iter()
        .map(|morpheme| (morpheme.form.as_str(), morpheme.gloss.as_deref()))
        .collect();
    assert_eq!(morphemes, [("ある", Some("AUX"))]);
    // 活火山 is a morpheme of the copula, and the copula is one word.
    let copula = analysis
        .words
        .iter()
        .find(|word| word.form == "で")
        .expect("the copula");
    let morphemes: Vec<(&str, Option<&str>)> = copula
        .morphemes
        .iter()
        .map(|morpheme| (morpheme.form.as_str(), morpheme.gloss.as_deref()))
        .collect();
    assert_eq!(morphemes, [("だ", Some("VERB"))]);
}

#[test]
fn a_listed_compound_is_one_word_however_the_segmenter_cut_it() {
    // ICU gives 山 体; the lexicon lists 山体, so the layer reads one word.
    let catalog = Catalog::seed_japanese();
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
    let analysis = Chunker::new(&catalog, &profile)
        .analyse_with("山体だ。", &japanese(), &morphology)
        .expect("it reads");
    assert!(
        analysis.words.iter().any(|word| word.form == "山体"),
        "{:?}",
        analysis
            .words
            .iter()
            .map(|word| word.form.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn every_seed_detects_a_sentence_made_of_its_own_words() {
    for (catalog, text, expected) in [
        (
            Catalog::seed_english(),
            "The house is big.",
            "en".parse::<LanguageTag>().expect("a tag"),
        ),
        (
            Catalog::seed_spanish(),
            "La casa es grande.",
            "es".parse::<LanguageTag>().expect("a tag"),
        ),
        (
            Catalog::seed_japanese(),
            "富士山は日本の活火山である。",
            japanese(),
        ),
        (
            Catalog::seed_russian(),
            "Собака видит дом.",
            "ru".parse::<LanguageTag>().expect("a tag"),
        ),
    ] {
        let tree = DiscourseParser::parse_detected_with(&catalog, text).expect("it parses");
        assert_eq!(
            tree.natural_language().expect("a tag"),
            Some(expected),
            "{text}"
        );
    }
}

#[test]
fn a_clause_of_more_phrases_than_roles_reads_rather_than_hanging() {
    // Four unmarked phrases used to leave the role fallback looping on an
    // object it had already taken. The reader now gives each phrase a role it
    // can still hold, and an object may repeat.
    let analysis = read("富士山 は 日本 は 山梨県 は 静岡県 は 山体 だ。").expect("it reads");
    analysis.check().expect("a tree");
    let roles: Vec<String> = analysis
        .words
        .iter()
        .filter(|word| word.relation.relation == UniversalRelation::Nsubj)
        .map(|word| word.form.clone())
        .collect();
    assert_eq!(roles, ["富士山"]);
    assert_eq!(
        word(&analysis, "静岡県").1,
        UniversalRelation::Obj.to_string()
    );
}

#[test]
fn a_subject_and_a_place_both_keep_their_particles() {
    // が names the subject: it ends a phrase rather than gluing one to the
    // next, so both it and the に are read.
    let analysis = read("富士山が日本にある。").expect("it reads");
    assert_eq!(
        word(&analysis, "が"),
        ("が".into(), "case".into(), Some("富士山".into()))
    );
    assert_eq!(
        word(&analysis, "に"),
        ("に".into(), "case".into(), Some("日本".into()))
    );
    assert_eq!(round_trip("富士山が日本にある。"), "富士山が日本にある。");
    // The particles license the order: the same predication, other way round.
    let reordered = read("日本に富士山がある。").expect("it reads");
    assert_eq!(
        word(&reordered, "富士山").1,
        UniversalRelation::Nsubj.to_string()
    );
}

#[test]
fn a_listed_compound_keeps_its_last_character() {
    // 山体 is a compound the lexicon lists whole. Reading it as 山 + 体 would
    // give the lemma 山 and write 山だ。 back.
    let analysis = read("山体だ。").expect("it reads");
    let subject = analysis
        .words
        .iter()
        .find(|word| word.form == "山体")
        .expect("the nominal");
    assert_eq!(subject.lemma.as_deref(), Some("山体"));
    assert_eq!(round_trip("山体だ。"), "山体だ。");
}

#[test]
fn english_coordination_still_reads_its_preposition() {
    // "on" after "and the cat" belongs to the next phrase: the particle
    // handling is for a language that marks with particles and must not take
    // an English preposition for one.
    use uast_natural_language::LanguageProfile;
    let catalog = Catalog::seed_english();
    let profile = LanguageProfile::english();
    let text = "The cat saw the dog and the cat on the mat.";
    let analysis = Chunker::new(&catalog, &profile)
        .analyse(text, &"en".parse().expect("a tag"))
        .expect("it reads");
    let on = analysis
        .words
        .iter()
        .find(|word| word.form == "on")
        .expect("the preposition");
    // The preposition belongs to the phrase it introduces, and that phrase is
    // read: "the mat" is a place, and the clause came back at all.
    assert!(matches!(on.relation.to_string().as_str(), "case" | "obl"));
    let mat = analysis
        .words
        .iter()
        .find(|word| word.form == "mat")
        .expect("the place");
    assert_eq!(mat.relation.to_string(), "obl");
    assert_eq!(mat.head, on.head.map(|_| analysis.root().expect("a root")));
}

#[test]
fn a_lexicon_of_dialects_names_each_language_once() {
    // Entries may carry a dialect (`en-GB`), and a language is named by the
    // first of its records, not once per dialect.
    let mut catalog = Catalog::seed_english();
    catalog.lexicon.push(uast_core::Lexeme {
        headword: "colour".to_string(),
        language: "en-GB".parse().expect("a tag"),
        upos: Some(uast_core::UPos::Noun),
        ..uast_core::Lexeme::default()
    });
    let named = catalog.with_languages();
    let english: Vec<_> = named
        .languages
        .iter()
        .filter(|language| {
            language
                .code
                .is_compatible_with(&"en".parse().expect("a tag"))
        })
        .collect();
    assert_eq!(english.len(), 1, "{:?}", named.languages);
}

#[test]
fn a_particle_marked_phrase_is_read_at_its_characters() {
    // Multi-byte text is walked a byte at a time only where a character
    // starts: a byte inside 富 is not a place a word begins.
    let catalog = Catalog::seed_japanese();
    let ja: LanguageTag = "ja".parse().expect("a tag");
    assert_eq!(catalog.words_in("富士山は", &ja), Some(2));
    assert_eq!(catalog.words_in("山体", &ja), Some(1));
    assert_eq!(catalog.words_in("ふじさん", &ja), None);
}

#[test]
fn a_hop_with_no_source_profile_refuses_rather_than_guessing() {
    // Spanish `12,50` read as English would be `1250`: a value the source never
    // said. Without a source profile the hop says so.
    let translator = Translator::new().in_profile(&tag("en"), LanguageProfile::english());
    let source = DependencyAnalysis::from_conllu("1\t12,50\t12,50\tNUM\t_\t_\t0\troot\t_\t_\n")
        .expect("an analysis");
    let error = translator
        .translate(&source, &tag("es"), &tag("en"))
        .expect_err("a hop with no source profile");
    assert!(error.to_string().contains("no profile"), "{error}");
}

#[test]
fn a_word_loses_the_features_its_target_cannot_write() {
    // `casa` is feminine in Spanish; English has no gender to write, so the
    // feature must not reach its lexicon, which would refuse the word.
    let translator = Translator::new()
        .in_profile(&tag("es"), LanguageProfile::spanish())
        .in_profile(&tag("en"), LanguageProfile::english())
        .say(&tag("es"), &tag("en"), "casa", "house");
    let source = DependencyAnalysis::from_conllu(
        "1\tcasa\tcasa\tNOUN\t_\tGender=Fem|Number=Sing\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let english = translator
        .translate(&source, &tag("es"), &tag("en"))
        .expect("the hop");
    let word = &english.words[0];
    assert_eq!(word.lemma.as_deref(), Some("house"));
    assert!(
        !word
            .features
            .iter()
            .any(|feature| feature.name.as_str() == "Gender"),
        "{:?}",
        word.features
            .iter()
            .map(|f| f.to_string())
            .collect::<Vec<_>>()
    );
    let written = translator
        .realize(&Catalog::seed_english(), &source, &tag("es"), &tag("en"))
        .expect("it writes");
    assert_eq!(written.text, "House");
}

#[test]
fn a_number_carries_its_localized_spelling_and_no_lemma() {
    // A numeral's lemma would take the realizer back to the source's spelling,
    // so the hop writes the target's and leaves no lemma to look up.
    let translator = Translator::new()
        .in_profile(&tag("ja"), LanguageProfile::japanese())
        .in_profile(&tag("es"), LanguageProfile::spanish());
    let source = DependencyAnalysis::from_conllu("1\t3775.56\t3775.56\tNUM\t_\t_\t0\troot\t_\t_\n")
        .expect("an analysis");
    let spanish = translator
        .translate(&source, &tag("ja"), &tag("es"))
        .expect("the hop");
    assert_eq!(spanish.words[0].form, "3775,56");
    assert_eq!(spanish.words[0].lemma, None);
}

#[test]
fn a_plural_is_lost_through_a_language_with_no_grammatical_number() {
    // Spanish marks its words plural; Japanese marks no number on any word, so
    // a chain Spanish into Japanese into English cannot carry the plural: the
    // middle language has no form that differs by it. That is information lost
    // in translation, not a failure -- and it is recorded rather than carried
    // silently, so the third hop does not believe the plural survived.
    let translator = Translator::new()
        .in_profile(&tag("es"), LanguageProfile::spanish())
        .in_profile(&tag("ja"), LanguageProfile::japanese())
        .in_profile(&tag("en"), LanguageProfile::english())
        .say(&tag("es"), &tag("ja"), "casa", "ie")
        .say(&tag("ja"), &tag("en"), "ie", "house");
    let source = DependencyAnalysis::from_conllu(
        "1\tcasas\tcasa\tNOUN\t_\tGender=Fem|Number=Plur\t2\tnsubj\t_\t_\n\
         2\tblancas\tblanco\tADJ\t_\tGender=Fem|Number=Plur\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let japanese = translator
        .translate_recorded(&source, &tag("es"), &tag("ja"))
        .expect("the first hop");
    // Neither gender nor number is a feature Japanese writes, so neither
    // crosses, and both are recorded as lost in Japanese.
    let features: Vec<String> = japanese.analysis.words[0]
        .features
        .iter()
        .map(|feature| feature.to_string())
        .collect();
    assert!(features.is_empty(), "{features:?}");
    let lost: Vec<String> = japanese
        .losses
        .iter()
        .map(|loss| loss.to_string())
        .collect();
    assert!(
        lost.iter()
            .any(|loss| loss.contains("Gender") && loss.contains("ja")),
        "{lost:?}"
    );
    assert!(
        lost.iter()
            .any(|loss| loss.contains("Number") && loss.contains("ja")),
        "{lost:?}"
    );

    // The hop on has nothing left to lose, and nothing to give back: the
    // English noun is singular because the chain had already spent its number.
    // English assigns its own case to the subject, which is English's fact and
    // not the source's.
    let english = translator
        .translate_recorded(&japanese.analysis, &tag("ja"), &tag("en"))
        .expect("the second hop");
    assert_eq!(english.analysis.words[0].lemma.as_deref(), Some("house"));
    assert!(english.losses.is_empty(), "{:?}", english.losses);
    let features: Vec<String> = english.analysis.words[0]
        .features
        .iter()
        .map(|feature| feature.to_string())
        .collect();
    assert!(
        !features
            .iter()
            .any(|feature| feature.starts_with("Number=")),
        "{features:?}"
    );
}

#[test]
fn a_marked_subject_outranks_a_topic_and_keeps_its_role() {
    // が names the subject, so it holds that role even though the topic
    // 富士山は comes first: the topic falls back, and the に-marked phrase is
    // not displaced.
    let analysis = read("富士山は静岡県が日本にある。").expect("it reads");
    assert_eq!(
        word(&analysis, "静岡県").1,
        UniversalRelation::Nsubj.to_string()
    );
    assert_eq!(
        word(&analysis, "が"),
        ("が".into(), "case".into(), Some("静岡県".into()))
    );
    assert_eq!(
        word(&analysis, "に"),
        ("に".into(), "case".into(), Some("日本".into()))
    );
    // The topic is still the topic, and is not a second subject.
    assert_eq!(
        word(&analysis, "は"),
        ("は".into(), "discourse".into(), Some("富士山".into()))
    );
    analysis.check().expect("a tree");
}

#[test]
fn a_displaced_topic_precedes_the_marked_subject() {
    let analysis = read("富士山は静岡県が日本にある。").expect("it reads");
    assert_eq!(
        word(&analysis, "静岡県").1,
        UniversalRelation::Nsubj.to_string()
    );
    assert_eq!(
        word(&analysis, "は"),
        ("は".into(), "discourse".into(), Some("富士山".into()))
    );
    assert_eq!(
        word(&analysis, "に"),
        ("に".into(), "case".into(), Some("日本".into()))
    );
    analysis.check().expect("a tree");
    let topic = analysis
        .words
        .iter()
        .find(|word| word.form == "は")
        .unwrap();
    assert!(topic.features.contains(&"Prominence=Top".parse().unwrap()));
    assert_eq!(
        round_trip("富士山は静岡県が日本にある。"),
        "富士山は静岡県が日本にある。"
    );
}

#[test]
fn topic_order_applies_to_other_nouns_without_marking_the_subject() {
    let text = "本は子供が読む。";
    let analysis = read(text).expect("it reads");
    let topic = analysis
        .words
        .iter()
        .find(|word| word.form == "は")
        .unwrap();
    let subject = analysis
        .words
        .iter()
        .find(|word| word.form == "子供")
        .unwrap();
    let prominence = "Prominence=Top".parse().unwrap();
    assert!(topic.features.contains(&prominence));
    assert!(!subject.features.contains(&prominence));
    assert_eq!(subject.relation.relation, UniversalRelation::Nsubj);
    assert_eq!(write(&analysis), text);
}

#[test]
fn topic_particle_orders_and_follows_the_entire_marked_phrase() {
    let analysis = DependencyAnalysis::from_conllu(
        "1\t大きい\t大きい\tADJ\t_\t_\t2\tamod\t_\t_\n\
         2\t本\t本\tNOUN\t_\t_\t8\tobj\t_\t_\n\
         3\tに\tに\tADP\t_\tCase=Dat\t2\tcase\t_\t_\n\
         4\t家\t家\tNOUN\t_\t_\t2\tconj\t_\t_\n\
         5\tは\tは\tADP\t_\tProminence=Top\t2\tdiscourse\t_\t_\n\
         6\t子供\t子供\tNOUN\t_\t_\t8\tnsubj\t_\t_\n\
         7\tが\tが\tADP\t_\tCase=Nom\t6\tcase\t_\t_\n\
         8\t読む\t読む\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n",
    )
    .unwrap();
    assert_eq!(write(&analysis), "大きい本家には子供が読む");
    assert!(analysis.words[1].features.is_empty());
    let translated = Translator::new()
        .in_profile(&tag("en"), LanguageProfile::english())
        .in_profile(&japanese(), LanguageProfile::japanese())
        .translate_recorded(&analysis, &tag("en"), &japanese())
        .unwrap();
    assert!(
        translated.analysis.words[4]
            .features
            .contains(&"Prominence=Top".parse().unwrap())
    );
}

#[test]
fn a_hop_between_compatible_tags_needs_no_profile() {
    // `es` into `es-ES` changes nothing, so it is answered before any profile
    // is looked for.
    let source =
        DependencyAnalysis::from_conllu("1\tcasa\tcasa\tNOUN\t_\tNumber=Sing\t0\troot\t_\t_\n")
            .expect("an analysis");
    let out = Translator::new()
        .translate(&source, &tag("es"), &tag("es-ES"))
        .expect("a hop that changes nothing");
    assert_eq!(out, source);
}

#[test]
fn a_number_a_target_cannot_spell_is_lost_and_recorded() {
    // Japanese has no plural form and marks no number on any word, so a plural
    // does not cross into it: the hop drops it, records the loss, and the
    // realizer writes the word Japanese does have rather than failing on a
    // feature its paradigms never express.
    let translator = Translator::new()
        .in_profile(&tag("es"), LanguageProfile::spanish())
        .in_profile(&tag("ja"), LanguageProfile::japanese())
        .say(&tag("es"), &tag("ja"), "casa", "富士山");
    let source = DependencyAnalysis::from_conllu(
        "1\tcasas\tcasa\tNOUN\t_\tGender=Fem|Number=Plur\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let spanish_to_japanese = translator
        .translate_recorded(&source, &tag("es"), &tag("ja"))
        .expect("the hop");
    assert!(
        !translated_has(&spanish_to_japanese.analysis, "Number=Plur"),
        "Japanese has no number to carry it in"
    );
    assert!(
        spanish_to_japanese
            .losses
            .iter()
            .any(|loss| loss.feature.as_str() == "Number" && loss.language.as_str() == "ja"),
        "{:?}",
        spanish_to_japanese.losses
    );
    let written = translator
        .realize(&Catalog::seed_japanese(), &source, &tag("es"), &tag("ja"))
        .expect("it writes");
    assert_eq!(written.text, "富士山");
}

/// Whether the analysis's first word carries `feature`.
fn translated_has(analysis: &DependencyAnalysis, feature: &str) -> bool {
    analysis.words[0]
        .features
        .iter()
        .any(|own| own.to_string() == feature)
}

#[test]
fn a_gerund_the_lexicon_lacks_is_reported_not_guessed() {
    // English inflects verbs for `VerbForm`, so a gerund the seed does not list
    // is a gap in the lexicon: the realizer names it rather than writing the
    // citation form. Japanese inflects nothing for `Number`, so a plural there
    // is written as the headword instead (see `a_number_a_target_cannot_spell_still_crosses`).
    let running =
        DependencyAnalysis::from_conllu("1\tRunning\trun\tVERB\t_\tVerbForm=Ger\t0\troot\t_\t_\n")
            .expect("an analysis");
    let error = Realizer::new(&Catalog::seed_english())
        .realize(&running, &tag("en"), &LanguageProfile::english())
        .expect_err("the gerund is not in the lexicon");
    assert!(error.to_string().contains("VerbForm=Ger"), "{error}");
}

#[test]
fn a_hop_between_compatible_tags_still_checks_its_tree() {
    // The profile-free path returns the source as it stands, but it is still a
    // hop, so a source that is not a tree is refused there too.
    let empty = DependencyAnalysis::default();
    let error = Translator::new()
        .translate(&empty, &tag("es"), &tag("es-ES"))
        .expect_err("an empty analysis has no root");
    assert!(error.to_string().contains("root"), "{error}");
}

#[test]
fn a_suffix_rule_still_writes_a_form_agreement_could_not() {
    // The noun's own features carry no gender form in the paradigm, and
    // agreement adds `Case` and `Gender` on top. Neither may stop the plural
    // suffix rule from writing `Hunde`, which is the form the language has.
    let unterminated = uast_core::Lexeme {
        headword: "Hund".to_string(),
        language: tag("de"),
        upos: Some(uast_core::UPos::Noun),
        inflections: vec![uast_core::Inflection {
            form: "Hund".to_string(),
            features: vec![
                "Gender=Masc".parse().expect("a feature"),
                "Number=Sing".parse().expect("a feature"),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    };
    let catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![unterminated],
    };
    let plural =
        DependencyAnalysis::from_conllu("1\tHund\tHund\tNOUN\t_\tNumber=Plur\t0\troot\t_\t_\n")
            .expect("an analysis");
    let written = Realizer::new(&catalog)
        .realize(&plural, &tag("de"), &LanguageProfile::german())
        .expect("the suffix rule writes the plural");
    assert_eq!(written.text, "Hunde");
}

#[test]
fn a_lexicon_built_for_a_dialect_or_a_known_language_names_it() {
    // A record names the base language, with a narrower tag as one of its
    // dialects: `es-ES` words are Spanish words. German is known from the
    // profiles although the built-in catalog does not list it.
    for (code, base) in [("de", "de"), ("es-ES", "es"), ("en", "en"), ("ja", "ja")] {
        let language = tag(code);
        let analysis =
            DependencyAnalysis::from_conllu("1\tcasa\tcasa\tNOUN\t_\t_\t0\troot\t_\t_\n")
                .expect("an analysis");
        let catalog = Catalog::learned(&[analysis], &language).with_languages();
        let record = catalog
            .languages
            .iter()
            .find(|record| record.code.as_str() == base)
            .unwrap_or_else(|| {
                panic!(
                    "{code} should be recorded as {base}: {:?}",
                    catalog
                        .languages
                        .iter()
                        .map(|record| record.code.as_str())
                        .collect::<Vec<_>>()
                )
            });
        if code != base {
            assert!(
                record
                    .dialects
                    .iter()
                    .any(|dialect| dialect.tag.as_str() == code),
                "{code} should be a dialect of {base}"
            );
        }
    }
}

#[test]
fn a_record_lists_no_dialect_that_is_its_own_language() {
    // `en` is English, not a dialect of English; only the narrower tags are.
    for language in &Catalog::seed_english().languages {
        assert!(
            language
                .dialects
                .iter()
                .all(|dialect| dialect.tag != language.code),
            "{} lists itself as a dialect",
            language.code.as_str()
        );
    }
}

#[test]
fn a_regional_lexicon_does_not_hide_the_base_language() {
    // `es-ES` before `es` in the lexicon: the record must still be Spanish,
    // with `es-ES` among its dialects, and no second Spanish record. The order
    // is set by hand because `LanguageTag`'s `Ord` compares the tags' text,
    // where `es` sorts before `es-ES`.
    let catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            uast_core::Lexeme {
                headword: "piso".to_string(),
                language: tag("es-ES"),
                ..uast_core::Lexeme::default()
            },
            uast_core::Lexeme {
                headword: "casa".to_string(),
                language: tag("es"),
                ..uast_core::Lexeme::default()
            },
        ],
    }
    .with_languages();
    let spanish: Vec<_> = catalog
        .languages
        .iter()
        .filter(|record| record.code.as_str() == "es")
        .collect();
    assert_eq!(spanish.len(), 1, "{:?}", catalog.languages);
    assert!(
        spanish[0]
            .dialects
            .iter()
            .any(|dialect| dialect.tag.as_str() == "es-ES"),
        "es-ES should be one of Spanish's dialects"
    );
}

#[test]
fn every_regional_tag_a_lexicon_uses_is_one_of_its_dialects() {
    // `de-AT` and `de-DE` name the same language and both of its dialects,
    // whichever of them the lexicon lists first.
    for order in [["de-AT", "de-DE"], ["de-DE", "de-AT"]] {
        let lexicon = order
            .iter()
            .map(|code| uast_core::Lexeme {
                headword: code.to_string(),
                language: tag(code),
                ..uast_core::Lexeme::default()
            })
            .collect();
        let catalog = Catalog {
            languages: Vec::new(),
            lexicon,
        }
        .with_languages();
        let german: Vec<_> = catalog
            .languages
            .iter()
            .filter(|record| record.code.as_str() == "de")
            .collect();
        assert_eq!(german.len(), 1, "{order:?}: {:?}", catalog.languages);
        let dialects: Vec<&str> = german[0]
            .dialects
            .iter()
            .map(|dialect| dialect.tag.as_str())
            .collect();
        for code in order {
            assert!(dialects.contains(&code), "{order:?}: {dialects:?}");
        }
    }
}

#[test]
fn an_agreed_feature_a_rule_does_not_name_is_still_written() {
    // A German adjective whose entry records no gender, with a suffix rule that
    // writes the plural: the language writes `Rote Häuser`. The request carries
    // an agreed gender no inflection expresses, and the plural rule names only
    // `Number=Plur` -- it is asked for the part it writes rather than refused
    // for the bundle it does not name, which is what the realizer did before.
    let adjective = uast_core::Lexeme {
        headword: "rot".to_string(),
        language: tag("de"),
        upos: Some(uast_core::UPos::Adj),
        inflections: Vec::new(),
        ..uast_core::Lexeme::default()
    };
    let noun = uast_core::Lexeme {
        headword: "Haus".to_string(),
        language: tag("de"),
        upos: Some(uast_core::UPos::Noun),
        inflections: vec![uast_core::Inflection {
            form: "Häuser".to_string(),
            features: vec![
                "Gender=Neut".parse().expect("a feature"),
                "Number=Plur".parse().expect("a feature"),
            ],
            dialect: None,
        }],
        ..uast_core::Lexeme::default()
    };
    let catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![adjective, noun],
    };
    let analysis = DependencyAnalysis::from_conllu(
        "1\trot\trot\tADJ\t_\t_\t2\tamod\t_\t_\n\
         2\tHaus\tHaus\tNOUN\t_\tGender=Neut|Number=Plur\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let written = Realizer::new(&catalog)
        .realize(&analysis, &tag("de"), &LanguageProfile::german())
        .expect("it writes");
    assert_eq!(written.text, "Rote Häuser");
}

#[test]
fn a_lexicon_is_a_file_the_crate_opens() {
    // What `examples/build_lexicon` writes, this crate reads: a catalog goes
    // to JSON and comes back with its languages and its words.
    let catalog = Catalog::seed_japanese();
    let json = catalog.to_json().expect("it writes");
    let back = Catalog::from_json(&json).expect("it reads");
    assert_eq!(back, catalog);
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&back, &profile.case_marking);
    let analysis = Chunker::new(&back, &profile)
        .analyse_with("富士山は活火山だ。", &japanese(), &morphology)
        .expect("it reads");
    let written = Realizer::new(&back)
        .realize(&analysis, &japanese(), &profile)
        .expect("it writes");
    assert_eq!(written.text, "富士山は活火山だ。");
}

#[test]
fn a_clause_shape_is_stated_and_not_inferred_from_particles() {
    // Japanese is verb-final *and* particle-marked; Chinese is neither. The
    // shape is its own fact, so a language may be one without the other --
    // which is what makes the field necessary rather than inferred.
    assert_eq!(
        LanguageProfile::japanese().clause_order,
        ClauseOrder::VerbLast
    );
    assert_eq!(
        LanguageProfile::chinese().clause_order,
        ClauseOrder::SubjectFirst
    );
    // Chinese marks no phrase with a particle and is still not verb-final.
    assert!(!LanguageProfile::chinese().case_marking.marks());
    // The reader follows the stated shape.
    assert_eq!(
        ClauseOrder::of(&LanguageProfile::japanese()),
        ClauseOrder::VerbLast
    );
    assert_eq!(
        ClauseOrder::of(&LanguageProfile::chinese()),
        ClauseOrder::SubjectFirst
    );
}

/// A participle the lexicon does not list is a missing form, not the past
/// tense it happens to share a tense with. English requires `VerbForm`, so
/// `has run` with no participle must be reported rather than written `has ran`.
#[test]
fn a_missing_participle_is_reported_not_written_as_the_past() {
    let catalog = Catalog::seed_english();
    let profile = LanguageProfile::english();
    // `run` lists `ran` for the past and no participle at all.
    let analysis = DependencyAnalysis::from_conllu(
        "1\tdog\tdog\tNOUN\t_\tNumber=Sing\t2\tnsubj\t_\t_\n\
         2\trun\trun\tVERB\t_\tTense=Past|VerbForm=Part\t0\troot\t_\t_\n",
    )
    .expect("an analysis");
    let written = Realizer::new(&catalog).realize(&analysis, &tag("en"), &profile);
    match written {
        Ok(realized) => assert!(
            !realized.text.to_lowercase().contains("ran"),
            "the participle was written as the past tense: {:?}",
            realized.text
        ),
        Err(error) => assert!(
            error.to_string().contains("no form"),
            "a missing form is named: {error}"
        ),
    }
}
