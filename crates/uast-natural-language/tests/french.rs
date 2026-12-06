use uast_core::LanguageTag;
use uast_natural_language::{Catalog, LanguageProfile, Realizer, SentenceAnalysis, translation};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
}

fn mappings(from: &str, into: &str) -> Vec<(String, String)> {
    translation::BUILTIN_PHRASES
        .iter()
        .find(|(source, target, _)| *source == from && *target == into)
        .expect("a demonstration lemma table")
        .2
        .iter()
        .map(|(source, target)| (source.to_string(), target.to_string()))
        .collect()
}

#[test]
fn the_french_seed_reads_and_translates_a_gender_agreeing_copular_clause() {
    let french = tag("fr");
    assert_eq!(
        LanguageProfile::for_language(&french),
        Some(LanguageProfile::french())
    );
    assert!(LanguageProfile::languages().contains(&french));
    assert!(
        Catalog::seed_for(&french)
            .expect("the French seed")
            .lexicon
            .iter()
            .any(|entry| entry.headword == "maison")
    );

    let sentence =
        SentenceAnalysis::read("La maison est grande.", &french).expect("a French clause");
    sentence.analysis.check().expect("a valid dependency tree");
    assert_eq!(
        sentence
            .realize(&french, &tag("en"), &mappings("fr", "en"))
            .as_deref(),
        Ok("The house is big.")
    );
    assert_eq!(
        sentence
            .realize(&french, &tag("es"), &mappings("fr", "es"))
            .as_deref(),
        Ok("La casa es grande.")
    );
}

#[test]
fn english_and_spanish_copular_clauses_can_be_realized_in_french() {
    for (from, source, table, expected) in [
        ("en", "The house is big.", "en", "La maison est grande."),
        (
            "en",
            "The houses are big.",
            "en",
            "Les maisons sont grandes.",
        ),
        ("es", "La casa es grande.", "es", "La maison est grande."),
    ] {
        assert_eq!(
            translation::translate_sentence(
                source,
                &tag(from),
                &tag("fr"),
                &mappings(table, "fr"),
            )
            .as_deref(),
            Some(expected)
        );
    }

    let spanish_sentence =
        SentenceAnalysis::read("La casa es grande.", &tag("es")).expect("a Spanish clause");
    let adjective = spanish_sentence
        .analysis
        .words
        .iter()
        .find(|word| word.lemma.as_deref() == Some("grande"))
        .expect("the predicate adjective");
    assert!(
        adjective.features.iter().any(|feature| {
            feature.name.as_str() == "Gender"
                && feature.values.iter().any(|value| value.as_str() == "Fem")
        }),
        "{adjective:?}"
    );
    assert!(
        SentenceAnalysis::read("La casa es cansado.", &tag("es"))
            .expect_err("a predicate adjective must agree with the subject")
            .to_string()
            .contains("agreeing with its subject")
    );
    assert_eq!(
        translation::detected_language("La maison est grande."),
        Some(tag("fr"))
    );
}

#[test]
fn english_plural_objects_resolve_modifier_agreement_without_case_marking() {
    let english = tag("en");
    let sentence =
        SentenceAnalysis::read("I bought the white houses.", &english).expect("an English clause");
    let words = [
        ("i", "yo"),
        ("buy", "comprar"),
        ("the", "el"),
        ("white", "blanco"),
        ("house", "casa"),
    ]
    .map(|(source, target)| (source.to_string(), target.to_string()));

    assert_eq!(
        sentence.realize(&english, &tag("es"), &words).as_deref(),
        Ok("Yo compré las casas blancas.")
    );
}

#[test]
fn coordination_and_surface_forms_disambiguate_agreement_safely() {
    let spanish = tag("es");
    SentenceAnalysis::read("La casa y la niña son grandes.", &spanish)
        .expect("a coordinated subject is not just its singular head");

    let mut analysis = SentenceAnalysis::read("La casa es grande.", &spanish)
        .expect("a Spanish clause")
        .analysis;
    for word in &mut analysis.words {
        if matches!(word.lemma.as_deref(), Some("casa" | "grande")) {
            word.features
                .retain(|feature| feature.name.as_str() != "Number");
        }
    }
    assert_eq!(
        Realizer::new(&Catalog::seed_spanish())
            .realize(&analysis, &spanish, &LanguageProfile::spanish())
            .map(|realized| realized.text),
        Ok("La casa es grande.".to_string())
    );
}

#[test]
fn invariant_english_predicates_do_not_supply_number_agreement() {
    let english = tag("en");
    let sentence = SentenceAnalysis::read("The line is big.", &english).expect("an English clause");
    let adjective = sentence
        .analysis
        .words
        .iter()
        .find(|word| word.lemma.as_deref() == Some("big"))
        .expect("the predicate adjective");
    assert!(
        !adjective
            .features
            .iter()
            .any(|feature| feature.name.as_str() == "Number"),
        "{adjective:?}"
    );
}

#[test]
fn productive_target_plural_keeps_gender_for_predicate_agreement() {
    let english = tag("en");
    let french = tag("fr");
    let sentence =
        SentenceAnalysis::read("The houses are big.", &english).expect("an English clause");
    let mut target = Catalog::seed_french();
    target
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "maison")
        .expect("the French noun")
        .inflections
        .retain(|inflection| inflection.form == "maison");

    assert_eq!(
        sentence
            .realize_with_catalog(&target, &english, &french, &mappings("en", "fr"))
            .as_deref(),
        Ok("Les maisons sont grandes.")
    );
}
