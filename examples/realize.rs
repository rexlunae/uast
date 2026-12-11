//! From a dependency tree to text: order, then morphology, then spelling.
//!
//! `DiscourseParser` goes from text to a tree. This goes the other way, which
//! a translator needs once it has a tree in the target language: the words are
//! ordered by their relation, inflected from the lexicon by their features and
//! their head's, and written out.
//!
//! ```sh
//! cargo run --example realize
//! ```

use uast_grammar::{
    Catalog, Chunker, DependencyAnalysis, Feature, LanguageProfile, LanguageTag, Realizer,
    SyntacticWord, UPos,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. A tree written back gives the sentence it was annotated from.
    let spanish = Catalog::seed_spanish();
    let written = Realizer::new(&spanish).realize(
        &spanish_tree(),
        &tag("es"),
        &LanguageProfile::spanish(),
    )?;
    assert_eq!(written.text, "La casa blanca es grande.");
    println!("es       {}", written.text);

    // 2. The same sentence's English tree: the adjective stands before its
    //    noun, because the English table says `amod` goes there.
    let english = Catalog::seed_english();
    let written = Realizer::new(&english).realize(
        &english_tree(),
        &tag("en"),
        &LanguageProfile::english(),
    )?;
    assert_eq!(written.text, "The white house is big.");
    println!("en       {}", written.text);

    // 3. What a translator does once it has a tree: keep its shape, swap the
    //    lemmas, and give the target's own features to the words that carry
    //    them. *Casa* is feminine, which English never shows, so the bilingual
    //    entry is where the gender comes from.
    let mut tree = english_tree();
    tree.words[0].lemma = Some("el".to_string());
    tree.words[1].lemma = Some("blanco".to_string());
    tree.words[2].lemma = Some("casa".to_string());
    tree.words[2].features = features(&["Gender=Fem", "Number=Sing"]);
    tree.words[3].lemma = Some("ser".to_string());
    tree.words[4].lemma = Some("grande".to_string());
    tree.words[4].features = features(&["Gender=Fem", "Number=Sing"]);

    let written =
        Realizer::new(&spanish).realize(&tree, &tag("es"), &LanguageProfile::spanish())?;
    assert_eq!(written.text, "La casa blanca es grande.");
    println!("en -> es {}", written.text);

    // The text is addressable: each span is one word of it, so a realized
    // sentence can be indexed and aligned like one that was read.
    for (span, word) in written.spans.iter().zip(written.words()) {
        assert_eq!(&written.text[span.start as usize..span.end as usize], word);
    }

    // 4. The loop closes: the chunker reads that sentence into the same tree,
    //    and the realizer writes it again.
    let read = Chunker::new(&spanish, &LanguageProfile::spanish())
        .analyse("La casa blanca es grande.", &tag("es"))?;
    let written =
        Realizer::new(&spanish).realize(&read, &tag("es"), &LanguageProfile::spanish())?;
    assert_eq!(written.text, "La casa blanca es grande.");
    println!("read ->  {}", written.text);

    // A word the lexicon cannot inflect is refused, not guessed: *casa* has no
    // masculine form.
    let mut broken = english_tree();
    broken.words[2].lemma = Some("casa".to_string());
    broken.words[2].features = features(&["Gender=Masc", "Number=Sing"]);
    assert!(
        Realizer::new(&spanish)
            .realize(&broken, &tag("es"), &LanguageProfile::spanish())
            .is_err()
    );
    Ok(())
}

fn tag(text: &str) -> LanguageTag {
    text.parse().expect("a language tag")
}

fn features(list: &[&str]) -> Vec<Feature> {
    list.iter()
        .map(|text| text.parse().expect("a UD feature"))
        .collect()
}

/// "La casa blanca es grande.", as a treebank annotates it.
fn spanish_tree() -> DependencyAnalysis {
    let mut analysis = DependencyAnalysis::from_conllu(
        "1\tLa\tel\tDET\t_\tGender=Fem|Number=Sing\t2\tdet\t_\t_\n\
         2\tcasa\tcasa\tNOUN\t_\tGender=Fem|Number=Sing\t5\tnsubj\t_\t_\n\
         3\tblanca\tblanco\tADJ\t_\tGender=Fem|Number=Sing\t2\tamod\t_\t_\n\
         4\tes\tser\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t5\tcop\t_\t_\n\
         5\tgrande\tgrande\tADJ\t_\tGender=Fem|Number=Sing\t0\troot\t_\t_\n",
    )
    .expect("a well-formed analysis");
    analysis.words.push(full_stop(4));
    analysis
}

/// "The white house is big.", the same structure in English.
fn english_tree() -> DependencyAnalysis {
    let mut analysis = DependencyAnalysis::from_conllu(
        "1\tThe\tthe\tDET\t_\t_\t3\tdet\t_\t_\n\
         2\twhite\twhite\tADJ\t_\t_\t3\tamod\t_\t_\n\
         3\thouse\thouse\tNOUN\t_\tNumber=Sing\t5\tnsubj\t_\t_\n\
         4\tis\tbe\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t5\tcop\t_\t_\n\
         5\tbig\tbig\tADJ\t_\t_\t0\troot\t_\t_\n",
    )
    .expect("a well-formed analysis");
    analysis.words.push(full_stop(4));
    analysis
}

/// A full stop: its own form, no lemma, and a `punct` relation that places it.
fn full_stop(head: usize) -> SyntacticWord {
    SyntacticWord {
        form: ".".to_string(),
        lemma: None,
        upos: UPos::Punct,
        xpos: None,
        features: Vec::new(),
        head: Some(head),
        relation: "punct".parse().expect("a relation"),
        span: None,
        misc: None,
        concept: None,
        morphemes: Vec::new(),
    }
}
