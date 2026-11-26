use uast_core::{Inflection, Lexeme, Spelling, UPos, Valency};

use crate::Catalog;

/// One entry, with the forms and features that realize it.
fn entry(upos: UPos, headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
    Lexeme {
        headword: headword.to_string(),
        language: "en".parse().expect("a language tag"),
        upos: Some(upos),
        spellings: Vec::<Spelling>::new(),
        inflections: forms
            .iter()
            .map(|(form, features)| Inflection {
                form: form.to_string(),
                features: features
                    .iter()
                    .map(|feature| feature.parse().expect("a UD feature"))
                    .collect(),
                dialect: None,
            })
            .collect(),
        ..Lexeme::default()
    }
}

/// The same entry, saying what it governs: a verb that wants an object.
fn transitive(lexeme: Lexeme) -> Lexeme {
    Lexeme {
        valency: Valency::Transitive,
        ..lexeme
    }
}

/// A verb that does not take one.
fn intransitive(lexeme: Lexeme) -> Lexeme {
    Lexeme {
        valency: Valency::Intransitive,
        ..lexeme
    }
}

/// The same, in another language.
fn entry_in(language: &str, upos: UPos, headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
    Lexeme {
        language: language.parse().expect("a language tag"),
        ..entry(upos, headword, forms)
    }
}

impl Catalog {
    /// A lexicon that ships with the crate: the words its documentation's
    /// sentences use, with their parts of speech and forms, written for this
    /// repository and so under its licence.
    ///
    /// It is a seed, not a dictionary. It exists so that the examples and the
    /// doc tests are runnable without a download, and so that `Catalog::learned`
    /// has a shape to aim at; a language of real text needs the treebank route.
    ///
    /// ```
    /// use uast_natural_language::Catalog;
    ///
    /// let english = Catalog::seed_english();
    /// assert!(english.lexicon.iter().any(|entry| entry.headword == "house"));
    /// ```
    pub fn seed_english() -> Self {
        Self {
            languages: Vec::new(),
            lexicon: vec![
                entry(
                    UPos::Det,
                    "the",
                    &[("the", &["Number=Sing"]), ("the", &["Number=Plur"])],
                ),
                entry(
                    UPos::Noun,
                    "house",
                    &[("house", &["Number=Sing"]), ("houses", &["Number=Plur"])],
                ),
                entry(
                    UPos::Adj,
                    "white",
                    &[("white", &["Number=Sing"]), ("white", &["Number=Plur"])],
                ),
                entry(
                    UPos::Adj,
                    "big",
                    &[("big", &["Number=Sing"]), ("big", &["Number=Plur"])],
                ),
                entry(
                    UPos::Aux,
                    "be",
                    &[
                        ("is", &["Number=Sing", "Person=3", "Tense=Pres"]),
                        ("are", &["Number=Plur", "Person=3", "Tense=Pres"]),
                    ],
                ),
                entry(UPos::Noun, "cat", &[("cat", &["Number=Sing"])]),
                entry(UPos::Noun, "dog", &[("dog", &["Number=Sing"])]),
                entry(UPos::Noun, "mat", &[("mat", &["Number=Sing"])]),
                entry(UPos::Adp, "on", &[("on", &[])]),
                entry(UPos::Cconj, "and", &[("and", &[])]),
                entry(UPos::Sconj, "that", &[("that", &[])]),
                entry(
                    UPos::Pron,
                    "which",
                    &[("which", &[]), ("which", &["PronType=Rel"])],
                ),
                entry(
                    UPos::Pron,
                    "I",
                    &[("I", &["Case=Nom"]), ("me", &["Case=Acc"])],
                ),
                intransitive(entry(UPos::Verb, "sit", &[("sat", &["Tense=Past"])])),
                intransitive(entry(
                    UPos::Verb,
                    "run",
                    &[("ran", &["Tense=Past"]), ("run", &["Mood=Imp"])],
                )),
                transitive(entry(UPos::Verb, "know", &[("know", &["Tense=Pres"])])),
                transitive(entry(UPos::Verb, "buy", &[("bought", &["Tense=Past"])])),
                transitive(entry(UPos::Verb, "see", &[("saw", &["Tense=Past"])])),
            ],
        }
    }

