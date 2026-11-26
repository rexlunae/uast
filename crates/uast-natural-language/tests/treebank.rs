//! Realizing a treebank back to its own sentences.
//!
//! Each fixture is a sentence and its Universal Dependencies annotation, as a
//! treebank would give it. The lexicon is *learned from the annotation itself*
//! -- every lemma with the forms the treebank recorded -- so what is measured
//! is order, agreement and spelling, not a hand-written dictionary. A sentence
//! that comes back as it was annotated is a sentence the realizer can write.

use uast_core::{DependencyAnalysis, LanguageTag};
use uast_natural_language::{Catalog, LanguageProfile, Realizer};

/// The sentence and the text written back from its annotation.
fn round_trip(
    pairs: &[(&str, &str)],
    language: &str,
    profile: &LanguageProfile,
) -> Vec<(String, String)> {
    let tag: LanguageTag = language.parse().expect("a language tag");
    let analyses: Vec<DependencyAnalysis> = pairs
        .iter()
        .map(|(_, conllu)| DependencyAnalysis::from_conllu(conllu).expect("a well-formed analysis"))
        .collect();
    let catalog = Catalog::learned(&analyses, &tag);
    let realizer = Realizer::new(&catalog);
    pairs
        .iter()
        .zip(&analyses)
        .map(|((source, _), analysis)| {
            let written = realizer
                .realize(analysis, &tag, profile)
                .expect("it writes");
            (source.to_string(), written.text)
        })
        .collect()
}

const ENGLISH: &[(&str, &str)] = &[
    (
        "The house is big.",
        "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
         2\thouse\thouse\tNOUN\t_\tNumber=Sing\t4\tnsubj\t_\t_\n\
         3\tis\tbe\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t4\tcop\t_\t_\n\
         4\tbig\tbig\tADJ\t_\t_\t0\troot\t_\t_\n\
         5\t.\t_\tPUNCT\t_\t_\t4\tpunct\t_\t_\n",
    ),
    (
        "The white house is big.",
        "1\tThe\tthe\tDET\t_\t_\t3\tdet\t_\t_\n\
         2\twhite\twhite\tADJ\t_\t_\t3\tamod\t_\t_\n\
         3\thouse\thouse\tNOUN\t_\tNumber=Sing\t5\tnsubj\t_\t_\n\
         4\tis\tbe\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t5\tcop\t_\t_\n\
         5\tbig\tbig\tADJ\t_\t_\t0\troot\t_\t_\n\
         6\t.\t_\tPUNCT\t_\t_\t5\tpunct\t_\t_\n",
    ),
    (
        "The cat sat on the mat.",
        "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
         2\tcat\tcat\tNOUN\t_\tNumber=Sing\t3\tnsubj\t_\t_\n\
         3\tsat\tsit\tVERB\t_\tTense=Past\t0\troot\t_\t_\n\
         4\ton\ton\tADP\t_\t_\t6\tcase\t_\t_\n\
         5\tthe\tthe\tDET\t_\t_\t6\tdet\t_\t_\n\
         6\tmat\tmat\tNOUN\t_\tNumber=Sing\t3\tobl\t_\t_\n\
         7\t.\t_\tPUNCT\t_\t_\t3\tpunct\t_\t_\n",
    ),
];

const SPANISH: &[(&str, &str)] = &[
    (
        "La casa es grande.",
        "1\tLa\tel\tDET\t_\tGender=Fem|Number=Sing\t2\tdet\t_\t_\n\
         2\tcasa\tcasa\tNOUN\t_\tGender=Fem|Number=Sing\t4\tnsubj\t_\t_\n\
         3\tes\tser\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t4\tcop\t_\t_\n\
         4\tgrande\tgrande\tADJ\t_\tGender=Fem|Number=Sing\t0\troot\t_\t_\n\
         5\t.\t_\tPUNCT\t_\t_\t4\tpunct\t_\t_\n",
    ),
    (
        "La casa blanca es grande.",
        "1\tLa\tel\tDET\t_\tGender=Fem|Number=Sing\t2\tdet\t_\t_\n\
         2\tcasa\tcasa\tNOUN\t_\tGender=Fem|Number=Sing\t5\tnsubj\t_\t_\n\
         3\tblanca\tblanco\tADJ\t_\tGender=Fem|Number=Sing\t2\tamod\t_\t_\n\
         4\tes\tser\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t5\tcop\t_\t_\n\
         5\tgrande\tgrande\tADJ\t_\tGender=Fem|Number=Sing\t0\troot\t_\t_\n\
         6\t.\t_\tPUNCT\t_\t_\t5\tpunct\t_\t_\n",
    ),
    (
        "El niño canta.",
        "1\tEl\tel\tDET\t_\tGender=Masc|Number=Sing\t2\tdet\t_\t_\n\
         2\tniño\tniño\tNOUN\t_\tGender=Masc|Number=Sing\t3\tnsubj\t_\t_\n\
         3\tcanta\tcantar\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n\
         4\t.\t_\tPUNCT\t_\t_\t3\tpunct\t_\t_\n",
    ),
    (
        "Canta el niño.",
        "1\tCanta\tcantar\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n\
         2\tel\tel\tDET\t_\tGender=Masc|Number=Sing\t3\tdet\t_\t_\n\
         3\tniño\tniño\tNOUN\t_\tGender=Masc|Number=Sing|Prominence=Foc\t1\tnsubj\t_\t_\n\
         4\t.\t_\tPUNCT\t_\t_\t1\tpunct\t_\t_\n",
    ),
];

#[test]
fn the_english_fixture_is_written_back_as_annotated() {
    let results = round_trip(ENGLISH, "en", &LanguageProfile::english());
    for (source, written) in &results {
        assert_eq!(written, source);
    }
    assert_eq!(results.len(), 3);
}

#[test]
fn the_spanish_fixture_is_written_back_as_annotated() {
    let results = round_trip(SPANISH, "es", &LanguageProfile::spanish());
    for (source, written) in &results {
        assert_eq!(written, source);
    }
    assert_eq!(results.len(), 4);
}
