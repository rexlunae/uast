use uast_core::{DependencyAnalysis, LanguageError, LanguageTag, Span};

use crate::{Catalog, LanguageProfile, Realized};

/// Writes a dependency tree out as text: the analysis-to-text direction of
/// [`DiscourseParser`](crate::DiscourseParser)'s text-to-analysis one.
///
/// Realizing is three steps, and each is separable:
///
/// 1. **Order.** The tree is walked by the language's
///    [`Linearization`](uast_core::Linearization), so where a word stands
///    comes from its relation, not from the order the analysis stored it in.
/// 2. **Morphology.** Each word's form is selected from its lemma's paradigm
///    by the features it carries, plus those of the head it agrees with, so
///    *blanco* is written *blanca* because *casa* is feminine.
/// 3. **Orthography.** The words are spaced and the sentence is capitalized.
///
/// A word the lexicon does not have, or a feature bundle its paradigm does not
/// carry, is an error naming the word: a realizer that invented a form would
/// be a translation nobody could check.
#[derive(Debug, Clone, Copy)]
pub struct Realizer<'a> {
    catalog: &'a Catalog,
}

impl<'a> Realizer<'a> {
    /// Realizes from `catalog`'s lexicon: each word's lemma must be a headword
    /// there, in the language being written.
    pub fn new(catalog: &'a Catalog) -> Self {
        Self { catalog }
    }

    /// `analysis` written as `language`, with `profile`'s order and agreement.
    ///
    /// ```
    /// use uast_core::{DependencyAnalysis, LanguageTag};
    /// use uast_natural_language::{Catalog, LanguageProfile, Realizer};
    ///
    /// let catalog = Catalog::builtin();
    /// let realizer = Realizer::new(&catalog);
    /// let analysis = DependencyAnalysis::default();
    /// let profile = LanguageProfile::english();
    /// // An empty analysis has no root, so it has no order to write in.
    /// assert!(realizer
    ///     .realize(&analysis, &"en".parse::<LanguageTag>().expect("a tag"), &profile)
    ///     .is_err());
    /// ```
    pub fn realize(
        &self,
        analysis: &DependencyAnalysis,
        language: &LanguageTag,
        profile: &LanguageProfile,
    ) -> Result<Realized, LanguageError> {
        let order = profile.order.order(analysis)?;
        let mut text = String::new();
        let mut spans = Vec::with_capacity(order.len());
        let mut previous = Edge::Start;
        for (position, &at) in order.iter().enumerate() {
            let mut form = self.form(analysis, language, profile, at)?;
            if position == 0 {
                form = capitalized(&form);
            }
            previous = write(&mut text, &form, previous);
            let end = text.len() as u64;
            // The piece ends where the text does; the space before it is not
            // part of any word.
            let start = end - form.len() as u64;
            spans.push(Span::new(start, end).expect("a span written forwards"));
        }
        Ok(Realized { text, spans })
    }

