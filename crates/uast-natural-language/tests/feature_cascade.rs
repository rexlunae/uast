//! What a hop does when the target cannot write one of a word's features.
//!
//! A word crosses a hop carrying structure -- person, number, tense -- and the
//! target writes a form that carries what it can. The question this file pins
//! down is what happens to the *rest* of the bundle when one feature cannot be
//! written. Dropping all of it turns a feature the target lacks into a wrong
//! translation of everything else: Spanish writes `venir` as `viene` (3rd
//! person) or `vengo` (1st), and a lost `Person` is not a missing detail but the
//! wrong sentence.

use uast_core::{DependencyAnalysis, LanguageTag};
use uast_natural_language::{Catalog, Chunker, LanguageProfile, Translator};

fn english() -> LanguageTag {
    "en".parse().expect("a tag")
}

fn spanish() -> LanguageTag {
    "es".parse().expect("a tag")
}

/// Reads `block` and returns the source analysis, reading through `Chunker` as
/// the pipeline does.
fn analyse(block: &str, text: &str) -> DependencyAnalysis {
    let mut source = DependencyAnalysis::from_conllu(block).expect("a valid block");
    source.align(text, 0).expect("aligned");
    let catalog = Catalog::learned(&[source.clone()], &english());
    let profile = LanguageProfile::english();
    Chunker::new(&catalog, &profile)
        .analyse(text, &english())
        .expect("readable")
}

/// A translator for the one sentence this file uses.
fn translator() -> Translator {
    let catalog = {
        let mut catalog = Catalog::learned(&[], &english());
        let spanish = Catalog::seed_spanish();
        catalog.lexicon.extend(spanish.lexicon.iter().cloned());
        for language in spanish.languages {
            if !catalog.languages.iter().any(|l| l.code == language.code) {
                catalog.languages.push(language);
            }
        }
        catalog
    };
    Translator::new()
        .with_lexicon(&catalog)
        .in_profile(&english(), LanguageProfile::english())
        .in_profile(&spanish(), LanguageProfile::spanish())
        .say(&english(), &spanish(), "the", "el")
        .say(&english(), &spanish(), "cat", "gato")
        .say(&english(), &spanish(), "come", "venir")
}

fn catalog_with_spanish() -> Catalog {
    let mut catalog = Catalog::learned(&[], &english());
    let spanish = Catalog::seed_spanish();
    catalog.lexicon.extend(spanish.lexicon.iter().cloned());
    for language in spanish.languages {
        if !catalog.languages.iter().any(|l| l.code == language.code) {
            catalog.languages.push(language);
        }
    }
    catalog
}

/// Known defect, recorded rather than fixed here.
///
/// `Says` asks each feature whether one form carries it *beside every other
/// feature in the bundle*. Spanish forms list no `Mood`, so a source word with
/// `Mood=Ind` matches no Spanish inflection, and `Person`, `Number` and `Tense`
/// are stripped along with it. `venir` is then written `vengo` -- first person
/// -- for a third-person source. The output is not merely incomplete, it says
/// the wrong thing.
///
/// A fix must keep the combination test the existing suite relies on: a
/// paradigm with a past form and a plural form but no plural past has *neither*
/// to write, and both features are correctly lost. Distinguishing "no form
/// carries this feature at all" from "forms carry it, but not together" is a
/// change to how the bundle is evaluated, so it is left for its own change.
#[test]
#[ignore = "known: an unmappable feature strips the rest of the bundle"]
fn an_unwritable_feature_does_not_strip_the_ones_the_target_can_write() {
    // `Mood=Ind` is in the source and not in the Spanish seed's forms. It must
    // not take `Person`, `Number` and `Tense` down with it: the target can
    // write all three, and losing `Person` writes `vengo` for `comes`.
    let block = "# text = the cat comes\n\
1\tthe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
2\tcat\tcat\tNOUN\t_\tNumber=Sing\t3\tnsubj\t_\t_\n\
3\tcomes\tcome\tVERB\t_\tMood=Ind|Number=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n";
    let source = analyse(block, "the cat comes");
    let translated = translator()
        .translate(&source, &english(), &spanish())
        .expect("a translation");
    let verb = translated
        .words
        .iter()
        .find(|word| word.lemma.as_deref() == Some("venir"))
        .expect("the verb crossed");
    assert!(
        verb.features
            .iter()
            .any(|feature| feature.name.as_str() == "Person"),
        "Person must survive: without it the target writes the wrong person, and \
         got {:?}",
        verb.features
    );

    let realized = translator()
        .realize(&catalog_with_spanish(), &source, &english(), &spanish())
        .expect("realized");
    assert_eq!(realized.text, "El gato viene");
}

#[test]
fn a_word_whose_features_all_cross_writes_the_same_form() {
    // The control: no feature the target lacks, so nothing should be lost. If
    // this passes and the test above fails, the cascade is the cause.
    let block = "# text = the cat comes\n\
1\tthe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
2\tcat\tcat\tNOUN\t_\tNumber=Sing\t3\tnsubj\t_\t_\n\
3\tcomes\tcome\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n";
    let source = analyse(block, "the cat comes");
    let realized = translator()
        .realize(&catalog_with_spanish(), &source, &english(), &spanish())
        .expect("realized");
    assert_eq!(realized.text, "El gato viene");
}