    /// The Spanish seed, for the same sentences.
    ///
    /// ```
    /// use uast_natural_language::Catalog;
    ///
    /// let spanish = Catalog::seed_spanish();
    /// assert!(spanish.lexicon.iter().any(|entry| entry.headword == "casa"));
    /// ```
    pub fn seed_spanish() -> Self {
        let es = "es";
        Self {
            languages: Vec::new(),
            lexicon: vec![
                entry_in(
                    es,
                    UPos::Det,
                    "el",
                    &[
                        ("el", &["Gender=Masc", "Number=Sing"]),
                        ("la", &["Gender=Fem", "Number=Sing"]),
                        ("los", &["Gender=Masc", "Number=Plur"]),
                        ("las", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                entry_in(
                    es,
                    UPos::Noun,
                    "casa",
                    &[
                        ("casa", &["Gender=Fem", "Number=Sing"]),
                        ("casas", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                entry_in(
                    es,
                    UPos::Adj,
                    "blanco",
                    &[
                        ("blanco", &["Gender=Masc", "Number=Sing"]),
                        ("blanca", &["Gender=Fem", "Number=Sing"]),
                        ("blancos", &["Gender=Masc", "Number=Plur"]),
                        ("blancas", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                entry_in(
                    es,
                    UPos::Adj,
                    "grande",
                    &[
                        ("grande", &["Gender=Masc", "Number=Sing"]),
                        ("grande", &["Gender=Fem", "Number=Sing"]),
                        ("grandes", &["Gender=Masc", "Number=Plur"]),
                        ("grandes", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                entry_in(
                    es,
                    UPos::Aux,
                    "ser",
                    &[
                        ("es", &["Number=Sing", "Person=3", "Tense=Pres"]),
                        ("son", &["Number=Plur", "Person=3", "Tense=Pres"]),
                    ],
                ),
                entry_in(es, UPos::Adp, "de", &[("de", &[])]),
                entry_in(
                    es,
                    UPos::Noun,
                    "centro",
                    &[("centro", &["Gender=Masc", "Number=Sing"])],
                ),
                entry_in(
                    es,
                    UPos::Noun,
                    "hombre",
                    &[("hombre", &["Gender=Masc", "Number=Sing"])],
                ),
                entry_in(
                    es,
                    UPos::Noun,
                    "gato",
                    &[("gato", &["Gender=Masc", "Number=Sing"])],
                ),
                entry_in(
                    es,
                    UPos::Noun,
                    "perro",
                    &[("perro", &["Gender=Masc", "Number=Sing"])],
                ),
                entry_in(
                    es,
                    UPos::Noun,
                    "flor",
                    &[("flor", &["Gender=Fem", "Number=Sing"])],
                ),
                entry_in(
                    es,
                    UPos::Noun,
                    "niña",
                    &[
                        ("niña", &["Gender=Fem", "Number=Sing"]),
                        ("niñas", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                entry_in(
                    es,
                    UPos::Adj,
                    "verde",
                    &[
                        ("verde", &["Gender=Masc", "Number=Sing"]),
                        ("verde", &["Gender=Fem", "Number=Sing"]),
                    ],
                ),
                entry_in(
                    es,
                    UPos::Adj,
                    "cansado",
                    &[
                        ("cansado", &["Gender=Masc", "Number=Sing"]),
                        ("cansada", &["Gender=Fem", "Number=Sing"]),
                    ],
                ),
                entry_in(
                    es,
                    UPos::Aux,
                    "estar",
                    &[("está", &["Number=Sing", "Person=3", "Tense=Pres"])],
                ),
                intransitive(entry_in(
                    es,
                    UPos::Verb,
                    "venir",
                    &[
                        ("vengo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                        ("viene", &["Number=Sing", "Person=3", "Tense=Pres"]),
                    ],
                )),
                intransitive(entry_in(
                    es,
                    UPos::Verb,
                    "cantar",
                    &[("canta", &["Number=Sing", "Person=3", "Tense=Pres"])],
                )),
                transitive(entry_in(
                    es,
                    UPos::Verb,
                    "comprar",
                    &[("compré", &["Number=Sing", "Person=1", "Tense=Past"])],
                )),
                transitive(entry_in(
                    es,
                    UPos::Verb,
                    "dar",
                    &[
                        ("da", &["Number=Sing", "Person=3", "Mood=Ind", "Tense=Pres"]),
                        ("da", &["Number=Sing", "Person=2", "Mood=Imp"]),
                    ],
                )),
                entry_in(es, UPos::Pron, "me", &[("me", &["Clitic=Yes"])]),
                entry_in(es, UPos::Pron, "lo", &[("lo", &["Clitic=Yes"])]),
                entry_in(es, UPos::Pron, "yo", &[("yo", &[])]),
                entry_in(
                    es,
                    UPos::Pron,
                    "que",
                    &[("que", &[]), ("que", &["PronType=Rel"])],
                ),
                entry_in(es, UPos::Cconj, "y", &[("y", &[])]),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Catalog, Chunker, LanguageProfile, Realizer};

    fn language(tag: &str) -> uast_core::LanguageTag {
        tag.parse().expect("a language tag")
    }

    #[test]
    fn the_english_seed_reads_and_writes_a_sentence() {
        let catalog = Catalog::seed_english();
        let profile = LanguageProfile::english();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse("The house is big.", &language("en"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &language("en"), &profile)
            .expect("it writes");
        assert_eq!(written.text, "The house is big.");
    }

    #[test]
    fn a_lexicon_is_a_file_a_caller_can_ship() {
        // The seed is written for this crate, but a lexicon learned from a
        // treebank carries that treebank's licence. Either way it is data: it
        // goes to JSON, comes back, and writes the same sentence.
        let catalog = Catalog::seed_spanish();
        let json = serde_json::to_string(&catalog).expect("it serializes");
        let back: Catalog = serde_json::from_str(&json).expect("it parses");
        assert_eq!(back.lexicon.len(), catalog.lexicon.len());
        let profile = LanguageProfile::spanish();
        let analysis = Chunker::new(&back, &profile)
            .analyse("La casa es grande.", &language("es"))
            .expect("it reads");
        let written = Realizer::new(&back)
            .realize(&analysis, &language("es"), &profile)
            .expect("it writes");
        assert_eq!(written.text, "La casa es grande.");
    }

    #[test]
    fn the_spanish_seed_reads_and_writes_a_sentence() {
        let catalog = Catalog::seed_spanish();
        let profile = LanguageProfile::spanish();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse("La casa blanca es grande.", &language("es"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &language("es"), &profile)
            .expect("it writes");
        assert_eq!(written.text, "La casa blanca es grande.");
    }
}