    /// The form of the word at `at`: its lemma's paradigm, selected by the
    /// word's features and the head's that the language agrees with.
    fn form(
        &self,
        analysis: &DependencyAnalysis,
        language: &LanguageTag,
        profile: &LanguageProfile,
        at: usize,
    ) -> Result<String, LanguageError> {
        let word = &analysis.words[at];
        let Some(lemma) = &word.lemma else {
            // Punctuation and other uninflected words carry their own form.
            return Ok(word.form.clone());
        };

        let mut features = word.features.clone();
        if let Some(head) = word
            .head
            .filter(|_| profile.agreement.agrees(&word.relation))
        {
            for feature in profile.agreement.of(&analysis.words[head].features) {
                if !features.iter().any(|own| own.name == feature.name) {
                    features.push(feature);
                }
            }
        }

        let lexeme = self
            .catalog
            .lexicon
            .iter()
            .find(|entry| entry.language == *language && entry.headword == *lemma)
            .ok_or_else(|| {
                LanguageError::new(format!(
                    "the lexicon has no {lemma:?} in {language}, so it cannot be written"
                ))
            })?;
        lexeme.form(&features).map(str::to_string).ok_or_else(|| {
            LanguageError::new(format!(
                "no form of {lemma:?} in {language} for {}",
                features
                    .iter()
                    .map(|feature| feature.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })
    }
}

/// What the last piece written wants beside the next one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Edge {
    Start,
    Word,
    /// An opening bracket or quote: a word after it takes no space.
    Opener,
    /// A closing bracket, a comma or a full stop: no space before it, one after.
    Attached,
    /// A hyphen or a slash: no space on either side.
    Connector,
}

fn write(text: &mut String, piece: &str, previous: Edge) -> Edge {
    let connects = matches!(piece, "-" | "/");
    let attaches = matches!(
        piece,
        ")" | "]" | "," | "." | ";" | ":" | "!" | "?" | "»" | "%"
    );
    let opens = matches!(piece, "(" | "[" | "¿" | "¡" | "«" | "\"" | "'");
    if connects {
        text.push_str(piece);
        return Edge::Connector;
    }
    if attaches {
        text.push_str(piece);
        return Edge::Attached;
    }
    if opens {
        if !matches!(previous, Edge::Start | Edge::Opener) {
            text.push(' ');
        }
        text.push_str(piece);
        return Edge::Opener;
    }
    if !matches!(previous, Edge::Start | Edge::Opener | Edge::Connector) {
        text.push(' ');
    }
    text.push_str(piece);
    Edge::Word
}

/// The sentence's first letter, capitalized; nothing else about it changes.
fn capitalized(word: &str) -> String {
    let mut characters = word.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::Realizer;
    use crate::{Catalog, LanguageProfile};
    use uast_core::{DependencyAnalysis, Feature, Inflection, LanguageTag, Lexeme, SyntacticWord};

    fn lexeme(language: &str, headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
        Lexeme {
            headword: headword.to_string(),
            language: language.parse().expect("a language tag"),
            spellings: Vec::new(),
            inflections: forms
                .iter()
                .map(|(form, features)| Inflection {
                    form: form.to_string(),
                    features: features
                        .iter()
                        .map(|text| text.parse().expect("a UD feature"))
                        .collect(),
                    dialect: None,
                })
                .collect(),
        }
    }

    fn features(list: &[&str]) -> Vec<Feature> {
        list.iter()
            .map(|text| text.parse().expect("a UD feature"))
            .collect()
    }

    /// A Spanish lexicon with exactly the words the tests write.
    fn es_catalog() -> Catalog {
        Catalog {
            languages: Vec::new(),
            lexicon: vec![
                lexeme(
                    "es",
                    "el",
                    &[
                        ("el", &["Gender=Masc", "Number=Sing"]),
                        ("la", &["Gender=Fem", "Number=Sing"]),
                        ("los", &["Gender=Masc", "Number=Plur"]),
                        ("las", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                lexeme(
                    "es",
                    "casa",
                    &[
                        ("casa", &["Gender=Fem", "Number=Sing"]),
                        ("casas", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                lexeme(
                    "es",
                    "blanco",
                    &[
                        ("blanco", &["Gender=Masc", "Number=Sing"]),
                        ("blanca", &["Gender=Fem", "Number=Sing"]),
                        ("blancos", &["Gender=Masc", "Number=Plur"]),
                        ("blancas", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                lexeme(
                    "es",
                    "grande",
                    &[
                        ("grande", &["Gender=Masc", "Number=Sing"]),
                        ("grande", &["Gender=Fem", "Number=Sing"]),
                        ("grandes", &["Gender=Masc", "Number=Plur"]),
                        ("grandes", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                lexeme(
                    "es",
                    "ser",
                    &[
                        ("es", &["Number=Sing", "Person=3", "Tense=Pres"]),
                        ("son", &["Number=Plur", "Person=3", "Tense=Pres"]),
                    ],
                ),
            ],
        }
    }

    /// An English lexicon with exactly the words the tests write.
    fn en_catalog() -> Catalog {
        Catalog {
            languages: Vec::new(),
            lexicon: vec![
                lexeme(
                    "en",
                    "the",
                    &[("the", &["Number=Sing"]), ("the", &["Number=Plur"])],
                ),
                lexeme(
                    "en",
                    "house",
                    &[("house", &["Number=Sing"]), ("houses", &["Number=Plur"])],
                ),
                lexeme("en", "white", &[("white", &["Number=Sing"])]),
                lexeme("en", "big", &[("big", &["Number=Sing"])]),
                lexeme(
                    "en",
                    "be",
                    &[
                        ("is", &["Number=Sing", "Person=3", "Tense=Pres"]),
                        ("are", &["Number=Plur", "Person=3", "Tense=Pres"]),
                    ],
                ),
            ],
        }
    }

    fn language(tag: &str) -> LanguageTag {
        tag.parse().expect("a language tag")
    }

    /// "La casa blanca es grande.", as a treebank would give it.
    fn spanish() -> DependencyAnalysis {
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

    /// "The white house is big.", the same sentence before transfer.
    fn english() -> DependencyAnalysis {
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

    /// A full stop, which carries its own form and no lemma.
    fn full_stop(head: usize) -> SyntacticWord {
        SyntacticWord {
            form: ".".to_string(),
            lemma: None,
            upos: uast_core::UPos::Punct,
            xpos: None,
            features: Vec::new(),
            head: Some(head),
            relation: "punct".parse().expect("a relation"),
            span: None,
            misc: None,
            morphemes: Vec::new(),
        }
    }

    #[test]
    fn a_tree_is_written_back_as_the_sentence_it_came_from() {
        let catalog = es_catalog();
        let realized = Realizer::new(&catalog)
            .realize(&spanish(), &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.text, "La casa blanca es grande.");
        assert_eq!(
            realized.words().collect::<Vec<_>>(),
            ["La", "casa", "blanca", "es", "grande", "."]
        );
    }

    #[test]
    fn the_same_tree_is_english_when_the_profile_is() {
        let catalog = en_catalog();
        let realized = Realizer::new(&catalog)
            .realize(&english(), &language("en"), &LanguageProfile::english())
            .expect("it writes");
        assert_eq!(realized.text, "The white house is big.");
    }

    #[test]
    fn a_transferred_tree_is_written_in_the_target_language() {
        // What a translator does to a tree: keep its shape, swap the lemmas,
        // and give the target's own features to the words that carry them.
        // Gender is not in the English analysis, so the bilingual entry for
        // *casa* is what says it is feminine.
        let mut analysis = english();
        analysis.words[0].lemma = Some("el".to_string());
        analysis.words[1].lemma = Some("blanco".to_string());
        analysis.words[2].lemma = Some("casa".to_string());
        analysis.words[2].features = features(&["Gender=Fem", "Number=Sing"]);
        analysis.words[3].lemma = Some("ser".to_string());
        analysis.words[4].lemma = Some("grande".to_string());
        analysis.words[4].features = features(&["Gender=Fem", "Number=Sing"]);

        let catalog = es_catalog();
        let realized = Realizer::new(&catalog)
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.text, "La casa blanca es grande.");
    }

    #[test]
    fn a_word_the_lexicon_does_not_have_is_refused() {
        let mut analysis = spanish();
        analysis.words[2].lemma = Some("gato".to_string());
        let error = Realizer::new(&es_catalog())
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect_err("no such word");
        assert!(error.to_string().contains("gato"), "{error}");
    }

    #[test]
    fn a_feature_the_paradigm_does_not_carry_is_refused() {
        // *casa* has no masculine form, so the tree cannot be written: the
        // realizer says which word it could not inflect rather than choosing.
        let mut analysis = spanish();
        analysis.words[1].features = features(&["Gender=Masc", "Number=Sing"]);
        let error = Realizer::new(&es_catalog())
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect_err("no such form");
        assert!(error.to_string().contains("casa"), "{error}");
    }

    #[test]
    fn the_span_of_each_word_indexes_the_text_it_wrote() {
        let catalog = es_catalog();
        let realized = Realizer::new(&catalog)
            .realize(&spanish(), &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        for (span, word) in realized.spans.iter().zip(realized.words()) {
            assert_eq!(&realized.text[span.start as usize..span.end as usize], word);
        }
    }

    #[test]
    fn a_word_without_a_lemma_is_written_as_it_stands() {
        // Punctuation carries its own form: the analysis gives it no lemma, and
        // the realizer writes it where its `punct` relation says -- last.
        let realized = Realizer::new(&es_catalog())
            .realize(&spanish(), &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.words().last(), Some("."));
        assert_eq!(realized.text, "La casa blanca es grande.");
    }
}
