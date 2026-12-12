use uast_core::{ConceptId, Inflection, Lexeme, Spelling, UPos, Valency};

use crate::Catalog;
use crate::catalog::language_record;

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

/// Attaches a shared semantic concept to a seed lexeme.
fn concept(mut lexeme: Lexeme, id: ConceptId) -> Lexeme {
    lexeme.concepts.push(id);
    lexeme
}

/// Parses a `uast:<local>` seed concept id.
fn seed_concept(local: &str) -> ConceptId {
    ConceptId::new("uast", local).expect("a valid seed concept id")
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
            languages: vec![language_record("en").expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry(
                        UPos::Det,
                        "the",
                        &[("the", &["Number=Sing"]), ("the", &["Number=Plur"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry(
                        UPos::Det,
                        "a",
                        &[
                            ("a", &["Definite=Ind", "Number=Sing"]),
                            ("an", &["Definite=Ind", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "give",
                        &[
                            ("give", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("give", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("give", &["Number=Plur", "Tense=Pres"]),
                            ("gives", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("gave", &["Tense=Past"]),
                            ("given", &["Tense=Past", "VerbForm=Part", "Voice=Pass"]),
                            ("given", &["Tense=Past", "VerbForm=Part"]),
                            ("give", &["VerbForm=Inf"]),
                            ("give", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("give", &["Mood=Imp", "Number=Plur", "Person=2"]),
                            ("give", &["Mood=Imp"]),
                        ],
                    )),
                    seed_concept("give"),
                ),
                concept(
                    entry(UPos::Adp, "without", &[("without", &[])]),
                    seed_concept("without"),
                ),
                concept(
                    entry(
                        UPos::Noun,
                        "house",
                        &[("house", &["Number=Sing"]), ("houses", &["Number=Plur"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry(
                        UPos::Adj,
                        "white",
                        &[("white", &["Number=Sing"]), ("white", &["Number=Plur"])],
                    ),
                    seed_concept("white"),
                ),
                concept(
                    entry(
                        UPos::Adj,
                        "big",
                        &[
                            ("big", &["Number=Sing"]),
                            ("big", &["Number=Plur"]),
                            ("bigger", &["Degree=Cmp", "Number=Plur,Sing"]),
                            ("biggest", &["Degree=Sup", "Number=Plur,Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry(
                        UPos::Aux,
                        "be",
                        &[
                            ("is", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("are", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("was", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("were", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("am", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("was", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("are", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("were", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("are", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("were", &["Number=Plur,Sing", "Person=2", "Tense=Past"]),
                            ("be", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry(
                        UPos::Aux,
                        "do",
                        &[
                            ("does", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("do", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("did", &["Tense=Past"]),
                            ("do", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("do", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("do", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                        ],
                    ),
                    seed_concept("do_aux"),
                ),
                concept(
                    entry(
                        UPos::Aux,
                        "can",
                        &[("can", &["Tense=Pres"]), ("could", &["Tense=Past"])],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry(UPos::Aux, "must", &[("must", &["Tense=Pres"])]),
                    seed_concept("must_modal"),
                ),
                concept(
                    entry(UPos::Aux, "may", &[("may", &["Tense=Pres"])]),
                    seed_concept("may_modal"),
                ),
                concept(
                    entry(UPos::Aux, "will", &[("will", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry(UPos::Aux, "would", &[("would", &["Mood=Cnd"])]),
                    seed_concept("would_aux"),
                ),
                concept(
                    entry(
                        UPos::Det,
                        "my",
                        &[
                            ("my", &["Number=Sing", "Poss=Yes"]),
                            ("my", &["Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
                concept(
                    entry(
                        UPos::Pron,
                        "it",
                        &[("it", &["Case=Acc,Nom", "Number=Sing", "Person=3"])],
                    ),
                    seed_concept("it"),
                ),
                concept(
                    entry(UPos::Noun, "cat", &[("cat", &["Number=Sing"])]),
                    seed_concept("cat"),
                ),
                concept(
                    entry(UPos::Noun, "line", &[("line", &[])]),
                    seed_concept("line"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "one",
                        &[("one", &[]), ("first", &["NumType=Ord"])],
                    ),
                    seed_concept("one"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "two",
                        &[("two", &[]), ("second", &["NumType=Ord"])],
                    ),
                    seed_concept("two"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "three",
                        &[("three", &[]), ("third", &["NumType=Ord"])],
                    ),
                    seed_concept("three"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "four",
                        &[("four", &[]), ("fourth", &["NumType=Ord"])],
                    ),
                    seed_concept("four"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "five",
                        &[("five", &[]), ("fifth", &["NumType=Ord"])],
                    ),
                    seed_concept("five"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "six",
                        &[("six", &[]), ("sixth", &["NumType=Ord"])],
                    ),
                    seed_concept("six"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "seven",
                        &[("seven", &[]), ("seventh", &["NumType=Ord"])],
                    ),
                    seed_concept("seven"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "eight",
                        &[("eight", &[]), ("eighth", &["NumType=Ord"])],
                    ),
                    seed_concept("eight"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "nine",
                        &[("nine", &[]), ("ninth", &["NumType=Ord"])],
                    ),
                    seed_concept("nine"),
                ),
                concept(
                    entry(
                        UPos::Num,
                        "ten",
                        &[("ten", &[]), ("tenth", &["NumType=Ord"])],
                    ),
                    seed_concept("ten"),
                ),
                concept(
                    entry(UPos::Noun, "dog", &[("dog", &["Number=Sing"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry(UPos::Noun, "mat", &[("mat", &["Number=Sing"])]),
                    seed_concept("mat"),
                ),
                concept(entry(UPos::Adp, "on", &[("on", &[])]), seed_concept("on")),
                concept(entry(UPos::Adp, "of", &[("of", &[])]), seed_concept("of")),
                concept(entry(UPos::Adp, "in", &[("in", &[])]), seed_concept("in")),
                concept(
                    entry(UPos::Adp, "into", &[("into", &[])]),
                    seed_concept("into"),
                ),
                concept(
                    intransitive(entry(
                        UPos::Verb,
                        "go",
                        &[
                            ("go", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("go", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("go", &["Number=Plur", "Tense=Pres"]),
                            ("goes", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("went", &["Tense=Past"]),
                            ("going", &["Tense=Pres", "VerbForm=Part"]),
                            ("gone", &["Tense=Past", "VerbForm=Part"]),
                            ("go", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("go"),
                ),
                concept(entry(UPos::Adp, "to", &[("to", &[])]), seed_concept("to")),
                concept(
                    entry(UPos::Adp, "from", &[("from", &[])]),
                    seed_concept("from"),
                ),
                concept(
                    entry(UPos::Adp, "about", &[("about", &[])]),
                    seed_concept("about"),
                ),
                concept(
                    intransitive(entry(
                        UPos::Verb,
                        "come",
                        &[
                            ("come", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("come", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("come", &["Number=Plur", "Tense=Pres"]),
                            ("comes", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("came", &["Tense=Past"]),
                            ("coming", &["Tense=Pres", "VerbForm=Part"]),
                            ("come", &["Tense=Past", "VerbForm=Part"]),
                            ("come", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("come"),
                ),
                concept(
                    intransitive(entry(
                        UPos::Verb,
                        "speak",
                        &[
                            ("speak", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("speak", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("speak", &["Number=Plur", "Tense=Pres"]),
                            ("speaks", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("spoke", &["Tense=Past"]),
                            ("speaking", &["Tense=Pres", "VerbForm=Part"]),
                            ("spoken", &["Tense=Past", "VerbForm=Part"]),
                            ("speak", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("speak"),
                ),
                concept(
                    entry(UPos::Cconj, "and", &[("and", &[])]),
                    seed_concept("and"),
                ),
                concept(entry(UPos::Cconj, "or", &[("or", &[])]), seed_concept("or")),
                concept(
                    entry(UPos::Cconj, "but", &[("but", &[])]),
                    seed_concept("but"),
                ),
                concept(
                    entry(UPos::Sconj, "that", &[("that", &[])]),
                    seed_concept("that_sconj"),
                ),
                concept(
                    entry(
                        UPos::Pron,
                        "which",
                        &[("which", &["Case=Acc,Nom", "PronType=Rel"])],
                    ),
                    seed_concept("rel_pron"),
                ),
                concept(
                    entry(UPos::Adp, "by", &[("by", &[])]),
                    seed_concept("by_agent"),
                ),
                concept(
                    entry(
                        UPos::Pron,
                        "I",
                        &[
                            ("I", &["Case=Nom", "Number=Sing", "Person=1"]),
                            ("me", &["Case=Acc", "Number=Sing", "Person=1"]),
                        ],
                    ),
                    seed_concept("i"),
                ),
                {
                    let mut you = entry(
                        UPos::Pron,
                        "you",
                        &[("you", &["Case=Acc,Nom", "Number=Plur,Sing", "Person=2"])],
                    );
                    you.concepts.push(seed_concept("you_sg"));
                    you.concepts.push(seed_concept("you_pl"));
                    you.concepts.push(seed_concept("you_formal"));
                    you
                },
                concept(
                    entry(
                        UPos::Pron,
                        "he",
                        &[
                            (
                                "he",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "him",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("he"),
                ),
                concept(
                    entry(
                        UPos::Pron,
                        "she",
                        &[
                            (
                                "she",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                            (
                                "her",
                                &["Case=Acc", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("she"),
                ),
                concept(
                    entry(
                        UPos::Pron,
                        "we",
                        &[
                            ("we", &["Case=Nom", "Number=Plur", "Person=1"]),
                            ("us", &["Case=Acc", "Number=Plur", "Person=1"]),
                        ],
                    ),
                    seed_concept("we"),
                ),
                concept(
                    entry(
                        UPos::Pron,
                        "they",
                        &[
                            ("they", &["Case=Nom", "Number=Plur", "Person=3"]),
                            ("them", &["Case=Acc", "Number=Plur", "Person=3"]),
                        ],
                    ),
                    seed_concept("they"),
                ),
                concept(
                    entry(
                        UPos::Pron,
                        "self",
                        &[
                            (
                                "myself",
                                &["Case=Acc", "Number=Sing", "Person=1", "Reflex=Yes"],
                            ),
                            (
                                "yourself",
                                &["Case=Acc", "Number=Sing", "Person=2", "Reflex=Yes"],
                            ),
                            (
                                "himself",
                                &[
                                    "Case=Acc",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                    "Reflex=Yes",
                                ],
                            ),
                            (
                                "herself",
                                &[
                                    "Case=Acc",
                                    "Gender=Fem",
                                    "Number=Sing",
                                    "Person=3",
                                    "Reflex=Yes",
                                ],
                            ),
                            (
                                "itself",
                                &[
                                    "Case=Acc",
                                    "Gender=Neut",
                                    "Number=Sing",
                                    "Person=3",
                                    "Reflex=Yes",
                                ],
                            ),
                            (
                                "ourselves",
                                &["Case=Acc", "Number=Plur", "Person=1", "Reflex=Yes"],
                            ),
                            (
                                "themselves",
                                &["Case=Acc", "Number=Plur", "Person=3", "Reflex=Yes"],
                            ),
                        ],
                    ),
                    seed_concept("self"),
                ),
                concept(
                    intransitive(entry(
                        UPos::Verb,
                        "sit",
                        &[
                            ("sat", &["Tense=Past"]),
                            ("sitting", &["Tense=Pres", "VerbForm=Part"]),
                        ],
                    )),
                    seed_concept("sit"),
                ),
                concept(
                    intransitive(entry(
                        UPos::Verb,
                        "run",
                        &[
                            ("ran", &["Tense=Past"]),
                            ("run", &["Mood=Imp"]),
                            ("running", &["Tense=Pres", "VerbForm=Part"]),
                        ],
                    )),
                    seed_concept("run"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "know",
                        &[
                            ("know", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("know", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("know", &["Number=Plur", "Tense=Pres"]),
                            ("knows", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("knew", &["Tense=Past"]),
                            ("knowing", &["Tense=Pres", "VerbForm=Part"]),
                            ("know", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("know"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "like",
                        &[
                            ("like", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("like", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("like", &["Number=Plur", "Tense=Pres"]),
                            ("likes", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("liked", &["Tense=Past"]),
                            ("like", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("like"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "buy",
                        &[
                            ("bought", &["Tense=Past"]),
                            ("buying", &["Tense=Pres", "VerbForm=Part"]),
                        ],
                    )),
                    seed_concept("buy"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "see",
                        &[
                            ("see", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("see", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("see", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("see", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("see", &["Number=Plur", "Tense=Pres"]),
                            ("sees", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("saw", &["Tense=Past"]),
                            ("seen", &["Tense=Past", "VerbForm=Part", "Voice=Pass"]),
                            ("seen", &["Tense=Past", "VerbForm=Part"]),
                            ("seeing", &["Tense=Pres", "VerbForm=Part"]),
                            ("see", &["VerbForm=Inf"]),
                            ("see", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("see", &["Mood=Imp", "Number=Plur", "Person=2"]),
                            ("see", &["Mood=Imp"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry(UPos::Part, "not", &[("not", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "read",
                        &[
                            ("read", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("read", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("read", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("read", &["Number=Plur", "Tense=Pres"]),
                            ("read", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("reads", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("read", &["Tense=Past"]),
                            ("read", &["Tense=Past", "VerbForm=Part", "Voice=Pass"]),
                            ("read", &["Tense=Past", "VerbForm=Part"]),
                            ("reading", &["Tense=Pres", "VerbForm=Part"]),
                            ("read", &["VerbForm=Inf"]),
                            ("read", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("read", &["Mood=Imp", "Number=Plur", "Person=2"]),
                            ("read", &["Mood=Imp"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                // Words a hop into English needs for the sentences these tests
                // translate, so that a translation has somewhere to be written.
                concept(
                    entry(UPos::Noun, "dog", &[("dog", &["Number=Sing"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry(
                        UPos::Noun,
                        "man",
                        &[("man", &["Number=Sing"]), ("men", &["Number=Plur"])],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    entry(UPos::Noun, "book", &[("book", &["Number=Sing"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry(UPos::Noun, "child", &[("child", &["Number=Sing"])]),
                    seed_concept("child"),
                ),
                concept(
                    entry(UPos::Propn, "Fuji", &[("Fuji", &[])]),
                    seed_concept("mount_fuji"),
                ),
                concept(
                    entry(UPos::Noun, "volcano", &[("volcano", &["Number=Sing"])]),
                    seed_concept("volcano"),
                ),
                concept(
                    entry(UPos::Adv, "why", &[("why", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry(UPos::Adv, "where", &[("where", &["PronType=Int"])]),
                    seed_concept("where"),
                ),
                concept(
                    entry(UPos::Adv, "when", &[("when", &["PronType=Int"])]),
                    seed_concept("when"),
                ),
                concept(
                    entry(UPos::Adv, "how", &[("how", &["PronType=Int"])]),
                    seed_concept("how"),
                ),
                concept(
                    entry(UPos::Adv, "more", &[("more", &["Degree=Cmp"])]),
                    seed_concept("more"),
                ),
                concept(
                    entry(UPos::Adv, "most", &[("most", &["Degree=Sup"])]),
                    seed_concept("most"),
                ),
                concept(
                    entry(
                        UPos::Aux,
                        "have",
                        &[
                            ("have", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("have", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("has", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("have", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("have", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("have", &["Number=Plur", "Tense=Pres"]),
                            ("had", &["Number=Plur,Sing", "Person=1,2,3", "Tense=Past"]),
                            ("have", &["VerbForm=Inf"]),
                        ],
                    ),
                    seed_concept("have_aux"),
                ),
                concept(
                    entry(UPos::Sconj, "because", &[("because", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry(UPos::Sconj, "when", &[("when", &[])]),
                    seed_concept("when_sconj"),
                ),
                concept(entry(UPos::Sconj, "if", &[("if", &[])]), seed_concept("if")),
                concept(
                    entry(UPos::Sconj, "after", &[("after", &[])]),
                    seed_concept("after"),
                ),
                concept(
                    entry(UPos::Sconj, "without", &[("without", &[])]),
                    seed_concept("without"),
                ),
                concept(
                    entry(UPos::Adp, "with", &[("with", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    entry(
                        UPos::Verb,
                        "become",
                        &[
                            ("become", &["Tense=Pres"]),
                            ("become", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("become", &["Number=Plur", "Tense=Pres"]),
                            ("become", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("becomes", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("became", &["Tense=Past"]),
                            ("becoming", &["Tense=Pres", "VerbForm=Part"]),
                        ],
                    ),
                    seed_concept("become"),
                ),
                concept(
                    entry(UPos::Part, "to", &[("to", &[])]),
                    seed_concept("inf_to"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "want",
                        &[
                            ("want", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("want", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("want", &["Number=Plur", "Tense=Pres"]),
                            ("wants", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("wanted", &["Tense=Past"]),
                            ("wanted", &["VerbForm=Part", "Voice=Pass"]),
                            ("want", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("want"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "fear",
                        &[
                            ("fear", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("fear", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("fear", &["Number=Plur", "Tense=Pres"]),
                            ("fears", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("feared", &["Tense=Past"]),
                            ("fear", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("fear"),
                ),
                concept(
                    intransitive(entry(
                        UPos::Verb,
                        "learn",
                        &[
                            ("learn", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("learn", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("learn", &["Number=Plur", "Tense=Pres"]),
                            ("learns", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("learned", &["Tense=Past"]),
                            ("learn", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("learn"),
                ),
                concept(
                    intransitive(entry(
                        UPos::Verb,
                        "laugh",
                        &[
                            ("laugh", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("laugh", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("laugh", &["Number=Plur", "Tense=Pres"]),
                            ("laughs", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("laughed", &["Tense=Past"]),
                            ("laugh", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("laugh"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "have",
                        &[
                            ("have", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("have", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("have", &["Number=Plur", "Tense=Pres"]),
                            ("has", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("had", &["Tense=Past"]),
                            ("have", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("have"),
                ),
                concept(
                    entry(
                        UPos::Pron,
                        "who",
                        &[
                            (
                                "who",
                                &["Case=Nom", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                            (
                                "who",
                                &["Case=Acc", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                            (
                                "whom",
                                &["Case=Acc", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                        ],
                    ),
                    seed_concept("who"),
                ),
                concept(
                    entry(
                        UPos::Pron,
                        "what",
                        &[
                            (
                                "what",
                                &["Case=Nom", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                            (
                                "what",
                                &["Case=Acc", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                        ],
                    ),
                    seed_concept("what"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "manage",
                        &[
                            ("manage", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("manage", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("manage", &["Number=Plur", "Tense=Pres"]),
                            ("manages", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("managed", &["Tense=Past"]),
                            ("manage", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("manage"),
                ),
                concept(
                    entry(UPos::Sconj, "whether", &[("whether", &[])]),
                    seed_concept("whether"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "ask",
                        &[
                            ("ask", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("ask", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("ask", &["Number=Plur", "Tense=Pres"]),
                            ("asks", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("asked", &["Tense=Past"]),
                            ("ask", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("ask"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "think",
                        &[
                            ("think", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("think", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("think", &["Number=Plur", "Tense=Pres"]),
                            ("thinks", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("thought", &["Tense=Past"]),
                            ("think", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("think"),
                ),
                concept(
                    transitive(entry(
                        UPos::Verb,
                        "help",
                        &[
                            ("help", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("help", &["Number=Plur,Sing", "Person=2", "Tense=Pres"]),
                            ("help", &["Number=Plur", "Tense=Pres"]),
                            ("helps", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("helped", &["Tense=Past"]),
                            ("help", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("help"),
                ),
                concept(
                    entry(UPos::Adv, "also", &[("also", &[])]),
                    seed_concept("also"),
                ),
                concept(
                    entry(UPos::Adp, "than", &[("than", &[])]),
                    seed_concept("than"),
                ),
                concept(
                    entry(
                        UPos::Det,
                        "this",
                        &[
                            ("this", &["Number=Sing", "PronType=Dem"]),
                            ("these", &["Number=Plur", "PronType=Dem"]),
                        ],
                    ),
                    seed_concept("this_det"),
                ),
                concept(
                    entry(
                        UPos::Det,
                        "that",
                        &[
                            ("that", &["Number=Sing", "PronType=Dem"]),
                            ("those", &["Number=Plur", "PronType=Dem"]),
                        ],
                    ),
                    seed_concept("that_det"),
                ),
                concept(
                    entry(
                        UPos::Det,
                        "his",
                        &[("his", &["Number=Plur,Sing", "Poss=Yes"])],
                    ),
                    seed_concept("his_det"),
                ),
                concept(
                    entry(
                        UPos::Det,
                        "her",
                        &[("her", &["Number=Plur,Sing", "Poss=Yes"])],
                    ),
                    seed_concept("her_det"),
                ),
                concept(
                    entry(
                        UPos::Det,
                        "our",
                        &[("our", &["Number=Plur,Sing", "Poss=Yes"])],
                    ),
                    seed_concept("our_det"),
                ),
                concept(
                    entry(
                        UPos::Det,
                        "their",
                        &[("their", &["Number=Plur,Sing", "Poss=Yes"])],
                    ),
                    seed_concept("their_det"),
                ),
            ],
        }
    }

    /// The French seed for a simple copular clause and its translation.
    ///
    /// It is intentionally small: it records the article, noun, adjective and
    /// copula forms needed for the demonstrated clause, not a general French
    /// dictionary or a complete French grammar.
    pub fn seed_french() -> Self {
        let fr = "fr";
        Self {
            languages: vec![language_record(fr).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        fr,
                        UPos::Det,
                        "un",
                        &[
                            ("un", &["Definite=Ind", "Gender=Masc", "Number=Sing"]),
                            ("une", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Det,
                        "le",
                        &[
                            ("le", &["Gender=Masc", "Number=Sing"]),
                            ("la", &["Gender=Fem", "Number=Sing"]),
                            ("les", &["Gender=Masc", "Number=Plur"]),
                            ("les", &["Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Noun,
                        "maison",
                        &[
                            ("maison", &["Gender=Fem", "Number=Sing"]),
                            ("maisons", &["Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Adj,
                        "grand",
                        &[
                            ("grand", &["Gender=Masc", "Number=Sing"]),
                            ("grande", &["Gender=Fem", "Number=Sing"]),
                            ("grands", &["Gender=Masc", "Number=Plur"]),
                            ("grandes", &["Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Aux,
                        "être",
                        &[
                            ("suis", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("es", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("est", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("sommes", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("sont", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("étais", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("étais", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("était", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("étions", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("étaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("serai", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("seras", &["Number=Sing", "Person=2", "Tense=Fut"]),
                            ("sera", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("serons", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("seront", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("serais", &["Mood=Cnd", "Number=Sing", "Person=1"]),
                            ("serais", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("serait", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("serions", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("seraient", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("être", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Adv,
                        "ne",
                        &[("ne", &["Polarity=Neg", "Clitic=Yes"])],
                    ),
                    seed_concept("not_pre"),
                ),
                concept(
                    entry_in(fr, UPos::Part, "pas", &[("pas", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Aux,
                        "pouvoir",
                        &[
                            ("peut", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("peuvent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("pouvait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("pouvaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Aux,
                        "devoir",
                        &[
                            ("dois", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("dois", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("doit", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("devons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("doivent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("devait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("devaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("must_modal"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Det,
                        "mon",
                        &[
                            ("mon", &["Gender=Masc", "Number=Sing", "Poss=Yes"]),
                            ("ma", &["Gender=Fem", "Number=Sing", "Poss=Yes"]),
                            ("mes", &["Gender=Masc", "Number=Plur", "Poss=Yes"]),
                            ("mes", &["Gender=Fem", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Noun,
                        "chien",
                        &[
                            ("chien", &["Gender=Masc", "Number=Sing"]),
                            ("chiens", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Noun,
                        "homme",
                        &[
                            ("homme", &["Gender=Masc", "Number=Sing"]),
                            ("hommes", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "voir",
                        &[
                            ("vois", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("vois", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("voit", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("voyons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("voient", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("voyais", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("voyais", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("voyait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("voyions", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("voyaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("verrai", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("verras", &["Number=Sing", "Person=2", "Tense=Fut"]),
                            ("verra", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("verrons", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("verront", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("verrais", &["Mood=Cnd", "Number=Sing", "Person=1"]),
                            ("verrais", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("verrait", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("verrions", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("verraient", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("vois", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            (
                                "vu",
                                &[
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "vue",
                                &[
                                    "Gender=Fem",
                                    "Number=Sing",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "vus",
                                &[
                                    "Gender=Masc",
                                    "Number=Plur",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "vues",
                                &[
                                    "Gender=Fem",
                                    "Number=Plur",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            ("vu", &["Tense=Past", "VerbForm=Part"]),
                            (
                                "vue",
                                &["Gender=Fem", "Number=Sing", "Tense=Past", "VerbForm=Part"],
                            ),
                            (
                                "vus",
                                &["Gender=Masc", "Number=Plur", "Tense=Past", "VerbForm=Part"],
                            ),
                            (
                                "vues",
                                &["Gender=Fem", "Number=Plur", "Tense=Past", "VerbForm=Part"],
                            ),
                            ("voir", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Verb,
                        "devenir",
                        &[
                            ("devient", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("deviennent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("devenait", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("become"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "vouloir",
                        &[
                            ("vouloir", &["VerbForm=Inf"]),
                            ("veux", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("veux", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("veut", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("voulons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("voulez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("veulent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("voulait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("voulaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("voudrait", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("voudraient", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                        ],
                    )),
                    seed_concept("want"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "craindre",
                        &[
                            ("craindre", &["VerbForm=Inf"]),
                            ("crains", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("crains", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("craint", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("craignons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("craignent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("craignait", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("fear"),
                ),
                concept(
                    intransitive(entry_in(
                        fr,
                        UPos::Verb,
                        "apprendre",
                        &[
                            ("apprendre", &["VerbForm=Inf"]),
                            ("apprends", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("apprend", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("apprennent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("apprenait", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("learn"),
                ),
                concept(
                    intransitive(entry_in(
                        fr,
                        UPos::Verb,
                        "rire",
                        &[
                            ("rire", &["VerbForm=Inf"]),
                            ("ris", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("rit", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("rient", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("riait", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("laugh"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "avoir",
                        &[
                            ("ai", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("as", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("a", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("avons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("avez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("ont", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("avais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("avait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("avions", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("avaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("aurai", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("auras", &["Number=Sing", "Person=2", "Tense=Fut"]),
                            ("aura", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("aurons", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("auront", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("aurais", &["Mood=Cnd", "Number=Sing", "Person=1,2"]),
                            ("aurait", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("auraient", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("avoir", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("have"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "savoir",
                        &[
                            ("sais", &["Number=Sing", "Person=1,2", "Tense=Pres"]),
                            ("sait", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("savons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("savez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("savent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("savais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("savait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("savaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("savoir", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("know"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "penser",
                        &[
                            ("pense", &["Number=Sing", "Person=1,3", "Tense=Pres"]),
                            ("penses", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("pensons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("pensez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("pensent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("pensais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("pensait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("pensaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("penser", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("think"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "aider",
                        &[
                            ("aide", &["Number=Sing", "Person=1,3", "Tense=Pres"]),
                            ("aides", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("aidons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("aidez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("aident", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("aidais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("aidait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("aidaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("aider", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("help"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "demander",
                        &[
                            ("demande", &["Number=Sing", "Person=1,3", "Tense=Pres"]),
                            ("demandes", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("demandons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("demandez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("demandent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("demandais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("demandait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("demandaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("demander", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("ask"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "aimer",
                        &[
                            ("aime", &["Number=Sing", "Person=1,3", "Tense=Pres"]),
                            ("aimes", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("aimons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("aimez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("aiment", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("aimais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("aimait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("aimaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("aimer", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("like"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "diriger",
                        &[
                            ("dirige", &["Number=Sing", "Person=1,3", "Tense=Pres"]),
                            ("diriges", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("dirigeons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("dirigez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("dirigent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("dirigeais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("dirigeait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("dirigeaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("diriger", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("manage"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Adv,
                        "pourquoi",
                        &[("pourquoi", &["PronType=Int"])],
                    ),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(fr, UPos::Adv, "où", &[("où", &["PronType=Int"])]),
                    seed_concept("where"),
                ),
                concept(
                    entry_in(fr, UPos::Adv, "quand", &[("quand", &["PronType=Int"])]),
                    seed_concept("when"),
                ),
                concept(
                    entry_in(fr, UPos::Adv, "comment", &[("comment", &["PronType=Int"])]),
                    seed_concept("how"),
                ),
                concept(
                    entry_in(fr, UPos::Sconj, "car", &[("car", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(fr, UPos::Sconj, "quand", &[("quand", &[])]),
                    seed_concept("when_sconj"),
                ),
                concept(
                    entry_in(fr, UPos::Sconj, "si", &[("si", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(fr, UPos::Adv, "aussi", &[("aussi", &[])]),
                    seed_concept("also"),
                ),
                concept(
                    entry_in(fr, UPos::Adp, "avec", &[("avec", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Pron,
                        "je",
                        &[
                            ("je", &["Case=Nom", "Number=Sing", "Person=1"]),
                            (
                                "me",
                                &["Case=Acc,Dat", "Clitic=Yes", "Number=Sing", "Person=1"],
                            ),
                            ("moi", &["Case=Acc", "Number=Sing", "Person=1"]),
                        ],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Pron,
                        "tu",
                        &[
                            ("tu", &["Case=Nom", "Number=Sing", "Person=2"]),
                            ("te", &["Case=Acc", "Clitic=Yes", "Number=Sing", "Person=2"]),
                            ("toi", &["Case=Acc", "Number=Sing", "Person=2"]),
                        ],
                    ),
                    seed_concept("you_sg"),
                ),
                {
                    let mut il = entry_in(
                        fr,
                        UPos::Pron,
                        "il",
                        &[
                            (
                                "il",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "le",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                ],
                            ),
                        ],
                    );
                    il.concepts.push(seed_concept("he"));
                    il.concepts.push(seed_concept("it"));
                    il
                },
                {
                    let mut elle = entry_in(
                        fr,
                        UPos::Pron,
                        "elle",
                        &[
                            (
                                "elle",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                            (
                                "la",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Gender=Fem",
                                    "Number=Sing",
                                    "Person=3",
                                ],
                            ),
                        ],
                    );
                    elle.concepts.push(seed_concept("she"));
                    elle.concepts.push(seed_concept("it"));
                    elle
                },
                concept(
                    entry_in(
                        fr,
                        UPos::Pron,
                        "nous",
                        &[
                            (
                                "nous",
                                &["Case=Nom", "Gender=Masc", "Number=Plur", "Person=1"],
                            ),
                            (
                                "nous",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Gender=Masc",
                                    "Number=Plur",
                                    "Person=1",
                                ],
                            ),
                        ],
                    ),
                    seed_concept("we"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Pron,
                        "ils",
                        &[
                            (
                                "ils",
                                &["Case=Nom", "Gender=Masc", "Number=Plur", "Person=3"],
                            ),
                            (
                                "les",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Gender=Masc",
                                    "Number=Plur",
                                    "Person=3",
                                ],
                            ),
                        ],
                    ),
                    seed_concept("they"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Pron,
                        "se",
                        &[
                            (
                                "me",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Number=Sing",
                                    "Person=1",
                                    "Reflex=Yes",
                                ],
                            ),
                            (
                                "te",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Number=Sing",
                                    "Person=2",
                                    "Reflex=Yes",
                                ],
                            ),
                            ("se", &["Case=Acc", "Clitic=Yes", "Person=3", "Reflex=Yes"]),
                            (
                                "nous",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Number=Plur",
                                    "Person=1",
                                    "Reflex=Yes",
                                ],
                            ),
                        ],
                    ),
                    seed_concept("self"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Noun,
                        "enfant",
                        &[
                            ("enfant", &["Gender=Masc", "Number=Sing"]),
                            ("enfants", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Noun,
                        "livre",
                        &[
                            ("livre", &["Gender=Masc", "Number=Sing"]),
                            ("livres", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        fr,
                        UPos::Verb,
                        "lire",
                        &[
                            ("lis", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("lis", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("lit", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("lisons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("lisent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("lisait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("lisaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("lirais", &["Mood=Cnd", "Number=Sing", "Person=1"]),
                            ("lirais", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("lirait", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("lirions", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("liraient", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("lis", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            (
                                "lu",
                                &[
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "lue",
                                &[
                                    "Gender=Fem",
                                    "Number=Sing",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "lus",
                                &[
                                    "Gender=Masc",
                                    "Number=Plur",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "lues",
                                &[
                                    "Gender=Fem",
                                    "Number=Plur",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            ("lu", &["Tense=Past", "VerbForm=Part"]),
                            (
                                "lue",
                                &["Gender=Fem", "Number=Sing", "Tense=Past", "VerbForm=Part"],
                            ),
                            (
                                "lus",
                                &["Gender=Masc", "Number=Plur", "Tense=Past", "VerbForm=Part"],
                            ),
                            (
                                "lues",
                                &["Gender=Fem", "Number=Plur", "Tense=Past", "VerbForm=Part"],
                            ),
                            ("lire", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Pron,
                        "qui",
                        &[
                            ("qui", &["Case=Nom", "PronType=Rel"]),
                            ("que", &["Case=Acc", "PronType=Rel"]),
                        ],
                    ),
                    seed_concept("rel_pron"),
                ),
                concept(
                    entry_in(fr, UPos::Adp, "par", &[("par", &[])]),
                    seed_concept("by_agent"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Adv,
                        "plus",
                        &[("plus", &["Degree=Cmp"]), ("plus", &["Degree=Sup"])],
                    ),
                    seed_concept("more"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Aux,
                        "avoir",
                        &[
                            ("ai", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("as", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("a", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("avons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("ont", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("avais", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("avais", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("avait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("avions", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("avaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("avoir", &["VerbForm=Inf"]),
                        ],
                    ),
                    seed_concept("have_aux"),
                ),
                concept(
                    entry_in(fr, UPos::Adp, "que", &[("que", &[])]),
                    seed_concept("than"),
                ),
                concept(
                    entry_in(fr, UPos::Sconj, "que", &[("que", &[])]),
                    seed_concept("that_sconj"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Pron,
                        "qui",
                        &[(
                            "qui",
                            &["Gender=Masc", "Number=Sing", "Person=3", "PronType=Int"],
                        )],
                    ),
                    seed_concept("who"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Pron,
                        "quoi",
                        &[("que", &["Number=Sing", "Person=3", "PronType=Int"])],
                    ),
                    seed_concept("what"),
                ),
                {
                    let mut dans = entry_in(fr, UPos::Adp, "dans", &[("dans", &[])]);
                    dans.concepts.push(seed_concept("in"));
                    dans.concepts.push(seed_concept("into"));
                    dans
                },
                concept(
                    intransitive(entry_in(
                        fr,
                        UPos::Verb,
                        "aller",
                        &[
                            ("vais", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("vas", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("va", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("allons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("allez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("vont", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("allais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("allait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("allaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("aller", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("go"),
                ),
                {
                    let mut de_fr = entry_in(fr, UPos::Adp, "de", &[("de", &[])]);
                    de_fr.concepts.push(seed_concept("of"));
                    de_fr.concepts.push(seed_concept("from"));
                    de_fr
                },
                concept(
                    intransitive(entry_in(
                        fr,
                        UPos::Verb,
                        "venir",
                        &[
                            ("viens", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("viens", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("vient", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("venons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("venez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("viennent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("venais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("venait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("venaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("venir", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("come"),
                ),
                concept(
                    intransitive(entry_in(
                        fr,
                        UPos::Verb,
                        "parler",
                        &[
                            ("parle", &["Number=Sing", "Person=1,3", "Tense=Pres"]),
                            ("parles", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("parlons", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("parlez", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("parlent", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("parlais", &["Number=Sing", "Person=1,2", "Tense=Past"]),
                            ("parlait", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("parlaient", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("parler", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("speak"),
                ),
                concept(
                    entry_in(fr, UPos::Cconj, "et", &[("et", &[])]),
                    seed_concept("and"),
                ),
                concept(
                    entry_in(fr, UPos::Cconj, "ou", &[("ou", &[])]),
                    seed_concept("or"),
                ),
                concept(
                    entry_in(fr, UPos::Cconj, "mais", &[("mais", &[])]),
                    seed_concept("but"),
                ),
                concept(
                    entry_in(fr, UPos::Num, "deux", &[("deux", &[])]),
                    seed_concept("two"),
                ),
                concept(
                    entry_in(fr, UPos::Num, "trois", &[("trois", &[])]),
                    seed_concept("three"),
                ),
                concept(
                    entry_in(fr, UPos::Num, "quatre", &[("quatre", &[])]),
                    seed_concept("four"),
                ),
                concept(
                    entry_in(fr, UPos::Num, "cinq", &[("cinq", &[])]),
                    seed_concept("five"),
                ),
                {
                    let mut ce = entry_in(
                        fr,
                        UPos::Det,
                        "ce",
                        &[
                            ("ce", &["Gender=Masc", "Number=Sing", "PronType=Dem"]),
                            ("cet", &["Gender=Masc", "Number=Sing", "PronType=Dem"]),
                            ("cette", &["Gender=Fem", "Number=Sing", "PronType=Dem"]),
                            ("ces", &["Gender=Masc", "Number=Plur", "PronType=Dem"]),
                            ("ces", &["Gender=Fem", "Number=Plur", "PronType=Dem"]),
                        ],
                    );
                    ce.concepts.push(seed_concept("this_det"));
                    ce.concepts.push(seed_concept("that_det"));
                    ce
                },
                {
                    let mut son = entry_in(
                        fr,
                        UPos::Det,
                        "son",
                        &[
                            ("son", &["Gender=Masc", "Number=Sing", "Poss=Yes"]),
                            ("sa", &["Gender=Fem", "Number=Sing", "Poss=Yes"]),
                            ("ses", &["Gender=Masc", "Number=Plur", "Poss=Yes"]),
                            ("ses", &["Gender=Fem", "Number=Plur", "Poss=Yes"]),
                        ],
                    );
                    son.concepts.push(seed_concept("his_det"));
                    son.concepts.push(seed_concept("her_det"));
                    son
                },
                concept(
                    entry_in(
                        fr,
                        UPos::Det,
                        "notre",
                        &[
                            ("notre", &["Gender=Masc", "Number=Sing", "Poss=Yes"]),
                            ("notre", &["Gender=Fem", "Number=Sing", "Poss=Yes"]),
                            ("nos", &["Gender=Masc", "Number=Plur", "Poss=Yes"]),
                            ("nos", &["Gender=Fem", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("our_det"),
                ),
                concept(
                    entry_in(
                        fr,
                        UPos::Det,
                        "leur",
                        &[
                            ("leur", &["Gender=Masc", "Number=Sing", "Poss=Yes"]),
                            ("leur", &["Gender=Fem", "Number=Sing", "Poss=Yes"]),
                            ("leurs", &["Gender=Masc", "Number=Plur", "Poss=Yes"]),
                            ("leurs", &["Gender=Fem", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("their_det"),
                ),
            ],
        }
    }

    /// The Japanese seed: the particles, the copula and the words the
    /// documentation's sentence uses, written for this repository and so under
    /// its licence.
    ///
    /// Japanese is the case a seed has to work hardest for. It is written
    /// without spaces, so a piece is not yet a word; 活火山である is one piece
    /// holding three; and its clauses are read from particles rather than from
    /// order. The entries here are the ones those facts need: the particles, so
    /// a reader can see what a phrase is; である, so the verb that ends the
    /// clause is known; and the nouns of 富士山は日本の活火山である。
    ///
    /// The treebank route is Universal Dependencies Japanese-GSD
    /// (<https://github.com/UniversalDependencies/UD_Japanese-GSD>), which is
    /// licensed CC BY-SA 4.0: a lexicon learned from it carries that licence,
    /// where this seed carries this repository's.
    ///
    /// ```
    /// use uast_natural_language::Catalog;
    ///
    /// let japanese = Catalog::seed_japanese();
    /// assert!(japanese.lexicon.iter().any(|entry| entry.headword == "富士山"));
    /// ```
    pub fn seed_japanese() -> Self {
        let ja = "ja";
        Self {
            languages: vec![language_record("ja").expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ja, UPos::Propn, "富士山", &[("富士山", &[])]),
                    seed_concept("mount_fuji"),
                ),
                concept(
                    entry_in(ja, UPos::Propn, "日本", &[("日本", &[])]),
                    seed_concept("japan"),
                ),
                concept(
                    entry_in(ja, UPos::Noun, "活火山", &[("活火山", &[])]),
                    seed_concept("active_volcano"),
                ),
                concept(
                    entry_in(ja, UPos::Noun, "火山", &[("火山", &[])]),
                    seed_concept("volcano"),
                ),
                entry_in(ja, UPos::Noun, "山体", &[("山体", &[])]),
                entry_in(ja, UPos::Noun, "山", &[("山", &[])]),
                entry_in(ja, UPos::Noun, "体", &[("体", &[])]),
                entry_in(ja, UPos::Noun, "標高", &[("標高", &[])]),
                entry_in(ja, UPos::Noun, "最高", &[("最高", &[])]),
                entry_in(ja, UPos::Noun, "地点", &[("地点", &[])]),
                entry_in(ja, UPos::Propn, "剣が峰", &[("剣が峰", &[])]),
                entry_in(ja, UPos::Noun, "県", &[("県", &[])]),
                entry_in(ja, UPos::Propn, "山梨県", &[("山梨県", &[])]),
                entry_in(ja, UPos::Propn, "静岡県", &[("静岡県", &[])]),
                // The copula writes itself as だ, and as で when it carries on:
                // である is で + ある. In a Universal Dependencies tree of
                // Japanese だ is the lexical *ある* carrying on the predicate
                // nominal, so it is a verb; で is the copula's auxiliary form,
                // and the one relation `cop` names.
                concept(
                    entry_in(
                        ja,
                        UPos::Verb,
                        "だ",
                        &[
                            ("だ", &["Tense=Pres"]),
                            ("です", &["Tense=Pres", "Polite=Form"]),
                            ("で", &["Tense=Pres", "VerbForm=Ger"]),
                            ("だった", &["Tense=Past"]),
                            ("でした", &["Tense=Past", "Polite=Form"]),
                            ("ではない", &["Polarity=Neg", "Tense=Pres"]),
                            ("じゃない", &["Polarity=Neg", "Tense=Pres"]),
                            ("ではなかった", &["Polarity=Neg", "Tense=Past"]),
                            ("じゃなかった", &["Polarity=Neg", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                entry_in(ja, UPos::Aux, "ある", &[("ある", &["Tense=Pres"])]),
                entry_in(ja, UPos::Verb, "ある", &[("ある", &["Tense=Pres"])]),
                entry_in(ja, UPos::Verb, "跨る", &[("跨る", &["Tense=Pres"])]),
                entry_in(ja, UPos::Adp, "は", &[("は", &["Prominence=Top"])]),
                entry_in(ja, UPos::Adp, "が", &[("が", &["Case=Nom"])]),
                entry_in(ja, UPos::Adp, "を", &[("を", &["Case=Acc"])]),
                entry_in(ja, UPos::Adp, "に", &[("に", &["Case=Dat"])]),
                entry_in(ja, UPos::Adp, "の", &[("の", &["Case=Gen"])]),
                entry_in(ja, UPos::Cconj, "と", &[("と", &["Case=Com"])]),
                entry_in(ja, UPos::Adp, "へ", &[("へ", &["Case=All"])]),
                // The words a hop into Japanese needs for the sentence these
                // tests translate, so that a translation has somewhere to be
                // written: *house*, *big* and the topic は already above.
                concept(
                    entry_in(ja, UPos::Noun, "家", &[("家", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ja, UPos::Adj, "大きい", &[("大きい", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ja, UPos::Noun, "行", &[("行", &[])]),
                    seed_concept("line"),
                ),
                concept(
                    entry_in(ja, UPos::Noun, "日", &[("日", &[])]),
                    seed_concept("day"),
                ),
                entry_in(ja, UPos::Part, "目", &[("目", &[])]),
                concept(
                    entry_in(ja, UPos::Num, "一", &[("一", &[])]),
                    seed_concept("one"),
                ),
                concept(
                    entry_in(ja, UPos::Num, "二", &[("二", &[])]),
                    seed_concept("two"),
                ),
                concept(
                    entry_in(ja, UPos::Num, "三", &[("三", &[])]),
                    seed_concept("three"),
                ),
                concept(
                    entry_in(ja, UPos::Num, "四", &[("四", &[])]),
                    seed_concept("four"),
                ),
                concept(
                    entry_in(ja, UPos::Num, "五", &[("五", &[])]),
                    seed_concept("five"),
                ),
                concept(
                    entry_in(ja, UPos::Num, "六", &[("六", &[])]),
                    seed_concept("six"),
                ),
                concept(
                    entry_in(ja, UPos::Num, "七", &[("七", &[])]),
                    seed_concept("seven"),
                ),
                concept(
                    entry_in(ja, UPos::Num, "八", &[("八", &[])]),
                    seed_concept("eight"),
                ),
                concept(
                    entry_in(ja, UPos::Num, "九", &[("九", &[])]),
                    seed_concept("nine"),
                ),
                concept(
                    entry_in(ja, UPos::Num, "十", &[("十", &[])]),
                    seed_concept("ten"),
                ),
                // The words a hop from Chinese into Japanese needs.
                concept(
                    entry_in(
                        ja,
                        UPos::Pron,
                        "私",
                        &[("私", &["Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(ja, UPos::Verb, "好き", &[("好き", &[])]),
                    seed_concept("like"),
                ),
                concept(
                    entry_in(ja, UPos::Noun, "猫", &[("猫", &[])]),
                    seed_concept("cat"),
                ),
                concept(
                    entry_in(ja, UPos::Noun, "犬", &[("犬", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    transitive(entry_in(
                        ja,
                        UPos::Verb,
                        "見る",
                        &[("見る", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                // The words a hop from Korean into Japanese needs.
                concept(
                    entry_in(ja, UPos::Noun, "子供", &[("子供", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(ja, UPos::Noun, "本", &[("本", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        ja,
                        UPos::Verb,
                        "読む",
                        &[("読む", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(ja, UPos::Adv, "なぜ", &[("なぜ", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(ja, UPos::Adv, "どこ", &[("どこ", &["PronType=Int"])]),
                    seed_concept("where"),
                ),
                concept(
                    entry_in(ja, UPos::Adv, "いつ", &[("いつ", &["PronType=Int"])]),
                    seed_concept("when"),
                ),
                concept(
                    entry_in(ja, UPos::Adv, "どう", &[("どう", &["PronType=Int"])]),
                    seed_concept("how"),
                ),
                concept(
                    entry_in(ja, UPos::Adv, "もっと", &[("もっと", &["Degree=Cmp"])]),
                    seed_concept("more"),
                ),
                concept(
                    entry_in(ja, UPos::Part, "か", &[("か", &["PronType=Int"])]),
                    seed_concept("q_particle"),
                ),
                concept(
                    concept(
                        entry_in(ja, UPos::Sconj, "から", &[("から", &[])]),
                        seed_concept("because"),
                    ),
                    seed_concept("after"),
                ),
                concept(
                    entry_in(ja, UPos::Sconj, "と", &[("と", &[])]),
                    seed_concept("when_sconj"),
                ),
                concept(
                    entry_in(ja, UPos::Sconj, "なら", &[("なら", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(ja, UPos::Adv, "も", &[("も", &[])]),
                    seed_concept("also"),
                ),
                concept(
                    entry_in(ja, UPos::Adp, "と", &[("と", &["Case=Com"])]),
                    seed_concept("with"),
                ),
                concept(
                    entry_in(ja, UPos::Verb, "なる", &[("なる", &["Tense=Pres"])]),
                    seed_concept("become"),
                ),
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
            languages: vec![language_record(es).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        es,
                        UPos::Det,
                        "un",
                        &[
                            ("un", &["Definite=Ind", "Gender=Masc", "Number=Sing"]),
                            ("una", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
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
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "casa",
                        &[
                            ("casa", &["Gender=Fem", "Number=Sing"]),
                            ("casas", &["Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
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
                    seed_concept("white"),
                ),
                concept(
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
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Aux,
                        "ser",
                        &[
                            ("soy", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("eres", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("es", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("somos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("son", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("era", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("eran", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("seré", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("serás", &["Number=Sing", "Person=2", "Tense=Fut"]),
                            ("será", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("seremos", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("serán", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("sería", &["Mood=Cnd", "Number=Sing", "Person=1"]),
                            ("serías", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("sería", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("seríamos", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("serían", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("ser", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Aux,
                        "poder",
                        &[
                            ("puede", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("pueden", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("podía", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("podían", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Aux,
                        "deber",
                        &[
                            ("debo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("debes", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("debe", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("debemos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("deben", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("debía", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("debían", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("must_modal"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "ver",
                        &[
                            ("veo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("ves", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("ve", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("vemos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("ven", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("vi", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("viste", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("vio", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("vimos", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("vieron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("veré", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("verás", &["Number=Sing", "Person=2", "Tense=Fut"]),
                            ("verá", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("veremos", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("verán", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("vería", &["Mood=Cnd", "Number=Sing", "Person=1"]),
                            ("verías", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("vería", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("veríamos", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("verían", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("ve", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            (
                                "visto",
                                &[
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "vista",
                                &[
                                    "Gender=Fem",
                                    "Number=Sing",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "vistos",
                                &[
                                    "Gender=Masc",
                                    "Number=Plur",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "vistas",
                                &[
                                    "Gender=Fem",
                                    "Number=Plur",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            ("visto", &["Tense=Past", "VerbForm=Part"]),
                            ("ver", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Det,
                        "mi",
                        &[
                            ("mi", &["Gender=Masc", "Number=Sing", "Poss=Yes"]),
                            ("mi", &["Gender=Fem", "Number=Sing", "Poss=Yes"]),
                            ("mis", &["Gender=Masc", "Number=Plur", "Poss=Yes"]),
                            ("mis", &["Gender=Fem", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
                {
                    let mut de_es = entry_in(es, UPos::Adp, "de", &[("de", &[])]);
                    de_es.concepts.push(seed_concept("of"));
                    de_es.concepts.push(seed_concept("from"));
                    de_es
                },
                {
                    let mut sobre = entry_in(es, UPos::Adp, "sobre", &[("sobre", &[])]);
                    sobre.concepts.push(seed_concept("about"));
                    sobre.concepts.push(seed_concept("on"));
                    sobre
                },
                {
                    let mut a_adp =
                        entry_in(es, UPos::Adp, "a", &[("a", &["Case=Acc"]), ("a", &[])]);
                    a_adp.concepts.push(seed_concept("personal_a"));
                    a_adp.concepts.push(seed_concept("to"));
                    a_adp.concepts.push(seed_concept("dat_a"));
                    a_adp
                },
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "centro",
                        &[("centro", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("center"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "hombre",
                        &[("hombre", &["Gender=Masc", "Number=Sing", "Animacy=Hum"])],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "gato",
                        &[("gato", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("cat"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "perro",
                        &[("perro", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "flor",
                        &[("flor", &["Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("flower"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "niña",
                        &[
                            ("niña", &["Gender=Fem", "Number=Sing", "Animacy=Hum"]),
                            ("niñas", &["Gender=Fem", "Number=Plur", "Animacy=Hum"]),
                        ],
                    ),
                    seed_concept("girl"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "niño",
                        &[
                            ("niño", &["Gender=Masc", "Number=Sing", "Animacy=Hum"]),
                            ("niños", &["Gender=Masc", "Number=Plur", "Animacy=Hum"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Adj,
                        "verde",
                        &[
                            ("verde", &["Gender=Masc", "Number=Sing"]),
                            ("verde", &["Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("green"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Adj,
                        "cansado",
                        &[
                            ("cansado", &["Gender=Masc", "Number=Sing"]),
                            ("cansada", &["Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("tired"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Aux,
                        "estar",
                        &[
                            ("estoy", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("estás", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("está", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("estamos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("están", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("estaba", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("estabas", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("estaba", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("estábamos", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("estaban", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("estaría", &["Mood=Cnd", "Number=Sing", "Person=1"]),
                            ("estarías", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("estaría", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("estaríamos", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("estarían", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("estar", &["VerbForm=Inf"]),
                        ],
                    ),
                    seed_concept("loc_copula"),
                ),
                concept(
                    intransitive(entry_in(
                        es,
                        UPos::Verb,
                        "venir",
                        &[
                            ("vengo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("vienes", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("viene", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("venimos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("vienen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("vine", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("vino", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("vinieron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("venir", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("come"),
                ),
                concept(
                    intransitive(entry_in(
                        es,
                        UPos::Verb,
                        "hablar",
                        &[
                            ("hablo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("hablas", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("habla", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("hablamos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("hablan", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("hablé", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("habló", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("hablaron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("hablar", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("speak"),
                ),
                concept(
                    intransitive(entry_in(
                        es,
                        UPos::Verb,
                        "cantar",
                        &[("canta", &["Number=Sing", "Person=3", "Tense=Pres"])],
                    )),
                    seed_concept("sing"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "comprar",
                        &[("compré", &["Number=Sing", "Person=1", "Tense=Past"])],
                    )),
                    seed_concept("buy"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "dar",
                        &[
                            ("da", &["Number=Sing", "Person=3", "Mood=Ind", "Tense=Pres"]),
                            ("da", &["Number=Sing", "Person=2", "Mood=Imp"]),
                            ("dar", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("give"),
                ),
                entry_in(es, UPos::Pron, "lo", &[("lo", &["Clitic=Yes"])]),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "yo",
                        &[
                            ("yo", &["Case=Nom", "Number=Sing", "Person=1"]),
                            (
                                "me",
                                &["Case=Acc,Dat", "Clitic=Yes", "Number=Sing", "Person=1"],
                            ),
                        ],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "tú",
                        &[
                            ("tú", &["Case=Nom", "Number=Sing", "Person=2"]),
                            ("te", &["Case=Dat", "Clitic=Yes", "Number=Sing", "Person=2"]),
                        ],
                    ),
                    seed_concept("you_sg"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "él",
                        &[
                            (
                                "él",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "él",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("he"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "ella",
                        &[
                            (
                                "ella",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                            (
                                "ella",
                                &["Case=Dat", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("she"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "nosotros",
                        &[
                            (
                                "nosotros",
                                &["Case=Nom", "Gender=Masc", "Number=Plur", "Person=1"],
                            ),
                            (
                                "nos",
                                &["Case=Dat", "Clitic=Yes", "Number=Plur", "Person=1"],
                            ),
                        ],
                    ),
                    seed_concept("we"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "ellos",
                        &[
                            (
                                "ellos",
                                &["Case=Nom", "Gender=Masc", "Number=Plur", "Person=3"],
                            ),
                            (
                                "ellos",
                                &["Case=Dat", "Gender=Masc", "Number=Plur", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("they"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "le",
                        &[
                            ("le", &["Case=Dat", "Clitic=Yes", "Number=Sing", "Person=3"]),
                            (
                                "les",
                                &["Case=Dat", "Clitic=Yes", "Number=Plur", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("dat_clitic"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "se",
                        &[
                            (
                                "me",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Number=Sing",
                                    "Person=1",
                                    "Reflex=Yes",
                                ],
                            ),
                            (
                                "te",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Number=Sing",
                                    "Person=2",
                                    "Reflex=Yes",
                                ],
                            ),
                            ("se", &["Case=Acc", "Clitic=Yes", "Person=3", "Reflex=Yes"]),
                            ("se", &["Case=Dat", "Clitic=Yes", "Person=3"]),
                            (
                                "nos",
                                &[
                                    "Case=Acc",
                                    "Clitic=Yes",
                                    "Number=Plur",
                                    "Person=1",
                                    "Reflex=Yes",
                                ],
                            ),
                        ],
                    ),
                    seed_concept("self"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "libro",
                        &[
                            ("libro", &["Gender=Masc", "Number=Sing"]),
                            ("libros", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "leer",
                        &[
                            ("leo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("lees", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("lee", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("leemos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("leen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("leyó", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("leyeron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("leerá", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("leería", &["Mood=Cnd", "Number=Sing", "Person=1"]),
                            ("leerías", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("leería", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("leeríamos", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("leerían", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("lee", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            (
                                "leído",
                                &[
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "leída",
                                &[
                                    "Gender=Fem",
                                    "Number=Sing",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "leídos",
                                &[
                                    "Gender=Masc",
                                    "Number=Plur",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            (
                                "leídas",
                                &[
                                    "Gender=Fem",
                                    "Number=Plur",
                                    "Tense=Past",
                                    "VerbForm=Part",
                                    "Voice=Pass",
                                ],
                            ),
                            ("leído", &["Tense=Past", "VerbForm=Part"]),
                            ("leer", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "querer",
                        &[
                            ("querer", &["VerbForm=Inf"]),
                            ("quiero", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("quieres", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("quiere", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("queremos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("quieren", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("quería", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("querían", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("querría", &["Mood=Cnd", "Number=Sing", "Person=1,3"]),
                            ("querrían", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                        ],
                    )),
                    seed_concept("want"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "temer",
                        &[
                            ("temer", &["VerbForm=Inf"]),
                            ("temo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("temes", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("teme", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("tememos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("temen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("temía", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("fear"),
                ),
                concept(
                    intransitive(entry_in(
                        es,
                        UPos::Verb,
                        "aprender",
                        &[
                            ("aprender", &["VerbForm=Inf"]),
                            ("aprendo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("aprende", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("aprenden", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("aprendía", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("learn"),
                ),
                concept(
                    intransitive(entry_in(
                        es,
                        UPos::Verb,
                        "reír",
                        &[
                            ("reír", &["VerbForm=Inf"]),
                            ("río", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("ríe", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ríen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("reía", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("laugh"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "tener",
                        &[
                            ("tengo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("tienes", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("tiene", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("tenemos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("tienen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("tuve", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("tuviste", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("tuvo", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("tuvimos", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("tuvieron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("tendré", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("tendrás", &["Number=Sing", "Person=2", "Tense=Fut"]),
                            ("tendrá", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("tendremos", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("tendrán", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("tendría", &["Mood=Cnd", "Number=Sing", "Person=1,3"]),
                            ("tendrían", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("tener", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("have"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "saber",
                        &[
                            ("sé", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("sabes", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("sabe", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("sabemos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("saben", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("supe", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("supo", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("supieron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("saber", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("know"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "pensar",
                        &[
                            ("pienso", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("piensas", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("piensa", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("pensamos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("piensan", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("pensé", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("pensó", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("pensaron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("pensar", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("think"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "ayudar",
                        &[
                            ("ayudo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("ayudas", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("ayuda", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ayudamos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("ayudan", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("ayudé", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("ayudó", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ayudaron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("ayudar", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("help"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "preguntar",
                        &[
                            ("pregunto", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("preguntas", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("pregunta", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("preguntamos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("preguntan", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("pregunté", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("preguntó", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("preguntaron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("preguntar", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("ask"),
                ),
                // The words a hop from Indonesian into Spanish needs.
                concept(
                    entry_in(
                        es,
                        UPos::Noun,
                        "gato",
                        &[("gato", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("cat"),
                ),
                concept(
                    intransitive(entry_in(
                        es,
                        UPos::Verb,
                        "dormir",
                        &[("duerme", &["Number=Sing", "Person=3", "Tense=Pres"])],
                    )),
                    seed_concept("sleep"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "que",
                        &[("que", &["Case=Acc,Nom", "PronType=Rel"])],
                    ),
                    seed_concept("rel_pron"),
                ),
                concept(
                    entry_in(es, UPos::Adp, "por", &[("por", &[])]),
                    seed_concept("by_agent"),
                ),
                concept(
                    entry_in(es, UPos::Cconj, "y", &[("y", &[])]),
                    seed_concept("and"),
                ),
                concept(
                    entry_in(es, UPos::Cconj, "o", &[("o", &[])]),
                    seed_concept("or"),
                ),
                concept(
                    entry_in(es, UPos::Cconj, "pero", &[("pero", &[])]),
                    seed_concept("but"),
                ),
                concept(
                    entry_in(es, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "quién",
                        &[("quién", &["Number=Sing", "Person=3", "PronType=Int"])],
                    ),
                    seed_concept("who"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Pron,
                        "qué",
                        &[("qué", &["Number=Sing", "Person=3", "PronType=Int"])],
                    ),
                    seed_concept("what"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "gustar",
                        &[
                            ("gusto", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("gustas", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("gusta", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("gustamos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("gustan", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("gustaba", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("gustabas", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("gustábamos", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("gustaban", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("gustaré", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("gustarás", &["Number=Sing", "Person=2", "Tense=Fut"]),
                            ("gustará", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("gustaremos", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("gustarán", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("gustaría", &["Mood=Cnd", "Number=Sing", "Person=1,3"]),
                            ("gustarías", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("gustaríamos", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("gustarían", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("gustar", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("like"),
                ),
                concept(
                    transitive(entry_in(
                        es,
                        UPos::Verb,
                        "dirigir",
                        &[
                            ("dirijo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("diriges", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("dirige", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("dirigimos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("dirigen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("dirigí", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("dirigió", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("dirigieron", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("dirigir", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("manage"),
                ),
                concept(
                    entry_in(es, UPos::Adv, "dónde", &[("dónde", &["PronType=Int"])]),
                    seed_concept("where"),
                ),
                concept(
                    entry_in(es, UPos::Adv, "adónde", &[("adónde", &["PronType=Int"])]),
                    seed_concept("whither"),
                ),
                concept(
                    intransitive(entry_in(
                        es,
                        UPos::Verb,
                        "ir",
                        &[
                            ("voy", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("vas", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("va", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("vamos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("vais", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("van", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("iba", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("iban", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("ir", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("go"),
                ),
                concept(
                    entry_in(es, UPos::Adv, "cuándo", &[("cuándo", &["PronType=Int"])]),
                    seed_concept("when"),
                ),
                concept(
                    entry_in(es, UPos::Adv, "cómo", &[("cómo", &["PronType=Int"])]),
                    seed_concept("how"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Adv,
                        "más",
                        &[
                            ("más", &["Degree=Cmp"]),
                            ("más", &["Degree=Sup"]),
                            ("más", &["Degree=Cmp,Sup"]),
                        ],
                    ),
                    seed_concept("more"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Aux,
                        "haber",
                        &[
                            ("he", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("has", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("ha", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("hemos", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("han", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("había", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("habías", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("había", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("habíamos", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("habían", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("haber", &["VerbForm=Inf"]),
                        ],
                    ),
                    seed_concept("have_aux"),
                ),
                concept(
                    entry_in(es, UPos::Sconj, "porque", &[("porque", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(es, UPos::Sconj, "cuando", &[("cuando", &[])]),
                    seed_concept("when_sconj"),
                ),
                concept(
                    entry_in(es, UPos::Sconj, "si", &[("si", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(es, UPos::Adv, "también", &[("también", &[])]),
                    seed_concept("also"),
                ),
                concept(
                    entry_in(es, UPos::Adp, "con", &[("con", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    entry_in(es, UPos::Adp, "en", &[("en", &[])]),
                    seed_concept("in"),
                ),
                concept(
                    entry_in(es, UPos::Num, "dos", &[("dos", &[])]),
                    seed_concept("two"),
                ),
                concept(
                    entry_in(es, UPos::Num, "tres", &[("tres", &[])]),
                    seed_concept("three"),
                ),
                concept(
                    entry_in(es, UPos::Num, "cuatro", &[("cuatro", &[])]),
                    seed_concept("four"),
                ),
                concept(
                    entry_in(es, UPos::Num, "cinco", &[("cinco", &[])]),
                    seed_concept("five"),
                ),
                concept(
                    entry_in(es, UPos::Adp, "que", &[("que", &[])]),
                    seed_concept("than"),
                ),
                concept(
                    entry_in(es, UPos::Sconj, "que", &[("que", &[])]),
                    seed_concept("that_sconj"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Det,
                        "este",
                        &[
                            ("este", &["Gender=Masc", "Number=Sing", "PronType=Dem"]),
                            ("esta", &["Gender=Fem", "Number=Sing", "PronType=Dem"]),
                            ("estos", &["Gender=Masc", "Number=Plur", "PronType=Dem"]),
                            ("estas", &["Gender=Fem", "Number=Plur", "PronType=Dem"]),
                        ],
                    ),
                    seed_concept("this_det"),
                ),
                concept(
                    entry_in(
                        es,
                        UPos::Det,
                        "ese",
                        &[
                            ("ese", &["Gender=Masc", "Number=Sing", "PronType=Dem"]),
                            ("esa", &["Gender=Fem", "Number=Sing", "PronType=Dem"]),
                            ("esos", &["Gender=Masc", "Number=Plur", "PronType=Dem"]),
                            ("esas", &["Gender=Fem", "Number=Plur", "PronType=Dem"]),
                        ],
                    ),
                    seed_concept("that_det"),
                ),
                {
                    let mut su = entry_in(
                        es,
                        UPos::Det,
                        "su",
                        &[
                            ("su", &["Gender=Masc", "Number=Sing", "Poss=Yes"]),
                            ("su", &["Gender=Fem", "Number=Sing", "Poss=Yes"]),
                            ("sus", &["Gender=Masc", "Number=Plur", "Poss=Yes"]),
                            ("sus", &["Gender=Fem", "Number=Plur", "Poss=Yes"]),
                        ],
                    );
                    su.concepts.push(seed_concept("his_det"));
                    su.concepts.push(seed_concept("her_det"));
                    su.concepts.push(seed_concept("their_det"));
                    su
                },
                concept(
                    entry_in(
                        es,
                        UPos::Det,
                        "nuestro",
                        &[
                            ("nuestro", &["Gender=Masc", "Number=Sing", "Poss=Yes"]),
                            ("nuestra", &["Gender=Fem", "Number=Sing", "Poss=Yes"]),
                            ("nuestros", &["Gender=Masc", "Number=Plur", "Poss=Yes"]),
                            ("nuestras", &["Gender=Fem", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("our_det"),
                ),
            ],
        }
    }

    /// The Chinese seed, for one sentence: 我喜欢猫, *I like cats*.
    ///
    /// Three words and nothing between them. Chinese has no article to stand
    /// before 猫, no particle to mark 我 as the subject or 猫 as the object, and
    /// no ending on 喜欢 to say who likes or when -- so the lexicon is the
    /// pronoun, the verb and the noun, each written once and as it stands. The
    /// full stop is written 。, the ideographic full stop, and is punctuation
    /// rather than a word: it is not in the lexicon.
    ///
    /// The words carry no features, and that is the point of the entry rather
    /// than an omission: nothing in the language inflects what they are, so 猫
    /// is *cat* or *cats* and only the context says which.
    ///
    /// ```
    /// use uast_natural_language::Catalog;
    ///
    /// let chinese = Catalog::seed_chinese();
    /// assert!(chinese.lexicon.iter().any(|entry| entry.headword == "猫"));
    /// ```
    pub fn seed_chinese() -> Self {
        let zh = "zh";
        Self {
            languages: vec![language_record(zh).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        zh,
                        UPos::Pron,
                        "我",
                        &[("我", &["Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    transitive(entry_in(zh, UPos::Verb, "喜欢", &[("喜欢", &[])])),
                    seed_concept("like"),
                ),
                concept(
                    entry_in(zh, UPos::Noun, "猫", &[("猫", &[])]),
                    seed_concept("cat"),
                ),
                // The words a hop into Chinese needs for the sentence these
                // tests translate: *house*, *big*, the copula 是, and the
                // demonstrative 这, which Chinese writes before its noun.
                concept(
                    entry_in(zh, UPos::Noun, "房子", &[("房子", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(zh, UPos::Adj, "大", &[("大", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(zh, UPos::Verb, "是", &[("是", &[])]),
                    ConceptId::COPULA,
                ),
                entry_in(zh, UPos::Det, "这", &[("这", &["PronType=Dem"])]),
                concept(
                    entry_in(zh, UPos::Sconj, "因为", &[("因为", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(zh, UPos::Sconj, "当", &[("当", &[])]),
                    seed_concept("when_sconj"),
                ),
                concept(
                    entry_in(zh, UPos::Sconj, "如果", &[("如果", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(zh, UPos::Adv, "也", &[("也", &[])]),
                    seed_concept("also"),
                ),
                concept(
                    entry_in(zh, UPos::Part, "不", &[("不", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(zh, UPos::Aux, "能", &[("能", &[])]),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(zh, UPos::Aux, "会", &[("会", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(zh, UPos::Det, "我的", &[("我的", &["Poss=Yes"])]),
                    seed_concept("my"),
                ),
                concept(
                    entry_in(zh, UPos::Part, "吗", &[("吗", &["PronType=Int"])]),
                    seed_concept("q_particle"),
                ),
                concept(
                    entry_in(zh, UPos::Adv, "为什么", &[("为什么", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(zh, UPos::Adp, "和", &[("和", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    transitive(entry_in(zh, UPos::Verb, "读", &[("读", &[])])),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(zh, UPos::Noun, "书", &[("书", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(zh, UPos::Noun, "狗", &[("狗", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    transitive(entry_in(zh, UPos::Verb, "看", &[("看", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(zh, UPos::Noun, "孩子", &[("孩子", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(zh, UPos::Noun, "人", &[("人", &[])]),
                    seed_concept("man"),
                ),
            ],
        }
    }

    /// The Indonesian seed, for one sentence: Kucing tidur, *the cat sleeps*.
    ///
    /// Every word of it is a word Indonesian writes by itself, and every one is
    /// in the lexicon the reader asks: *kucing* a cat, and *tidur* to sleep, the
    /// same form whichever subject it is said of, since Indonesian inflects no
    /// verb. Nothing is glued: *rumah-rumah* would be, as reduplication is, and
    /// so would a verb with its *me-* or *ber-* prefix; neither belongs in a
    /// sentence this seed has to split.
    ///
    /// Two words a learner would expect are missing on purpose.
    ///
    /// *itu*, the demonstrative *that*, stands after its noun in Indonesian --
    /// *kucing itu*, that cat -- and the crate's reader reads a noun phrase as
    /// the things before its noun, a det included, and never looks past the noun
    /// for one. A clause that opened with *kucing itu* is refused, naming *itu*
    /// where a verb belongs; so the seed is a clause without a determiner, and
    /// the demonstrative waits for a reader that can read one after its noun.
    ///
    /// *yang*, the relative marker, is not a relative pronoun: see
    /// `LanguageProfile::indonesian`.
    ///
    /// The full stop is written ., as Indonesian writes it, and is punctuation
    /// rather than a word.
    ///
    /// ```text
    /// Kucing tidur.   The cat sleeps.
    /// ```
    ///
    /// ```no_run
    /// use uast_natural_language::Catalog;
    ///
    /// let indonesian = Catalog::seed_indonesian();
    /// assert!(indonesian.lexicon.iter().any(|entry| entry.headword == "kucing"));
    /// ```
    pub fn seed_indonesian() -> Self {
        let id = "id";
        Self {
            languages: vec![language_record(id).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(id, UPos::Noun, "kucing", &[("kucing", &[])]),
                    seed_concept("cat"),
                ),
                // *itu* is the demonstrative determiner, and it follows its
                // noun: *kucing itu*, that cat. Indonesian has no articles, so
                // a determiner here is this word and no other.
                entry_in(id, UPos::Det, "itu", &[("itu", &["PronType=Dem"])]),
                // *tidur* is one word for every subject and every tense, which
                // is what an entry with no features says: the form is the
                // headword.
                concept(
                    intransitive(entry_in(id, UPos::Verb, "tidur", &[("tidur", &[])])),
                    seed_concept("sleep"),
                ),
                // The words a hop into Indonesian needs for the sentence these
                // tests translate: *house*, *big* and the copula *adalah*.
                concept(
                    entry_in(id, UPos::Noun, "rumah", &[("rumah", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(id, UPos::Adj, "besar", &[("besar", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(id, UPos::Verb, "adalah", &[("adalah", &[])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        id,
                        UPos::Num,
                        "satu",
                        &[("satu", &[]), ("pertama", &["NumType=Ord"])],
                    ),
                    seed_concept("one"),
                ),
                concept(
                    entry_in(
                        id,
                        UPos::Num,
                        "dua",
                        &[("dua", &[]), ("kedua", &["NumType=Ord"])],
                    ),
                    seed_concept("two"),
                ),
                concept(
                    entry_in(id, UPos::Part, "tidak", &[("tidak", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(id, UPos::Aux, "bisa", &[("bisa", &[])]),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(id, UPos::Aux, "akan", &[("akan", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(id, UPos::Adv, "mengapa", &[("mengapa", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(id, UPos::Sconj, "karena", &[("karena", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(id, UPos::Sconj, "jika", &[("jika", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(id, UPos::Adp, "dengan", &[("dengan", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    entry_in(id, UPos::Adv, "juga", &[("juga", &[])]),
                    seed_concept("also"),
                ),
                concept(
                    entry_in(id, UPos::Noun, "anjing", &[("anjing", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    transitive(entry_in(id, UPos::Verb, "melihat", &[("melihat", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(id, UPos::Verb, "membaca", &[("membaca", &[])])),
                    seed_concept("read"),
                ),
                concept(
                    transitive(entry_in(id, UPos::Verb, "suka", &[("suka", &[])])),
                    seed_concept("like"),
                ),
                concept(
                    entry_in(id, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(id, UPos::Noun, "anak", &[("anak", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(
                        id,
                        UPos::Pron,
                        "saya",
                        &[("saya", &["Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
            ],
        }
    }

    /// The Swahili seed, for one sentence: Mimi ninasoma kitabu, *I read a
    /// book*.
    ///
    /// It is written the way Swahili writes it, with no morpheme taken off and
    /// none added. *Mimi* is the free pronoun *I*, written where a clause may
    /// also leave it out; *ninasoma* is one word holding the subject prefix ni-
    /// (*I*), the present tense -na- and the stem -soma (*read*); *kitabu* is
    /// *book*, of noun class 7. The reader asks the lexicon for each word as the
    /// text writes it, and the verb is one word, so it is one entry -- the
    /// prefix inside it is not something the reader has to split, and this
    /// crate could not split it: nothing here takes a prefix off a word.
    ///
    /// The form is listed with `Tense=Pres` because *ninasoma* is the present,
    /// as *nilisoma* is the past and *nitasoma* the future; the feature says
    /// which of a paradigm the one form here belongs to, and `inflects` being
    /// empty for Swahili means the realizer writes the headword whatever is
    /// asked of it. It is one form because the prefix is part of it: a paradigm
    /// of *soma* with *ninasoma* and *anasoma* would be written by no rule this
    /// crate has.
    ///
    /// ```text
    /// Mimi ninasoma kitabu.   I read a book.
    /// ```
    ///
    /// The full stop is written ., as Swahili writes it, and is punctuation
    /// rather than a word.
    ///
    /// ```no_run
    /// use uast_natural_language::Catalog;
    ///
    /// let swahili = Catalog::seed_swahili();
    /// assert!(swahili.lexicon.iter().any(|entry| entry.headword == "kitabu"));
    /// ```
    pub fn seed_swahili() -> Self {
        let sw = "sw";
        Self {
            languages: vec![language_record(sw).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        sw,
                        UPos::Pron,
                        "Mimi",
                        &[("Mimi", &["Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
                transitive(entry_in(
                    sw,
                    UPos::Verb,
                    "ninasoma",
                    &[("ninasoma", &["Tense=Pres"])],
                )),
                concept(
                    entry_in(sw, UPos::Noun, "kitabu", &[("kitabu", &[])]),
                    seed_concept("book"),
                ),
                // The words a hop into Swahili needs for the sentence these
                // tests translate: *house*, *big* and the demonstrative *huyu*.
                // The copula is not among them: Swahili writes *ni*, which is
                // also the 1st-person prefix, and the seed keeps that prefix
                // inside the verb rather than as a word of its own.
                concept(
                    entry_in(sw, UPos::Noun, "nyumba", &[("nyumba", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(sw, UPos::Adj, "kubwa", &[("kubwa", &[])]),
                    seed_concept("big"),
                ),
                entry_in(sw, UPos::Det, "huyu", &[("huyu", &["PronType=Dem"])]),
                // The copula, as a word of its own. It is spelled like the
                // first person prefix, and the two are different things: the
                // prefix is bound inside a verb (*ninasoma*), and this is the
                // free word *ni* that joins a subject to what it is.
                concept(
                    entry_in(sw, UPos::Verb, "ni", &[("ni", &["Tense=Pres"])]),
                    ConceptId::COPULA,
                ),
            ],
        }
    }

    /// The German seed, for one sentence: Der Hund sieht den Mann, *the dog
    /// sees the man*.
    ///
    /// German is the language this crate has the most to say about -- three
    /// genders, four cases, the verb second, a separable particle last -- so a
    /// seed for it needs a case a reader can see: `den` is the accusative
    /// masculine article and `der` the nominative, which is how the object is
    /// told from the subject without the verb moving.
    ///
    /// ```no_run
    /// use uast_natural_language::Catalog;
    ///
    /// let german = Catalog::seed_german();
    /// assert!(german.lexicon.iter().any(|entry| entry.headword == "Hund"));
    /// ```
    pub fn seed_german() -> Self {
        let de = "de";
        Self {
            languages: vec![language_record(de).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        de,
                        UPos::Det,
                        "der",
                        &[
                            ("der", &["Gender=Masc", "Number=Sing", "Case=Nom"]),
                            ("das", &["Gender=Neut", "Number=Sing", "Case=Nom"]),
                            ("das", &["Gender=Neut", "Number=Sing", "Case=Acc"]),
                            ("die", &["Gender=Fem", "Number=Sing", "Case=Acc,Nom"]),
                            ("den", &["Gender=Masc", "Number=Sing", "Case=Acc"]),
                            ("dem", &["Gender=Masc", "Number=Sing", "Case=Dat"]),
                            ("dem", &["Gender=Neut", "Number=Sing", "Case=Dat"]),
                            ("der", &["Gender=Fem", "Number=Sing", "Case=Dat"]),
                            (
                                "die",
                                &["Gender=Fem,Masc,Neut", "Number=Plur", "Case=Acc,Nom"],
                            ),
                            ("den", &["Gender=Fem,Masc,Neut", "Number=Plur", "Case=Dat"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Det,
                        "ein",
                        &[
                            (
                                "ein",
                                &["Case=Nom", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "einen",
                                &["Case=Acc", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "einem",
                                &["Case=Dat", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "ein",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Neut", "Number=Sing"],
                            ),
                            (
                                "einem",
                                &["Case=Dat", "Definite=Ind", "Gender=Neut", "Number=Sing"],
                            ),
                            (
                                "eine",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Fem", "Number=Sing"],
                            ),
                            (
                                "einer",
                                &["Case=Dat", "Definite=Ind", "Gender=Fem", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Noun,
                        "Kind",
                        &[
                            ("Kind", &["Gender=Neut", "Number=Sing", "Case=Acc,Dat,Nom"]),
                            ("Kinder", &["Gender=Neut", "Number=Plur", "Case=Acc,Nom"]),
                            ("Kindern", &["Gender=Neut", "Number=Plur", "Case=Dat"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Noun,
                        "Buch",
                        &[
                            ("Buch", &["Gender=Neut", "Number=Sing", "Case=Acc,Dat,Nom"]),
                            ("Bücher", &["Gender=Neut", "Number=Plur", "Case=Acc,Nom"]),
                            ("Büchern", &["Gender=Neut", "Number=Plur", "Case=Dat"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "geben",
                        &[
                            ("gebe", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("gibst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("gibt", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("geben", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("geben", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("gab", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("gaben", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("gib", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("geben", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("give"),
                ),
                {
                    let mut de_in = entry_in(de, UPos::Adp, "in", &[("in", &[])]);
                    de_in.concepts.push(seed_concept("in"));
                    de_in.concepts.push(seed_concept("into"));
                    de_in
                },
                concept(
                    entry_in(de, UPos::Adv, "wohin", &[("wohin", &["PronType=Int"])]),
                    seed_concept("whither"),
                ),
                concept(
                    intransitive(entry_in(
                        de,
                        UPos::Verb,
                        "gehen",
                        &[
                            ("gehe", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("gehst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("geht", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("gehen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("geht", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("ging", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("gingen", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("gehen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("go"),
                ),
                concept(
                    entry_in(de, UPos::Adp, "aus", &[("aus", &[])]),
                    seed_concept("from"),
                ),
                {
                    let mut ueber = entry_in(de, UPos::Adp, "über", &[("über", &[])]);
                    ueber.concepts.push(seed_concept("about"));
                    ueber.concepts.push(seed_concept("over"));
                    ueber
                },
                concept(
                    intransitive(entry_in(
                        de,
                        UPos::Verb,
                        "kommen",
                        &[
                            ("komme", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("kommst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("kommt", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("kommen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("kommt", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("kam", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("kamst", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("kamen", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("kommen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("come"),
                ),
                concept(
                    intransitive(entry_in(
                        de,
                        UPos::Verb,
                        "sprechen",
                        &[
                            ("spreche", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("sprichst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("spricht", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("sprechen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("sprecht", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("sprach", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("sprachst", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("sprachen", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("sprechen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("speak"),
                ),
                concept(
                    entry_in(de, UPos::Cconj, "und", &[("und", &[])]),
                    seed_concept("and"),
                ),
                concept(
                    entry_in(de, UPos::Cconj, "oder", &[("oder", &[])]),
                    seed_concept("or"),
                ),
                concept(
                    entry_in(de, UPos::Cconj, "aber", &[("aber", &[])]),
                    seed_concept("but"),
                ),
                concept(
                    entry_in(de, UPos::Adp, "ohne", &[("ohne", &[])]),
                    seed_concept("without"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "lesen",
                        &[
                            ("lese", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("liest", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("liest", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("lesen", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("lesen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("las", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("lasen", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("lies", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("gelesen", &["Tense=Past", "VerbForm=Part", "Voice=Pass"]),
                            ("gelesen", &["Tense=Past", "VerbForm=Part"]),
                            ("lesen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Noun,
                        "Hund",
                        &[
                            ("Hund", &["Gender=Masc", "Number=Sing", "Case=Acc,Dat,Nom"]),
                            ("Hunde", &["Gender=Masc", "Number=Plur", "Case=Acc,Nom"]),
                            ("Hunden", &["Gender=Masc", "Number=Plur", "Case=Dat"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Noun,
                        "Mann",
                        &[
                            ("Mann", &["Gender=Masc", "Number=Sing", "Case=Acc,Dat,Nom"]),
                            ("Männer", &["Gender=Masc", "Number=Plur", "Case=Acc,Nom"]),
                            ("Männern", &["Gender=Masc", "Number=Plur", "Case=Dat"]),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "sehen",
                        &[
                            ("sehe", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("siehst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("sieht", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("sehen", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("sehen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("sah", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("sahen", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("sieh", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("gesehen", &["Tense=Past", "VerbForm=Part", "Voice=Pass"]),
                            ("gesehen", &["Tense=Past", "VerbForm=Part"]),
                            ("sehen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Aux,
                        "können",
                        &[
                            ("kann", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("kannst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("kann", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("können", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("können", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("konnte", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("konnten", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Aux,
                        "müssen",
                        &[
                            ("muss", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("musst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("muss", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("müssen", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("müssen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("musste", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("musste", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("mussten", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("mussten", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("must_modal"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Aux,
                        "dürfen",
                        &[
                            ("darf", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("darfst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("darf", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("dürfen", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("dürfen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("durfte", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("durfte", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("durften", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("durften", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("may_modal"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Aux,
                        "würde",
                        &[
                            ("würde", &["Mood=Cnd", "Number=Sing", "Person=1"]),
                            ("würdest", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("würde", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("würden", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("würden", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                        ],
                    ),
                    seed_concept("would_aux"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Aux,
                        "werden",
                        &[
                            ("werde", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("wirst", &["Number=Sing", "Person=2", "Tense=Fut"]),
                            ("wird", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("werden", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("werden", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            (
                                "werde",
                                &["Number=Sing", "Person=1", "Tense=Pres", "Voice=Pass"],
                            ),
                            (
                                "wirst",
                                &["Number=Sing", "Person=2", "Tense=Pres", "Voice=Pass"],
                            ),
                            (
                                "wird",
                                &["Number=Sing", "Person=3", "Tense=Pres", "Voice=Pass"],
                            ),
                            (
                                "werden",
                                &["Number=Plur", "Person=1", "Tense=Pres", "Voice=Pass"],
                            ),
                            (
                                "werden",
                                &["Number=Plur", "Person=3", "Tense=Pres", "Voice=Pass"],
                            ),
                            (
                                "wurde",
                                &["Number=Sing", "Person=1", "Tense=Past", "Voice=Pass"],
                            ),
                            (
                                "wurdest",
                                &["Number=Sing", "Person=2", "Tense=Past", "Voice=Pass"],
                            ),
                            (
                                "wurde",
                                &["Number=Sing", "Person=3", "Tense=Past", "Voice=Pass"],
                            ),
                            (
                                "wurden",
                                &["Number=Plur", "Person=1", "Tense=Past", "Voice=Pass"],
                            ),
                            (
                                "wurden",
                                &["Number=Plur", "Person=3", "Tense=Past", "Voice=Pass"],
                            ),
                        ],
                    ),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "der",
                        &[
                            (
                                "der",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "PronType=Rel"],
                            ),
                            (
                                "den",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "PronType=Rel"],
                            ),
                            (
                                "dem",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "PronType=Rel"],
                            ),
                            (
                                "die",
                                &["Case=Acc,Nom", "Gender=Fem", "Number=Sing", "PronType=Rel"],
                            ),
                            (
                                "der",
                                &["Case=Dat", "Gender=Fem", "Number=Sing", "PronType=Rel"],
                            ),
                            (
                                "das",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "PronType=Rel"],
                            ),
                            (
                                "dem",
                                &["Case=Dat", "Gender=Neut", "Number=Sing", "PronType=Rel"],
                            ),
                            ("die", &["Case=Acc,Nom", "Number=Plur", "PronType=Rel"]),
                            ("denen", &["Case=Dat", "Number=Plur", "PronType=Rel"]),
                        ],
                    ),
                    seed_concept("rel_pron"),
                ),
                concept(
                    entry_in(de, UPos::Adp, "von", &[("von", &[])]),
                    seed_concept("by_agent"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "ich",
                        &[
                            ("ich", &["Case=Nom", "Number=Sing", "Person=1"]),
                            ("mich", &["Case=Acc", "Number=Sing", "Person=1"]),
                            ("mir", &["Case=Dat", "Number=Sing", "Person=1"]),
                        ],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "du",
                        &[
                            ("du", &["Case=Nom", "Number=Sing", "Person=2"]),
                            ("dich", &["Case=Acc", "Number=Sing", "Person=2"]),
                            ("dir", &["Case=Dat", "Number=Sing", "Person=2"]),
                        ],
                    ),
                    seed_concept("you_sg"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "er",
                        &[
                            (
                                "er",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "ihn",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "ihm",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("he"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "sie",
                        &[
                            (
                                "sie",
                                &["Case=Acc,Nom", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                            (
                                "ihr",
                                &["Case=Dat", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("she"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "wir",
                        &[
                            ("wir", &["Case=Nom", "Number=Plur", "Person=1"]),
                            ("uns", &["Case=Acc,Dat", "Number=Plur", "Person=1"]),
                        ],
                    ),
                    seed_concept("we"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "sie",
                        &[
                            ("sie", &["Case=Acc,Nom", "Number=Plur", "Person=3"]),
                            ("ihnen", &["Case=Dat", "Number=Plur", "Person=3"]),
                        ],
                    ),
                    seed_concept("they"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "sich",
                        &[
                            (
                                "mich",
                                &["Case=Acc", "Number=Sing", "Person=1", "Reflex=Yes"],
                            ),
                            (
                                "dich",
                                &["Case=Acc", "Number=Sing", "Person=2", "Reflex=Yes"],
                            ),
                            ("sich", &["Case=Acc", "Person=3", "Reflex=Yes"]),
                            ("sich", &["Case=Dat", "Person=3", "Reflex=Yes"]),
                            (
                                "uns",
                                &["Case=Acc", "Number=Plur", "Person=1", "Reflex=Yes"],
                            ),
                            (
                                "uns",
                                &["Case=Dat", "Number=Plur", "Person=1", "Reflex=Yes"],
                            ),
                        ],
                    ),
                    seed_concept("self"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "Sie",
                        &[
                            (
                                "Sie",
                                &["Case=Acc,Nom", "Number=Plur", "Person=3", "Polite=Form"],
                            ),
                            (
                                "Ihnen",
                                &["Case=Dat", "Number=Plur", "Person=3", "Polite=Form"],
                            ),
                        ],
                    ),
                    seed_concept("you_formal"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Det,
                        "mein",
                        &[
                            (
                                "mein",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "meinen",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "meinem",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "mein",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "meinem",
                                &["Case=Dat", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "meine",
                                &["Case=Acc,Nom", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "meiner",
                                &["Case=Dat", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            ("meine", &["Case=Acc,Nom", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
                // The words a hop into German needs for the sentence these
                // tests translate, so that a translation has somewhere to be
                // written: *Haus*, *groß* and the copula *sein*.
                concept(
                    entry_in(
                        de,
                        UPos::Noun,
                        "Haus",
                        &[
                            ("Haus", &["Gender=Neut", "Number=Sing", "Case=Acc,Dat,Nom"]),
                            ("Häuser", &["Gender=Neut", "Number=Plur", "Case=Acc,Nom"]),
                            ("Häusern", &["Gender=Neut", "Number=Plur", "Case=Dat"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Adj,
                        "groß",
                        &[
                            ("groß", &["Number=Sing"]),
                            ("größer", &["Degree=Cmp"]),
                            (
                                "größte",
                                &[
                                    "Case=Nom",
                                    "Definite=Def",
                                    "Degree=Sup",
                                    "Gender=Masc",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "größte",
                                &[
                                    "Case=Acc,Nom",
                                    "Definite=Def",
                                    "Degree=Sup",
                                    "Gender=Fem",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "größte",
                                &[
                                    "Case=Acc,Nom",
                                    "Definite=Def",
                                    "Degree=Sup",
                                    "Gender=Neut",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "größten",
                                &[
                                    "Case=Acc",
                                    "Definite=Def",
                                    "Degree=Sup",
                                    "Gender=Masc",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "größten",
                                &["Case=Dat", "Definite=Def", "Degree=Sup", "Number=Sing"],
                            ),
                            ("größten", &["Definite=Def", "Degree=Sup", "Number=Plur"]),
                            (
                                "größter",
                                &[
                                    "Case=Nom",
                                    "Definite=Ind",
                                    "Degree=Sup",
                                    "Gender=Masc",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "größten",
                                &[
                                    "Case=Acc",
                                    "Definite=Ind",
                                    "Degree=Sup",
                                    "Gender=Masc",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "größte",
                                &[
                                    "Case=Acc,Nom",
                                    "Definite=Ind",
                                    "Degree=Sup",
                                    "Gender=Fem",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "größtes",
                                &[
                                    "Case=Acc,Nom",
                                    "Definite=Ind",
                                    "Degree=Sup",
                                    "Gender=Neut",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "größte",
                                &["Case=Acc,Nom", "Definite=Ind", "Degree=Sup", "Number=Plur"],
                            ),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Aux,
                        "haben",
                        &[
                            ("habe", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("hast", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("hat", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("haben", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("haben", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("hatte", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("hattest", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("hatte", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("hatten", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("hatten", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("haben", &["VerbForm=Inf"]),
                        ],
                    ),
                    seed_concept("have_aux"),
                ),
                concept(
                    entry_in(de, UPos::Num, "zwei", &[("zwei", &[])]),
                    seed_concept("two"),
                ),
                concept(
                    entry_in(de, UPos::Num, "drei", &[("drei", &[])]),
                    seed_concept("three"),
                ),
                concept(
                    entry_in(de, UPos::Num, "vier", &[("vier", &[])]),
                    seed_concept("four"),
                ),
                concept(
                    entry_in(de, UPos::Num, "fünf", &[("fünf", &[])]),
                    seed_concept("five"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Aux,
                        "sein",
                        &[
                            ("bin", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("bist", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("ist", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("sind", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("sind", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("war", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("warst", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("war", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("waren", &["Number=Plur", "Person=1", "Tense=Past"]),
                            ("waren", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("wäre", &["Mood=Cnd", "Number=Sing", "Person=1"]),
                            ("wärst", &["Mood=Cnd", "Number=Sing", "Person=2"]),
                            ("wäre", &["Mood=Cnd", "Number=Sing", "Person=3"]),
                            ("wären", &["Mood=Cnd", "Number=Plur", "Person=1"]),
                            ("wären", &["Mood=Cnd", "Number=Plur", "Person=3"]),
                            ("sein", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(de, UPos::Part, "nicht", &[("nicht", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "wer",
                        &[
                            (
                                "wer",
                                &["Case=Nom", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                            (
                                "wen",
                                &["Case=Acc", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                            (
                                "wem",
                                &["Case=Dat", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                        ],
                    ),
                    seed_concept("who"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Pron,
                        "was",
                        &[(
                            "was",
                            &["Case=Acc,Nom", "Number=Sing", "Person=3", "PronType=Int"],
                        )],
                    ),
                    seed_concept("what"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "leiten",
                        &[
                            ("leite", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("leitest", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("leitet", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("leiten", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("leitet", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("leitete", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("leiteten", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("leiten", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("manage"),
                ),
                concept(
                    entry_in(de, UPos::Adv, "warum", &[("warum", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(de, UPos::Adv, "wo", &[("wo", &["PronType=Int"])]),
                    seed_concept("where"),
                ),
                concept(
                    entry_in(de, UPos::Adv, "wann", &[("wann", &["PronType=Int"])]),
                    seed_concept("when"),
                ),
                concept(
                    entry_in(de, UPos::Adv, "wie", &[("wie", &["PronType=Int"])]),
                    seed_concept("how"),
                ),
                concept(
                    entry_in(de, UPos::Adv, "mehr", &[("mehr", &["Degree=Cmp"])]),
                    seed_concept("more"),
                ),
                concept(
                    entry_in(de, UPos::Sconj, "weil", &[("weil", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(de, UPos::Sconj, "wenn", &[("wenn", &[])]),
                    seed_concept("when_sconj"),
                ),
                concept(
                    entry_in(de, UPos::Sconj, "falls", &[("falls", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(de, UPos::Sconj, "nachdem", &[("nachdem", &[])]),
                    seed_concept("after"),
                ),
                concept(
                    entry_in(de, UPos::Adp, "mit", &[("mit", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Verb,
                        "werden",
                        &[
                            ("wird", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("werden", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("werde", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("wurde", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("wurden", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("become"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "wollen",
                        &[
                            ("wollen", &["VerbForm=Inf"]),
                            ("will", &["Number=Sing", "Person=1,3", "Tense=Pres"]),
                            ("willst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("wollen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("wollt", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("wollte", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("wolltest", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("wollten", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("want"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "fürchten",
                        &[
                            ("fürchten", &["VerbForm=Inf"]),
                            ("fürchte", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("fürchtest", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("fürchtet", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("fürchten", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("fürchtete", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("fear"),
                ),
                concept(
                    intransitive(entry_in(
                        de,
                        UPos::Verb,
                        "lernen",
                        &[
                            ("lernen", &["VerbForm=Inf"]),
                            ("lerne", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("lernt", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("lernen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("lernte", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("learn"),
                ),
                concept(
                    intransitive(entry_in(
                        de,
                        UPos::Verb,
                        "lachen",
                        &[
                            ("lachen", &["VerbForm=Inf"]),
                            ("lache", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("lacht", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("lachen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("lachte", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("laugh"),
                ),
                concept(
                    entry_in(de, UPos::Sconj, "dass", &[("dass", &[])]),
                    seed_concept("that_sconj"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "haben",
                        &[
                            ("habe", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("hast", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("hat", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("haben", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("habt", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("hatte", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("hattest", &["Number=Sing", "Person=2", "Tense=Past"]),
                            ("hatten", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("hätte", &["Mood=Cnd", "Number=Sing", "Person=1,3"]),
                            ("hätten", &["Mood=Cnd", "Number=Plur", "Person=1,3"]),
                            ("haben", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("have"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "wissen",
                        &[
                            ("weiß", &["Number=Sing", "Person=1,3", "Tense=Pres"]),
                            ("weißt", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("wissen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("wisst", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("wusste", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("wussten", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("wissen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("know"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "denken",
                        &[
                            ("denke", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("denkst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("denkt", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("denken", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("dachte", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("dachten", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("denken", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("think"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "helfen",
                        &[
                            ("helfe", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("hilfst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("hilft", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("helfen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("helft", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("half", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("halfen", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("helfen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("help"),
                ),
                concept(
                    entry_in(de, UPos::Sconj, "ob", &[("ob", &[])]),
                    seed_concept("whether"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "fragen",
                        &[
                            ("frage", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("fragst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("fragt", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("fragen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("fragt", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("fragte", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("fragten", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("fragen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("ask"),
                ),
                concept(
                    transitive(entry_in(
                        de,
                        UPos::Verb,
                        "mögen",
                        &[
                            ("mag", &["Number=Sing", "Person=1,3", "Tense=Pres"]),
                            ("magst", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("mögen", &["Number=Plur", "Person=1,3", "Tense=Pres"]),
                            ("mögt", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("mochte", &["Number=Sing", "Person=1,3", "Tense=Past"]),
                            ("mochten", &["Number=Plur", "Person=1,3", "Tense=Past"]),
                            ("mögen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("like"),
                ),
                concept(
                    entry_in(de, UPos::Adv, "auch", &[("auch", &[])]),
                    seed_concept("also"),
                ),
                concept(
                    entry_in(de, UPos::Adp, "als", &[("als", &[])]),
                    seed_concept("than"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Det,
                        "dieser",
                        &[
                            (
                                "dieser",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "diesen",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "diesem",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "diese",
                                &["Case=Acc,Nom", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "dieser",
                                &["Case=Dat", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "dieses",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "diesem",
                                &["Case=Dat", "Gender=Neut", "Number=Sing", "PronType=Dem"],
                            ),
                            ("diese", &["Case=Acc,Nom", "Number=Plur", "PronType=Dem"]),
                            ("diesen", &["Case=Dat", "Number=Plur", "PronType=Dem"]),
                        ],
                    ),
                    seed_concept("this_det"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Det,
                        "jener",
                        &[
                            (
                                "jener",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "jenen",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "jenem",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "jene",
                                &["Case=Acc,Nom", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "jener",
                                &["Case=Dat", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "jenes",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "jenem",
                                &["Case=Dat", "Gender=Neut", "Number=Sing", "PronType=Dem"],
                            ),
                            ("jene", &["Case=Acc,Nom", "Number=Plur", "PronType=Dem"]),
                            ("jenen", &["Case=Dat", "Number=Plur", "PronType=Dem"]),
                        ],
                    ),
                    seed_concept("that_det"),
                ),
                concept(
                    entry_in(
                        de,
                        UPos::Det,
                        "sein",
                        &[
                            (
                                "sein",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "seinen",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "seinem",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "seine",
                                &["Case=Acc,Nom", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "seiner",
                                &["Case=Dat", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "sein",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "seinem",
                                &["Case=Dat", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            ("seine", &["Case=Acc,Nom", "Number=Plur", "Poss=Yes"]),
                            ("seinen", &["Case=Dat", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("his_det"),
                ),
                {
                    let mut ihr = entry_in(
                        de,
                        UPos::Det,
                        "ihr",
                        &[
                            (
                                "ihr",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "ihren",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "ihrem",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "ihre",
                                &["Case=Acc,Nom", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "ihrer",
                                &["Case=Dat", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "ihr",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "ihrem",
                                &["Case=Dat", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            ("ihre", &["Case=Acc,Nom", "Number=Plur", "Poss=Yes"]),
                            ("ihren", &["Case=Dat", "Number=Plur", "Poss=Yes"]),
                        ],
                    );
                    ihr.concepts.push(seed_concept("her_det"));
                    ihr.concepts.push(seed_concept("their_det"));
                    ihr
                },
                concept(
                    entry_in(
                        de,
                        UPos::Det,
                        "unser",
                        &[
                            (
                                "unser",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "unseren",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "unserem",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "unsere",
                                &["Case=Acc,Nom", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "unserer",
                                &["Case=Dat", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "unser",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "unserem",
                                &["Case=Dat", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            ("unsere", &["Case=Acc,Nom", "Number=Plur", "Poss=Yes"]),
                            ("unseren", &["Case=Dat", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("our_det"),
                ),
            ],
        }
    }

    /// The Korean seed, for one sentence: 아이가 책을 읽는다, *the child reads
    /// the book*, as the reader and the realizer meet it before the josa is
    /// joined back to its noun.
    ///
    /// Korean writes the particle a noun takes against the noun -- 아이 + 가 is
    /// 아이가, 책 + 을 is 책을 -- but the space that separates Korean words
    /// separates phrases, not morphemes, and nothing in the text tells a reader
    /// that ends a noun from the particle that follows it: 가 is a particle in
    /// 아이가 and a syllable in 가방 (*bag*), and 아가방 is not what 가방 is.
    /// This crate reads a token as one word, splits no morpheme off a spaced
    /// token, and its one morphological layer is Japanese's, whose lattice
    /// joins an unspaced run and does not split one. So the seed writes the
    /// sentence with each josa a word after its noun, which is where Korean
    /// writes it and the one place this crate's reader looks for it: 아이 가 책
    /// 을 읽는다. A reader that wrote the sentence as Korean spells it would
    /// need a Korean layer that split the josa off, and there is none here.
    ///
    /// Each particle is in the shape its noun takes, which the noun's last
    /// syllable decides: 아이 ends in 아, an open syllable with no final
    /// consonant, and takes 가; 책 ends in a closed syllable, with the final
    /// consonant ㄱ, and takes 을.
    ///
    /// ```text
    /// 아이 가 책 을 읽는다.   The child reads the book.
    /// ```
    ///
    /// The verb is 읽는다, *reads*: the stem 읽- and -는다, the ending a verb
    /// opens its plain present with in a written declarative, listed as a form
    /// of the headword 읽다. The full stop is written ., as Korean writes it,
    /// and is punctuation rather than a word.
    ///
    /// ```no_run
    /// use uast_natural_language::Catalog;
    ///
    /// let korean = Catalog::seed_korean();
    /// assert!(korean.lexicon.iter().any(|entry| entry.headword == "읽다"));
    /// ```
    pub fn seed_korean() -> Self {
        let ko = "ko";
        Self {
            languages: vec![language_record(ko).expect("a recorded language")],
            lexicon: vec![
                // The clause as the reader and the realizer meet it: a noun and
                // its josa are two words with the josa after its noun, which is
                // where Korean writes it. The two are set apart by a space so
                // that the spaced reader sees them; see the doc comment.
                concept(
                    entry_in(ko, UPos::Noun, "아이", &[("아이", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(ko, UPos::Noun, "책", &[("책", &[])]),
                    seed_concept("book"),
                ),
                entry_in(ko, UPos::Adp, "가", &[("가", &[])]),
                entry_in(ko, UPos::Adp, "이", &[("이", &[])]),
                entry_in(ko, UPos::Adp, "을", &[("을", &[])]),
                entry_in(ko, UPos::Adp, "를", &[("를", &[])]),
                entry_in(ko, UPos::Adp, "은", &[("은", &[])]),
                entry_in(ko, UPos::Adp, "는", &[("는", &[])]),
                entry_in(ko, UPos::Adp, "에", &[("에", &[])]),
                entry_in(ko, UPos::Adp, "에서", &[("에서", &[])]),
                entry_in(ko, UPos::Adp, "의", &[("의", &[])]),
                entry_in(ko, UPos::Adp, "와", &[("와", &[])]),
                entry_in(ko, UPos::Adp, "과", &[("과", &[])]),
                entry_in(ko, UPos::Adp, "로", &[("로", &[])]),
                entry_in(ko, UPos::Adp, "으로", &[("으로", &[])]),
                // 읽는다 is the plain present, so the form says what it is: a
                // form with no features would be the citation form, and the
                // realizer would write 읽다 for a sentence that says 읽는다.
                concept(
                    transitive(entry_in(
                        ko,
                        UPos::Verb,
                        "읽다",
                        &[("읽는다", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
                // The words a hop into Korean needs for the sentence these
                // tests translate: *house*, *big*, the copula 이다 and the
                // demonstrative 그, which Korean writes before its noun.
                concept(
                    entry_in(ko, UPos::Noun, "집", &[("집", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ko, UPos::Adj, "크다", &[("크다", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ko, UPos::Adj, "조용하다", &[("조용하다", &[])]),
                    seed_concept("quiet"),
                ),
                concept(
                    entry_in(ko, UPos::Verb, "이다", &[("이다", &[])]),
                    ConceptId::COPULA,
                ),
                entry_in(ko, UPos::Det, "그", &[("그", &["PronType=Dem"])]),
                concept(
                    entry_in(ko, UPos::Part, "안", &[("안", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ko, UPos::Adv, "왜", &[("왜", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    transitive(entry_in(
                        ko,
                        UPos::Verb,
                        "보다",
                        &[("본다", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(ko, UPos::Noun, "개", &[("개", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ko, UPos::Noun, "사람", &[("사람", &[])]),
                    seed_concept("man"),
                ),
                concept(
                    entry_in(ko, UPos::Noun, "고양이", &[("고양이", &[])]),
                    seed_concept("cat"),
                ),
                concept(
                    entry_in(
                        ko,
                        UPos::Pron,
                        "나",
                        &[("나", &["Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(ko, UPos::Adj, "작다", &[("작다", &[])]),
                    seed_concept("small"),
                ),
                concept(
                    entry_in(ko, UPos::Adj, "조용하다", &[("조용하다", &[])]),
                    seed_concept("quiet"),
                ),
            ],
        }
    }

    /// The Arabic seed, for one sentence: يقرأ الكتاب, *he reads the book*, as
    /// modern written Arabic writes it.
    ///
    /// Two words and a full stop. Arabic's verbal clause opens with its verb, so
    /// the verb comes first: يقرأ *yaqraʼu*, *reads*, third person masculine
    /// singular, agreeing with a subject it may leave unspoken, as it does here.
    /// الكتاب *al-kitāb* is *the book*: the definite article ال is written
    /// against its noun, not before it as a word, so it is one entry and there
    /// is no entry for *the*.
    ///
    /// **What the seed cannot yet say.** The full verbal clause is يقرأ الطفل
    /// الكتاب, *the child reads the book*, and this crate's reader refuses it:
    /// it reads a verb and the one noun phrase after it, and stops at the
    /// second. See `LanguageProfile::arabic` for both gaps. The seed lists all
    /// three words, so that the refusal is the clause's and not the lexicon's;
    /// what reads and writes is the verb and its object, *يقرأ الكتاب*, and a
    /// verb with nothing after it, *يقرأ*, the subject dropped.
    ///
    /// Nothing is marked. The case endings that would say the book is the object
    /// -- ـَ for the accusative, ـُ for the nominative of a subject -- are
    /// harakat, the short vowels modern written Arabic leaves out, so the text
    /// as written says the phrase is an object on no letter at all. That is why
    /// the reader's guess of `obj` happens, for this sentence, to be right:
    /// position alone is what tells a reader of unvocalized Arabic, and it is
    /// what the lexicon's valency records instead of a case.
    ///
    /// ```text
    /// يقرأ الكتاب.   He reads the book.
    /// ```
    ///
    /// Each word is the form the sentence uses, listed as a form of its own
    /// headword, with no features, because nothing in the text selects a form:
    /// يقرأ is listed under itself rather than under a stem, and الكتاب is
    /// listed with the article it takes. The full stop is written ., as Arabic
    /// writes it, and is punctuation rather than a word.
    ///
    /// ```no_run
    /// use uast_natural_language::Catalog;
    ///
    /// let arabic = Catalog::seed_arabic();
    /// assert!(
    ///     arabic
    ///         .lexicon
    ///         .iter()
    ///         .any(|entry| entry.headword == "الكتاب")
    /// );
    /// ```
    pub fn seed_arabic() -> Self {
        let ar = "ar";
        Self {
            languages: vec![language_record(ar).expect("a recorded language")],
            lexicon: vec![
                // The verb first, as the clause opens with it, and transitive
                // because الكتاب is what it reads.
                transitive(entry_in(ar, UPos::Verb, "يقرأ", &[("يقرأ", &[])])),
                // The subject of the full clause, يقرأ الطفل الكتاب, which the
                // verb-initial reader reads as the subject and the object after
                // it. ال is part of the noun.
                entry_in(ar, UPos::Noun, "الطفل", &[("الطفل", &[])]),
                // *The book*, one word, with its article.
                entry_in(ar, UPos::Noun, "الكتاب", &[("الكتاب", &[])]),
                // The words a hop into Arabic needs for the sentence these
                // tests translate: *house*, *big* and the copula *كان*. The
                // article is written against the noun, so the house is البيته
                // only when the table asks for it as one word.
                concept(
                    entry_in(ar, UPos::Noun, "بيت", &[("بيت", &["Number=Sing"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ar, UPos::Adj, "كبير", &[("كبير", &["Number=Sing"])]),
                    seed_concept("big"),
                ),
                // The copula as the hop's features ask for it: the source is
                // English's present *is*, and Arabic writes *يكون* for that.
                // The past form takes the number too, as Arabic's own does:
                // *كان* is the past singular, and a sentence it completes is
                // one that carries `Number=Sing` from its source.
                concept(
                    entry_in(
                        ar,
                        UPos::Verb,
                        "كان",
                        &[
                            ("كان", &["Number=Sing", "Tense=Past"]),
                            ("يكون", &["Number=Sing", "Person=3", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                // The article as a word of its own, which Arabic's prose writes
                // against its noun: it is listed so that a hop that carries the
                // source's article word for word has somewhere to put it.
                concept(
                    entry_in(
                        ar,
                        UPos::Det,
                        "ال",
                        &[
                            ("ال", &["Definite=Def", "Number=Sing"]),
                            ("ال", &["Definite=Def", "Number=Plur"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(ar, UPos::Part, "لا", &[("لا", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ar, UPos::Adv, "لماذا", &[("لماذا", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(ar, UPos::Sconj, "لأن", &[("لأن", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(ar, UPos::Sconj, "إذا", &[("إذا", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(ar, UPos::Adp, "مع", &[("مع", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    entry_in(ar, UPos::Noun, "كلب", &[("كلب", &["Number=Sing"])]),
                    seed_concept("dog"),
                ),
                concept(
                    transitive(entry_in(
                        ar,
                        UPos::Verb,
                        "يرى",
                        &[("يرى", &["Number=Sing", "Person=3", "Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(ar, UPos::Noun, "رجل", &[("رجل", &["Number=Sing"])]),
                    seed_concept("man"),
                ),
            ],
        }
    }

    /// The Russian seed, for one sentence: Книга большая, *the book is big*.
    ///
    /// Russian has no articles, so the sentence is two words and a full stop.
    /// Each word is listed in the form the sentence writes -- книга is the
    /// nominative singular, большая agrees with it in feminine, singular
    /// nominative -- because Russian marks a noun's number and case in an
    /// ending that is not one rule for every stem: the plural of книга is
    /// книги, of дом дома, of стол столы. The paradigm is the lexicon's; the
    /// profile states no suffix rule, and the realizer writes only a form the
    /// lexicon lists.
    ///
    /// ```no_run
    /// use uast_natural_language::Catalog;
    ///
    /// let russian = Catalog::seed_russian();
    /// assert!(russian.lexicon.iter().any(|entry| entry.headword == "книга"));
    /// ```
    pub fn seed_russian() -> Self {
        let ru = "ru";
        Self {
            languages: vec![language_record(ru).expect("a recorded language")],
            lexicon: vec![
                entry_in(ru, UPos::Noun, "общество", &[]),
                entry_in(ru, UPos::Adj, "ограниченной", &[]),
                entry_in(ru, UPos::Noun, "ответственностью", &[]),
                entry_in(ru, UPos::Noun, "экспертиза", &[]),
                // The sentence's own words.
                concept(
                    entry_in(
                        ru,
                        UPos::Noun,
                        "книга",
                        &[
                            (
                                "книга",
                                &["Animacy=Inan", "Gender=Fem", "Number=Sing", "Case=Nom"],
                            ),
                            (
                                "книгу",
                                &["Animacy=Inan", "Gender=Fem", "Number=Sing", "Case=Acc"],
                            ),
                            (
                                "книги",
                                &["Animacy=Inan", "Gender=Fem", "Number=Sing", "Case=Gen"],
                            ),
                            (
                                "книге",
                                &["Animacy=Inan", "Gender=Fem", "Number=Sing", "Case=Dat,Loc"],
                            ),
                            (
                                "книгой",
                                &["Animacy=Inan", "Gender=Fem", "Number=Sing", "Case=Ins"],
                            ),
                            (
                                "книги",
                                &["Animacy=Inan", "Gender=Fem", "Number=Plur", "Case=Acc,Nom"],
                            ),
                            (
                                "книг",
                                &["Animacy=Inan", "Gender=Fem", "Number=Plur", "Case=Gen"],
                            ),
                            (
                                "книгам",
                                &["Animacy=Inan", "Gender=Fem", "Number=Plur", "Case=Dat"],
                            ),
                            (
                                "книгами",
                                &["Animacy=Inan", "Gender=Fem", "Number=Plur", "Case=Ins"],
                            ),
                            (
                                "книгах",
                                &["Animacy=Inan", "Gender=Fem", "Number=Plur", "Case=Loc"],
                            ),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Adj,
                        "большой",
                        &[
                            ("большой", &["Gender=Masc", "Number=Sing", "Case=Nom"]),
                            (
                                "большой",
                                &["Animacy=Inan", "Gender=Masc", "Number=Sing", "Case=Acc"],
                            ),
                            (
                                "большого",
                                &["Animacy=Anim", "Gender=Masc", "Number=Sing", "Case=Acc"],
                            ),
                            ("большая", &["Gender=Fem", "Number=Sing", "Case=Nom"]),
                            ("большую", &["Gender=Fem", "Number=Sing", "Case=Acc"]),
                            ("большое", &["Gender=Neut", "Number=Sing", "Case=Acc,Nom"]),
                            ("большие", &["Number=Plur", "Case=Nom"]),
                            ("большие", &["Animacy=Inan", "Number=Plur", "Case=Acc"]),
                            ("больших", &["Animacy=Anim", "Number=Plur", "Case=Acc"]),
                            ("большого", &["Gender=Masc", "Number=Sing", "Case=Gen"]),
                            (
                                "большой",
                                &["Gender=Fem", "Number=Sing", "Case=Dat,Gen,Ins,Loc"],
                            ),
                            ("большому", &["Gender=Masc", "Number=Sing", "Case=Dat"]),
                            ("большом", &["Gender=Masc", "Number=Sing", "Case=Loc"]),
                            ("большим", &["Gender=Masc", "Number=Sing", "Case=Ins"]),
                            ("большим", &["Gender=Neut", "Number=Sing", "Case=Ins"]),
                            ("больших", &["Number=Plur", "Case=Gen,Loc"]),
                            ("большим", &["Number=Plur", "Case=Dat"]),
                            ("большими", &["Number=Plur", "Case=Ins"]),
                            ("больше", &["Degree=Cmp"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ru, UPos::Part, "не", &[("не", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                // The copula. Russian's present tense is the bare predicate,
                // with no word for *is*: a clause with a nominal predicate
                // needs no verb in the present tense, while past tense uses
                // gendered/plural `быть` (`был`/`была`/`было`/`были`).
                concept(
                    entry_in(
                        ru,
                        UPos::Aux,
                        "быть",
                        &[
                            ("был", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("была", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("было", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("были", &["Number=Plur", "Tense=Past"]),
                            ("буду", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("будешь", &["Number=Sing", "Person=2", "Tense=Fut"]),
                            ("будет", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("будем", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("будут", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("будь", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("быть", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ru, UPos::Aux, "бы", &[("бы", &["Mood=Cnd"])]),
                    seed_concept("cnd_part"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Det,
                        "мой",
                        &[
                            (
                                "мой",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "мой",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "моя",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "мою",
                                &["Case=Acc", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "моё",
                                &["Case=Nom", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "моё",
                                &["Case=Acc", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            ("мои", &["Case=Nom", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Aux,
                        "мочь",
                        &[
                            ("могу", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("можешь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("может", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("можем", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("могут", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("мог", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("могла", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("могло", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("могли", &["Number=Plur", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Aux,
                        "должен",
                        &[
                            ("должен", &["Gender=Masc", "Number=Sing", "Tense=Pres"]),
                            ("должна", &["Gender=Fem", "Number=Sing", "Tense=Pres"]),
                            ("должно", &["Gender=Neut", "Number=Sing", "Tense=Pres"]),
                            ("должны", &["Number=Plur", "Tense=Pres"]),
                        ],
                    ),
                    seed_concept("must_modal"),
                ),
                concept(
                    entry_in(ru, UPos::Aux, "можно", &[("можно", &["Tense=Pres"])]),
                    seed_concept("may_modal"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Aux,
                        "нельзя",
                        &[("нельзя", &["Polarity=Neg", "Tense=Pres"])],
                    ),
                    seed_concept("prohibit_modal"),
                ),
                concept(
                    entry_in(ru, UPos::Aux, "нужно", &[("нужно", &["Tense=Pres"])]),
                    seed_concept("need_modal"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Verb,
                        "стать",
                        &[
                            ("стал", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("стала", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("стало", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("стали", &["Number=Plur", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("become"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "хотеть",
                        &[
                            ("хотеть", &["VerbForm=Inf"]),
                            ("хочу", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("хочешь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("хочет", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("хотим", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("хотите", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("хотят", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("хотел", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("хотела", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("хотело", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("хотели", &["Number=Plur", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("want"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "бояться",
                        &[
                            ("бояться", &["VerbForm=Inf"]),
                            ("боюсь", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("боишься", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("боится", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("боимся", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("боятся", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("боялся", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("боялась", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("боялось", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("боялись", &["Number=Plur", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("fear"),
                ),
                concept(
                    intransitive(entry_in(
                        ru,
                        UPos::Verb,
                        "учиться",
                        &[
                            ("учиться", &["VerbForm=Inf"]),
                            ("учусь", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("учишься", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("учится", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("учимся", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("учатся", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("учился", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("училась", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("училось", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("учились", &["Number=Plur", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("learn"),
                ),
                concept(
                    intransitive(entry_in(
                        ru,
                        UPos::Verb,
                        "смеяться",
                        &[
                            ("смеяться", &["VerbForm=Inf"]),
                            ("смеюсь", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("смеёшься", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("смеётся", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("смеёмся", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("смеются", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("смеялся", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("смеялась", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("смеялось", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("смеялись", &["Number=Plur", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("laugh"),
                ),
                concept(
                    entry_in(ru, UPos::Sconj, "что", &[("что", &[])]),
                    seed_concept("that_sconj"),
                ),
                concept(
                    entry_in(ru, UPos::Adp, "у", &[("у", &[])]),
                    seed_concept("poss_adp"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "есть",
                        &[
                            ("есть", &["Tense=Pres"]),
                            ("нет", &["Polarity=Neg", "Tense=Pres"]),
                            ("был", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("была", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("было", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("были", &["Number=Plur", "Tense=Past"]),
                            ("будет", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("будут", &["Number=Plur", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("have"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "иметь",
                        &[("иметь", &["VerbForm=Inf"])],
                    )),
                    seed_concept("have"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "знать",
                        &[
                            ("знаю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("знаешь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("знает", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("знаем", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("знаете", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("знают", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("знал", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("знала", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("знало", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("знали", &["Number=Plur", "Tense=Past"]),
                            ("знать", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("know"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "думать",
                        &[
                            ("думаю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("думаешь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("думает", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("думаем", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("думаете", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("думают", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("думал", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("думала", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("думало", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("думали", &["Number=Plur", "Tense=Past"]),
                            ("думать", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("think"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "помогать",
                        &[
                            ("помогаю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("помогаешь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("помогает", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("помогаем", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("помогаете", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("помогают", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("помогал", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("помогала", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("помогало", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("помогали", &["Number=Plur", "Tense=Past"]),
                            ("помогать", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("help"),
                ),
                concept(
                    entry_in(ru, UPos::Sconj, "ли", &[("ли", &[])]),
                    seed_concept("whether"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "спрашивать",
                        &[
                            ("спрашиваю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("спрашиваешь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("спрашивает", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("спрашиваем", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("спрашиваете", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("спрашивают", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("спрашивал", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("спрашивала", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("спрашивало", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("спрашивали", &["Number=Plur", "Tense=Past"]),
                            ("спрашивать", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("ask"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "нравиться",
                        &[
                            ("нравлюсь", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("нравишься", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("нравится", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("нравимся", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("нравитесь", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("нравятся", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("нравился", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("нравилась", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("нравилось", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("нравились", &["Number=Plur", "Tense=Past"]),
                            ("нравиться", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("like"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "кто",
                        &[
                            (
                                "кто",
                                &[
                                    "Animacy=Anim",
                                    "Case=Nom",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                            (
                                "кого",
                                &[
                                    "Animacy=Anim",
                                    "Case=Acc,Gen",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                            (
                                "кому",
                                &[
                                    "Animacy=Anim",
                                    "Case=Dat",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                            (
                                "кем",
                                &[
                                    "Animacy=Anim",
                                    "Case=Ins",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                            (
                                "ком",
                                &[
                                    "Animacy=Anim",
                                    "Case=Loc",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                        ],
                    ),
                    seed_concept("who"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "что",
                        &[
                            (
                                "что",
                                &[
                                    "Animacy=Inan",
                                    "Case=Acc,Nom",
                                    "Gender=Neut",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                            (
                                "чего",
                                &[
                                    "Animacy=Inan",
                                    "Case=Gen",
                                    "Gender=Neut",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                            (
                                "чему",
                                &[
                                    "Animacy=Inan",
                                    "Case=Dat",
                                    "Gender=Neut",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                            (
                                "чем",
                                &[
                                    "Animacy=Inan",
                                    "Case=Ins",
                                    "Gender=Neut",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                            (
                                "чём",
                                &[
                                    "Animacy=Inan",
                                    "Case=Loc",
                                    "Gender=Neut",
                                    "Number=Sing",
                                    "Person=3",
                                    "PronType=Int",
                                ],
                            ),
                        ],
                    ),
                    seed_concept("what"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "управлять",
                        &[
                            ("управляю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("управляешь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("управляет", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("управляем", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("управляете", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("управляют", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("управлял", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("управляла", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("управляло", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("управляли", &["Number=Plur", "Tense=Past"]),
                            ("управлять", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("manage"),
                ),
                // The words a hop into Russian needs, so that a translation
                // has somewhere to be written: *dog*, *house* and the verb
                // *to see*.
                concept(
                    entry_in(
                        ru,
                        UPos::Noun,
                        "собака",
                        &[
                            (
                                "собака",
                                &["Animacy=Anim", "Gender=Fem", "Number=Sing", "Case=Nom"],
                            ),
                            (
                                "собаку",
                                &["Animacy=Anim", "Gender=Fem", "Number=Sing", "Case=Acc"],
                            ),
                            (
                                "собаки",
                                &["Animacy=Anim", "Gender=Fem", "Number=Sing", "Case=Gen"],
                            ),
                            (
                                "собаке",
                                &["Animacy=Anim", "Gender=Fem", "Number=Sing", "Case=Dat,Loc"],
                            ),
                            (
                                "собакой",
                                &["Animacy=Anim", "Gender=Fem", "Number=Sing", "Case=Ins"],
                            ),
                            (
                                "собаки",
                                &["Animacy=Anim", "Gender=Fem", "Number=Plur", "Case=Nom"],
                            ),
                            (
                                "собак",
                                &["Animacy=Anim", "Gender=Fem", "Number=Plur", "Case=Acc,Gen"],
                            ),
                            (
                                "собакам",
                                &["Animacy=Anim", "Gender=Fem", "Number=Plur", "Case=Dat"],
                            ),
                            (
                                "собаками",
                                &["Animacy=Anim", "Gender=Fem", "Number=Plur", "Case=Ins"],
                            ),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Noun,
                        "дом",
                        &[
                            (
                                "дом",
                                &["Animacy=Inan", "Gender=Masc", "Number=Sing", "Case=Nom"],
                            ),
                            (
                                "дом",
                                &["Animacy=Inan", "Gender=Masc", "Number=Sing", "Case=Acc"],
                            ),
                            (
                                "дома",
                                &["Animacy=Inan", "Gender=Masc", "Number=Sing", "Case=Gen"],
                            ),
                            (
                                "дому",
                                &["Animacy=Inan", "Gender=Masc", "Number=Sing", "Case=Dat"],
                            ),
                            (
                                "домом",
                                &["Animacy=Inan", "Gender=Masc", "Number=Sing", "Case=Ins"],
                            ),
                            (
                                "доме",
                                &["Animacy=Inan", "Gender=Masc", "Number=Sing", "Case=Loc"],
                            ),
                            (
                                "дома",
                                &["Animacy=Inan", "Gender=Masc", "Number=Plur", "Case=Acc,Nom"],
                            ),
                            (
                                "домов",
                                &["Animacy=Inan", "Gender=Masc", "Number=Plur", "Case=Gen"],
                            ),
                            (
                                "домам",
                                &["Animacy=Inan", "Gender=Masc", "Number=Plur", "Case=Dat"],
                            ),
                            (
                                "домами",
                                &["Animacy=Inan", "Gender=Masc", "Number=Plur", "Case=Ins"],
                            ),
                            (
                                "домах",
                                &["Animacy=Inan", "Gender=Masc", "Number=Plur", "Case=Loc"],
                            ),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "видеть",
                        &[
                            ("вижу", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("видишь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("видит", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("видим", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("видят", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("видел", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("видела", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("видело", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("видели", &["Number=Plur", "Tense=Past"]),
                            (
                                "увидел",
                                &["Aspect=Perf", "Gender=Masc", "Number=Sing", "Tense=Past"],
                            ),
                            (
                                "увидела",
                                &["Aspect=Perf", "Gender=Fem", "Number=Sing", "Tense=Past"],
                            ),
                            (
                                "увидело",
                                &["Aspect=Perf", "Gender=Neut", "Number=Sing", "Tense=Past"],
                            ),
                            ("увидели", &["Aspect=Perf", "Number=Plur", "Tense=Past"]),
                            ("видь", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            (
                                "видится",
                                &["Number=Sing", "Person=3", "Tense=Pres", "Voice=Pass"],
                            ),
                            (
                                "видятся",
                                &["Number=Plur", "Person=3", "Tense=Pres", "Voice=Pass"],
                            ),
                            (
                                "виделся",
                                &["Gender=Masc", "Number=Sing", "Tense=Past", "Voice=Pass"],
                            ),
                            (
                                "виделась",
                                &["Gender=Fem", "Number=Sing", "Tense=Past", "Voice=Pass"],
                            ),
                            (
                                "виделось",
                                &["Gender=Neut", "Number=Sing", "Tense=Past", "Voice=Pass"],
                            ),
                            ("виделись", &["Number=Plur", "Tense=Past", "Voice=Pass"]),
                            ("видеть", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Noun,
                        "человек",
                        &[
                            (
                                "человек",
                                &["Animacy=Anim", "Gender=Masc", "Number=Sing", "Case=Nom"],
                            ),
                            (
                                "человека",
                                &["Animacy=Anim", "Gender=Masc", "Number=Sing", "Case=Acc,Gen"],
                            ),
                            (
                                "человеку",
                                &["Animacy=Anim", "Gender=Masc", "Number=Sing", "Case=Dat"],
                            ),
                            (
                                "человеком",
                                &["Animacy=Anim", "Gender=Masc", "Number=Sing", "Case=Ins"],
                            ),
                            (
                                "человеке",
                                &["Animacy=Anim", "Gender=Masc", "Number=Sing", "Case=Loc"],
                            ),
                            (
                                "люди",
                                &["Animacy=Anim", "Gender=Masc", "Number=Plur", "Case=Nom"],
                            ),
                            (
                                "людей",
                                &["Animacy=Anim", "Gender=Masc", "Number=Plur", "Case=Acc,Gen"],
                            ),
                            (
                                "людям",
                                &["Animacy=Anim", "Gender=Masc", "Number=Plur", "Case=Dat"],
                            ),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Noun,
                        "кот",
                        &[
                            (
                                "кот",
                                &["Animacy=Anim", "Gender=Masc", "Number=Sing", "Case=Nom"],
                            ),
                            (
                                "кота",
                                &["Animacy=Anim", "Gender=Masc", "Number=Sing", "Case=Acc,Gen"],
                            ),
                            (
                                "котом",
                                &["Animacy=Anim", "Gender=Masc", "Number=Sing", "Case=Ins"],
                            ),
                        ],
                    ),
                    seed_concept("cat"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "читать",
                        &[
                            ("читаю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("читаешь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("читает", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("читаем", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("читают", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("читал", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("читала", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("читало", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("читали", &["Number=Plur", "Tense=Past"]),
                            (
                                "прочитал",
                                &["Aspect=Perf", "Gender=Masc", "Number=Sing", "Tense=Past"],
                            ),
                            (
                                "прочитала",
                                &["Aspect=Perf", "Gender=Fem", "Number=Sing", "Tense=Past"],
                            ),
                            (
                                "прочитало",
                                &["Aspect=Perf", "Gender=Neut", "Number=Sing", "Tense=Past"],
                            ),
                            ("прочитали", &["Aspect=Perf", "Number=Plur", "Tense=Past"]),
                            ("читай", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            (
                                "читается",
                                &["Number=Sing", "Person=3", "Tense=Pres", "Voice=Pass"],
                            ),
                            (
                                "читаются",
                                &["Number=Plur", "Person=3", "Tense=Pres", "Voice=Pass"],
                            ),
                            (
                                "читался",
                                &["Gender=Masc", "Number=Sing", "Tense=Past", "Voice=Pass"],
                            ),
                            (
                                "читалась",
                                &["Gender=Fem", "Number=Sing", "Tense=Past", "Voice=Pass"],
                            ),
                            (
                                "читалось",
                                &["Gender=Neut", "Number=Sing", "Tense=Past", "Voice=Pass"],
                            ),
                            ("читались", &["Number=Plur", "Tense=Past", "Voice=Pass"]),
                            ("читать", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "который",
                        &[
                            (
                                "который",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "PronType=Rel"],
                            ),
                            (
                                "который",
                                &[
                                    "Animacy=Inan",
                                    "Case=Acc",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "PronType=Rel",
                                ],
                            ),
                            (
                                "которого",
                                &[
                                    "Animacy=Anim",
                                    "Case=Acc,Gen",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "PronType=Rel",
                                ],
                            ),
                            (
                                "которая",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "PronType=Rel"],
                            ),
                            (
                                "которую",
                                &["Case=Acc", "Gender=Fem", "Number=Sing", "PronType=Rel"],
                            ),
                            (
                                "которое",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "PronType=Rel"],
                            ),
                            ("которые", &["Case=Nom", "Number=Plur", "PronType=Rel"]),
                            (
                                "которые",
                                &["Animacy=Inan", "Case=Acc", "Number=Plur", "PronType=Rel"],
                            ),
                            (
                                "которых",
                                &[
                                    "Animacy=Anim",
                                    "Case=Acc,Gen",
                                    "Number=Plur",
                                    "PronType=Rel",
                                ],
                            ),
                        ],
                    ),
                    seed_concept("rel_pron"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "я",
                        &[
                            ("я", &["Case=Nom", "Number=Sing", "Person=1"]),
                            ("меня", &["Case=Acc,Gen", "Number=Sing", "Person=1"]),
                            ("мне", &["Case=Dat,Loc", "Number=Sing", "Person=1"]),
                            ("мной", &["Case=Ins", "Number=Sing", "Person=1"]),
                        ],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "ты",
                        &[
                            ("ты", &["Case=Nom", "Number=Sing", "Person=2"]),
                            ("тебя", &["Case=Acc,Gen", "Number=Sing", "Person=2"]),
                            ("тебе", &["Case=Dat,Loc", "Number=Sing", "Person=2"]),
                            ("тобой", &["Case=Ins", "Number=Sing", "Person=2"]),
                        ],
                    ),
                    seed_concept("you_sg"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "он",
                        &[
                            (
                                "он",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "его",
                                &["Case=Acc,Gen", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "ему",
                                &["Case=Dat", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "им",
                                &["Case=Ins", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "него",
                                &[
                                    "Case=Acc,Gen",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                    "PrepCase=Pre",
                                ],
                            ),
                            (
                                "нему",
                                &[
                                    "Case=Dat",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                    "PrepCase=Pre",
                                ],
                            ),
                            (
                                "ним",
                                &[
                                    "Case=Ins",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Person=3",
                                    "PrepCase=Pre",
                                ],
                            ),
                        ],
                    ),
                    seed_concept("he"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "она",
                        &[
                            (
                                "она",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                            (
                                "её",
                                &["Case=Acc,Gen", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                            (
                                "ей",
                                &["Case=Dat,Ins", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                            (
                                "неё",
                                &[
                                    "Case=Acc,Gen",
                                    "Gender=Fem",
                                    "Number=Sing",
                                    "Person=3",
                                    "PrepCase=Pre",
                                ],
                            ),
                            (
                                "ней",
                                &[
                                    "Case=Dat,Ins,Loc",
                                    "Gender=Fem",
                                    "Number=Sing",
                                    "Person=3",
                                    "PrepCase=Pre",
                                ],
                            ),
                        ],
                    ),
                    seed_concept("she"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "мы",
                        &[
                            ("мы", &["Case=Nom", "Number=Plur", "Person=1"]),
                            ("нас", &["Case=Acc,Gen,Loc", "Number=Plur", "Person=1"]),
                            ("нам", &["Case=Dat", "Number=Plur", "Person=1"]),
                            ("нами", &["Case=Ins", "Number=Plur", "Person=1"]),
                        ],
                    ),
                    seed_concept("we"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "они",
                        &[
                            ("они", &["Case=Nom", "Number=Plur", "Person=3"]),
                            ("их", &["Case=Acc,Gen,Loc", "Number=Plur", "Person=3"]),
                            ("им", &["Case=Dat", "Number=Plur", "Person=3"]),
                            ("ими", &["Case=Ins", "Number=Plur", "Person=3"]),
                            (
                                "них",
                                &[
                                    "Case=Acc,Gen,Loc",
                                    "Number=Plur",
                                    "Person=3",
                                    "PrepCase=Pre",
                                ],
                            ),
                            (
                                "ним",
                                &["Case=Dat", "Number=Plur", "Person=3", "PrepCase=Pre"],
                            ),
                            (
                                "ними",
                                &["Case=Ins", "Number=Plur", "Person=3", "PrepCase=Pre"],
                            ),
                        ],
                    ),
                    seed_concept("they"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Pron,
                        "себя",
                        &[
                            ("себя", &["Case=Acc", "Reflex=Yes"]),
                            ("себя", &["Case=Gen", "Reflex=Yes"]),
                            ("себе", &["Case=Dat", "Reflex=Yes"]),
                            ("себе", &["Case=Loc", "Reflex=Yes"]),
                            ("собой", &["Case=Ins", "Reflex=Yes"]),
                        ],
                    ),
                    seed_concept("self"),
                ),
                concept(
                    entry_in(ru, UPos::Adv, "почему", &[("почему", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(ru, UPos::Adv, "где", &[("где", &["PronType=Int"])]),
                    seed_concept("where"),
                ),
                concept(
                    entry_in(ru, UPos::Adv, "когда", &[("когда", &["PronType=Int"])]),
                    seed_concept("when"),
                ),
                concept(
                    entry_in(ru, UPos::Adv, "как", &[("как", &["PronType=Int"])]),
                    seed_concept("how"),
                ),
                concept(
                    entry_in(ru, UPos::Adv, "более", &[("более", &["Degree=Cmp"])]),
                    seed_concept("more"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Adv,
                        "самый",
                        &[
                            (
                                "самый",
                                &["Case=Nom", "Degree=Sup", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "самый",
                                &[
                                    "Animacy=Inan",
                                    "Case=Acc",
                                    "Degree=Sup",
                                    "Gender=Masc",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "самого",
                                &[
                                    "Animacy=Anim",
                                    "Case=Acc",
                                    "Degree=Sup",
                                    "Gender=Masc",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "самая",
                                &["Case=Nom", "Degree=Sup", "Gender=Fem", "Number=Sing"],
                            ),
                            (
                                "самую",
                                &["Case=Acc", "Degree=Sup", "Gender=Fem", "Number=Sing"],
                            ),
                            (
                                "самое",
                                &["Case=Acc,Nom", "Degree=Sup", "Gender=Neut", "Number=Sing"],
                            ),
                            ("самые", &["Case=Nom", "Degree=Sup", "Number=Plur"]),
                            (
                                "самые",
                                &["Animacy=Inan", "Case=Acc", "Degree=Sup", "Number=Plur"],
                            ),
                            (
                                "самых",
                                &["Animacy=Anim", "Case=Acc", "Degree=Sup", "Number=Plur"],
                            ),
                            ("самых", &["Case=Gen,Loc", "Degree=Sup", "Number=Plur"]),
                            (
                                "самого",
                                &["Case=Gen", "Degree=Sup", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "самой",
                                &[
                                    "Case=Dat,Gen,Ins,Loc",
                                    "Degree=Sup",
                                    "Gender=Fem",
                                    "Number=Sing",
                                ],
                            ),
                            (
                                "самому",
                                &["Case=Dat", "Degree=Sup", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "самом",
                                &["Case=Loc", "Degree=Sup", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "самым",
                                &["Case=Ins", "Degree=Sup", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "самым",
                                &["Case=Ins", "Degree=Sup", "Gender=Neut", "Number=Sing"],
                            ),
                            ("самых", &["Case=Gen,Loc", "Degree=Sup", "Number=Plur"]),
                            ("самым", &["Case=Dat", "Degree=Sup", "Number=Plur"]),
                            ("самыми", &["Case=Ins", "Degree=Sup", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("most"),
                ),
                concept(
                    entry_in(ru, UPos::Sconj, "ибо", &[("ибо", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(ru, UPos::Sconj, "когда", &[("когда", &[])]),
                    seed_concept("when_sconj"),
                ),
                concept(
                    entry_in(ru, UPos::Sconj, "если", &[("если", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(ru, UPos::Adv, "тоже", &[("тоже", &[])]),
                    seed_concept("also"),
                ),
                concept(
                    entry_in(ru, UPos::Adp, "с", &[("с", &[])]),
                    seed_concept("with"),
                ),
                {
                    let mut ru_v = entry_in(ru, UPos::Adp, "в", &[("в", &[])]);
                    ru_v.concepts.push(seed_concept("in"));
                    ru_v.concepts.push(seed_concept("into"));
                    ru_v
                },
                concept(
                    entry_in(ru, UPos::Adv, "куда", &[("куда", &["PronType=Int"])]),
                    seed_concept("whither"),
                ),
                concept(
                    intransitive(entry_in(
                        ru,
                        UPos::Verb,
                        "идти",
                        &[
                            ("иду", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("идёшь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("идёт", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("идём", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("идёте", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("идут", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("шёл", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("шла", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("шло", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("шли", &["Number=Plur", "Tense=Past"]),
                            ("идти", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("go"),
                ),
                concept(
                    entry_in(ru, UPos::Adp, "из", &[("из", &[])]),
                    seed_concept("from"),
                ),
                concept(
                    entry_in(ru, UPos::Adp, "о", &[("о", &[])]),
                    seed_concept("about"),
                ),
                concept(
                    intransitive(entry_in(
                        ru,
                        UPos::Verb,
                        "приходить",
                        &[
                            ("прихожу", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("приходишь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("приходит", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("приходим", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("приходите", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("приходят", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("приходил", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("приходила", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("приходило", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("приходили", &["Number=Plur", "Tense=Past"]),
                            ("приходить", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("come"),
                ),
                concept(
                    intransitive(entry_in(
                        ru,
                        UPos::Verb,
                        "говорить",
                        &[
                            ("говорю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("говоришь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("говорит", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("говорим", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("говорите", &["Number=Plur", "Person=2", "Tense=Pres"]),
                            ("говорят", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("говорил", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("говорила", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("говорило", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("говорили", &["Number=Plur", "Tense=Past"]),
                            ("говорить", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("speak"),
                ),
                concept(
                    entry_in(ru, UPos::Cconj, "и", &[("и", &[])]),
                    seed_concept("and"),
                ),
                concept(
                    entry_in(ru, UPos::Cconj, "или", &[("или", &[])]),
                    seed_concept("or"),
                ),
                concept(
                    entry_in(ru, UPos::Cconj, "но", &[("но", &[])]),
                    seed_concept("but"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Num,
                        "два",
                        &[
                            ("два", &["Case=Nom", "Gender=Masc"]),
                            ("два", &["Case=Nom", "Gender=Neut"]),
                            ("две", &["Case=Nom", "Gender=Fem"]),
                            ("два", &["Animacy=Inan", "Case=Acc", "Gender=Masc"]),
                            ("два", &["Animacy=Inan", "Case=Acc", "Gender=Neut"]),
                            ("две", &["Animacy=Inan", "Case=Acc", "Gender=Fem"]),
                            ("двух", &["Animacy=Anim", "Case=Acc"]),
                            ("двух", &["Case=Gen,Loc"]),
                            ("двум", &["Case=Dat"]),
                            ("двумя", &["Case=Ins"]),
                        ],
                    ),
                    seed_concept("two"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Num,
                        "три",
                        &[
                            ("три", &["Case=Nom"]),
                            ("три", &["Animacy=Inan", "Case=Acc"]),
                            ("трёх", &["Animacy=Anim", "Case=Acc"]),
                            ("трёх", &["Case=Gen,Loc"]),
                            ("трём", &["Case=Dat"]),
                            ("тремя", &["Case=Ins"]),
                        ],
                    ),
                    seed_concept("three"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Num,
                        "четыре",
                        &[
                            ("четыре", &["Case=Nom"]),
                            ("четыре", &["Animacy=Inan", "Case=Acc"]),
                            ("четырёх", &["Animacy=Anim", "Case=Acc"]),
                            ("четырёх", &["Case=Gen,Loc"]),
                            ("четырём", &["Case=Dat"]),
                            ("четырьмя", &["Case=Ins"]),
                        ],
                    ),
                    seed_concept("four"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Num,
                        "пять",
                        &[
                            ("пять", &["Case=Acc,Nom"]),
                            ("пяти", &["Case=Dat,Gen,Loc"]),
                            ("пятью", &["Case=Ins"]),
                        ],
                    ),
                    seed_concept("five"),
                ),
                concept(
                    entry_in(ru, UPos::Adp, "на", &[("на", &[])]),
                    seed_concept("on"),
                ),
                concept(
                    entry_in(ru, UPos::Adp, "без", &[("без", &[])]),
                    seed_concept("without"),
                ),
                concept(
                    entry_in(ru, UPos::Adp, "к", &[("к", &[])]),
                    seed_concept("to"),
                ),
                concept(
                    transitive(entry_in(
                        ru,
                        UPos::Verb,
                        "давать",
                        &[
                            ("даю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("даёшь", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("даёт", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("даём", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("дают", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("дал", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("дала", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("дали", &["Number=Plur", "Tense=Past"]),
                            ("дай", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("давать", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("give"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Noun,
                        "ребёнок",
                        &[
                            (
                                "ребёнок",
                                &["Animacy=Anim", "Case=Nom", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "ребёнка",
                                &["Animacy=Anim", "Case=Acc,Gen", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "ребёнку",
                                &["Animacy=Anim", "Case=Dat", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "ребёнком",
                                &["Animacy=Anim", "Case=Ins", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "ребёнке",
                                &["Animacy=Anim", "Case=Loc", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "дети",
                                &["Animacy=Anim", "Case=Nom", "Gender=Masc", "Number=Plur"],
                            ),
                            (
                                "детей",
                                &["Animacy=Anim", "Case=Acc,Gen", "Gender=Masc", "Number=Plur"],
                            ),
                            (
                                "детям",
                                &["Animacy=Anim", "Case=Dat", "Gender=Masc", "Number=Plur"],
                            ),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Det,
                        "этот",
                        &[
                            (
                                "этот",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "этот",
                                &[
                                    "Animacy=Inan",
                                    "Case=Acc",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "PronType=Dem",
                                ],
                            ),
                            (
                                "этого",
                                &[
                                    "Animacy=Anim",
                                    "Case=Acc",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "PronType=Dem",
                                ],
                            ),
                            (
                                "этого",
                                &["Case=Gen", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "эта",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "эту",
                                &["Case=Acc", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "этой",
                                &["Case=Gen", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "это",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "PronType=Dem"],
                            ),
                            ("эти", &["Case=Nom", "Number=Plur", "PronType=Dem"]),
                            (
                                "эти",
                                &["Animacy=Inan", "Case=Acc", "Number=Plur", "PronType=Dem"],
                            ),
                            (
                                "этих",
                                &["Animacy=Anim", "Case=Acc", "Number=Plur", "PronType=Dem"],
                            ),
                            ("этих", &["Case=Gen", "Number=Plur", "PronType=Dem"]),
                        ],
                    ),
                    seed_concept("this_det"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Det,
                        "тот",
                        &[
                            (
                                "тот",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "тот",
                                &[
                                    "Animacy=Inan",
                                    "Case=Acc",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "PronType=Dem",
                                ],
                            ),
                            (
                                "того",
                                &[
                                    "Animacy=Anim",
                                    "Case=Acc",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "PronType=Dem",
                                ],
                            ),
                            (
                                "того",
                                &["Case=Gen", "Gender=Masc", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "та",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "ту",
                                &["Case=Acc", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "той",
                                &["Case=Gen", "Gender=Fem", "Number=Sing", "PronType=Dem"],
                            ),
                            (
                                "то",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "PronType=Dem"],
                            ),
                            ("те", &["Case=Nom", "Number=Plur", "PronType=Dem"]),
                            (
                                "те",
                                &["Animacy=Inan", "Case=Acc", "Number=Plur", "PronType=Dem"],
                            ),
                            (
                                "тех",
                                &["Animacy=Anim", "Case=Acc", "Number=Plur", "PronType=Dem"],
                            ),
                            ("тех", &["Case=Gen", "Number=Plur", "PronType=Dem"]),
                        ],
                    ),
                    seed_concept("that_det"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Det,
                        "его",
                        &[(
                            "его",
                            &[
                                "Case=Acc,Dat,Gen,Ins,Loc,Nom",
                                "Gender=Fem,Masc,Neut",
                                "Number=Plur,Sing",
                                "Poss=Yes",
                            ],
                        )],
                    ),
                    seed_concept("his_det"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Det,
                        "её",
                        &[(
                            "её",
                            &[
                                "Case=Acc,Dat,Gen,Ins,Loc,Nom",
                                "Gender=Fem,Masc,Neut",
                                "Number=Plur,Sing",
                                "Poss=Yes",
                            ],
                        )],
                    ),
                    seed_concept("her_det"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Det,
                        "наш",
                        &[
                            (
                                "наш",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "наш",
                                &[
                                    "Animacy=Inan",
                                    "Case=Acc",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Poss=Yes",
                                ],
                            ),
                            (
                                "нашего",
                                &[
                                    "Animacy=Anim",
                                    "Case=Acc",
                                    "Gender=Masc",
                                    "Number=Sing",
                                    "Poss=Yes",
                                ],
                            ),
                            (
                                "нашего",
                                &["Case=Gen", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "наша",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "нашу",
                                &["Case=Acc", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "нашей",
                                &["Case=Gen", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "наше",
                                &["Case=Acc,Nom", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            ("наши", &["Case=Nom", "Number=Plur", "Poss=Yes"]),
                            (
                                "наши",
                                &["Animacy=Inan", "Case=Acc", "Number=Plur", "Poss=Yes"],
                            ),
                            (
                                "наших",
                                &["Animacy=Anim", "Case=Acc", "Number=Plur", "Poss=Yes"],
                            ),
                            ("наших", &["Case=Gen", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("our_det"),
                ),
                concept(
                    entry_in(
                        ru,
                        UPos::Det,
                        "их",
                        &[(
                            "их",
                            &[
                                "Case=Acc,Dat,Gen,Ins,Loc,Nom",
                                "Gender=Fem,Masc,Neut",
                                "Number=Plur,Sing",
                                "Poss=Yes",
                            ],
                        )],
                    ),
                    seed_concept("their_det"),
                ),
            ],
        }
    }
}

impl Catalog {
    /// The Portuguese seed catalog.
    pub fn seed_portuguese() -> Self {
        let pt = "pt";
        Self {
            languages: vec![language_record(pt).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        pt,
                        UPos::Det,
                        "um",
                        &[
                            ("um", &["Definite=Ind", "Gender=Masc", "Number=Sing"]),
                            ("uma", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Det,
                        "o",
                        &[
                            ("o", &["Gender=Masc", "Number=Sing"]),
                            ("a", &["Gender=Fem", "Number=Sing"]),
                            ("os", &["Gender=Masc", "Number=Plur"]),
                            ("as", &["Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Aux,
                        "ser",
                        &[
                            ("é", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("são", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("era", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("eram", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("será", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("serão", &["Number=Plur", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Det,
                        "meu",
                        &[
                            ("meu", &["Gender=Masc", "Number=Sing", "Poss=Yes"]),
                            ("minha", &["Gender=Fem", "Number=Sing", "Poss=Yes"]),
                            ("meus", &["Gender=Masc", "Number=Plur", "Poss=Yes"]),
                            ("minhas", &["Gender=Fem", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
                concept(
                    entry_in(pt, UPos::Part, "não", &[("não", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Aux,
                        "poder",
                        &[
                            ("posso", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("pode", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("podem", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("podia", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Noun,
                        "casa",
                        &[
                            ("casa", &["Gender=Fem", "Number=Sing"]),
                            ("casas", &["Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Adj,
                        "grande",
                        &[
                            ("grande", &["Gender=Fem", "Number=Sing"]),
                            ("grande", &["Gender=Masc", "Number=Sing"]),
                            ("grandes", &["Gender=Fem", "Number=Plur"]),
                            ("grandes", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Noun,
                        "cão",
                        &[
                            ("cão", &["Gender=Masc", "Number=Sing"]),
                            ("cães", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Noun,
                        "homem",
                        &[
                            ("homem", &["Gender=Masc", "Number=Sing"]),
                            ("homens", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    transitive(entry_in(
                        pt,
                        UPos::Verb,
                        "ver",
                        &[
                            ("vejo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("vê", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("veem", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("viu", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("verei", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("verá", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("verão", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("visto", &["Tense=Past", "VerbForm=Part"]),
                            ("ver", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Noun,
                        "livro",
                        &[
                            ("livro", &["Gender=Masc", "Number=Sing"]),
                            ("livros", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        pt,
                        UPos::Verb,
                        "ler",
                        &[
                            ("leio", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("lê", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("leem", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("leu", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ler", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Noun,
                        "criança",
                        &[("criança", &["Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Noun,
                        "gato",
                        &[("gato", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("cat"),
                ),
                concept(
                    entry_in(
                        pt,
                        UPos::Pron,
                        "eu",
                        &[("eu", &["Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(pt, UPos::Sconj, "porque", &[("porque", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(pt, UPos::Sconj, "se", &[("se", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(pt, UPos::Adp, "com", &[("com", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    entry_in(pt, UPos::Adp, "de", &[("de", &[])]),
                    seed_concept("of"),
                ),
                concept(
                    entry_in(pt, UPos::Adp, "em", &[("em", &[])]),
                    seed_concept("in"),
                ),
                concept(
                    entry_in(pt, UPos::Adp, "a", &[("a", &[])]),
                    seed_concept("to"),
                ),
                concept(
                    entry_in(pt, UPos::Adv, "também", &[("também", &[])]),
                    seed_concept("also"),
                ),
            ],
        }
    }

    /// The Dutch seed catalog.
    pub fn seed_dutch() -> Self {
        let nl = "nl";
        Self {
            languages: vec![language_record(nl).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        nl,
                        UPos::Det,
                        "een",
                        &[
                            ("een", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("een", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Det,
                        "de",
                        &[
                            ("de", &["Gender=Com", "Number=Sing"]),
                            ("het", &["Gender=Neut", "Number=Sing"]),
                            ("de", &["Gender=Com", "Number=Plur"]),
                            ("de", &["Gender=Neut", "Number=Plur"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Aux,
                        "zijn",
                        &[
                            ("ben", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("is", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("zijn", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("was", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("waren", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("zijn", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(nl, UPos::Part, "niet", &[("niet", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Aux,
                        "kunnen",
                        &[
                            ("kan", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("kan", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("kunnen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("kon", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("konden", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Aux,
                        "zullen",
                        &[
                            ("zal", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("zal", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("zullen", &["Number=Plur", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Det,
                        "mijn",
                        &[
                            ("mijn", &["Gender=Com", "Number=Sing", "Poss=Yes"]),
                            ("mijn", &["Gender=Neut", "Number=Sing", "Poss=Yes"]),
                            ("mijn", &["Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Noun,
                        "huis",
                        &[
                            ("huis", &["Gender=Neut", "Number=Sing"]),
                            ("huizen", &["Gender=Neut", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Adj,
                        "groot",
                        &[
                            ("grote", &["Definite=Def", "Gender=Com", "Number=Sing"]),
                            ("grote", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("grote", &["Definite=Def", "Gender=Neut", "Number=Sing"]),
                            ("groot", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                            ("grote", &["Definite=Def", "Number=Plur"]),
                            ("grote", &["Definite=Ind", "Number=Plur"]),
                            ("groot", &["Variant=Short"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Noun,
                        "hond",
                        &[
                            ("hond", &["Gender=Com", "Number=Sing"]),
                            ("honden", &["Gender=Com", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Noun,
                        "man",
                        &[
                            ("man", &["Gender=Com", "Number=Sing"]),
                            ("mannen", &["Gender=Com", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    transitive(entry_in(
                        nl,
                        UPos::Verb,
                        "zien",
                        &[
                            ("zie", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("ziet", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("zien", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("zag", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("zien", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Noun,
                        "boek",
                        &[
                            ("boek", &["Gender=Neut", "Number=Sing"]),
                            ("boeken", &["Gender=Neut", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        nl,
                        UPos::Verb,
                        "lezen",
                        &[
                            ("lees", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("leest", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("lezen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("las", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("lezen", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Noun,
                        "kind",
                        &[("kind", &["Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Noun,
                        "kat",
                        &[("kat", &["Gender=Com", "Number=Sing"])],
                    ),
                    seed_concept("cat"),
                ),
                concept(
                    entry_in(
                        nl,
                        UPos::Pron,
                        "ik",
                        &[("ik", &["Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(nl, UPos::Adv, "waarom", &[("waarom", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(nl, UPos::Sconj, "omdat", &[("omdat", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(nl, UPos::Sconj, "als", &[("als", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(nl, UPos::Adp, "met", &[("met", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    entry_in(nl, UPos::Adv, "ook", &[("ook", &[])]),
                    seed_concept("also"),
                ),
            ],
        }
    }

    /// The Polish seed catalog.
    pub fn seed_polish() -> Self {
        let pl = "pl";
        Self {
            languages: vec![language_record(pl).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        pl,
                        UPos::Aux,
                        "być",
                        &[
                            ("jest", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("są", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("był", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("była", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("było", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("byli", &["Number=Plur", "Tense=Past"]),
                            ("będę", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("będzie", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("będą", &["Number=Plur", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Det,
                        "mój",
                        &[
                            (
                                "mój",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "mój",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "moja",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "moją",
                                &["Case=Acc", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "moje",
                                &["Case=Nom", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "moje",
                                &["Case=Acc", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                        ],
                    ),
                    seed_concept("my"),
                ),
                concept(
                    entry_in(pl, UPos::Part, "nie", &[("nie", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Aux,
                        "móc",
                        &[
                            ("mogę", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("może", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("mogą", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("mógł", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("mogła", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Noun,
                        "dom",
                        &[
                            ("dom", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("dom", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("domu", &["Case=Gen", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Adj,
                        "duży",
                        &[
                            ("duży", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("duża", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("duże", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("duże", &["Case=Nom", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Noun,
                        "pies",
                        &[
                            ("pies", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("psa", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("psa", &["Case=Gen", "Gender=Masc", "Number=Sing"]),
                            ("psem", &["Case=Ins", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Noun,
                        "mężczyzna",
                        &[
                            ("mężczyzna", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("mężczyznę", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("mężczyzny", &["Case=Gen", "Gender=Masc", "Number=Sing"]),
                            ("mężczyzną", &["Case=Ins", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    transitive(entry_in(
                        pl,
                        UPos::Verb,
                        "widzieć",
                        &[
                            ("widzę", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("widzi", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("widzą", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("widział", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("widziała", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("widzieć", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Noun,
                        "książka",
                        &[
                            ("książka", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("książkę", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                            ("książki", &["Case=Gen", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        pl,
                        UPos::Verb,
                        "czytać",
                        &[
                            ("czytam", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("czytasz", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("czyta", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("czytamy", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("czytają", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("czytał", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("czytała", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("czytaj", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("czytać", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Noun,
                        "dziecko",
                        &[
                            ("dziecko", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("dziecko", &["Case=Acc", "Gender=Neut", "Number=Sing"]),
                            ("dziecka", &["Case=Gen", "Gender=Neut", "Number=Sing"]),
                            ("dziecku", &["Case=Dat", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        pl,
                        UPos::Verb,
                        "dawać",
                        &[
                            ("daję", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("daje", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("dają", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("dał", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("dała", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("dawać", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("give"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Noun,
                        "kot",
                        &[
                            ("kot", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("kota", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("kota", &["Case=Gen", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("cat"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Pron,
                        "ja",
                        &[("ja", &["Case=Nom", "Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(
                        pl,
                        UPos::Adv,
                        "dlaczego",
                        &[("dlaczego", &["PronType=Int"])],
                    ),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(pl, UPos::Sconj, "ponieważ", &[("ponieważ", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(pl, UPos::Sconj, "jeśli", &[("jeśli", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(pl, UPos::Adp, "z", &[("z", &[])]),
                    seed_concept("with"),
                ),
            ],
        }
    }

    /// The Ukrainian seed catalog.
    pub fn seed_ukrainian() -> Self {
        let uk = "uk";
        Self {
            languages: vec![language_record(uk).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        uk,
                        UPos::Aux,
                        "бути",
                        &[
                            ("був", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("була", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("було", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("були", &["Number=Plur", "Tense=Past"]),
                            ("буду", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("буде", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("будуть", &["Number=Plur", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Det,
                        "мій",
                        &[
                            (
                                "мій",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "мій",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "моя",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "мою",
                                &["Case=Acc", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "моє",
                                &["Case=Nom", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "моє",
                                &["Case=Acc", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                        ],
                    ),
                    seed_concept("my"),
                ),
                concept(
                    entry_in(uk, UPos::Part, "не", &[("не", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Aux,
                        "могти",
                        &[
                            ("можу", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("може", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("можуть", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("міг", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("могла", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Noun,
                        "дім",
                        &[
                            ("дім", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("дім", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Adj,
                        "великий",
                        &[
                            ("великий", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("велика", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("велике", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("великі", &["Case=Nom", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Noun,
                        "собака",
                        &[
                            ("собака", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("собаку", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("собакою", &["Case=Ins", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Noun,
                        "чоловік",
                        &[
                            ("чоловік", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("чоловіка", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("чоловіком", &["Case=Ins", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    transitive(entry_in(
                        uk,
                        UPos::Verb,
                        "бачити",
                        &[
                            ("бачу", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("бачить", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("бачать", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("бачив", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("бачила", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("бачити", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Noun,
                        "книга",
                        &[
                            ("книга", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("книгу", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        uk,
                        UPos::Verb,
                        "читати",
                        &[
                            ("читаю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("читаєш", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("читає", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("читаємо", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("читають", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("читав", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("читала", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("читай", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("читати", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Noun,
                        "дитина",
                        &[
                            ("дитина", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("дитину", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                            ("дитині", &["Case=Dat", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        uk,
                        UPos::Verb,
                        "давати",
                        &[
                            ("даю", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("дає", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("дають", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("дав", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("дала", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("давати", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("give"),
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Noun,
                        "кіт",
                        &[
                            ("кіт", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("кота", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("cat"),
                ),
                concept(
                    entry_in(
                        uk,
                        UPos::Pron,
                        "я",
                        &[("я", &["Case=Nom", "Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(uk, UPos::Adv, "чому", &[("чому", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(uk, UPos::Sconj, "бо", &[("бо", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(uk, UPos::Sconj, "якщо", &[("якщо", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(uk, UPos::Adp, "з", &[("з", &[])]),
                    seed_concept("with"),
                ),
            ],
        }
    }

    /// The Turkish seed catalog.
    pub fn seed_turkish() -> Self {
        let tr = "tr";
        Self {
            languages: vec![language_record(tr).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        tr,
                        UPos::Noun,
                        "ev",
                        &[
                            ("ev", &["Case=Nom", "Number=Sing"]),
                            ("evi", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                            ("evler", &["Case=Nom", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(tr, UPos::Adj, "büyük", &[("büyük", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(tr, UPos::Part, "değil", &[("değil", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        tr,
                        UPos::Noun,
                        "köpek",
                        &[
                            ("köpek", &["Case=Nom", "Number=Sing"]),
                            ("köpeği", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        tr,
                        UPos::Noun,
                        "adam",
                        &[
                            ("adam", &["Case=Nom", "Number=Sing"]),
                            ("adamı", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    transitive(entry_in(
                        tr,
                        UPos::Verb,
                        "görmek",
                        &[
                            ("görüyor", &["Tense=Pres"]),
                            ("görmüyor", &["Polarity=Neg", "Tense=Pres"]),
                            ("gördü", &["Tense=Past"]),
                            ("görmedi", &["Polarity=Neg", "Tense=Past"]),
                            ("görecek", &["Tense=Fut"]),
                            ("görmeyecek", &["Polarity=Neg", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(
                        tr,
                        UPos::Det,
                        "benim",
                        &[
                            ("benim", &["Number=Sing", "Poss=Yes"]),
                            ("benim", &["Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
                concept(
                    entry_in(
                        tr,
                        UPos::Noun,
                        "kitap",
                        &[
                            ("kitap", &["Case=Nom", "Number=Sing"]),
                            ("kitabı", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        tr,
                        UPos::Verb,
                        "okumak",
                        &[
                            ("okuyor", &["Tense=Pres"]),
                            ("okumuyor", &["Polarity=Neg", "Tense=Pres"]),
                            ("okudu", &["Tense=Past"]),
                            ("okumadı", &["Polarity=Neg", "Tense=Past"]),
                            ("oku", &["Mood=Imp", "Number=Sing", "Person=2"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(
                        tr,
                        UPos::Noun,
                        "çocuk",
                        &[
                            ("çocuk", &["Case=Nom", "Number=Sing"]),
                            ("çocuğu", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(
                        tr,
                        UPos::Noun,
                        "kedi",
                        &[
                            ("kedi", &["Case=Nom", "Number=Sing"]),
                            ("kediyi", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("cat"),
                ),
                concept(
                    entry_in(tr, UPos::Adv, "neden", &[("neden", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(tr, UPos::Adp, "ile", &[("ile", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    entry_in(
                        tr,
                        UPos::Pron,
                        "ben",
                        &[("ben", &["Case=Nom", "Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
            ],
        }
    }

    /// The Hindi seed catalog.
    pub fn seed_hindi() -> Self {
        let hi = "hi";
        Self {
            languages: vec![language_record(hi).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        hi,
                        UPos::Aux,
                        "होना",
                        &[
                            ("है", &["Number=Sing", "Tense=Pres"]),
                            ("हैं", &["Number=Plur", "Tense=Pres"]),
                            ("था", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("थी", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(hi, UPos::Part, "नहीं", &[("नहीं", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        hi,
                        UPos::Noun,
                        "घर",
                        &[("घर", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        hi,
                        UPos::Adj,
                        "बड़ा",
                        &[
                            ("बड़ा", &["Gender=Masc", "Number=Sing"]),
                            ("बड़ी", &["Gender=Fem", "Number=Sing"]),
                            ("बड़े", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        hi,
                        UPos::Noun,
                        "कुत्ता",
                        &[("कुत्ता", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        hi,
                        UPos::Noun,
                        "आदमी",
                        &[("आदमी", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    entry_in(
                        hi,
                        UPos::Noun,
                        "किताब",
                        &[("किताब", &["Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        hi,
                        UPos::Noun,
                        "बच्चा",
                        &[("बच्चा", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    entry_in(
                        hi,
                        UPos::Noun,
                        "बिल्ली",
                        &[("बिल्ली", &["Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("cat"),
                ),
                concept(
                    transitive(entry_in(
                        hi,
                        UPos::Verb,
                        "देखना",
                        &[
                            ("देखता", &["Gender=Masc", "Number=Sing", "Tense=Pres"]),
                            ("देखती", &["Gender=Fem", "Number=Sing", "Tense=Pres"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        hi,
                        UPos::Verb,
                        "पढ़ना",
                        &[
                            ("पढ़ता", &["Gender=Masc", "Number=Sing", "Tense=Pres"]),
                            ("पढ़ती", &["Gender=Fem", "Number=Sing", "Tense=Pres"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(hi, UPos::Adv, "क्यों", &[("क्यों", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(hi, UPos::Pron, "मैं", &[("मैं", &["Number=Sing", "Person=1"])]),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(
                        hi,
                        UPos::Det,
                        "मेरा",
                        &[
                            ("मेरा", &["Gender=Masc", "Number=Sing", "Poss=Yes"]),
                            ("मेरी", &["Gender=Fem", "Number=Sing", "Poss=Yes"]),
                            ("मेरे", &["Gender=Masc", "Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
            ],
        }
    }

    /// The Swedish seed catalog.
    pub fn seed_swedish() -> Self {
        let sv = "sv";
        Self {
            languages: vec![language_record(sv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        sv,
                        UPos::Det,
                        "en",
                        &[
                            ("en", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("ett", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        sv,
                        UPos::Aux,
                        "vara",
                        &[
                            ("är", &["Tense=Pres"]),
                            ("var", &["Tense=Past"]),
                            ("vara", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(sv, UPos::Part, "inte", &[("inte", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        sv,
                        UPos::Aux,
                        "kunna",
                        &[("kan", &["Tense=Pres"]), ("kunde", &["Tense=Past"])],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(sv, UPos::Aux, "ska", &[("ska", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(
                        sv,
                        UPos::Noun,
                        "hus",
                        &[
                            ("hus", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                            ("huset", &["Definite=Def", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        sv,
                        UPos::Adj,
                        "stor",
                        &[
                            ("stor", &["Gender=Com", "Number=Sing"]),
                            ("stort", &["Gender=Neut", "Number=Sing"]),
                            ("stora", &["Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        sv,
                        UPos::Noun,
                        "hund",
                        &[
                            ("hund", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("hunden", &["Definite=Def", "Gender=Com", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        sv,
                        UPos::Noun,
                        "bok",
                        &[
                            ("bok", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("boken", &["Definite=Def", "Gender=Com", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        sv,
                        UPos::Noun,
                        "barn",
                        &[
                            ("barn", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                            ("barnet", &["Definite=Def", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sv,
                        UPos::Verb,
                        "se",
                        &[
                            ("ser", &["Tense=Pres"]),
                            ("såg", &["Tense=Past"]),
                            ("se", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sv,
                        UPos::Verb,
                        "läsa",
                        &[
                            ("läser", &["Tense=Pres"]),
                            ("läste", &["Tense=Past"]),
                            ("läsa", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(sv, UPos::Adv, "varför", &[("varför", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(
                        sv,
                        UPos::Det,
                        "min",
                        &[
                            ("min", &["Gender=Com", "Number=Sing", "Poss=Yes"]),
                            ("mitt", &["Gender=Neut", "Number=Sing", "Poss=Yes"]),
                            ("mina", &["Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
            ],
        }
    }

    /// The Vietnamese seed catalog.
    pub fn seed_vietnamese() -> Self {
        let vi = "vi";
        Self {
            languages: vec![language_record(vi).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(vi, UPos::Part, "không", &[("không", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(vi, UPos::Aux, "sẽ", &[("sẽ", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(vi, UPos::Noun, "nhà", &[("nhà", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(vi, UPos::Adj, "lớn", &[("lớn", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(vi, UPos::Noun, "chó", &[("chó", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(vi, UPos::Noun, "sách", &[("sách", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(vi, UPos::Noun, "mèo", &[("mèo", &[])]),
                    seed_concept("cat"),
                ),
                concept(
                    transitive(entry_in(vi, UPos::Verb, "thấy", &[("thấy", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(vi, UPos::Verb, "đọc", &[("đọc", &[])])),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(
                        vi,
                        UPos::Pron,
                        "tôi",
                        &[("tôi", &["Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(vi, UPos::Sconj, "vì", &[("vì", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(vi, UPos::Sconj, "nếu", &[("nếu", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(vi, UPos::Adp, "với", &[("với", &[])]),
                    seed_concept("with"),
                ),
            ],
        }
    }

    /// The Modern Greek seed catalog.
    pub fn seed_greek() -> Self {
        let el = "el";
        Self {
            languages: vec![language_record(el).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        el,
                        UPos::Det,
                        "ένας",
                        &[
                            (
                                "ένας",
                                &["Case=Nom", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "έναν",
                                &["Case=Acc", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "μία",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Fem", "Number=Sing"],
                            ),
                            (
                                "ένα",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Neut", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        el,
                        UPos::Det,
                        "ο",
                        &[
                            ("ο", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("τον", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("η", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("την", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                            ("το", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("το", &["Case=Acc", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        el,
                        UPos::Aux,
                        "είμαι",
                        &[
                            ("είναι", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("είναι", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("ήταν", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ήταν", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(el, UPos::Part, "δεν", &[("δεν", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        el,
                        UPos::Noun,
                        "σπίτι",
                        &[
                            ("σπίτι", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("σπίτι", &["Case=Acc", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        el,
                        UPos::Adj,
                        "μεγάλος",
                        &[
                            ("μεγάλος", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("μεγάλη", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("μεγάλο", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        el,
                        UPos::Noun,
                        "σκύλος",
                        &[
                            ("σκύλος", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("σκύλο", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        el,
                        UPos::Noun,
                        "βιβλίο",
                        &[
                            ("βιβλίο", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("βιβλίο", &["Case=Acc", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        el,
                        UPos::Verb,
                        "βλέπω",
                        &[
                            ("βλέπω", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("βλέπει", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("είδε", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        el,
                        UPos::Verb,
                        "διαβάζω",
                        &[
                            ("διαβάζω", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("διαβάζει", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("διάβασε", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(el, UPos::Adv, "γιατί", &[("γιατί", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
            ],
        }
    }

    /// The Czech seed catalog.
    pub fn seed_czech() -> Self {
        let cs = "cs";
        Self {
            languages: vec![language_record(cs).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        cs,
                        UPos::Aux,
                        "být",
                        &[
                            ("je", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("jsou", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("byl", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("byla", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("bylo", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("bude", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("budou", &["Number=Plur", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(cs, UPos::Part, "ne", &[("ne", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        cs,
                        UPos::Aux,
                        "moci",
                        &[
                            ("mohu", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("může", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("mohou", &["Number=Plur", "Person=3", "Tense=Pres"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        cs,
                        UPos::Noun,
                        "dům",
                        &[
                            ("dům", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("dům", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        cs,
                        UPos::Adj,
                        "velký",
                        &[
                            ("velký", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("velká", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("velké", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        cs,
                        UPos::Noun,
                        "pes",
                        &[
                            ("pes", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("psa", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        cs,
                        UPos::Noun,
                        "kniha",
                        &[
                            ("kniha", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("knihu", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        cs,
                        UPos::Verb,
                        "vidět",
                        &[
                            ("vidí", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("viděl", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("viděla", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("vidět", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        cs,
                        UPos::Verb,
                        "číst",
                        &[
                            ("čte", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("četl", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("četla", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("číst", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(cs, UPos::Adv, "proč", &[("proč", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(
                        cs,
                        UPos::Det,
                        "můj",
                        &[
                            (
                                "můj",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "můj",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "moje",
                                &["Case=Nom", "Gender=Fem", "Number=Sing", "Poss=Yes"],
                            ),
                            (
                                "moje",
                                &["Case=Nom", "Gender=Neut", "Number=Sing", "Poss=Yes"],
                            ),
                        ],
                    ),
                    seed_concept("my"),
                ),
            ],
        }
    }

    /// The Finnish seed catalog.
    pub fn seed_finnish() -> Self {
        let fi = "fi";
        Self {
            languages: vec![language_record(fi).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        fi,
                        UPos::Aux,
                        "olla",
                        &[
                            ("on", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ovat", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("oli", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ole", &["Polarity=Neg", "Tense=Pres"]),
                            ("ollut", &["Number=Sing", "Polarity=Neg", "Tense=Past"]),
                            ("olleet", &["Number=Plur", "Polarity=Neg", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(fi, UPos::Part, "ei", &[("ei", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        fi,
                        UPos::Aux,
                        "voida",
                        &[
                            ("voi", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("voivat", &["Number=Plur", "Person=3", "Tense=Pres"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(
                        fi,
                        UPos::Noun,
                        "talo",
                        &[
                            ("talo", &["Case=Nom", "Number=Sing"]),
                            ("talon", &["Case=Acc", "Number=Sing"]),
                            ("taloa", &["Case=Par", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        fi,
                        UPos::Adj,
                        "suuri",
                        &[
                            ("suuri", &["Case=Nom", "Number=Sing"]),
                            ("suurta", &["Case=Par", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        fi,
                        UPos::Noun,
                        "koira",
                        &[
                            ("koira", &["Case=Nom", "Number=Sing"]),
                            ("koiran", &["Case=Acc", "Number=Sing"]),
                            ("koiraa", &["Case=Par", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        fi,
                        UPos::Noun,
                        "kirja",
                        &[
                            ("kirja", &["Case=Nom", "Number=Sing"]),
                            ("kirjan", &["Case=Acc", "Number=Sing"]),
                            ("kirjaa", &["Case=Par", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        fi,
                        UPos::Verb,
                        "nähdä",
                        &[
                            ("näkee", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("näki", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("näe", &["Polarity=Neg", "Tense=Pres"]),
                            ("nähnyt", &["Number=Sing", "Polarity=Neg", "Tense=Past"]),
                            ("nähdä", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        fi,
                        UPos::Verb,
                        "lukea",
                        &[
                            ("lukee", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("luki", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("lue", &["Polarity=Neg", "Tense=Pres"]),
                            ("lukenut", &["Number=Sing", "Polarity=Neg", "Tense=Past"]),
                            ("lukea", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(fi, UPos::Adv, "miksi", &[("miksi", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(
                        fi,
                        UPos::Det,
                        "minun",
                        &[
                            ("minun", &["Number=Sing", "Poss=Yes"]),
                            ("minun", &["Number=Plur", "Poss=Yes"]),
                        ],
                    ),
                    seed_concept("my"),
                ),
            ],
        }
    }

    /// The Persian (Farsi) seed catalog.
    pub fn seed_persian() -> Self {
        let fa = "fa";
        Self {
            languages: vec![language_record(fa).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        fa,
                        UPos::Aux,
                        "بودن",
                        &[
                            ("است", &["Number=Sing", "Tense=Pres"]),
                            ("نیست", &["Number=Sing", "Polarity=Neg", "Tense=Pres"]),
                            ("بود", &["Number=Sing", "Tense=Past"]),
                            ("نبود", &["Number=Sing", "Polarity=Neg", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(fa, UPos::Noun, "خانه", &[("خانه", &["Number=Sing"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(fa, UPos::Adj, "بزرگ", &[("بزرگ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(fa, UPos::Noun, "سگ", &[("سگ", &["Number=Sing"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(fa, UPos::Noun, "کتاب", &[("کتاب", &["Number=Sing"])]),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        fa,
                        UPos::Verb,
                        "دیدن",
                        &[
                            ("می‌بیند", &["Number=Sing", "Tense=Pres"]),
                            ("نمی‌بیند", &["Number=Sing", "Polarity=Neg", "Tense=Pres"]),
                            ("دید", &["Number=Sing", "Tense=Past"]),
                            ("ندید", &["Number=Sing", "Polarity=Neg", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    entry_in(fa, UPos::Adv, "چرا", &[("چرا", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
            ],
        }
    }

    /// The Bengali seed catalog.
    pub fn seed_bengali() -> Self {
        let bn = "bn";
        Self {
            languages: vec![language_record(bn).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        bn,
                        UPos::Aux,
                        "হওয়া",
                        &[("ছিল", &["Number=Sing", "Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(bn, UPos::Part, "না", &[("না", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(bn, UPos::Noun, "বাড়ি", &[("বাড়ি", &["Number=Sing"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(bn, UPos::Adj, "বড়", &[("বড়", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(bn, UPos::Noun, "কুকুর", &[("কুকুর", &["Number=Sing"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(bn, UPos::Noun, "বই", &[("বই", &["Number=Sing"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(bn, UPos::Noun, "শিশু", &[("শিশু", &["Number=Sing"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        bn,
                        UPos::Verb,
                        "দেখা",
                        &[
                            ("দেখে", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("দেখেছিল", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("দেখবে", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        bn,
                        UPos::Verb,
                        "পড়া",
                        &[
                            ("পড়ে", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("পড়েছিল", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("পড়বে", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(bn, UPos::Adv, "কেন", &[("কেন", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
            ],
        }
    }

    /// The Tamil seed catalog.
    pub fn seed_tamil() -> Self {
        let ta = "ta";
        Self {
            languages: vec![language_record(ta).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ta, UPos::Part, "இல்லை", &[("இல்லை", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ta,
                        UPos::Noun,
                        "வீடு",
                        &[
                            ("வீடு", &["Case=Nom", "Number=Sing"]),
                            ("வீட்டை", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ta, UPos::Adj, "பெரிய", &[("பெரிய", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ta,
                        UPos::Noun,
                        "நாய்",
                        &[
                            ("நாய்", &["Case=Nom", "Number=Sing"]),
                            ("நாயை", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ta,
                        UPos::Noun,
                        "புத்தகம்",
                        &[
                            ("புத்தகம்", &["Case=Nom", "Number=Sing"]),
                            ("புத்தகத்தை", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ta,
                        UPos::Noun,
                        "குழந்தை",
                        &[
                            ("குழந்தை", &["Case=Nom", "Number=Sing"]),
                            ("குழந்தையை", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ta,
                        UPos::Verb,
                        "பார்க்க",
                        &[
                            ("பார்க்கிறது", &["Tense=Pres"]),
                            ("பார்த்தது", &["Tense=Past"]),
                            ("பார்க்கும்", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ta,
                        UPos::Verb,
                        "படிக்க",
                        &[
                            ("படிக்கிறது", &["Tense=Pres"]),
                            ("படித்தது", &["Tense=Past"]),
                            ("படிக்கும்", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(ta, UPos::Adv, "ஏன்", &[("ஏன்", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
            ],
        }
    }

    /// The Thai seed catalog (unspaced Thai script segmented by `LexiconMorphology`).
    pub fn seed_thai() -> Self {
        let th = "th";
        Self {
            languages: vec![language_record(th).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(th, UPos::Part, "ไม่", &[("ไม่", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(th, UPos::Aux, "จะ", &[("จะ", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(th, UPos::Part, "ไหม", &[("ไหม", &["PronType=Int"])]),
                    seed_concept("q_particle"),
                ),
                concept(
                    entry_in(th, UPos::Noun, "บ้าน", &[("บ้าน", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(th, UPos::Adj, "ใหญ่", &[("ใหญ่", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(th, UPos::Noun, "หมา", &[("หมา", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(th, UPos::Noun, "หนังสือ", &[("หนังสือ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(th, UPos::Noun, "เด็ก", &[("เด็ก", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(th, UPos::Verb, "เห็น", &[("เห็น", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(th, UPos::Verb, "อ่าน", &[("อ่าน", &[])])),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(th, UPos::Adv, "ทำไม", &[("ทำไม", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(
                        th,
                        UPos::Pron,
                        "ฉัน",
                        &[("ฉัน", &["Number=Sing", "Person=1"])],
                    ),
                    seed_concept("i"),
                ),
            ],
        }
    }

    /// The Hebrew seed catalog (proclitic definite `ה-` via `AffixMorphology`).
    pub fn seed_hebrew() -> Self {
        let he = "he";
        Self {
            languages: vec![language_record(he).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        he,
                        UPos::Det,
                        "ה",
                        &[
                            ("ה", &["Definite=Def", "Number=Sing"]),
                            ("ה", &["Definite=Def", "Number=Plur"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        he,
                        UPos::Aux,
                        "היה",
                        &[
                            ("היה", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("הייתה", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("היו", &["Number=Plur", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(he, UPos::Part, "לא", &[("לא", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        he,
                        UPos::Noun,
                        "בית",
                        &[("בית", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        he,
                        UPos::Adj,
                        "גדול",
                        &[
                            ("גדול", &["Gender=Masc", "Number=Sing"]),
                            ("גדולה", &["Gender=Fem", "Number=Sing"]),
                            ("גדולים", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        he,
                        UPos::Noun,
                        "כלב",
                        &[("כלב", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        he,
                        UPos::Noun,
                        "ספר",
                        &[("ספר", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        he,
                        UPos::Noun,
                        "ילד",
                        &[("ילד", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        he,
                        UPos::Verb,
                        "ראה",
                        &[
                            ("רואה", &["Gender=Masc", "Number=Sing", "Tense=Pres"]),
                            ("ראה", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        he,
                        UPos::Verb,
                        "קרא",
                        &[
                            ("קורא", &["Gender=Masc", "Number=Sing", "Tense=Pres"]),
                            ("קרא", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(he, UPos::Adp, "את", &[("את", &[])]),
                    seed_concept("direct_object_marker"),
                ),
                concept(
                    entry_in(he, UPos::Adv, "למה", &[("למה", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
            ],
        }
    }

    /// The Romanian seed catalog (suffixed definite nouns + analytic indefinites).
    pub fn seed_romanian() -> Self {
        let ro = "ro";
        Self {
            languages: vec![language_record(ro).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ro,
                        UPos::Det,
                        "un",
                        &[
                            ("un", &["Definite=Ind", "Gender=Masc", "Number=Sing"]),
                            ("o", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        ro,
                        UPos::Aux,
                        "fi",
                        &[
                            ("este", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("sunt", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("era", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("erau", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("fi", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ro, UPos::Part, "nu", &[("nu", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ro,
                        UPos::Aux,
                        "vrea",
                        &[
                            ("voi", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("va", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("vor", &["Number=Plur", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(
                        ro,
                        UPos::Noun,
                        "casă",
                        &[
                            ("casă", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                            ("casa", &["Definite=Def", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        ro,
                        UPos::Adj,
                        "mare",
                        &[
                            ("mare", &["Gender=Masc", "Number=Sing"]),
                            ("mare", &["Gender=Fem", "Number=Sing"]),
                            ("mari", &["Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ro,
                        UPos::Noun,
                        "câine",
                        &[
                            ("câine", &["Definite=Ind", "Gender=Masc", "Number=Sing"]),
                            ("câinele", &["Definite=Def", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ro,
                        UPos::Noun,
                        "carte",
                        &[
                            ("carte", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                            ("cartea", &["Definite=Def", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ro,
                        UPos::Noun,
                        "copil",
                        &[
                            ("copil", &["Definite=Ind", "Gender=Masc", "Number=Sing"]),
                            ("copilul", &["Definite=Def", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ro,
                        UPos::Verb,
                        "vedea",
                        &[
                            ("vede", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("văd", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("vedea", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ro,
                        UPos::Verb,
                        "citi",
                        &[
                            ("citește", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("citesc", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("citi", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Hungarian seed catalog (accusative `-t`, `a`/`az`, `egy`, bare present copula).
    pub fn seed_hungarian() -> Self {
        let hu = "hu";
        Self {
            languages: vec![language_record(hu).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        hu,
                        UPos::Det,
                        "a",
                        &[
                            ("a", &["Definite=Def", "Number=Sing"]),
                            ("a", &["Definite=Def", "Number=Plur"]),
                            ("az", &["Definite=Def", "Number=Sing"]),
                            ("az", &["Definite=Def", "Number=Plur"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        hu,
                        UPos::Det,
                        "egy",
                        &[("egy", &["Definite=Ind", "Number=Sing"])],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        hu,
                        UPos::Aux,
                        "van",
                        &[
                            ("volt", &["Number=Sing", "Tense=Past"]),
                            ("voltak", &["Number=Plur", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(hu, UPos::Part, "nem", &[("nem", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        hu,
                        UPos::Noun,
                        "ház",
                        &[
                            ("ház", &["Case=Nom", "Number=Sing"]),
                            ("házat", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(hu, UPos::Adj, "nagy", &[("nagy", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        hu,
                        UPos::Noun,
                        "kutya",
                        &[
                            ("kutya", &["Case=Nom", "Number=Sing"]),
                            ("kutyát", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        hu,
                        UPos::Noun,
                        "ember",
                        &[
                            ("ember", &["Case=Nom", "Number=Sing"]),
                            ("embert", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    entry_in(
                        hu,
                        UPos::Noun,
                        "könyv",
                        &[
                            ("könyv", &["Case=Nom", "Number=Sing"]),
                            ("könyvet", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        hu,
                        UPos::Noun,
                        "gyerek",
                        &[
                            ("gyerek", &["Case=Nom", "Number=Sing"]),
                            ("gyereket", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        hu,
                        UPos::Verb,
                        "lát",
                        &[
                            (
                                "látja",
                                &["Definite=Def", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "lát",
                                &["Definite=Ind", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "látta",
                                &["Definite=Def", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                            (
                                "látott",
                                &["Definite=Ind", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        hu,
                        UPos::Verb,
                        "olvas",
                        &[
                            (
                                "olvassa",
                                &["Definite=Def", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "olvas",
                                &["Definite=Ind", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "olvasta",
                                &["Definite=Def", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                            (
                                "olvasott",
                                &["Definite=Ind", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Norwegian Bokmål seed catalog.
    pub fn seed_norwegian() -> Self {
        let nb = "nb";
        Self {
            languages: vec![language_record(nb).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        nb,
                        UPos::Det,
                        "en",
                        &[
                            ("en", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("et", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        nb,
                        UPos::Aux,
                        "være",
                        &[
                            ("er", &["Tense=Pres"]),
                            ("var", &["Tense=Past"]),
                            ("være", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(nb, UPos::Part, "ikke", &[("ikke", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(nb, UPos::Aux, "skal", &[("skal", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(
                        nb,
                        UPos::Noun,
                        "hus",
                        &[
                            ("hus", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                            ("huset", &["Definite=Def", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        nb,
                        UPos::Adj,
                        "stor",
                        &[
                            ("stor", &["Gender=Com", "Number=Sing"]),
                            ("stort", &["Gender=Neut", "Number=Sing"]),
                            ("store", &["Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        nb,
                        UPos::Noun,
                        "hund",
                        &[
                            ("hund", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("hunden", &["Definite=Def", "Gender=Com", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        nb,
                        UPos::Noun,
                        "bok",
                        &[
                            ("bok", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("boken", &["Definite=Def", "Gender=Com", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        nb,
                        UPos::Verb,
                        "se",
                        &[
                            ("ser", &["Tense=Pres"]),
                            ("så", &["Tense=Past"]),
                            ("se", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        nb,
                        UPos::Verb,
                        "lese",
                        &[
                            ("leser", &["Tense=Pres"]),
                            ("leste", &["Tense=Past"]),
                            ("lese", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Danish seed catalog.
    pub fn seed_danish() -> Self {
        let da = "da";
        Self {
            languages: vec![language_record(da).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        da,
                        UPos::Det,
                        "en",
                        &[
                            ("en", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("et", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        da,
                        UPos::Aux,
                        "være",
                        &[
                            ("er", &["Tense=Pres"]),
                            ("var", &["Tense=Past"]),
                            ("være", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(da, UPos::Part, "ikke", &[("ikke", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(da, UPos::Aux, "vil", &[("vil", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(
                        da,
                        UPos::Noun,
                        "hus",
                        &[
                            ("hus", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                            ("huset", &["Definite=Def", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        da,
                        UPos::Adj,
                        "stor",
                        &[
                            ("stor", &["Gender=Com", "Number=Sing"]),
                            ("stort", &["Gender=Neut", "Number=Sing"]),
                            ("store", &["Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        da,
                        UPos::Noun,
                        "hund",
                        &[
                            ("hund", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("hunden", &["Definite=Def", "Gender=Com", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        da,
                        UPos::Noun,
                        "bog",
                        &[
                            ("bog", &["Definite=Ind", "Gender=Com", "Number=Sing"]),
                            ("bogen", &["Definite=Def", "Gender=Com", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    transitive(entry_in(
                        da,
                        UPos::Verb,
                        "se",
                        &[
                            ("ser", &["Tense=Pres"]),
                            ("så", &["Tense=Past"]),
                            ("se", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        da,
                        UPos::Verb,
                        "læse",
                        &[
                            ("læser", &["Tense=Pres"]),
                            ("læste", &["Tense=Past"]),
                            ("læse", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Bulgarian seed catalog (South Slavic Cyrillic, suffixed definites, `ще` future).
    pub fn seed_bulgarian() -> Self {
        let bg = "bg";
        Self {
            languages: vec![language_record(bg).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        bg,
                        UPos::Aux,
                        "съм",
                        &[
                            ("съм", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("си", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("е", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("сме", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("са", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("беше", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("бяха", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(bg, UPos::Aux, "ще", &[("ще", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(bg, UPos::Part, "не", &[("не", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        bg,
                        UPos::Noun,
                        "къща",
                        &[
                            ("къща", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                            ("къщата", &["Definite=Def", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        bg,
                        UPos::Adj,
                        "голям",
                        &[
                            ("голям", &["Gender=Masc", "Number=Sing"]),
                            ("голяма", &["Gender=Fem", "Number=Sing"]),
                            ("голямо", &["Gender=Neut", "Number=Sing"]),
                            ("големи", &["Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        bg,
                        UPos::Noun,
                        "куче",
                        &[
                            ("куче", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                            ("кучето", &["Definite=Def", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        bg,
                        UPos::Noun,
                        "книга",
                        &[
                            ("книга", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                            ("книгата", &["Definite=Def", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        bg,
                        UPos::Noun,
                        "дете",
                        &[
                            ("дете", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                            ("детето", &["Definite=Def", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        bg,
                        UPos::Verb,
                        "виждам",
                        &[
                            ("виждам", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("вижда", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("виждат", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("видя", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("види", &["Number=Sing", "Person=3"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        bg,
                        UPos::Verb,
                        "чета",
                        &[
                            ("чета", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("чете", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("четат", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("чети", &["Mood=Imp", "Number=Sing", "Person=2"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Croatian seed catalog (South Slavic Latin, 3 genders, `nije` fusion, `će` future).
    pub fn seed_croatian() -> Self {
        let hr = "hr";
        Self {
            languages: vec![language_record(hr).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        hr,
                        UPos::Aux,
                        "biti",
                        &[
                            ("sam", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("si", &["Number=Sing", "Person=2", "Tense=Pres"]),
                            ("je", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("smo", &["Number=Plur", "Person=1", "Tense=Pres"]),
                            ("su", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("bio", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("bila", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("bilo", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("biti", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        hr,
                        UPos::Aux,
                        "htjeti",
                        &[
                            ("ću", &["Number=Sing", "Person=1", "Tense=Fut"]),
                            ("će", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("ćemo", &["Number=Plur", "Person=1", "Tense=Fut"]),
                            ("će", &["Number=Plur", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(hr, UPos::Part, "ne", &[("ne", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        hr,
                        UPos::Noun,
                        "kuća",
                        &[
                            ("kuća", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("kuću", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        hr,
                        UPos::Adj,
                        "velik",
                        &[
                            ("velik", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("velika", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("veliko", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("veliku", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        hr,
                        UPos::Noun,
                        "pas",
                        &[
                            ("pas", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("psa", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        hr,
                        UPos::Noun,
                        "knjiga",
                        &[
                            ("knjiga", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("knjigu", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        hr,
                        UPos::Noun,
                        "dijete",
                        &[
                            ("dijete", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"]),
                            ("djetetu", &["Case=Dat", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        hr,
                        UPos::Verb,
                        "vidjeti",
                        &[
                            ("vidim", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("vidi", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("vide", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("vidjeti", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        hr,
                        UPos::Verb,
                        "čitati",
                        &[
                            ("čitam", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("čita", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("čitaju", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("čitaj", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("čitati", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Slovak seed catalog (West Slavic SVO, 3 genders, `bude` future).
    pub fn seed_slovak() -> Self {
        let sk = "sk";
        Self {
            languages: vec![language_record(sk).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        sk,
                        UPos::Aux,
                        "byť",
                        &[
                            ("som", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("je", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("sú", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("bol", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("bola", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("bolo", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("bude", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("budú", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("byť", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(sk, UPos::Part, "nie", &[("nie", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        sk,
                        UPos::Noun,
                        "dom",
                        &[("dom", &["Case=Acc,Nom", "Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        sk,
                        UPos::Adj,
                        "veľký",
                        &[
                            ("veľký", &["Case=Acc,Nom", "Gender=Masc", "Number=Sing"]),
                            ("veľká", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("veľké", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        sk,
                        UPos::Noun,
                        "pes",
                        &[
                            ("pes", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("psa", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        sk,
                        UPos::Noun,
                        "kniha",
                        &[
                            ("kniha", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("knihu", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        sk,
                        UPos::Noun,
                        "dieťa",
                        &[
                            ("dieťa", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"]),
                            ("dieťaťu", &["Case=Dat", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sk,
                        UPos::Verb,
                        "vidieť",
                        &[
                            ("vidím", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("vidí", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("vidia", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("vidieť", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sk,
                        UPos::Verb,
                        "čítať",
                        &[
                            ("čítam", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("číta", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("čítajú", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("čítaj", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("čítať", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Catalan seed catalog (Western Romance SVO, articles, synthetic future).
    pub fn seed_catalan() -> Self {
        let ca = "ca";
        Self {
            languages: vec![language_record(ca).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ca,
                        UPos::Det,
                        "el",
                        &[
                            ("el", &["Definite=Def", "Gender=Masc", "Number=Sing"]),
                            ("la", &["Definite=Def", "Gender=Fem", "Number=Sing"]),
                            ("els", &["Definite=Def", "Gender=Masc", "Number=Plur"]),
                            ("les", &["Definite=Def", "Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        ca,
                        UPos::Det,
                        "un",
                        &[
                            ("un", &["Definite=Ind", "Gender=Masc", "Number=Sing"]),
                            ("una", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        ca,
                        UPos::Aux,
                        "ser",
                        &[
                            ("soc", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("és", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("són", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("era", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("serà", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("ser", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ca, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ca,
                        UPos::Noun,
                        "casa",
                        &[
                            ("casa", &["Gender=Fem", "Number=Sing"]),
                            ("cases", &["Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        ca,
                        UPos::Adj,
                        "gran",
                        &[
                            ("gran", &["Gender=Masc", "Number=Sing"]),
                            ("gran", &["Gender=Fem", "Number=Sing"]),
                            ("grans", &["Gender=Masc", "Number=Plur"]),
                            ("grans", &["Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ca,
                        UPos::Noun,
                        "gos",
                        &[
                            ("gos", &["Gender=Masc", "Number=Sing"]),
                            ("gossos", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ca,
                        UPos::Noun,
                        "llibre",
                        &[
                            ("llibre", &["Gender=Masc", "Number=Sing"]),
                            ("llibres", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ca,
                        UPos::Noun,
                        "nen",
                        &[
                            ("nen", &["Gender=Masc", "Number=Sing"]),
                            ("nens", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ca,
                        UPos::Verb,
                        "veure",
                        &[
                            ("veig", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("veu", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("veuen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("veurà", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("veure", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ca,
                        UPos::Verb,
                        "llegir",
                        &[
                            ("llegeixo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("llegeix", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("llegeixen", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("llegirà", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("llegeix", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("llegir", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Lithuanian seed catalog (Baltic SVO, 2 genders, synthetic future).
    pub fn seed_lithuanian() -> Self {
        let lt = "lt";
        Self {
            languages: vec![language_record(lt).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        lt,
                        UPos::Aux,
                        "būti",
                        &[
                            ("esu", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("yra", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("yra", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("buvo", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("bus", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("būti", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(lt, UPos::Part, "ne", &[("ne", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        lt,
                        UPos::Noun,
                        "namas",
                        &[
                            ("namas", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("namą", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("namo", &["Case=Gen", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        lt,
                        UPos::Adj,
                        "didelis",
                        &[
                            ("didelis", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("didelį", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("didelio", &["Case=Gen", "Gender=Masc", "Number=Sing"]),
                            ("didelė", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("didelę", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                            ("didelės", &["Case=Gen", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        lt,
                        UPos::Noun,
                        "šuo",
                        &[
                            ("šuo", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("šunį", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("šuns", &["Case=Gen", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        lt,
                        UPos::Noun,
                        "knyga",
                        &[
                            ("knyga", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("knygą", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                            ("knygos", &["Case=Gen", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        lt,
                        UPos::Noun,
                        "vaikas",
                        &[
                            ("vaikas", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("vaiką", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("vaiko", &["Case=Gen", "Gender=Masc", "Number=Sing"]),
                            ("vaikui", &["Case=Dat", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        lt,
                        UPos::Verb,
                        "matyti",
                        &[
                            ("matau", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("mato", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("matė", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("matys", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("matyti", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        lt,
                        UPos::Verb,
                        "skaityti",
                        &[
                            ("skaitau", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("skaito", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("skaitė", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("skaitys", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("skaityk", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("skaityti", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Estonian seed catalog (Finnic Uralic SVO, `ei` + connegative stems).
    pub fn seed_estonian() -> Self {
        let et = "et";
        Self {
            languages: vec![language_record(et).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        et,
                        UPos::Aux,
                        "olema",
                        &[
                            ("olen", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("on", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("on", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("oli", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ole", &["Polarity=Neg", "Tense=Pres"]),
                            ("olnud", &["Polarity=Neg", "Tense=Past"]),
                            ("olla", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        et,
                        UPos::Aux,
                        "võima",
                        &[
                            ("võin", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("võib", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("võivad", &["Number=Plur", "Person=3", "Tense=Pres"]),
                        ],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(et, UPos::Part, "ei", &[("ei", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        et,
                        UPos::Noun,
                        "maja",
                        &[("maja", &["Case=Acc,Nom", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        et,
                        UPos::Adj,
                        "suur",
                        &[("suur", &["Case=Nom", "Number=Sing"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        et,
                        UPos::Noun,
                        "koer",
                        &[
                            ("koer", &["Case=Nom", "Number=Sing"]),
                            ("koera", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        et,
                        UPos::Noun,
                        "raamat",
                        &[
                            ("raamat", &["Case=Nom", "Number=Sing"]),
                            ("raamatut", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        et,
                        UPos::Noun,
                        "laps",
                        &[
                            ("laps", &["Case=Nom", "Number=Sing"]),
                            ("last", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        et,
                        UPos::Verb,
                        "nägema",
                        &[
                            ("näen", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("näeb", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("näevad", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("nägi", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("näe", &["Polarity=Neg", "Tense=Pres"]),
                            ("näinud", &["Polarity=Neg", "Tense=Past"]),
                            ("näha", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        et,
                        UPos::Verb,
                        "lugema",
                        &[
                            ("loen", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("loeb", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("loevad", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("luges", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("loe", &["Polarity=Neg", "Tense=Pres"]),
                            ("lugenud", &["Polarity=Neg", "Tense=Past"]),
                            ("loe", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("lugeda", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Malay seed catalog (Austronesian SVO, bare adjectival predicates, `boleh`/`akan`).
    pub fn seed_malay() -> Self {
        let ms = "ms";
        Self {
            languages: vec![language_record(ms).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ms, UPos::Aux, "ialah", &[("ialah", &[])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ms, UPos::Aux, "boleh", &[("boleh", &[])]),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(ms, UPos::Aux, "akan", &[("akan", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(ms, UPos::Part, "tidak", &[("tidak", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ms, UPos::Noun, "rumah", &[("rumah", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ms, UPos::Adj, "besar", &[("besar", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ms, UPos::Noun, "anjing", &[("anjing", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ms, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ms, UPos::Noun, "budak", &[("budak", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(ms, UPos::Verb, "melihat", &[("melihat", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(ms, UPos::Verb, "membaca", &[("membaca", &[])])),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(ms, UPos::Pron, "saya", &[("saya", &["Person=1"])]),
                    seed_concept("i"),
                ),
            ],
        }
    }

    /// The Tagalog seed catalog (Austronesian VSO, bare predicates, `ang`/`ng` case markers).
    pub fn seed_tagalog() -> Self {
        let tl = "tl";
        Self {
            languages: vec![language_record(tl).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        tl,
                        UPos::Det,
                        "ang",
                        &[("ang", &["Case=Nom"]), ("ng", &["Case=Acc"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(tl, UPos::Part, "hindi", &[("hindi", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(tl, UPos::Noun, "bahay", &[("bahay", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(tl, UPos::Adj, "malaki", &[("malaki", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(tl, UPos::Noun, "aso", &[("aso", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(tl, UPos::Noun, "libro", &[("libro", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(tl, UPos::Noun, "bata", &[("bata", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        tl,
                        UPos::Verb,
                        "makakita",
                        &[
                            ("nakakakita", &["Tense=Pres"]),
                            ("nakakita", &["Tense=Past"]),
                            ("makakakita", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        tl,
                        UPos::Verb,
                        "magbasa",
                        &[
                            ("nagbabasa", &["Tense=Pres"]),
                            ("nagbasa", &["Tense=Past"]),
                            ("magbabasa", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Urdu seed catalog (Indo-Aryan SOV in Perso-Arabic script, `ہے`/`تھا`/`تھی`).
    pub fn seed_urdu() -> Self {
        let ur = "ur";
        Self {
            languages: vec![language_record(ur).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ur,
                        UPos::Aux,
                        "ہونا",
                        &[
                            ("ہے", &["Number=Sing", "Tense=Pres"]),
                            ("ہیں", &["Number=Plur", "Tense=Pres"]),
                            ("تھا", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("تھی", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("تھے", &["Gender=Masc", "Number=Plur", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ur, UPos::Part, "نہیں", &[("نہیں", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ur,
                        UPos::Noun,
                        "گھر",
                        &[("گھر", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        ur,
                        UPos::Adj,
                        "بڑا",
                        &[
                            ("بڑا", &["Gender=Masc", "Number=Sing"]),
                            ("بڑی", &["Gender=Fem", "Number=Sing"]),
                            ("بڑے", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ur,
                        UPos::Noun,
                        "کتا",
                        &[("کتا", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ur,
                        UPos::Noun,
                        "کتاب",
                        &[("کتاب", &["Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ur,
                        UPos::Noun,
                        "بچہ",
                        &[("بچہ", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ur,
                        UPos::Verb,
                        "دیکھنا",
                        &[
                            ("دیکھتا", &["Gender=Masc", "Number=Sing", "Tense=Pres"]),
                            ("دیکھتی", &["Gender=Fem", "Number=Sing", "Tense=Pres"]),
                            ("دیکھتے", &["Gender=Masc", "Number=Plur", "Tense=Pres"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ur,
                        UPos::Verb,
                        "پڑھنا",
                        &[
                            ("پڑھتا", &["Gender=Masc", "Number=Sing", "Tense=Pres"]),
                            ("پڑھتی", &["Gender=Fem", "Number=Sing", "Tense=Pres"]),
                            ("پڑھتے", &["Gender=Masc", "Number=Plur", "Tense=Pres"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Georgian seed catalog (Kartvelian SOV in Mkhedruli script).
    pub fn seed_georgian() -> Self {
        let ka = "ka";
        Self {
            languages: vec![language_record(ka).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ka,
                        UPos::Aux,
                        "ყოფნა",
                        &[
                            ("არის", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("არიან", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("იყო", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ka, UPos::Part, "არ", &[("არ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ka,
                        UPos::Noun,
                        "სახლი",
                        &[
                            ("სახლი", &["Case=Nom", "Number=Sing"]),
                            ("სახლს", &["Case=Dat", "Number=Sing"]),
                            ("სახლმა", &["Case=Erg", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ka, UPos::Adj, "დიდი", &[("დიდი", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ka,
                        UPos::Noun,
                        "ძაღლი",
                        &[
                            ("ძაღლი", &["Case=Nom", "Number=Sing"]),
                            ("ძაღლს", &["Case=Dat", "Number=Sing"]),
                            ("ძაღლმა", &["Case=Erg", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ka,
                        UPos::Noun,
                        "წიგნი",
                        &[
                            ("წიგნი", &["Case=Nom", "Number=Sing"]),
                            ("წიგნს", &["Case=Dat", "Number=Sing"]),
                            ("წიგნმა", &["Case=Erg", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ka,
                        UPos::Noun,
                        "ბავშვი",
                        &[
                            ("ბავშვი", &["Case=Nom", "Number=Sing"]),
                            ("ბავშვს", &["Case=Dat", "Number=Sing"]),
                            ("ბავშვმა", &["Case=Erg", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ka,
                        UPos::Verb,
                        "ხედვა",
                        &[
                            ("ხედავს", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ნახა", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ka,
                        UPos::Verb,
                        "კითხვა",
                        &[
                            ("კითხულობს", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("წაიკითხა", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Armenian seed catalog (Armenian script SOV ending in `։`, suffixed definite `-ը`/`-ն`).
    pub fn seed_armenian() -> Self {
        let hy = "hy";
        Self {
            languages: vec![language_record(hy).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        hy,
                        UPos::Aux,
                        "լինել",
                        &[
                            ("է", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("են", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("էր", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        hy,
                        UPos::Noun,
                        "տուն",
                        &[
                            ("տուն", &["Definite=Ind", "Number=Sing"]),
                            ("տունը", &["Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(hy, UPos::Adj, "մեծ", &[("մեծ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        hy,
                        UPos::Noun,
                        "շուն",
                        &[
                            ("շուն", &["Definite=Ind", "Number=Sing"]),
                            ("շունը", &["Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        hy,
                        UPos::Noun,
                        "գիրք",
                        &[
                            ("գիրք", &["Definite=Ind", "Number=Sing"]),
                            ("գիրքը", &["Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        hy,
                        UPos::Noun,
                        "երեխա",
                        &[
                            ("երեխա", &["Definite=Ind", "Number=Sing"]),
                            ("երեխան", &["Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        hy,
                        UPos::Verb,
                        "տեսնել",
                        &[("տեսավ", &["Number=Sing", "Person=3", "Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        hy,
                        UPos::Verb,
                        "կարդալ",
                        &[("կարդաց", &["Number=Sing", "Person=3", "Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kazakh seed catalog (Turkic SOV in Cyrillic, accusative `-ді`/`-ті`/`-ны`, bare present).
    pub fn seed_kazakh() -> Self {
        let kk = "kk";
        Self {
            languages: vec![language_record(kk).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        kk,
                        UPos::Aux,
                        "болу",
                        &[("болды", &["Number=Sing", "Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        kk,
                        UPos::Noun,
                        "үй",
                        &[
                            ("үй", &["Case=Nom", "Number=Sing"]),
                            ("үйді", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(kk, UPos::Adj, "үлкен", &[("үлкен", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        kk,
                        UPos::Noun,
                        "ит",
                        &[
                            ("ит", &["Case=Nom", "Number=Sing"]),
                            ("итті", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        kk,
                        UPos::Noun,
                        "кітап",
                        &[
                            ("кітап", &["Case=Nom", "Number=Sing"]),
                            ("кітапты", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        kk,
                        UPos::Noun,
                        "бала",
                        &[
                            ("бала", &["Case=Nom", "Number=Sing"]),
                            ("баланы", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        kk,
                        UPos::Verb,
                        "көру",
                        &[
                            ("көреді", &["Number=Sing", "Tense=Pres"]),
                            ("көрді", &["Number=Sing", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kk,
                        UPos::Verb,
                        "оқу",
                        &[
                            ("оқиды", &["Number=Sing", "Tense=Pres"]),
                            ("оқыды", &["Number=Sing", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Uzbek seed catalog (Turkic SOV in Latin script, accusative `-ni`, bare present).
    pub fn seed_uzbek() -> Self {
        let uz = "uz";
        Self {
            languages: vec![language_record(uz).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        uz,
                        UPos::Aux,
                        "boʻlmoq",
                        &[("edi", &["Number=Sing", "Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        uz,
                        UPos::Noun,
                        "uy",
                        &[
                            ("uy", &["Case=Nom", "Number=Sing"]),
                            ("uyni", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(uz, UPos::Adj, "katta", &[("katta", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        uz,
                        UPos::Noun,
                        "it",
                        &[
                            ("it", &["Case=Nom", "Number=Sing"]),
                            ("itni", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        uz,
                        UPos::Noun,
                        "kitob",
                        &[
                            ("kitob", &["Case=Nom", "Number=Sing"]),
                            ("kitobni", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        uz,
                        UPos::Noun,
                        "bola",
                        &[
                            ("bola", &["Case=Nom", "Number=Sing"]),
                            ("bolani", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        uz,
                        UPos::Verb,
                        "koʻrmoq",
                        &[
                            ("koʻradi", &["Number=Sing", "Tense=Pres"]),
                            ("koʻrdi", &["Number=Sing", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        uz,
                        UPos::Verb,
                        "oʻqimoq",
                        &[
                            ("oʻqiydi", &["Number=Sing", "Tense=Pres"]),
                            ("oʻqidi", &["Number=Sing", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Slovenian seed catalog (South Slavic SVO, 3 genders, `ne + je -> ni` fusion).
    pub fn seed_slovenian() -> Self {
        let sl = "sl";
        Self {
            languages: vec![language_record(sl).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        sl,
                        UPos::Aux,
                        "biti",
                        &[
                            ("sem", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("je", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("so", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("bo", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("biti", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(sl, UPos::Part, "ne", &[("ne", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        sl,
                        UPos::Noun,
                        "hiša",
                        &[
                            ("hiša", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("hišo", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        sl,
                        UPos::Adj,
                        "velik",
                        &[
                            ("velik", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("velika", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("veliko", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        sl,
                        UPos::Noun,
                        "pes",
                        &[
                            ("pes", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("psa", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        sl,
                        UPos::Noun,
                        "knjiga",
                        &[
                            ("knjiga", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("knjigo", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        sl,
                        UPos::Noun,
                        "otrok",
                        &[
                            ("otrok", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("otroka", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("otroku", &["Case=Dat", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sl,
                        UPos::Verb,
                        "videti",
                        &[
                            ("vidim", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("vidi", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("vidijo", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("videti", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sl,
                        UPos::Verb,
                        "brati",
                        &[
                            ("berem", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("bere", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("berejo", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("beri", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("brati", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Latvian seed catalog (Baltic SVO, 2 genders, `ne + ir -> nav` & `ne-` verb negation).
    pub fn seed_latvian() -> Self {
        let lv = "lv";
        Self {
            languages: vec![language_record(lv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        lv,
                        UPos::Aux,
                        "būt",
                        &[
                            ("esmu", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("ir", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ir", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("bija", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("būs", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("būt", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(lv, UPos::Part, "ne", &[("ne", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        lv,
                        UPos::Noun,
                        "māja",
                        &[
                            ("māja", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("māju", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        lv,
                        UPos::Adj,
                        "liels",
                        &[
                            ("liels", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("lielu", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("liela", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("lielu", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        lv,
                        UPos::Noun,
                        "suns",
                        &[
                            ("suns", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("suni", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        lv,
                        UPos::Noun,
                        "grāmata",
                        &[
                            ("grāmata", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("grāmatu", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        lv,
                        UPos::Noun,
                        "bērns",
                        &[
                            ("bērns", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("bērnu", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                            ("bērnam", &["Case=Dat", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        lv,
                        UPos::Verb,
                        "redzēt",
                        &[
                            ("redzu", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("redz", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("redzēja", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("redzēs", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("redzēt", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        lv,
                        UPos::Verb,
                        "lasīt",
                        &[
                            ("lasu", &["Number=Sing", "Person=1", "Tense=Pres"]),
                            ("lasa", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("lasīja", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("lasīs", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("lasi", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("lasīt", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Icelandic seed catalog (North Germanic VO, 3 genders, suffixed definite nouns).
    pub fn seed_icelandic() -> Self {
        let is = "is";
        Self {
            languages: vec![language_record(is).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        is,
                        UPos::Aux,
                        "vera",
                        &[
                            ("er", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("eru", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("var", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("voru", &["Number=Plur", "Person=3", "Tense=Past"]),
                            ("vera", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        is,
                        UPos::Aux,
                        "munu",
                        &[
                            ("mun", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("munu", &["Number=Plur", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(is, UPos::Part, "ekki", &[("ekki", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        is,
                        UPos::Noun,
                        "hús",
                        &[
                            (
                                "hús",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Neut", "Number=Sing"],
                            ),
                            (
                                "húsið",
                                &["Case=Acc,Nom", "Definite=Def", "Gender=Neut", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        is,
                        UPos::Adj,
                        "stór",
                        &[
                            ("stór", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("stór", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("stórt", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        is,
                        UPos::Noun,
                        "hundur",
                        &[
                            (
                                "hundur",
                                &["Case=Nom", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "hundurinn",
                                &["Case=Nom", "Definite=Def", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "hund",
                                &["Case=Acc", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "hundinn",
                                &["Case=Acc", "Definite=Def", "Gender=Masc", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        is,
                        UPos::Noun,
                        "bók",
                        &[
                            (
                                "bók",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Fem", "Number=Sing"],
                            ),
                            (
                                "bókin",
                                &["Case=Nom", "Definite=Def", "Gender=Fem", "Number=Sing"],
                            ),
                            (
                                "bókina",
                                &["Case=Acc", "Definite=Def", "Gender=Fem", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        is,
                        UPos::Noun,
                        "barn",
                        &[
                            (
                                "barn",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Neut", "Number=Sing"],
                            ),
                            (
                                "barnið",
                                &["Case=Acc,Nom", "Definite=Def", "Gender=Neut", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        is,
                        UPos::Verb,
                        "sjá",
                        &[
                            ("sér", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("sá", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("sjá", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        is,
                        UPos::Verb,
                        "lesa",
                        &[
                            ("les", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("las", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("lesa", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Welsh seed catalog (Celtic VSO with definite article `y` and VSO verbs/copula).
    pub fn seed_welsh() -> Self {
        let cy = "cy";
        Self {
            languages: vec![language_record(cy).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        cy,
                        UPos::Det,
                        "y",
                        &[("y", &["Number=Sing"]), ("y", &["Number=Plur"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        cy,
                        UPos::Aux,
                        "bod",
                        &[
                            ("mae", &["Number=Sing", "Tense=Pres"]),
                            ("roedd", &["Number=Sing", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(cy, UPos::Noun, "tŷ", &[("tŷ", &["Number=Sing"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(cy, UPos::Adj, "mawr", &[("mawr", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(cy, UPos::Noun, "ci", &[("ci", &["Number=Sing"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(cy, UPos::Noun, "llyfr", &[("llyfr", &["Number=Sing"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(cy, UPos::Noun, "plentyn", &[("plentyn", &["Number=Sing"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        cy,
                        UPos::Verb,
                        "gweld",
                        &[("gwêl", &["Tense=Pres"]), ("gwelodd", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        cy,
                        UPos::Verb,
                        "darllen",
                        &[
                            ("darllen", &["Tense=Pres"]),
                            ("darllenodd", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Esperanto seed catalog (regular SVO, accusative `-n`, relatives `kiu`/`kiun`, passive `-ata de`).
    pub fn seed_esperanto() -> Self {
        let eo = "eo";
        Self {
            languages: vec![language_record(eo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        eo,
                        UPos::Det,
                        "la",
                        &[("la", &["Number=Sing"]), ("la", &["Number=Plur"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Aux,
                        "esti",
                        &[
                            ("estas", &["Tense=Pres"]),
                            ("estis", &["Tense=Past"]),
                            ("estos", &["Tense=Fut"]),
                            ("estus", &["Mood=Cnd"]),
                            ("esti", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Aux,
                        "povi",
                        &[("povas", &["Tense=Pres"]), ("povis", &["Tense=Past"])],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(eo, UPos::Part, "ne", &[("ne", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(eo, UPos::Sconj, "se", &[("se", &[])]),
                    seed_concept("if"),
                ),
                concept(
                    entry_in(eo, UPos::Sconj, "ĉar", &[("ĉar", &[])]),
                    seed_concept("because"),
                ),
                concept(
                    entry_in(eo, UPos::Sconj, "kiam", &[("kiam", &[])]),
                    seed_concept("when_sconj"),
                ),
                concept(
                    entry_in(eo, UPos::Adv, "kial", &[("kial", &["PronType=Int"])]),
                    seed_concept("why"),
                ),
                concept(
                    entry_in(eo, UPos::Adv, "kie", &[("kie", &["PronType=Int"])]),
                    seed_concept("where"),
                ),
                concept(
                    entry_in(eo, UPos::Adv, "kiam", &[("kiam", &["PronType=Int"])]),
                    seed_concept("when"),
                ),
                concept(
                    entry_in(eo, UPos::Adv, "kiel", &[("kiel", &["PronType=Int"])]),
                    seed_concept("how"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "kiu",
                        &[
                            ("kiu", &["Case=Nom", "Number=Sing", "PronType=Rel"]),
                            ("kiun", &["Case=Acc", "Number=Sing", "PronType=Rel"]),
                            ("kiuj", &["Case=Nom", "Number=Plur", "PronType=Rel"]),
                            ("kiujn", &["Case=Acc", "Number=Plur", "PronType=Rel"]),
                        ],
                    ),
                    seed_concept("rel_pron"),
                ),
                concept(
                    entry_in(eo, UPos::Adp, "de", &[("de", &[])]),
                    seed_concept("by_agent"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Noun,
                        "domo",
                        &[
                            ("domo", &["Case=Nom", "Number=Sing"]),
                            ("domon", &["Case=Acc", "Number=Sing"]),
                            ("domoj", &["Case=Nom", "Number=Plur"]),
                            ("domojn", &["Case=Acc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Adj,
                        "granda",
                        &[
                            ("granda", &["Case=Nom", "Number=Sing"]),
                            ("grandan", &["Case=Acc", "Number=Sing"]),
                            ("grandaj", &["Case=Nom", "Number=Plur"]),
                            ("grandajn", &["Case=Acc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Noun,
                        "hundo",
                        &[
                            ("hundo", &["Case=Nom", "Number=Sing"]),
                            ("hundon", &["Case=Acc", "Number=Sing"]),
                            ("hundoj", &["Case=Nom", "Number=Plur"]),
                            ("hundojn", &["Case=Acc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Noun,
                        "libro",
                        &[
                            ("libro", &["Case=Nom", "Number=Sing"]),
                            ("libron", &["Case=Acc", "Number=Sing"]),
                            ("libroj", &["Case=Nom", "Number=Plur"]),
                            ("librojn", &["Case=Acc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Noun,
                        "infano",
                        &[
                            ("infano", &["Case=Nom", "Number=Sing"]),
                            ("infanon", &["Case=Acc", "Number=Sing"]),
                            ("infanoj", &["Case=Nom", "Number=Plur"]),
                            ("infanojn", &["Case=Acc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "voli",
                        &[
                            ("voli", &["VerbForm=Inf"]),
                            ("volas", &["Tense=Pres"]),
                            ("volis", &["Tense=Past"]),
                            ("volos", &["Tense=Fut"]),
                            ("volus", &["Mood=Cnd"]),
                        ],
                    )),
                    seed_concept("want"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "timi",
                        &[
                            ("timi", &["VerbForm=Inf"]),
                            ("timas", &["Tense=Pres"]),
                            ("timis", &["Tense=Past"]),
                            ("timos", &["Tense=Fut"]),
                            ("timus", &["Mood=Cnd"]),
                        ],
                    )),
                    seed_concept("fear"),
                ),
                concept(
                    intransitive(entry_in(
                        eo,
                        UPos::Verb,
                        "lerni",
                        &[
                            ("lerni", &["VerbForm=Inf"]),
                            ("lernas", &["Tense=Pres"]),
                            ("lernis", &["Tense=Past"]),
                            ("lernos", &["Tense=Fut"]),
                            ("lernus", &["Mood=Cnd"]),
                        ],
                    )),
                    seed_concept("learn"),
                ),
                concept(
                    intransitive(entry_in(
                        eo,
                        UPos::Verb,
                        "ridi",
                        &[
                            ("ridi", &["VerbForm=Inf"]),
                            ("ridas", &["Tense=Pres"]),
                            ("ridis", &["Tense=Past"]),
                            ("ridos", &["Tense=Fut"]),
                            ("ridus", &["Mood=Cnd"]),
                        ],
                    )),
                    seed_concept("laugh"),
                ),
                concept(
                    entry_in(eo, UPos::Sconj, "ke", &[("ke", &[])]),
                    seed_concept("that_sconj"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "havi",
                        &[
                            ("havas", &["Tense=Pres"]),
                            ("havis", &["Tense=Past"]),
                            ("havos", &["Tense=Fut"]),
                            ("havus", &["Mood=Cnd"]),
                            ("havi", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("have"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "scii",
                        &[
                            ("scias", &["Tense=Pres"]),
                            ("sciis", &["Tense=Past"]),
                            ("scios", &["Tense=Fut"]),
                            ("scius", &["Mood=Cnd"]),
                            ("scii", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("know"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "pensi",
                        &[
                            ("pensas", &["Tense=Pres"]),
                            ("pensis", &["Tense=Past"]),
                            ("pensos", &["Tense=Fut"]),
                            ("pensus", &["Mood=Cnd"]),
                            ("pensi", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("think"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "helpi",
                        &[
                            ("helpas", &["Tense=Pres"]),
                            ("helpis", &["Tense=Past"]),
                            ("helpos", &["Tense=Fut"]),
                            ("helpus", &["Mood=Cnd"]),
                            ("helpi", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("help"),
                ),
                concept(
                    entry_in(eo, UPos::Sconj, "ĉu", &[("ĉu", &[])]),
                    seed_concept("whether"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "demandi",
                        &[
                            ("demandas", &["Tense=Pres"]),
                            ("demandis", &["Tense=Past"]),
                            ("demandos", &["Tense=Fut"]),
                            ("demandus", &["Mood=Cnd"]),
                            ("demandi", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("ask"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "ŝati",
                        &[
                            ("ŝatas", &["Tense=Pres"]),
                            ("ŝatis", &["Tense=Past"]),
                            ("ŝatos", &["Tense=Fut"]),
                            ("ŝatus", &["Mood=Cnd"]),
                            ("ŝati", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("like"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "vidi",
                        &[
                            ("vidas", &["Tense=Pres"]),
                            ("vidis", &["Tense=Past"]),
                            ("vidos", &["Tense=Fut"]),
                            ("vidus", &["Mood=Cnd"]),
                            ("vidu", &["Mood=Imp", "Number=Plur,Sing"]),
                            ("vidi", &["VerbForm=Inf"]),
                            (
                                "vidata",
                                &["Number=Sing", "Tense=Past", "VerbForm=Part", "Voice=Pass"],
                            ),
                            (
                                "vidataj",
                                &["Number=Plur", "Tense=Past", "VerbForm=Part", "Voice=Pass"],
                            ),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "legi",
                        &[
                            ("legas", &["Tense=Pres"]),
                            ("legis", &["Tense=Past"]),
                            ("legos", &["Tense=Fut"]),
                            ("legus", &["Mood=Cnd"]),
                            ("legu", &["Mood=Imp", "Number=Plur,Sing"]),
                            ("legi", &["VerbForm=Inf"]),
                            (
                                "legata",
                                &["Number=Sing", "Tense=Past", "VerbForm=Part", "Voice=Pass"],
                            ),
                            (
                                "legataj",
                                &["Number=Plur", "Tense=Past", "VerbForm=Part", "Voice=Pass"],
                            ),
                        ],
                    )),
                    seed_concept("read"),
                ),
                concept(
                    entry_in(eo, UPos::Adv, "pli", &[("pli", &["Degree=Cmp"])]),
                    seed_concept("more"),
                ),
                concept(
                    entry_in(eo, UPos::Adv, "plej", &[("plej", &["Degree=Sup"])]),
                    seed_concept("most"),
                ),
                concept(
                    entry_in(eo, UPos::Adp, "ol", &[("ol", &[])]),
                    seed_concept("than"),
                ),
                {
                    let mut eo_en = entry_in(eo, UPos::Adp, "en", &[("en", &[])]);
                    eo_en.concepts.push(seed_concept("in"));
                    eo_en.concepts.push(seed_concept("into"));
                    eo_en
                },
                concept(
                    entry_in(eo, UPos::Adv, "kien", &[("kien", &["PronType=Int"])]),
                    seed_concept("whither"),
                ),
                concept(
                    intransitive(entry_in(
                        eo,
                        UPos::Verb,
                        "iri",
                        &[
                            ("iri", &["VerbForm=Inf"]),
                            ("iras", &["Tense=Pres"]),
                            ("iris", &["Tense=Past"]),
                            ("iros", &["Tense=Fut"]),
                            ("irus", &["Mood=Cnd"]),
                        ],
                    )),
                    seed_concept("go"),
                ),
                concept(
                    entry_in(eo, UPos::Adp, "el", &[("el", &[])]),
                    seed_concept("from"),
                ),
                concept(
                    entry_in(eo, UPos::Adp, "pri", &[("pri", &[])]),
                    seed_concept("about"),
                ),
                concept(
                    entry_in(eo, UPos::Adp, "kun", &[("kun", &[])]),
                    seed_concept("with"),
                ),
                concept(
                    intransitive(entry_in(
                        eo,
                        UPos::Verb,
                        "veni",
                        &[
                            ("veni", &["VerbForm=Inf"]),
                            ("venas", &["Tense=Pres"]),
                            ("venis", &["Tense=Past"]),
                            ("venos", &["Tense=Fut"]),
                            ("venus", &["Mood=Cnd"]),
                        ],
                    )),
                    seed_concept("come"),
                ),
                concept(
                    intransitive(entry_in(
                        eo,
                        UPos::Verb,
                        "paroli",
                        &[
                            ("paroli", &["VerbForm=Inf"]),
                            ("parolas", &["Tense=Pres"]),
                            ("parolis", &["Tense=Past"]),
                            ("parolos", &["Tense=Fut"]),
                            ("parolus", &["Mood=Cnd"]),
                        ],
                    )),
                    seed_concept("speak"),
                ),
                concept(
                    entry_in(eo, UPos::Cconj, "kaj", &[("kaj", &[])]),
                    seed_concept("and"),
                ),
                concept(
                    entry_in(eo, UPos::Cconj, "aŭ", &[("aŭ", &[])]),
                    seed_concept("or"),
                ),
                concept(
                    entry_in(eo, UPos::Cconj, "sed", &[("sed", &[])]),
                    seed_concept("but"),
                ),
                concept(
                    entry_in(eo, UPos::Num, "du", &[("du", &[])]),
                    seed_concept("two"),
                ),
                concept(
                    entry_in(eo, UPos::Num, "tri", &[("tri", &[])]),
                    seed_concept("three"),
                ),
                concept(
                    entry_in(eo, UPos::Num, "kvar", &[("kvar", &[])]),
                    seed_concept("four"),
                ),
                concept(
                    entry_in(eo, UPos::Num, "kvin", &[("kvin", &[])]),
                    seed_concept("five"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Aux,
                        "devi",
                        &[
                            ("devas", &["Tense=Pres"]),
                            ("devis", &["Tense=Past"]),
                            ("devos", &["Tense=Fut"]),
                        ],
                    ),
                    seed_concept("must_modal"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "mi",
                        &[
                            ("mi", &["Case=Nom", "Number=Sing", "Person=1"]),
                            ("min", &["Case=Acc", "Number=Sing", "Person=1"]),
                        ],
                    ),
                    seed_concept("i"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "vi",
                        &[
                            ("vi", &["Case=Nom", "Person=2"]),
                            ("vin", &["Case=Acc", "Person=2"]),
                        ],
                    ),
                    seed_concept("you_sg"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "li",
                        &[
                            (
                                "li",
                                &["Case=Nom", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                            (
                                "lin",
                                &["Case=Acc", "Gender=Masc", "Number=Sing", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("he"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "ŝi",
                        &[
                            ("ŝi", &["Case=Nom", "Gender=Fem", "Number=Sing", "Person=3"]),
                            (
                                "ŝin",
                                &["Case=Acc", "Gender=Fem", "Number=Sing", "Person=3"],
                            ),
                        ],
                    ),
                    seed_concept("she"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "ni",
                        &[
                            ("ni", &["Case=Nom", "Number=Plur", "Person=1"]),
                            ("nin", &["Case=Acc", "Number=Plur", "Person=1"]),
                        ],
                    ),
                    seed_concept("we"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "ili",
                        &[
                            ("ili", &["Case=Nom", "Number=Plur", "Person=3"]),
                            ("ilin", &["Case=Acc", "Number=Plur", "Person=3"]),
                        ],
                    ),
                    seed_concept("they"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "si",
                        &[
                            (
                                "min",
                                &["Case=Acc", "Number=Sing", "Person=1", "Reflex=Yes"],
                            ),
                            ("vin", &["Case=Acc", "Person=2", "Reflex=Yes"]),
                            ("sin", &["Case=Acc", "Person=3", "Reflex=Yes"]),
                            (
                                "nin",
                                &["Case=Acc", "Number=Plur", "Person=1", "Reflex=Yes"],
                            ),
                        ],
                    ),
                    seed_concept("self"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "kiu",
                        &[
                            (
                                "kiu",
                                &["Case=Nom", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                            (
                                "kiun",
                                &["Case=Acc", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                        ],
                    ),
                    seed_concept("who"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Pron,
                        "kio",
                        &[
                            (
                                "kio",
                                &["Case=Nom", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                            (
                                "kion",
                                &["Case=Acc", "Number=Sing", "Person=3", "PronType=Int"],
                            ),
                        ],
                    ),
                    seed_concept("what"),
                ),
                concept(
                    entry_in(
                        eo,
                        UPos::Noun,
                        "viro",
                        &[
                            ("viro", &["Case=Nom", "Number=Sing"]),
                            ("viron", &["Case=Acc", "Number=Sing"]),
                            ("viroj", &["Case=Nom", "Number=Plur"]),
                            ("virojn", &["Case=Acc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("man"),
                ),
                concept(
                    transitive(entry_in(
                        eo,
                        UPos::Verb,
                        "regi",
                        &[
                            ("regas", &["Tense=Pres"]),
                            ("regis", &["Tense=Past"]),
                            ("regos", &["Tense=Fut"]),
                            ("regus", &["Mood=Cnd"]),
                            ("regu", &["Mood=Imp", "Number=Plur,Sing"]),
                            ("regi", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("manage"),
                ),
            ],
        }
    }

    /// The Afrikaans seed catalog (West Germanic SVO, invariant definite `die`, future `sal`, modal `kan`).
    pub fn seed_afrikaans() -> Self {
        let af = "af";
        Self {
            languages: vec![language_record(af).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(af, UPos::Det, "die", &[("die", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(af, UPos::Det, "'n", &[("'n", &["Definite=Ind"])]),
                    seed_concept("indefinite_article"),
                ),
                concept(
                    entry_in(
                        af,
                        UPos::Aux,
                        "wees",
                        &[
                            ("is", &["Tense=Pres"]),
                            ("was", &["Tense=Past"]),
                            ("wees", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(af, UPos::Aux, "sal", &[("sal", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(
                        af,
                        UPos::Aux,
                        "kan",
                        &[("kan", &["Tense=Pres"]), ("kon", &["Tense=Past"])],
                    ),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(af, UPos::Noun, "huis", &[("huis", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(af, UPos::Adj, "groot", &[("groot", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(af, UPos::Noun, "hond", &[("hond", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(af, UPos::Noun, "boek", &[("boek", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(af, UPos::Noun, "kind", &[("kind", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        af,
                        UPos::Verb,
                        "sien",
                        &[
                            ("sien", &["Tense=Pres"]),
                            ("sien", &["VerbForm=Inf"]),
                            ("sien", &["Mood=Imp"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        af,
                        UPos::Verb,
                        "lees",
                        &[
                            ("lees", &["Tense=Pres"]),
                            ("lees", &["VerbForm=Inf"]),
                            ("lees", &["Mood=Imp"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Belarusian seed catalog (East Slavic Cyrillic SVO, bare present copula).
    pub fn seed_belarusian() -> Self {
        let be = "be";
        Self {
            languages: vec![language_record(be).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        be,
                        UPos::Aux,
                        "быць",
                        &[
                            ("быў", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("была", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("было", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("былі", &["Number=Plur", "Tense=Past"]),
                            ("будзе", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("будуць", &["Number=Plur", "Person=3", "Tense=Fut"]),
                            ("быць", &["VerbForm=Inf"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(be, UPos::Part, "не", &[("не", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        be,
                        UPos::Noun,
                        "дом",
                        &[
                            ("дом", &["Case=Acc,Nom", "Gender=Masc", "Number=Sing"]),
                            ("дамы", &["Case=Acc,Nom", "Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        be,
                        UPos::Adj,
                        "вялікі",
                        &[
                            ("вялікі", &["Case=Acc,Nom", "Gender=Masc", "Number=Sing"]),
                            ("вялікая", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("вялікую", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                            ("вялікае", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"]),
                            ("вялікія", &["Case=Acc,Nom", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        be,
                        UPos::Noun,
                        "сабака",
                        &[
                            ("сабака", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("сабаку", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        be,
                        UPos::Noun,
                        "кніга",
                        &[
                            ("кніга", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("кнігу", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        be,
                        UPos::Noun,
                        "дзіця",
                        &[("дзіця", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        be,
                        UPos::Verb,
                        "бачыць",
                        &[
                            ("бачыць", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("бачаць", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("бачыў", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("бачыла", &["Gender=Fem", "Number=Sing", "Tense=Past"]),
                            ("бачыць", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        be,
                        UPos::Verb,
                        "чытаць",
                        &[
                            ("чытае", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("чытаюць", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("чытаў", &["Gender=Masc", "Number=Sing", "Tense=Past"]),
                            ("чытала", &["Gender=Neut", "Number=Sing", "Tense=Past"]),
                            ("чытай", &["Mood=Imp", "Number=Sing", "Person=2"]),
                            ("чытаць", &["VerbForm=Inf"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Macedonian seed catalog (South Slavic Cyrillic SVO, suffixed definite `-от`/`-та`/`-то`, future `ќе`).
    pub fn seed_macedonian() -> Self {
        let mk = "mk";
        Self {
            languages: vec![language_record(mk).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        mk,
                        UPos::Aux,
                        "сум",
                        &[
                            ("е", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("се", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("беше", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(mk, UPos::Aux, "ќе", &[("ќе", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(mk, UPos::Part, "не", &[("не", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        mk,
                        UPos::Noun,
                        "куќа",
                        &[
                            ("куќа", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                            ("куќата", &["Definite=Def", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        mk,
                        UPos::Adj,
                        "голем",
                        &[
                            ("голем", &["Gender=Masc", "Number=Sing"]),
                            ("голема", &["Gender=Fem", "Number=Sing"]),
                            ("големо", &["Gender=Neut", "Number=Sing"]),
                            ("големи", &["Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        mk,
                        UPos::Noun,
                        "куче",
                        &[
                            ("куче", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                            ("кучето", &["Definite=Def", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        mk,
                        UPos::Noun,
                        "книга",
                        &[
                            ("книга", &["Definite=Ind", "Gender=Fem", "Number=Sing"]),
                            ("книгата", &["Definite=Def", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        mk,
                        UPos::Noun,
                        "дете",
                        &[
                            ("дете", &["Definite=Ind", "Gender=Neut", "Number=Sing"]),
                            ("детето", &["Definite=Def", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        mk,
                        UPos::Verb,
                        "гледа",
                        &[
                            ("гледа", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("гледаат", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("виде", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        mk,
                        UPos::Verb,
                        "чита",
                        &[
                            ("чита", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("читаат", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("прочита", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("читај", &["Mood=Imp", "Number=Sing", "Person=2"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Serbian Cyrillic seed catalog (South Slavic SVO, fused negative copula `није`).
    pub fn seed_serbian() -> Self {
        let sr = "sr";
        Self {
            languages: vec![language_record(sr).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        sr,
                        UPos::Aux,
                        "бити",
                        &[
                            ("је", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("су", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("биће", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(sr, UPos::Part, "не", &[("не", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        sr,
                        UPos::Noun,
                        "кућа",
                        &[
                            ("кућа", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("кућу", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        sr,
                        UPos::Adj,
                        "велик",
                        &[
                            ("велик", &["Case=Acc,Nom", "Gender=Masc", "Number=Sing"]),
                            ("велика", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("велику", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                            ("велико", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"]),
                            ("велики", &["Case=Acc,Nom", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        sr,
                        UPos::Noun,
                        "пас",
                        &[
                            ("пас", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("пса", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        sr,
                        UPos::Noun,
                        "књига",
                        &[
                            ("књига", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("књигу", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        sr,
                        UPos::Noun,
                        "дете",
                        &[("дете", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sr,
                        UPos::Verb,
                        "видети",
                        &[
                            ("види", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("виде", &["Number=Plur", "Person=3", "Tense=Pres"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sr,
                        UPos::Verb,
                        "читати",
                        &[
                            ("чита", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("читају", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("читај", &["Mood=Imp", "Number=Sing", "Person=2"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Albanian seed catalog (Indo-European SVO, suffixed definite nouns, linking adjectives `i madh`/`e madhe`).
    pub fn seed_albanian() -> Self {
        let sq = "sq";
        Self {
            languages: vec![language_record(sq).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        sq,
                        UPos::Aux,
                        "jam",
                        &[
                            ("është", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("janë", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("ishte", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(sq, UPos::Part, "nuk", &[("nuk", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        sq,
                        UPos::Noun,
                        "shtëpi",
                        &[
                            (
                                "shtëpi",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Fem", "Number=Sing"],
                            ),
                            (
                                "shtëpia",
                                &["Case=Nom", "Definite=Def", "Gender=Fem", "Number=Sing"],
                            ),
                            (
                                "shtëpinë",
                                &["Case=Acc", "Definite=Def", "Gender=Fem", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        sq,
                        UPos::Adj,
                        "i madh",
                        &[
                            ("i madh", &["Gender=Masc", "Number=Sing"]),
                            ("e madhe", &["Gender=Fem", "Number=Sing"]),
                            ("të mëdhenj", &["Gender=Masc", "Number=Plur"]),
                            ("të mëdha", &["Gender=Fem", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        sq,
                        UPos::Noun,
                        "qen",
                        &[
                            (
                                "qen",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "qeni",
                                &["Case=Nom", "Definite=Def", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "qenin",
                                &["Case=Acc", "Definite=Def", "Gender=Masc", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        sq,
                        UPos::Noun,
                        "libër",
                        &[
                            (
                                "libër",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "libri",
                                &["Case=Nom", "Definite=Def", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "librin",
                                &["Case=Acc", "Definite=Def", "Gender=Masc", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        sq,
                        UPos::Noun,
                        "fëmijë",
                        &[
                            (
                                "fëmijë",
                                &["Case=Acc,Nom", "Definite=Ind", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "fëmija",
                                &["Case=Nom", "Definite=Def", "Gender=Masc", "Number=Sing"],
                            ),
                            (
                                "fëmijën",
                                &["Case=Acc", "Definite=Def", "Gender=Masc", "Number=Sing"],
                            ),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sq,
                        UPos::Verb,
                        "shoh",
                        &[
                            ("sheh", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("shohin", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("pa", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sq,
                        UPos::Verb,
                        "lexoj",
                        &[
                            ("lexon", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("lexojnë", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("lexoi", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("lexo", &["Mood=Imp", "Number=Sing", "Person=2"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Irish seed catalog (Goidelic Celtic VSO, definite `an`, fused negative `níl`, lenited `ní fheiceann`).
    pub fn seed_irish() -> Self {
        let ga = "ga";
        Self {
            languages: vec![language_record(ga).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ga, UPos::Det, "an", &[("an", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        ga,
                        UPos::Aux,
                        "bí",
                        &[
                            ("tá", &["Tense=Pres"]),
                            ("bhí", &["Tense=Past"]),
                            ("beidh", &["Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ga, UPos::Part, "ní", &[("ní", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ga, UPos::Noun, "teach", &[("teach", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ga, UPos::Adj, "mór", &[("mór", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ga, UPos::Noun, "madra", &[("madra", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ga, UPos::Noun, "leabhar", &[("leabhar", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ga, UPos::Noun, "páiste", &[("páiste", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ga,
                        UPos::Verb,
                        "feic",
                        &[
                            ("feiceann", &["Tense=Pres"]),
                            ("fheiceann", &["Polarity=Neg", "Tense=Pres"]),
                            ("chonaic", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ga,
                        UPos::Verb,
                        "léigh",
                        &[
                            ("léann", &["Tense=Pres"]),
                            ("léigh", &["Tense=Past"]),
                            ("léigh", &["Mood=Imp", "Number=Sing", "Person=2"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Basque seed catalog (Ergative-absolutive SOV isolate, suffixed definite `-a`/`-ak`).
    pub fn seed_basque() -> Self {
        let eu = "eu";
        Self {
            languages: vec![language_record(eu).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        eu,
                        UPos::Aux,
                        "izan",
                        &[
                            ("da", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("dira", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("zen", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(eu, UPos::Part, "ez", &[("ez", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        eu,
                        UPos::Noun,
                        "etxe",
                        &[
                            ("etxe", &["Case=Abs", "Definite=Ind", "Number=Sing"]),
                            ("etxea", &["Case=Abs", "Definite=Def", "Number=Sing"]),
                            ("etxeak", &["Case=Erg", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(eu, UPos::Adj, "handia", &[("handia", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        eu,
                        UPos::Noun,
                        "txakur",
                        &[
                            ("txakur", &["Case=Abs", "Definite=Ind", "Number=Sing"]),
                            ("txakurra", &["Case=Abs", "Definite=Def", "Number=Sing"]),
                            ("txakurrak", &["Case=Erg", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        eu,
                        UPos::Noun,
                        "liburu",
                        &[
                            ("liburu", &["Case=Abs", "Definite=Ind", "Number=Sing"]),
                            ("liburua", &["Case=Abs", "Definite=Def", "Number=Sing"]),
                            ("liburuak", &["Case=Erg", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        eu,
                        UPos::Noun,
                        "haur",
                        &[
                            ("haur", &["Case=Abs", "Definite=Ind", "Number=Sing"]),
                            ("haurra", &["Case=Abs", "Definite=Def", "Number=Sing"]),
                            ("haurrak", &["Case=Erg", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        eu,
                        UPos::Verb,
                        "ikusi",
                        &[
                            ("dakusa", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("zekusan", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
            ],
        }
    }

    /// The Azerbaijani seed catalog (Oghuz Turkic SOV, agglutinative case & synthetic tenses).
    pub fn seed_azerbaijani() -> Self {
        let az = "az";
        Self {
            languages: vec![language_record(az).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        az,
                        UPos::Aux,
                        "olmaq",
                        &[
                            ("idi", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("olacaq", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(az, UPos::Part, "deyil", &[("deyil", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        az,
                        UPos::Noun,
                        "ev",
                        &[
                            ("ev", &["Case=Nom", "Number=Sing"]),
                            ("evi", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(az, UPos::Adj, "böyük", &[("böyük", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        az,
                        UPos::Noun,
                        "it",
                        &[
                            ("it", &["Case=Nom", "Number=Sing"]),
                            ("iti", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        az,
                        UPos::Noun,
                        "kitab",
                        &[
                            ("kitab", &["Case=Nom", "Number=Sing"]),
                            ("kitabı", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        az,
                        UPos::Noun,
                        "uşaq",
                        &[
                            ("uşaq", &["Case=Nom", "Number=Sing"]),
                            ("uşağı", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        az,
                        UPos::Verb,
                        "görmək",
                        &[
                            ("görür", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("gördü", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("görəcək", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        az,
                        UPos::Verb,
                        "oxumaq",
                        &[
                            ("oxuyur", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("oxudu", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("oxuyacaq", &["Number=Sing", "Person=3", "Tense=Fut"]),
                            ("oxu", &["Mood=Imp", "Number=Sing", "Person=2"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Telugu seed catalog (Dravidian SOV in Telugu script, gender/number verb agreement).
    pub fn seed_telugu() -> Self {
        let te = "te";
        Self {
            languages: vec![language_record(te).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        te,
                        UPos::Noun,
                        "ఇల్లు",
                        &[
                            ("ఇల్లు", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("ఇంటిని", &["Case=Acc", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        te,
                        UPos::Adj,
                        "పెద్ద",
                        &[
                            ("పెద్దది", &["Gender=Neut", "Number=Sing"]),
                            ("పెద్దవాడు", &["Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        te,
                        UPos::Noun,
                        "కుక్క",
                        &[
                            ("కుక్క", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("కుక్కను", &["Case=Acc", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        te,
                        UPos::Noun,
                        "పుస్తకం",
                        &[
                            ("పుస్తకం", &["Case=Nom", "Gender=Neut", "Number=Sing"]),
                            ("పుస్తకాన్ని", &["Case=Acc", "Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        te,
                        UPos::Noun,
                        "పిల్లవాడు",
                        &[
                            ("పిల్లవాడు", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("పిల్లవాడిని", &["Case=Acc", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        te,
                        UPos::Verb,
                        "చూడు",
                        &[
                            (
                                "చూస్తుంది",
                                &["Gender=Neut", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "చూసింది",
                                &["Gender=Neut", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                            (
                                "చూస్తాడు",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "చూశాడు",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        te,
                        UPos::Verb,
                        "చదువు",
                        &[
                            (
                                "చదువుతాడు",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "చదివాడు",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Marathi seed catalog (Indo-Aryan Devanagari SOV, 3-gender agreement).
    pub fn seed_marathi() -> Self {
        let mr = "mr";
        Self {
            languages: vec![language_record(mr).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        mr,
                        UPos::Aux,
                        "असणे",
                        &[
                            ("आहे", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("आहेत", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            (
                                "होते",
                                &["Gender=Neut", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                            (
                                "होता",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(mr, UPos::Part, "नाही", &[("नाही", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        mr,
                        UPos::Noun,
                        "घर",
                        &[("घर", &["Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        mr,
                        UPos::Adj,
                        "मोठा",
                        &[
                            ("मोठा", &["Gender=Masc", "Number=Sing"]),
                            ("मोठी", &["Gender=Fem", "Number=Sing"]),
                            ("मोठे", &["Gender=Neut", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        mr,
                        UPos::Noun,
                        "कुत्रा",
                        &[("कुत्रा", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        mr,
                        UPos::Noun,
                        "पुस्तक",
                        &[("पुस्तक", &["Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        mr,
                        UPos::Noun,
                        "मूल",
                        &[("मूल", &["Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        mr,
                        UPos::Verb,
                        "पाहणे",
                        &[
                            (
                                "पाहतो",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "पाहते",
                                &["Gender=Neut", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        mr,
                        UPos::Verb,
                        "वाचणे",
                        &[
                            (
                                "वाचते",
                                &["Gender=Neut", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "वाचतो",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Amharic seed catalog (Ethiopic Semitic SOV ending in `።`, suffixed definite `-ኡ`/`-ው` & accusative `-ን`).
    pub fn seed_amharic() -> Self {
        let am = "am";
        Self {
            languages: vec![language_record(am).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        am,
                        UPos::Aux,
                        "መሆን",
                        &[
                            ("ነው", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ናቸው", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("ነበር", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        am,
                        UPos::Noun,
                        "ቤት",
                        &[
                            ("ቤት", &["Case=Acc,Nom", "Definite=Ind", "Number=Sing"]),
                            ("ቤቱ", &["Case=Nom", "Definite=Def", "Number=Sing"]),
                            ("ቤቱን", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(am, UPos::Adj, "ትልቅ", &[("ትልቅ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        am,
                        UPos::Noun,
                        "ውሻ",
                        &[
                            ("ውሻ", &["Case=Acc,Nom", "Definite=Ind", "Number=Sing"]),
                            ("ውሻው", &["Case=Nom", "Definite=Def", "Number=Sing"]),
                            ("ውሻውን", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        am,
                        UPos::Noun,
                        "መጽሐፍ",
                        &[
                            ("መጽሐፍ", &["Case=Acc,Nom", "Definite=Ind", "Number=Sing"]),
                            ("መጽሐፉ", &["Case=Nom", "Definite=Def", "Number=Sing"]),
                            ("መጽሐፉን", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        am,
                        UPos::Noun,
                        "ልጅ",
                        &[
                            ("ልጅ", &["Case=Acc,Nom", "Definite=Ind", "Number=Sing"]),
                            ("ልጁ", &["Case=Nom", "Definite=Def", "Number=Sing"]),
                            ("ልጁን", &["Case=Acc", "Definite=Def", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        am,
                        UPos::Verb,
                        "ማየት",
                        &[
                            ("ያያል", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("አየ", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        am,
                        UPos::Verb,
                        "ማንበብ",
                        &[
                            ("ያነባል", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("አነበበ", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Gujarati seed catalog (Indo-Aryan Gujarati-script SOV, 3-gender agreement,
    /// clause-final copula `છે` and fused negative copula `નથી`).
    pub fn seed_gujarati() -> Self {
        let gu = "gu";
        Self {
            languages: vec![language_record(gu).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        gu,
                        UPos::Aux,
                        "હોવું",
                        &[
                            ("છે", &["Number=Plur,Sing", "Person=3", "Tense=Pres"]),
                            (
                                "નથી",
                                &["Number=Plur,Sing", "Person=3", "Polarity=Neg", "Tense=Pres"],
                            ),
                            (
                                "હતો",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                            (
                                "હતી",
                                &["Gender=Fem", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                            (
                                "હતું",
                                &["Gender=Neut", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(gu, UPos::Part, "નહીં", &[("નહીં", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        gu,
                        UPos::Noun,
                        "ઘર",
                        &[("ઘર", &["Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        gu,
                        UPos::Adj,
                        "મોટું",
                        &[
                            ("મોટો", &["Gender=Masc", "Number=Sing"]),
                            ("મોટી", &["Gender=Fem", "Number=Sing"]),
                            ("મોટું", &["Gender=Neut", "Number=Sing"]),
                            ("મોટાં", &["Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        gu,
                        UPos::Noun,
                        "કૂતરો",
                        &[("કૂતરો", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        gu,
                        UPos::Noun,
                        "પુસ્તક",
                        &[("પુસ્તક", &["Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        gu,
                        UPos::Noun,
                        "બાળક",
                        &[("બાળક", &["Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        gu,
                        UPos::Verb,
                        "જોવું",
                        &[
                            ("જુએ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("જોશે", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        gu,
                        UPos::Verb,
                        "વાંચવું",
                        &[
                            ("વાંચે", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("વાંચશે", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Punjabi seed catalog (Indo-Aryan Gurmukhi SOV ending in `।`, 2-gender
    /// agreement, copula `ਹੈ`/`ਸੀ`, pre-copular negation `ਨਹੀਂ`, synthetic future).
    pub fn seed_punjabi() -> Self {
        let pa = "pa";
        Self {
            languages: vec![language_record(pa).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        pa,
                        UPos::Aux,
                        "ਹੋਣਾ",
                        &[
                            ("ਹੈ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ਹਨ", &["Number=Plur", "Person=3", "Tense=Pres"]),
                            ("ਸੀ", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ਸਨ", &["Number=Plur", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(pa, UPos::Part, "ਨਹੀਂ", &[("ਨਹੀਂ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        pa,
                        UPos::Noun,
                        "ਘਰ",
                        &[("ਘਰ", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        pa,
                        UPos::Adj,
                        "ਵੱਡਾ",
                        &[
                            ("ਵੱਡਾ", &["Gender=Masc", "Number=Sing"]),
                            ("ਵੱਡੀ", &["Gender=Fem", "Number=Sing"]),
                            ("ਵੱਡੇ", &["Gender=Masc", "Number=Plur"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        pa,
                        UPos::Noun,
                        "ਕੁੱਤਾ",
                        &[("ਕੁੱਤਾ", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        pa,
                        UPos::Noun,
                        "ਕਿਤਾਬ",
                        &[("ਕਿਤਾਬ", &["Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        pa,
                        UPos::Noun,
                        "ਬੱਚਾ",
                        &[("ਬੱਚਾ", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        pa,
                        UPos::Verb,
                        "ਦੇਖਣਾ",
                        &[
                            (
                                "ਦੇਖੇਗਾ",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Fut"],
                            ),
                            (
                                "ਦੇਖਿਆ",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        pa,
                        UPos::Verb,
                        "ਪੜ੍ਹਨਾ",
                        &[
                            (
                                "ਪੜ੍ਹੇਗਾ",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Fut"],
                            ),
                            (
                                "ਪੜ੍ਹਿਆ",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Malayalam seed catalog (Dravidian agglutinative SOV, accusative `-നെ`/`-ത്തെ`,
    /// non-agreeing synthetic present/past/future verbs, copula `ആണ്`/`അല്ല`).
    pub fn seed_malayalam() -> Self {
        let ml = "ml";
        Self {
            languages: vec![language_record(ml).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ml,
                        UPos::Aux,
                        "ആകുക",
                        &[
                            ("ആണ്", &["Tense=Pres"]),
                            ("അല്ല", &["Polarity=Neg", "Tense=Pres"]),
                            ("ആയിരുന്നു", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        ml,
                        UPos::Noun,
                        "വീട്",
                        &[
                            ("വീട്", &["Case=Nom", "Number=Sing"]),
                            ("വീടിനെ", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ml, UPos::Adj, "വലുത്", &[("വലുത്", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ml,
                        UPos::Noun,
                        "നായ",
                        &[
                            ("നായ", &["Case=Nom", "Number=Sing"]),
                            ("നായയെ", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ml,
                        UPos::Noun,
                        "പുസ്തകം",
                        &[
                            ("പുസ്തകം", &["Case=Nom", "Number=Sing"]),
                            ("പുസ്തകത്തെ", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ml,
                        UPos::Noun,
                        "കുട്ടി",
                        &[
                            ("കുട്ടി", &["Case=Nom", "Number=Sing"]),
                            ("കുട്ടിയെ", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ml,
                        UPos::Verb,
                        "കാണുക",
                        &[
                            ("കാണുന്നു", &["Tense=Pres"]),
                            ("കണ്ടു", &["Tense=Past"]),
                            ("കാണും", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ml,
                        UPos::Verb,
                        "വായിക്കുക",
                        &[
                            ("വായിക്കുന്നു", &["Tense=Pres"]),
                            ("വായിച്ചു", &["Tense=Past"]),
                            ("വായിക്കും", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kannada seed catalog (Dravidian agglutinative SOV, accusative `-ಅನ್ನು`,
    /// copula `ಇದೆ`/`ಅಲ್ಲ`, synthetic present/past/future verbs).
    pub fn seed_kannada() -> Self {
        let kn = "kn";
        Self {
            languages: vec![language_record(kn).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        kn,
                        UPos::Aux,
                        "ಇರು",
                        &[
                            ("ಇದೆ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            (
                                "ಅಲ್ಲ",
                                &["Number=Plur,Sing", "Person=3", "Polarity=Neg", "Tense=Pres"],
                            ),
                            ("ಇತ್ತು", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        kn,
                        UPos::Noun,
                        "ಮನೆ",
                        &[
                            ("ಮನೆ", &["Case=Nom", "Number=Sing"]),
                            ("ಮನೆಯನ್ನು", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(kn, UPos::Adj, "ದೊಡ್ಡದು", &[("ದೊಡ್ಡದು", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        kn,
                        UPos::Noun,
                        "ನಾಯಿ",
                        &[
                            ("ನಾಯಿ", &["Case=Nom", "Number=Sing"]),
                            ("ನಾಯಿಯನ್ನು", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        kn,
                        UPos::Noun,
                        "ಪುಸ್ತಕ",
                        &[
                            ("ಪುಸ್ತಕ", &["Case=Nom", "Number=Sing"]),
                            ("ಪುಸ್ತಕವನ್ನು", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        kn,
                        UPos::Noun,
                        "ಮಗು",
                        &[
                            ("ಮಗು", &["Case=Nom", "Number=Sing"]),
                            ("ಮಗುವನ್ನು", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        kn,
                        UPos::Verb,
                        "ನೋಡು",
                        &[
                            ("ನೋಡುತ್ತದೆ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ನೋಡಿತು", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ನೋಡುವುದು", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kn,
                        UPos::Verb,
                        "ಓದು",
                        &[
                            ("ಓದುತ್ತದೆ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ಓದಿತು", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ಓದುವುದು", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Nepali seed catalog (Indo-Aryan Devanagari SOV ending in `।`,
    /// split-ergative `-ले` on past transitive subjects, fused negative copula `छैन`).
    pub fn seed_nepali() -> Self {
        let ne = "ne";
        Self {
            languages: vec![language_record(ne).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ne,
                        UPos::Aux,
                        "हुनु",
                        &[
                            ("छ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            (
                                "छैन",
                                &["Number=Sing", "Person=3", "Polarity=Neg", "Tense=Pres"],
                            ),
                            ("थियो", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        ne,
                        UPos::Noun,
                        "घर",
                        &[("घर", &["Case=Nom", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ne, UPos::Adj, "ठूलो", &[("ठूलो", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ne,
                        UPos::Noun,
                        "कुकुर",
                        &[
                            ("कुकुर", &["Case=Nom", "Number=Sing"]),
                            ("कुकुरले", &["Case=Erg", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ne,
                        UPos::Noun,
                        "किताब",
                        &[("किताब", &["Case=Nom", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ne,
                        UPos::Noun,
                        "बच्चा",
                        &[
                            ("बच्चा", &["Case=Nom", "Number=Sing"]),
                            ("बच्चाले", &["Case=Erg", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ne,
                        UPos::Verb,
                        "देख्नु",
                        &[
                            ("देख्छ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("देख्यो", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("देख्नेछ", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ne,
                        UPos::Verb,
                        "पढ्नु",
                        &[
                            ("पढ्छ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("पढ्यो", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("पढ्नेछ", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Sinhala seed catalog (Insular Indo-Aryan SOV in Sinhala script,
    /// copula `වේ` and synthetic non-agreeing present/past verbs).
    pub fn seed_sinhala() -> Self {
        let si = "si";
        Self {
            languages: vec![language_record(si).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(si, UPos::Aux, "වේ", &[("වේ", &["Tense=Pres"])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(si, UPos::Noun, "ගෙදර", &[("ගෙදර", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(si, UPos::Adj, "ලොකු", &[("ලොකු", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(si, UPos::Noun, "බල්ලා", &[("බල්ලා", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(si, UPos::Noun, "පොත", &[("පොත", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(si, UPos::Noun, "ළමයා", &[("ළමයා", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        si,
                        UPos::Verb,
                        "දකිනවා",
                        &[("දකිනවා", &["Tense=Pres"]), ("දැක්කා", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        si,
                        UPos::Verb,
                        "කියවනවා",
                        &[("කියවනවා", &["Tense=Pres"]), ("කියෙව්වා", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Burmese seed catalog (Sino-Tibetan SOV in unspaced Myanmar script
    /// segmented by `LexiconMorphology`, ending in `။`).
    pub fn seed_burmese() -> Self {
        let my = "my";
        Self {
            languages: vec![language_record(my).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        my,
                        UPos::Aux,
                        "တယ်",
                        &[("တယ်", &["Tense=Pres"]), ("ခဲ့တယ်", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(my, UPos::Noun, "အိမ်", &[("အိမ်", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(my, UPos::Adj, "ကြီး", &[("ကြီး", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(my, UPos::Noun, "ခွေး", &[("ခွေး", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(my, UPos::Noun, "စာအုပ်", &[("စာအုပ်", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(my, UPos::Noun, "ကလေး", &[("ကလေး", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        my,
                        UPos::Verb,
                        "မြင်တယ်",
                        &[
                            ("မြင်တယ်", &["Tense=Pres"]),
                            ("မြင်ခဲ့တယ်", &["Tense=Past"]),
                            ("မြင်မယ်", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        my,
                        UPos::Verb,
                        "ဖတ်တယ်",
                        &[
                            ("ဖတ်တယ်", &["Tense=Pres"]),
                            ("ဖတ်ခဲ့တယ်", &["Tense=Past"]),
                            ("ဖတ်မယ်", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Khmer seed catalog (Austroasiatic analytic SVO in unspaced Khmer
    /// script segmented by `LexiconMorphology`, ending in `។`).
    pub fn seed_khmer() -> Self {
        let km = "km";
        Self {
            languages: vec![language_record(km).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(km, UPos::Aux, "នឹង", &[("នឹង", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(km, UPos::Aux, "អាច", &[("អាច", &[])]),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(km, UPos::Noun, "ផ្ទះ", &[("ផ្ទះ", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(km, UPos::Adj, "ធំ", &[("ធំ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(km, UPos::Noun, "ឆ្កែ", &[("ឆ្កែ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(km, UPos::Noun, "សៀវភៅ", &[("សៀវភៅ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(km, UPos::Noun, "ក្មេង", &[("ក្មេង", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(km, UPos::Verb, "ឃើញ", &[("ឃើញ", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(km, UPos::Verb, "អាន", &[("អាន", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Lao seed catalog (Kra-Dai analytic SVO in unspaced Lao script
    /// segmented by `LexiconMorphology`, with bare predicates, `ບໍ່` negation,
    /// and `ຈະ` future auxiliary).
    pub fn seed_lao() -> Self {
        let lo = "lo";
        Self {
            languages: vec![language_record(lo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(lo, UPos::Part, "ບໍ່", &[("ບໍ່", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(lo, UPos::Aux, "ຈະ", &[("ຈະ", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(lo, UPos::Noun, "ເຮືອນ", &[("ເຮືອນ", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(lo, UPos::Adj, "ໃຫຍ່", &[("ໃຫຍ່", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(lo, UPos::Noun, "ໝາ", &[("ໝາ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(lo, UPos::Noun, "ປຶ້ມ", &[("ປຶ້ມ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(lo, UPos::Noun, "ເດັກນ້ອຍ", &[("ເດັກນ້ອຍ", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(lo, UPos::Verb, "ເຫັນ", &[("ເຫັນ", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(lo, UPos::Verb, "ອ່ານ", &[("ອ່ານ", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Hausa seed catalog (Afroasiatic Chadic SVO in Latin script with
    /// clause-final gender-agreeing copula `ne`/`ce` and pre-verbal future
    /// auxiliary `zai`).
    pub fn seed_hausa() -> Self {
        let ha = "ha";
        Self {
            languages: vec![language_record(ha).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ha,
                        UPos::Aux,
                        "ne",
                        &[
                            ("ne", &["Gender=Masc", "Number=Sing", "Tense=Pres"]),
                            ("ce", &["Gender=Fem", "Number=Sing", "Tense=Pres"]),
                            ("ne", &["Number=Plur", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        ha,
                        UPos::Aux,
                        "zai",
                        &[
                            (
                                "zai",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Fut"],
                            ),
                            (
                                "za",
                                &["Gender=Fem", "Number=Sing", "Person=3", "Tense=Fut"],
                            ),
                        ],
                    ),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(
                        ha,
                        UPos::Noun,
                        "gida",
                        &[("gida", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ha, UPos::Adj, "babba", &[("babba", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ha,
                        UPos::Noun,
                        "kare",
                        &[("kare", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ha,
                        UPos::Noun,
                        "littafi",
                        &[("littafi", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ha,
                        UPos::Noun,
                        "yaro",
                        &[("yaro", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(ha, UPos::Verb, "ga", &[("ga", &["VerbForm=Inf"])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ha,
                        UPos::Verb,
                        "karanta",
                        &[("karanta", &["VerbForm=Inf"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Yoruba seed catalog (Niger-Congo SVO in tone-marked Latin script,
    /// copula `jẹ́`, negation `kò`, future `yóò`, modal `lè`).
    pub fn seed_yoruba() -> Self {
        let yo = "yo";
        Self {
            languages: vec![language_record(yo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(yo, UPos::Aux, "jẹ́", &[("jẹ́", &[])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(yo, UPos::Part, "kò", &[("kò", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(yo, UPos::Aux, "yóò", &[("yóò", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(yo, UPos::Aux, "lè", &[("lè", &[])]),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(yo, UPos::Noun, "ilé", &[("ilé", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(yo, UPos::Adj, "ńlá", &[("ńlá", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(yo, UPos::Noun, "ajá", &[("ajá", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(yo, UPos::Noun, "ìwé", &[("ìwé", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(yo, UPos::Noun, "ọmọ", &[("ọmọ", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(yo, UPos::Verb, "rí", &[("rí", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(yo, UPos::Verb, "kà", &[("kà", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Igbo seed catalog (Niger-Congo SVO in subdot-marked Latin script,
    /// copula `bụ`, synthetic `-rụ` past tense).
    pub fn seed_igbo() -> Self {
        let ig = "ig";
        Self {
            languages: vec![language_record(ig).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ig, UPos::Aux, "bụ", &[("bụ", &["Tense=Pres"])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ig, UPos::Noun, "ụlọ", &[("ụlọ", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ig, UPos::Adj, "ukwu", &[("ukwu", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ig, UPos::Noun, "nkịta", &[("nkịta", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ig, UPos::Noun, "akwụkwọ", &[("akwụkwọ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ig, UPos::Noun, "nwatakịrị", &[("nwatakịrị", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ig,
                        UPos::Verb,
                        "hụ",
                        &[("hụ", &["Tense=Pres"]), ("hụrụ", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ig,
                        UPos::Verb,
                        "gụ",
                        &[("gụ", &["Tense=Pres"]), ("gụrụ", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Zulu seed catalog (Bantu SVO with class-9 `in-`/`i-` concords and
    /// synthetic present/past/future verbs).
    pub fn seed_zulu() -> Self {
        let zu = "zu";
        Self {
            languages: vec![language_record(zu).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(zu, UPos::Noun, "indlu", &[("indlu", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(zu, UPos::Adj, "inkulu", &[("inkulu", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(zu, UPos::Noun, "inja", &[("inja", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(zu, UPos::Noun, "incwadi", &[("incwadi", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(zu, UPos::Noun, "ingane", &[("ingane", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        zu,
                        UPos::Verb,
                        "bona",
                        &[
                            ("ibona", &["Tense=Pres"]),
                            ("ibonile", &["Tense=Past"]),
                            ("izobona", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        zu,
                        UPos::Verb,
                        "funda",
                        &[
                            ("ifunda", &["Tense=Pres"]),
                            ("ifundile", &["Tense=Past"]),
                            ("izofunda", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Somali seed catalog (Cushitic SOV with suffixed definiteness
    /// `-ga`/`-ka`/`-ha` and gender-agreeing clause-final copula `yahay`/`tahay`).
    pub fn seed_somali() -> Self {
        let so = "so";
        Self {
            languages: vec![language_record(so).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        so,
                        UPos::Aux,
                        "ah",
                        &[
                            (
                                "yahay",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "tahay",
                                &["Gender=Fem", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "ahaa",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        so,
                        UPos::Noun,
                        "guri",
                        &[
                            ("guri", &["Gender=Masc", "Number=Sing"]),
                            ("guriga", &["Definite=Def", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(so, UPos::Adj, "weyn", &[("weyn", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        so,
                        UPos::Noun,
                        "ey",
                        &[
                            ("ey", &["Gender=Masc", "Number=Sing"]),
                            ("eyga", &["Definite=Def", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        so,
                        UPos::Noun,
                        "buug",
                        &[
                            ("buug", &["Gender=Masc", "Number=Sing"]),
                            ("buugga", &["Definite=Def", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        so,
                        UPos::Noun,
                        "ilmo",
                        &[
                            ("ilmo", &["Gender=Masc", "Number=Sing"]),
                            ("ilmaha", &["Definite=Def", "Gender=Masc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        so,
                        UPos::Verb,
                        "arag",
                        &[
                            ("arkaa", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("arkay", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        so,
                        UPos::Verb,
                        "akhri",
                        &[
                            ("akhriyaa", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("akhriyey", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Mongolian seed catalog (Mongolic Cyrillic SOV, bare predicates,
    /// post-predicate negation `биш`, accusative objects, synthetic tense).
    pub fn seed_mongolian() -> Self {
        let mn = "mn";
        Self {
            languages: vec![language_record(mn).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(mn, UPos::Part, "биш", &[("биш", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        mn,
                        UPos::Noun,
                        "байшин",
                        &[("байшин", &["Case=Nom"]), ("байшинг", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(mn, UPos::Adj, "том", &[("том", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        mn,
                        UPos::Noun,
                        "нохой",
                        &[("нохой", &["Case=Nom"]), ("нохойг", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        mn,
                        UPos::Noun,
                        "ном",
                        &[("ном", &["Case=Nom"]), ("номыг", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        mn,
                        UPos::Noun,
                        "хүүхэд",
                        &[("хүүхэд", &["Case=Nom"]), ("хүүхдийг", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        mn,
                        UPos::Verb,
                        "харах",
                        &[("хардаг", &["Tense=Pres"]), ("харсан", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        mn,
                        UPos::Verb,
                        "унших",
                        &[("уншдаг", &["Tense=Pres"]), ("уншсан", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kyrgyz seed catalog (Turkic Cyrillic SOV, bare predicates,
    /// post-predicate negation `эмес`, accusative `-дү`/`-ти`, synthetic tense).
    pub fn seed_kyrgyz() -> Self {
        let ky = "ky";
        Self {
            languages: vec![language_record(ky).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ky, UPos::Part, "эмес", &[("эмес", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ky,
                        UPos::Noun,
                        "үй",
                        &[("үй", &["Case=Nom"]), ("үйдү", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ky, UPos::Adj, "чоң", &[("чоң", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ky,
                        UPos::Noun,
                        "ит",
                        &[("ит", &["Case=Nom"]), ("итти", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ky,
                        UPos::Noun,
                        "китеп",
                        &[("китеп", &["Case=Nom"]), ("китепти", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ky,
                        UPos::Noun,
                        "бала",
                        &[("бала", &["Case=Nom"]), ("баланы", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ky,
                        UPos::Verb,
                        "көрүү",
                        &[
                            ("көрөт", &["Person=3", "Tense=Pres"]),
                            ("көрдү", &["Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ky,
                        UPos::Verb,
                        "окуу",
                        &[
                            ("окуйт", &["Person=3", "Tense=Pres"]),
                            ("окуду", &["Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tajik seed catalog (Western Iranian Cyrillic SOV, accusative `-ро`,
    /// clause-final copula `аст` with fused negative `нест`).
    pub fn seed_tajik() -> Self {
        let tg = "tg";
        Self {
            languages: vec![language_record(tg).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        tg,
                        UPos::Aux,
                        "будан",
                        &[
                            ("аст", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            (
                                "нест",
                                &["Number=Sing", "Person=3", "Polarity=Neg", "Tense=Pres"],
                            ),
                            ("буд", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        tg,
                        UPos::Noun,
                        "хона",
                        &[
                            ("хона", &["Case=Nom", "Number=Sing"]),
                            ("хонаро", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(tg, UPos::Adj, "калон", &[("калон", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        tg,
                        UPos::Noun,
                        "саг",
                        &[
                            ("саг", &["Case=Nom", "Number=Sing"]),
                            ("сагро", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        tg,
                        UPos::Noun,
                        "китоб",
                        &[
                            ("китоб", &["Case=Nom", "Number=Sing"]),
                            ("китобро", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        tg,
                        UPos::Noun,
                        "кӯдак",
                        &[
                            ("кӯдак", &["Case=Nom", "Number=Sing"]),
                            ("кӯдакро", &["Case=Acc", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        tg,
                        UPos::Verb,
                        "дидан",
                        &[
                            ("мебинад", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("дид", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        tg,
                        UPos::Verb,
                        "хондан",
                        &[
                            ("мехонад", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("хонд", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Pashto seed catalog (Eastern Iranian Perso-Arabic SOV ending in `۔`,
    /// 2-gender agreement, clause-final copula `دی`/`ده`).
    pub fn seed_pashto() -> Self {
        let ps = "ps";
        Self {
            languages: vec![language_record(ps).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ps,
                        UPos::Aux,
                        "ول",
                        &[
                            (
                                "دی",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "ده",
                                &["Gender=Fem", "Number=Sing", "Person=3", "Tense=Pres"],
                            ),
                            (
                                "و",
                                &["Gender=Masc", "Number=Sing", "Person=3", "Tense=Past"],
                            ),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        ps,
                        UPos::Noun,
                        "کور",
                        &[("کور", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        ps,
                        UPos::Adj,
                        "لوی",
                        &[
                            ("لوی", &["Gender=Masc", "Number=Sing"]),
                            ("لویه", &["Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ps,
                        UPos::Noun,
                        "سپی",
                        &[("سپی", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ps,
                        UPos::Noun,
                        "کتاب",
                        &[("کتاب", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ps,
                        UPos::Noun,
                        "ماشوم",
                        &[("ماشوم", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ps,
                        UPos::Verb,
                        "لیدل",
                        &[("ویني", &["Number=Sing", "Person=3", "Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ps,
                        UPos::Verb,
                        "لوستل",
                        &[("لولي", &["Number=Sing", "Person=3", "Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Odia seed catalog (Indo-Aryan Odia-script SOV ending in `।`,
    /// copula `ଅଟେ`, fused negative `ନୁହେଁ`, synthetic present/past/future).
    pub fn seed_odia() -> Self {
        let or = "or";
        Self {
            languages: vec![language_record(or).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        or,
                        UPos::Aux,
                        "ହେବା",
                        &[
                            ("ଅଟେ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            (
                                "ନୁହେଁ",
                                &["Number=Sing", "Person=3", "Polarity=Neg", "Tense=Pres"],
                            ),
                            ("ଥିଲା", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(or, UPos::Noun, "ଘର", &[("ଘର", &["Number=Sing"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(or, UPos::Adj, "ବଡ଼", &[("ବଡ଼", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(or, UPos::Noun, "କୁକୁର", &[("କୁକୁର", &["Number=Sing"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(or, UPos::Noun, "ବହି", &[("ବହି", &["Number=Sing"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(or, UPos::Noun, "ପିଲା", &[("ପିଲା", &["Number=Sing"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        or,
                        UPos::Verb,
                        "ଦେଖିବା",
                        &[
                            ("ଦେଖେ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ଦେଖିଲା", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ଦେଖିବ", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        or,
                        UPos::Verb,
                        "ପଢ଼ିବା",
                        &[
                            ("ପଢ଼େ", &["Number=Sing", "Person=3", "Tense=Pres"]),
                            ("ପଢ଼ିଲା", &["Number=Sing", "Person=3", "Tense=Past"]),
                            ("ପଢ଼ିବ", &["Number=Sing", "Person=3", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Cebuano seed catalog (Austronesian Visayan VSO with `ang`/`sa`
    /// topic/object determiners, bare adjectival predicates, and `dili` negation).
    pub fn seed_cebuano() -> Self {
        let ceb = "ceb";
        Self {
            languages: vec![language_record(ceb).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ceb,
                        UPos::Det,
                        "ang",
                        &[("ang", &["Case=Nom"]), ("sa", &["Case=Acc"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(ceb, UPos::Part, "dili", &[("dili", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ceb, UPos::Noun, "balay", &[("balay", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ceb, UPos::Adj, "dako", &[("dako", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ceb, UPos::Noun, "iro", &[("iro", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ceb, UPos::Noun, "libro", &[("libro", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ceb, UPos::Noun, "bata", &[("bata", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ceb,
                        UPos::Verb,
                        "kita",
                        &[
                            ("nagakita", &["Tense=Pres"]),
                            ("nakakita", &["Tense=Past"]),
                            ("makakita", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ceb,
                        UPos::Verb,
                        "basa",
                        &[
                            ("nagbasa", &["Tense=Pres"]),
                            ("mibasa", &["Tense=Past"]),
                            ("magbasa", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Javanese seed catalog (Austronesian SVO with bare adjectival
    /// predicates, `ora` negation, `bakal` future, and `bisa` modal).
    pub fn seed_javanese() -> Self {
        let jv = "jv";
        Self {
            languages: vec![language_record(jv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(jv, UPos::Part, "ora", &[("ora", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(jv, UPos::Aux, "bakal", &[("bakal", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(jv, UPos::Aux, "bisa", &[("bisa", &["Tense=Pres"])]),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(jv, UPos::Noun, "omah", &[("omah", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(jv, UPos::Adj, "gedhe", &[("gedhe", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(jv, UPos::Noun, "asu", &[("asu", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(jv, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(jv, UPos::Noun, "bocah", &[("bocah", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(jv, UPos::Verb, "ndeleng", &[("ndeleng", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(jv, UPos::Verb, "maca", &[("maca", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Sundanese seed catalog (Austronesian SVO with bare adjectival
    /// predicates, `teu` negation, `bakal` future, and `tiasa` modal).
    pub fn seed_sundanese() -> Self {
        let su = "su";
        Self {
            languages: vec![language_record(su).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(su, UPos::Part, "teu", &[("teu", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(su, UPos::Aux, "bakal", &[("bakal", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(su, UPos::Aux, "tiasa", &[("tiasa", &["Tense=Pres"])]),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(su, UPos::Noun, "imah", &[("imah", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(su, UPos::Adj, "gedé", &[("gedé", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(su, UPos::Noun, "anjing", &[("anjing", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(su, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(su, UPos::Noun, "budak", &[("budak", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(su, UPos::Verb, "ningali", &[("ningali", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(su, UPos::Verb, "maca", &[("maca", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Malagasy seed catalog (Austronesian VOS with `ny` definite article,
    /// `tsy` negation, bare adjectival predicates, and `m-/n-/h-` tense verbs).
    pub fn seed_malagasy() -> Self {
        let mg = "mg";
        Self {
            languages: vec![language_record(mg).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(mg, UPos::Det, "ny", &[("ny", &["Definite=Def"])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(mg, UPos::Part, "tsy", &[("tsy", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(mg, UPos::Noun, "trano", &[("trano", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(mg, UPos::Adj, "lehibe", &[("lehibe", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(mg, UPos::Noun, "alika", &[("alika", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(mg, UPos::Noun, "boky", &[("boky", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(mg, UPos::Noun, "zaza", &[("zaza", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        mg,
                        UPos::Verb,
                        "mahita",
                        &[
                            ("mahita", &["Tense=Pres"]),
                            ("nahita", &["Tense=Past"]),
                            ("hahita", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        mg,
                        UPos::Verb,
                        "mamaky",
                        &[
                            ("mamaky", &["Tense=Pres"]),
                            ("namaky", &["Tense=Past"]),
                            ("hamaky", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Maori seed catalog (Polynesian VSO with macron orthography, `te`
    /// definite article, `kāore` negation, and `ka` future auxiliary).
    pub fn seed_maori() -> Self {
        let mi = "mi";
        Self {
            languages: vec![language_record(mi).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(mi, UPos::Det, "te", &[("te", &["Definite=Def"])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(mi, UPos::Part, "kāore", &[("kāore", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(mi, UPos::Aux, "ka", &[("ka", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(mi, UPos::Noun, "whare", &[("whare", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(mi, UPos::Adj, "nui", &[("nui", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(mi, UPos::Noun, "kurī", &[("kurī", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(mi, UPos::Noun, "pukapuka", &[("pukapuka", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(mi, UPos::Noun, "tamaiti", &[("tamaiti", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(mi, UPos::Verb, "kite", &[("kite", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(mi, UPos::Verb, "pānui", &[("pānui", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Quechua seed catalog (Andean SOV with suffixed accusative `-ta`,
    /// bare present adjectival predicates, and synthetic `-rqa-`/`-nqa` tense).
    pub fn seed_quechua() -> Self {
        let qu = "qu";
        Self {
            languages: vec![language_record(qu).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(qu, UPos::Part, "mana", &[("mana", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        qu,
                        UPos::Noun,
                        "wasi",
                        &[("wasi", &["Case=Nom"]), ("wasita", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(qu, UPos::Adj, "hatun", &[("hatun", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        qu,
                        UPos::Noun,
                        "allqu",
                        &[("allqu", &["Case=Nom"]), ("allquta", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        qu,
                        UPos::Noun,
                        "liwru",
                        &[("liwru", &["Case=Nom"]), ("liwruta", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        qu,
                        UPos::Noun,
                        "wawa",
                        &[("wawa", &["Case=Nom"]), ("wawata", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        qu,
                        UPos::Verb,
                        "rikuy",
                        &[
                            ("rikun", &["Tense=Pres"]),
                            ("rikurqan", &["Tense=Past"]),
                            ("rikunqa", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        qu,
                        UPos::Verb,
                        "ñawinchay",
                        &[
                            ("ñawinchan", &["Tense=Pres"]),
                            ("ñawincharqan", &["Tense=Past"]),
                            ("ñawinchanqa", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Guarani seed catalog (Tupian SVO with nasal diacritics, bare
    /// adjectival predicates, and synthetic tense forms).
    pub fn seed_guarani() -> Self {
        let gn = "gn";
        Self {
            languages: vec![language_record(gn).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(gn, UPos::Noun, "óga", &[("óga", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(gn, UPos::Adj, "tuicha", &[("tuicha", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(gn, UPos::Noun, "jagua", &[("jagua", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(gn, UPos::Noun, "aranduka", &[("aranduka", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(gn, UPos::Noun, "mitã", &[("mitã", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        gn,
                        UPos::Verb,
                        "hecha",
                        &[
                            ("ohecha", &["Tense=Pres"]),
                            ("ohechakuri", &["Tense=Past"]),
                            ("ohecháta", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        gn,
                        UPos::Verb,
                        "moñe'ẽ",
                        &[
                            ("omoñe'ẽ", &["Tense=Pres"]),
                            ("omoñe'ẽkuri", &["Tense=Past"]),
                            ("omoñe'ẽta", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Haitian Creole seed catalog (SVO with post-nominal definite
    /// determiner `la`, bare adjectival predicates, `pa` negation, `pral`
    /// future, and `ka` modal).
    pub fn seed_haitian_creole() -> Self {
        let ht = "ht";
        Self {
            languages: vec![language_record(ht).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ht, UPos::Det, "la", &[("la", &["Definite=Def"])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(ht, UPos::Part, "pa", &[("pa", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ht, UPos::Aux, "pral", &[("pral", &["Tense=Fut"])]),
                    seed_concept("will_aux"),
                ),
                concept(
                    entry_in(ht, UPos::Aux, "ka", &[("ka", &["Tense=Pres"])]),
                    seed_concept("can_modal"),
                ),
                concept(
                    entry_in(ht, UPos::Noun, "kay", &[("kay", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ht, UPos::Adj, "gwo", &[("gwo", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ht, UPos::Noun, "chen", &[("chen", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ht, UPos::Noun, "liv", &[("liv", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ht, UPos::Noun, "timoun", &[("timoun", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(ht, UPos::Verb, "wè", &[("wè", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(ht, UPos::Verb, "li", &[("li", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kinyarwanda seed catalog (Bantu SVO with copula `ni` / fused
    /// negative copula `si` and synthetic tense-prefixed verbs).
    pub fn seed_kinyarwanda() -> Self {
        let rw = "rw";
        Self {
            languages: vec![language_record(rw).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        rw,
                        UPos::Aux,
                        "ni",
                        &[
                            ("ni", &["Tense=Pres"]),
                            ("si", &["Polarity=Neg", "Tense=Pres"]),
                            ("yari", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(rw, UPos::Noun, "inzu", &[("inzu", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(rw, UPos::Adj, "nini", &[("nini", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(rw, UPos::Noun, "imbwa", &[("imbwa", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(rw, UPos::Noun, "igitabo", &[("igitabo", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(rw, UPos::Noun, "umwana", &[("umwana", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        rw,
                        UPos::Verb,
                        "kubona",
                        &[
                            ("ibona", &["Tense=Pres"]),
                            ("yabonye", &["Tense=Past"]),
                            ("izabona", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        rw,
                        UPos::Verb,
                        "gusoma",
                        &[
                            ("asoma", &["Tense=Pres"]),
                            ("yasomye", &["Tense=Past"]),
                            ("azasoma", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Shona seed catalog (Bantu SVO with bare adjectival predicates and
    /// synthetic tense-prefixed verbs).
    pub fn seed_shona() -> Self {
        let sn = "sn";
        Self {
            languages: vec![language_record(sn).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(sn, UPos::Noun, "imba", &[("imba", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(sn, UPos::Adj, "huru", &[("huru", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(sn, UPos::Noun, "imbwa", &[("imbwa", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(sn, UPos::Noun, "bhuku", &[("bhuku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(sn, UPos::Noun, "mwana", &[("mwana", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sn,
                        UPos::Verb,
                        "kuona",
                        &[
                            ("inoona", &["Tense=Pres"]),
                            ("yakaona", &["Tense=Past"]),
                            ("ichaona", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sn,
                        UPos::Verb,
                        "kuverenga",
                        &[
                            ("anoverenga", &["Tense=Pres"]),
                            ("akaverenga", &["Tense=Past"]),
                            ("achaverenga", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kurdish (Kurmanji) seed catalog (Western Iranian SOV with copula
    /// `e`, fused negative copula `nîne`, and synthetic present/past verbs).
    pub fn seed_kurdish() -> Self {
        let ku = "ku";
        Self {
            languages: vec![language_record(ku).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ku,
                        UPos::Aux,
                        "bûn",
                        &[
                            ("e", &["Tense=Pres"]),
                            ("nîne", &["Polarity=Neg", "Tense=Pres"]),
                            ("bû", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ku, UPos::Noun, "xanî", &[("xanî", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ku, UPos::Adj, "mezin", &[("mezin", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ku, UPos::Noun, "kûçik", &[("kûçik", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ku, UPos::Noun, "pirtûk", &[("pirtûk", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ku, UPos::Noun, "zarok", &[("zarok", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ku,
                        UPos::Verb,
                        "dîtin",
                        &[("dibîne", &["Tense=Pres"]), ("dît", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ku,
                        UPos::Verb,
                        "xwendin",
                        &[("dixwîne", &["Tense=Pres"]), ("xwend", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Turkmen seed catalog (Turkic SOV with `däl` negation and accusative `-i`/`-y`).
    pub fn seed_turkmen() -> Self {
        let tk = "tk";
        Self {
            languages: vec![language_record(tk).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(tk, UPos::Part, "däl", &[("däl", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        tk,
                        UPos::Noun,
                        "öý",
                        &[("öý", &["Case=Nom"]), ("öýi", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(tk, UPos::Adj, "uly", &[("uly", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        tk,
                        UPos::Noun,
                        "it",
                        &[("it", &["Case=Nom"]), ("iti", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        tk,
                        UPos::Noun,
                        "kitap",
                        &[("kitap", &["Case=Nom"]), ("kitaby", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        tk,
                        UPos::Noun,
                        "çaga",
                        &[("çaga", &["Case=Nom"]), ("çagany", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        tk,
                        UPos::Verb,
                        "görmek",
                        &[
                            ("görýär", &["Tense=Pres"]),
                            ("gördi", &["Tense=Past"]),
                            ("görer", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        tk,
                        UPos::Verb,
                        "okamak",
                        &[
                            ("okaýar", &["Tense=Pres"]),
                            ("okady", &["Tense=Past"]),
                            ("okar", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tatar seed catalog (Turkic Cyrillic SOV with `түгел` negation and `-не`/`-ны` Acc).
    pub fn seed_tatar() -> Self {
        let tt = "tt";
        Self {
            languages: vec![language_record(tt).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(tt, UPos::Part, "түгел", &[("түгел", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        tt,
                        UPos::Noun,
                        "өй",
                        &[("өй", &["Case=Nom"]), ("өйне", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(tt, UPos::Adj, "зур", &[("зур", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        tt,
                        UPos::Noun,
                        "эт",
                        &[("эт", &["Case=Nom"]), ("этне", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        tt,
                        UPos::Noun,
                        "китап",
                        &[("китап", &["Case=Nom"]), ("китапны", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        tt,
                        UPos::Noun,
                        "бала",
                        &[("бала", &["Case=Nom"]), ("баланы", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        tt,
                        UPos::Verb,
                        "күрергә",
                        &[
                            ("күрә", &["Tense=Pres"]),
                            ("күрде", &["Tense=Past"]),
                            ("күрер", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        tt,
                        UPos::Verb,
                        "укырга",
                        &[
                            ("укый", &["Tense=Pres"]),
                            ("укыды", &["Tense=Past"]),
                            ("укыр", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Maltese seed catalog (Semitic Latin SVO with `mhux` negation).
    pub fn seed_maltese() -> Self {
        let mt = "mt";
        Self {
            languages: vec![language_record(mt).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(mt, UPos::Part, "mhux", &[("mhux", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(mt, UPos::Noun, "dar", &[("dar", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(mt, UPos::Adj, "kbira", &[("kbira", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(mt, UPos::Noun, "kelb", &[("kelb", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(mt, UPos::Noun, "ktieb", &[("ktieb", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(mt, UPos::Noun, "tifel", &[("tifel", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        mt,
                        UPos::Verb,
                        "ra",
                        &[("jara", &["Tense=Pres"]), ("ra", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        mt,
                        UPos::Verb,
                        "qara",
                        &[("jaqra", &["Tense=Pres"]), ("qara", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Samoan seed catalog (Polynesian VSO with `le` article and `lē` negation).
    pub fn seed_samoan() -> Self {
        let sm = "sm";
        Self {
            languages: vec![language_record(sm).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(sm, UPos::Det, "le", &[("le", &["Definite=Def"])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(sm, UPos::Part, "lē", &[("lē", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(sm, UPos::Noun, "fale", &[("fale", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(sm, UPos::Adj, "tele", &[("tele", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(sm, UPos::Noun, "taifau", &[("taifau", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(sm, UPos::Noun, "tusi", &[("tusi", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(sm, UPos::Noun, "tamaitiiti", &[("tamaitiiti", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(sm, UPos::Verb, "vaai", &[("vaai", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(sm, UPos::Verb, "faitau", &[("faitau", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tongan seed catalog (Polynesian VSO with `he` article, macrons, and `ʻikai` negation).
    pub fn seed_tongan() -> Self {
        let to = "to";
        Self {
            languages: vec![language_record(to).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(to, UPos::Det, "he", &[("he", &["Definite=Def"])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(to, UPos::Part, "ʻikai", &[("ʻikai", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(to, UPos::Noun, "fale", &[("fale", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(to, UPos::Adj, "lahi", &[("lahi", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(to, UPos::Noun, "kulī", &[("kulī", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(to, UPos::Noun, "tohi", &[("tohi", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(to, UPos::Noun, "tamasiʻi", &[("tamasiʻi", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(to, UPos::Verb, "sio", &[("sio", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(to, UPos::Verb, "lau", &[("lau", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Fijian seed catalog (Austronesian VOS with `na` article and `sega` negation).
    pub fn seed_fijian() -> Self {
        let fj = "fj";
        Self {
            languages: vec![language_record(fj).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(fj, UPos::Det, "na", &[("na", &["Definite=Def"])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(fj, UPos::Part, "sega", &[("sega", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(fj, UPos::Noun, "vale", &[("vale", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(fj, UPos::Adj, "levu", &[("levu", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(fj, UPos::Noun, "koli", &[("koli", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(fj, UPos::Noun, "ivola", &[("ivola", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(fj, UPos::Noun, "gone", &[("gone", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(fj, UPos::Verb, "raica", &[("raica", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(fj, UPos::Verb, "wilika", &[("wilika", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Chichewa seed catalog (Bantu SVO with synthetic tense prefixes).
    pub fn seed_chichewa() -> Self {
        let ny = "ny";
        Self {
            languages: vec![language_record(ny).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ny, UPos::Noun, "nyumba", &[("nyumba", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ny, UPos::Adj, "yaikulu", &[("yaikulu", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ny, UPos::Noun, "galu", &[("galu", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ny, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ny, UPos::Noun, "mwana", &[("mwana", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ny,
                        UPos::Verb,
                        "kuona",
                        &[
                            ("amaona", &["Tense=Pres"]),
                            ("anaona", &["Tense=Past"]),
                            ("adzaona", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ny,
                        UPos::Verb,
                        "kuwerenga",
                        &[
                            ("amawerenga", &["Tense=Pres"]),
                            ("anawerenga", &["Tense=Past"]),
                            ("adzawerenga", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Lingala seed catalog (Bantu SVO with `ezali` copula and tense affixes).
    pub fn seed_lingala() -> Self {
        let ln = "ln";
        Self {
            languages: vec![language_record(ln).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ln,
                        UPos::Aux,
                        "kozala",
                        &[
                            ("ezali", &["Tense=Pres"]),
                            ("ezalaki", &["Tense=Past"]),
                            ("ekozala", &["Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ln, UPos::Noun, "ndako", &[("ndako", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ln, UPos::Adj, "monene", &[("monene", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ln, UPos::Noun, "mbwa", &[("mbwa", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ln, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ln, UPos::Noun, "mwana", &[("mwana", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ln,
                        UPos::Verb,
                        "komona",
                        &[
                            ("amoni", &["Tense=Pres"]),
                            ("amonaki", &["Tense=Past"]),
                            ("akomona", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ln,
                        UPos::Verb,
                        "kotanga",
                        &[
                            ("atangi", &["Tense=Pres"]),
                            ("atangaki", &["Tense=Past"]),
                            ("akotanga", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Oromo seed catalog (Cushitic SOV with `dha` copula and fused negative `miti`).
    pub fn seed_oromo() -> Self {
        let om = "om";
        Self {
            languages: vec![language_record(om).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        om,
                        UPos::Aux,
                        "dha",
                        &[
                            ("dha", &["Tense=Pres"]),
                            ("miti", &["Polarity=Neg", "Tense=Pres"]),
                            ("ture", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(om, UPos::Noun, "mana", &[("mana", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(om, UPos::Adj, "guddaa", &[("guddaa", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(om, UPos::Noun, "saree", &[("saree", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(om, UPos::Noun, "kitaaba", &[("kitaaba", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(om, UPos::Noun, "mucaa", &[("mucaa", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        om,
                        UPos::Verb,
                        "arguu",
                        &[("arga", &["Tense=Pres"]), ("arge", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        om,
                        UPos::Verb,
                        "dubbisuu",
                        &[("dubbisa", &["Tense=Pres"]), ("dubbise", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Wolof seed catalog (Niger-Congo SVO with post-nominal definite `gi` and `du` negation).
    pub fn seed_wolof() -> Self {
        let wo = "wo";
        Self {
            languages: vec![language_record(wo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(wo, UPos::Det, "gi", &[("gi", &["Definite=Def"])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(wo, UPos::Part, "du", &[("du", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(wo, UPos::Noun, "kër", &[("kër", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(wo, UPos::Adj, "mag", &[("mag", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(wo, UPos::Noun, "xaj", &[("xaj", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(wo, UPos::Noun, "téere", &[("téere", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(wo, UPos::Noun, "xale", &[("xale", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(wo, UPos::Verb, "gis", &[("gis", &[])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(wo, UPos::Verb, "jàng", &[("jàng", &[])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Sardinian seed catalog (Romance SVO with `su`/`sa` articles and `est`/`no`).
    pub fn seed_sardinian() -> Self {
        let sc = "sc";
        Self {
            languages: vec![language_record(sc).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        sc,
                        UPos::Det,
                        "su",
                        &[
                            ("su", &["Definite=Def", "Gender=Masc"]),
                            ("sa", &["Definite=Def", "Gender=Fem"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        sc,
                        UPos::Aux,
                        "èssere",
                        &[("est", &["Tense=Pres"]), ("fit", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(sc, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(sc, UPos::Noun, "domo", &[("domo", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        sc,
                        UPos::Adj,
                        "mannu",
                        &[("mannu", &["Gender=Masc"]), ("manna", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(sc, UPos::Noun, "cane", &[("cane", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(sc, UPos::Noun, "libru", &[("libru", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        sc,
                        UPos::Noun,
                        "pitzinnu",
                        &[("pitzinnu", &["Gender=Masc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sc,
                        UPos::Verb,
                        "bidere",
                        &[("bidet", &["Tense=Pres"]), ("bidit", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sc,
                        UPos::Verb,
                        "lèghere",
                        &[("leghet", &["Tense=Pres"]), ("leghit", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The West Frisian seed catalog (West Germanic SVO with `de`/`it` articles and `is`/`net`).
    pub fn seed_west_frisian() -> Self {
        let fy = "fy";
        Self {
            languages: vec![language_record(fy).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        fy,
                        UPos::Det,
                        "de",
                        &[
                            ("de", &["Definite=Def", "Gender=Com"]),
                            ("it", &["Definite=Def", "Gender=Neut"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        fy,
                        UPos::Aux,
                        "wêze",
                        &[("is", &["Tense=Pres"]), ("wie", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(fy, UPos::Part, "net", &[("net", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(fy, UPos::Noun, "hûs", &[("hûs", &["Gender=Neut"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(fy, UPos::Adj, "grut", &[("grut", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(fy, UPos::Noun, "hûn", &[("hûn", &["Gender=Com"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(fy, UPos::Noun, "boek", &[("boek", &["Gender=Neut"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(fy, UPos::Noun, "bern", &[("bern", &["Gender=Neut"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        fy,
                        UPos::Verb,
                        "sjen",
                        &[("sjocht", &["Tense=Pres"]), ("seach", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        fy,
                        UPos::Verb,
                        "lêze",
                        &[("lêst", &["Tense=Pres"]), ("lies", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Faroese seed catalog (North Germanic SVO with three-gender adjectives and `er`/`ikki`).
    pub fn seed_faroese() -> Self {
        let fo = "fo";
        Self {
            languages: vec![language_record(fo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        fo,
                        UPos::Aux,
                        "vera",
                        &[("er", &["Tense=Pres"]), ("var", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(fo, UPos::Part, "ikki", &[("ikki", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        fo,
                        UPos::Noun,
                        "hús",
                        &[("hús", &["Case=Acc,Nom", "Gender=Neut"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        fo,
                        UPos::Adj,
                        "stórur",
                        &[
                            ("stórur", &["Gender=Masc"]),
                            ("stór", &["Gender=Fem"]),
                            ("stórt", &["Gender=Neut"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        fo,
                        UPos::Noun,
                        "hundur",
                        &[
                            ("hundur", &["Case=Nom", "Gender=Masc"]),
                            ("hund", &["Case=Acc", "Gender=Masc"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        fo,
                        UPos::Noun,
                        "bók",
                        &[("bók", &["Case=Acc,Nom", "Gender=Fem"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        fo,
                        UPos::Noun,
                        "barn",
                        &[("barn", &["Case=Acc,Nom", "Gender=Neut"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        fo,
                        UPos::Verb,
                        "síggja",
                        &[("sær", &["Tense=Pres"]), ("sá", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        fo,
                        UPos::Verb,
                        "lesa",
                        &[("lesur", &["Tense=Pres"]), ("las", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Occitan seed catalog (Romance SVO with `lo`/`la` elision `l'ostal` and `es`/`pas`).
    pub fn seed_occitan() -> Self {
        let oc = "oc";
        Self {
            languages: vec![language_record(oc).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        oc,
                        UPos::Det,
                        "lo",
                        &[
                            ("lo", &["Definite=Def", "Gender=Masc"]),
                            ("la", &["Definite=Def", "Gender=Fem"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        oc,
                        UPos::Aux,
                        "èsser",
                        &[
                            ("es", &["Tense=Pres"]),
                            ("èra", &["Tense=Past"]),
                            ("serà", &["Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(oc, UPos::Part, "pas", &[("pas", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(oc, UPos::Noun, "ostal", &[("ostal", &["Gender=Masc"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        oc,
                        UPos::Adj,
                        "grand",
                        &[("grand", &["Gender=Masc"]), ("granda", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(oc, UPos::Noun, "can", &[("can", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(oc, UPos::Noun, "libre", &[("libre", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(oc, UPos::Noun, "enfant", &[("enfant", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        oc,
                        UPos::Verb,
                        "veire",
                        &[
                            ("vei", &["Tense=Pres"]),
                            ("vegèt", &["Tense=Past"]),
                            ("veirà", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        oc,
                        UPos::Verb,
                        "legir",
                        &[
                            ("legís", &["Tense=Pres"]),
                            ("legiguèt", &["Tense=Past"]),
                            ("legirà", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Breton seed catalog (Brythonic Celtic SVO with `zo`/`oa`/`vo` copula and `ket` negation).
    pub fn seed_breton() -> Self {
        let br = "br";
        Self {
            languages: vec![language_record(br).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        br,
                        UPos::Aux,
                        "bezañ",
                        &[
                            ("zo", &["Tense=Pres"]),
                            ("n'eo", &["Polarity=Neg", "Tense=Pres"]),
                            ("oa", &["Tense=Past"]),
                            ("n'oa", &["Polarity=Neg", "Tense=Past"]),
                            ("vo", &["Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(br, UPos::Part, "ket", &[("ket", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(br, UPos::Noun, "ti", &[("ti", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(br, UPos::Adj, "bras", &[("bras", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(br, UPos::Noun, "ki", &[("ki", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(br, UPos::Noun, "levr", &[("levr", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(br, UPos::Noun, "bugel", &[("bugel", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        br,
                        UPos::Verb,
                        "gwelout",
                        &[
                            ("gwel", &["Tense=Pres"]),
                            ("gwelas", &["Tense=Past"]),
                            ("gwelo", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        br,
                        UPos::Verb,
                        "lenn",
                        &[
                            ("lenn", &["Tense=Pres"]),
                            ("lennas", &["Tense=Past"]),
                            ("lenno", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Bashkir seed catalog (Turkic Cyrillic SOV with `ҙур`, `өйҙө`, and `түгел` negation).
    pub fn seed_bashkir() -> Self {
        let ba = "ba";
        Self {
            languages: vec![language_record(ba).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ba, UPos::Part, "түгел", &[("түгел", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ba,
                        UPos::Noun,
                        "өй",
                        &[("өй", &["Case=Nom"]), ("өйҙө", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ba, UPos::Adj, "ҙур", &[("ҙур", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ba,
                        UPos::Noun,
                        "эт",
                        &[("эт", &["Case=Nom"]), ("этте", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ba,
                        UPos::Noun,
                        "китап",
                        &[("китап", &["Case=Nom"]), ("китапты", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ba,
                        UPos::Noun,
                        "бала",
                        &[("бала", &["Case=Nom"]), ("баланы", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ba,
                        UPos::Verb,
                        "күреү",
                        &[
                            ("күрә", &["Tense=Pres"]),
                            ("күрҙе", &["Tense=Past"]),
                            ("күрәсәк", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ba,
                        UPos::Verb,
                        "уҡыу",
                        &[
                            ("уҡый", &["Tense=Pres"]),
                            ("уҡыны", &["Tense=Past"]),
                            ("уҡыясаҡ", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Chuvash seed catalog (Oghur Turkic Cyrillic SOV with `ӑ`/`ӗ`/`ӳ` and `мар` negation).
    pub fn seed_chuvash() -> Self {
        let cv = "cv";
        Self {
            languages: vec![language_record(cv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(cv, UPos::Part, "мар", &[("мар", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        cv,
                        UPos::Noun,
                        "пӳрт",
                        &[("пӳрт", &["Case=Nom"]), ("пӳрте", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(cv, UPos::Adj, "пысӑк", &[("пысӑк", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        cv,
                        UPos::Noun,
                        "йытӑ",
                        &[("йытӑ", &["Case=Nom"]), ("йытта", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        cv,
                        UPos::Noun,
                        "кӗнеке",
                        &[("кӗнеке", &["Case=Nom"]), ("кӗнекене", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        cv,
                        UPos::Noun,
                        "ача",
                        &[("ача", &["Case=Nom"]), ("ачана", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        cv,
                        UPos::Verb,
                        "кур",
                        &[
                            ("курать", &["Tense=Pres"]),
                            ("курчӗ", &["Tense=Past"]),
                            ("курӗ", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        cv,
                        UPos::Verb,
                        "вула",
                        &[
                            ("вулать", &["Tense=Pres"]),
                            ("вуларӗ", &["Tense=Past"]),
                            ("вулӗ", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Luganda seed catalog (Bantu SVO with bare predicates, `si` negation, and noun-class verb agreement).
    pub fn seed_luganda() -> Self {
        let lg = "lg";
        Self {
            languages: vec![language_record(lg).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(lg, UPos::Part, "si", &[("si", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        lg,
                        UPos::Noun,
                        "ennyumba",
                        &[("ennyumba", &["NounClass=Bantu9"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(lg, UPos::Adj, "nnene", &[("nnene", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(lg, UPos::Noun, "embwa", &[("embwa", &["NounClass=Bantu9"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        lg,
                        UPos::Noun,
                        "ekitabo",
                        &[("ekitabo", &["NounClass=Bantu7"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        lg,
                        UPos::Noun,
                        "omwana",
                        &[("omwana", &["NounClass=Bantu1"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        lg,
                        UPos::Verb,
                        "okulaba",
                        &[
                            ("alaba", &["NounClass=Bantu1", "Tense=Pres"]),
                            ("yalaba", &["NounClass=Bantu1", "Tense=Past"]),
                            ("aliraba", &["NounClass=Bantu1", "Tense=Fut"]),
                            ("eraba", &["NounClass=Bantu9", "Tense=Pres"]),
                            ("yalaba", &["NounClass=Bantu9", "Tense=Past"]),
                            ("eriraba", &["NounClass=Bantu9", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        lg,
                        UPos::Verb,
                        "okusoma",
                        &[
                            ("asoma", &["NounClass=Bantu1", "Tense=Pres"]),
                            ("yasoma", &["NounClass=Bantu1", "Tense=Past"]),
                            ("alisoma", &["NounClass=Bantu1", "Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kalaallisut (Greenlandic) seed catalog (Eskimo-Aleut SOV with ergative/relative transitive subjects and polysynthetic suffixal negation).
    pub fn seed_kalaallisut() -> Self {
        let kl = "kl";
        Self {
            languages: vec![language_record(kl).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        kl,
                        UPos::Noun,
                        "illu",
                        &[("illu", &["Case=Abs"]), ("illup", &["Case=Erg"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        kl,
                        UPos::Adj,
                        "angivoq",
                        &[("angivoq", &[]), ("anginngilaq", &["Polarity=Neg"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        kl,
                        UPos::Noun,
                        "qimmeq",
                        &[("qimmeq", &["Case=Abs"]), ("qimmip", &["Case=Erg"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        kl,
                        UPos::Noun,
                        "atuagaq",
                        &[("atuagaq", &["Case=Abs"]), ("atuakkap", &["Case=Erg"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        kl,
                        UPos::Noun,
                        "meeraq",
                        &[("meeraq", &["Case=Abs"]), ("meerap", &["Case=Erg"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        kl,
                        UPos::Verb,
                        "takuvaa",
                        &[
                            ("takuaa", &["Tense=Pres"]),
                            ("takunngilaa", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kl,
                        UPos::Verb,
                        "atuarpaa",
                        &[
                            ("atuarpaa", &["Tense=Pres"]),
                            ("atuanngilaa", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Aymara seed catalog (Aymaran SOV with bare predicates, `janiw` negation, and synthetic tenses).
    pub fn seed_aymara() -> Self {
        let ay = "ay";
        Self {
            languages: vec![language_record(ay).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ay, UPos::Part, "janiw", &[("janiw", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ay, UPos::Noun, "uta", &[("uta", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ay, UPos::Adj, "jach'a", &[("jach'a", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ay, UPos::Noun, "anu", &[("anu", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ay, UPos::Noun, "panka", &[("panka", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ay, UPos::Noun, "wawa", &[("wawa", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ay,
                        UPos::Verb,
                        "uñjaña",
                        &[
                            ("uñji", &["Tense=Pres"]),
                            ("uñjäna", &["Tense=Past"]),
                            ("uñjani", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ay,
                        UPos::Verb,
                        "ulljaña",
                        &[
                            ("ullji", &["Tense=Pres"]),
                            ("ulljäna", &["Tense=Past"]),
                            ("ulljani", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Scottish Gaelic seed catalog (Goidelic Celtic VSO with `tha`/`chan eil` copula and `chan` negation).
    pub fn seed_scottish_gaelic() -> Self {
        let gd = "gd";
        Self {
            languages: vec![language_record(gd).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(gd, UPos::Det, "an", &[("an", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        gd,
                        UPos::Aux,
                        "bi",
                        &[
                            ("tha", &["Tense=Pres"]),
                            ("eil", &["Polarity=Neg", "Tense=Pres"]),
                            ("bha", &["Tense=Past"]),
                            ("robh", &["Polarity=Neg", "Tense=Past"]),
                            ("bidh", &["Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(gd, UPos::Part, "chan", &[("chan", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(gd, UPos::Noun, "taigh", &[("taigh", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(gd, UPos::Adj, "mòr", &[("mòr", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(gd, UPos::Noun, "cù", &[("cù", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(gd, UPos::Noun, "leabhar", &[("leabhar", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(gd, UPos::Noun, "pàiste", &[("pàiste", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        gd,
                        UPos::Verb,
                        "faic",
                        &[
                            ("chì", &["Tense=Pres"]),
                            ("fhaic", &["Polarity=Neg", "Tense=Pres"]),
                            ("chunnaic", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        gd,
                        UPos::Verb,
                        "leugh",
                        &[("leughaidh", &["Tense=Pres"]), ("leugh", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Galician seed catalog (Western Romance SVO with `o`/`a` articles and `é`/`non`).
    pub fn seed_galician() -> Self {
        let gl = "gl";
        Self {
            languages: vec![language_record(gl).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        gl,
                        UPos::Det,
                        "o",
                        &[("o", &["Gender=Masc"]), ("a", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        gl,
                        UPos::Aux,
                        "ser",
                        &[
                            ("é", &["Tense=Pres"]),
                            ("era", &["Tense=Past"]),
                            ("será", &["Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(gl, UPos::Part, "non", &[("non", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(gl, UPos::Noun, "casa", &[("casa", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(gl, UPos::Adj, "grande", &[("grande", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(gl, UPos::Noun, "can", &[("can", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(gl, UPos::Noun, "libro", &[("libro", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(gl, UPos::Noun, "neno", &[("neno", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        gl,
                        UPos::Verb,
                        "ver",
                        &[
                            ("ve", &["Tense=Pres"]),
                            ("viu", &["Tense=Past"]),
                            ("verá", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        gl,
                        UPos::Verb,
                        "ler",
                        &[
                            ("le", &["Tense=Pres"]),
                            ("leu", &["Tense=Past"]),
                            ("lerá", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Northern Sámi seed catalog (Uralic SVO with connegative `ii leat` and consonant gradation).
    pub fn seed_northern_sami() -> Self {
        let se = "se";
        Self {
            languages: vec![language_record(se).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        se,
                        UPos::Aux,
                        "leat",
                        &[
                            ("lea", &["Tense=Pres"]),
                            ("leat", &["Polarity=Neg", "Tense=Pres"]),
                            ("lei", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(se, UPos::Part, "ii", &[("ii", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        se,
                        UPos::Noun,
                        "viessu",
                        &[("viessu", &["Case=Nom"]), ("viesu", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(se, UPos::Adj, "stuoris", &[("stuoris", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        se,
                        UPos::Noun,
                        "beana",
                        &[("beana", &["Case=Nom"]), ("beatnaga", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        se,
                        UPos::Noun,
                        "girji",
                        &[("girji", &["Case=Nom"]), ("girjji", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        se,
                        UPos::Noun,
                        "mánná",
                        &[("mánná", &["Case=Nom"]), ("máná", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        se,
                        UPos::Verb,
                        "oaidnit",
                        &[
                            ("oaidná", &["Tense=Pres"]),
                            ("oainne", &["Polarity=Neg", "Tense=Pres"]),
                            ("oinnii", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        se,
                        UPos::Verb,
                        "lohkat",
                        &[
                            ("lohká", &["Tense=Pres"]),
                            ("loga", &["Polarity=Neg", "Tense=Pres"]),
                            ("logai", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kabyle (Berber) seed catalog (Afro-Asiatic SVO with bare stative predicates and `ur` negation).
    pub fn seed_kabyle() -> Self {
        let kab = "kab";
        Self {
            languages: vec![language_record(kab).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(kab, UPos::Part, "ur", &[("ur", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(kab, UPos::Noun, "axxam", &[("axxam", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(kab, UPos::Adj, "meqqer", &[("meqqer", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(kab, UPos::Noun, "aqjun", &[("aqjun", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(kab, UPos::Noun, "adlis", &[("adlis", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(kab, UPos::Noun, "aqrur", &[("aqrur", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        kab,
                        UPos::Verb,
                        "wali",
                        &[("yettwali", &["Tense=Pres"]), ("iwala", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kab,
                        UPos::Verb,
                        "ɣer",
                        &[("yeqqar", &["Tense=Pres"]), ("yeɣra", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kikuyu seed catalog (Bantu SVO with `nĩ`/`ti` copula and Bantu noun-class verb agreement).
    pub fn seed_kikuyu() -> Self {
        let ki = "ki";
        Self {
            languages: vec![language_record(ki).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ki,
                        UPos::Aux,
                        "nĩ",
                        &[
                            ("nĩ", &["Tense=Pres"]),
                            ("ti", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ki, UPos::Part, "ti", &[("ti", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ki,
                        UPos::Noun,
                        "nyũmba",
                        &[("nyũmba", &["NounClass=Bantu9"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ki, UPos::Adj, "nene", &[("nene", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ki, UPos::Noun, "ngui", &[("ngui", &["NounClass=Bantu9"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ki, UPos::Noun, "ibuku", &[("ibuku", &["NounClass=Bantu5"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ki, UPos::Noun, "mwana", &[("mwana", &["NounClass=Bantu1"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ki,
                        UPos::Verb,
                        "kuona",
                        &[
                            ("onaga", &["NounClass=Bantu1", "Tense=Pres"]),
                            ("onire", &["NounClass=Bantu1", "Tense=Past"]),
                            ("yonaga", &["NounClass=Bantu9", "Tense=Pres"]),
                            ("yonire", &["NounClass=Bantu9", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ki,
                        UPos::Verb,
                        "gũthoma",
                        &[
                            ("athomaga", &["NounClass=Bantu1", "Tense=Pres"]),
                            ("athomire", &["NounClass=Bantu1", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Akan (Twi) seed catalog (Kwa SVO with `yɛ`/`nyɛ` copula and nasal verbal negation).
    pub fn seed_akan() -> Self {
        let ak = "ak";
        Self {
            languages: vec![language_record(ak).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ak,
                        UPos::Aux,
                        "yɛ",
                        &[
                            ("yɛ", &["Tense=Pres"]),
                            ("nyɛ", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ak, UPos::Noun, "ofie", &[("ofie", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ak, UPos::Adj, "kɛse", &[("kɛse", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ak, UPos::Noun, "ɔkraman", &[("ɔkraman", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ak, UPos::Noun, "nhoma", &[("nhoma", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ak, UPos::Noun, "abofra", &[("abofra", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ak,
                        UPos::Verb,
                        "hu",
                        &[
                            ("hu", &["Tense=Pres"]),
                            ("nhu", &["Polarity=Neg", "Tense=Pres"]),
                            ("huu", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ak,
                        UPos::Verb,
                        "kenkan",
                        &[
                            ("kenkan", &["Tense=Pres"]),
                            ("nkenkan", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Ewe seed catalog (Kwa SVO with postposed definite article `la` and `me-` negation).
    pub fn seed_ewe() -> Self {
        let ee = "ee";
        Self {
            languages: vec![language_record(ee).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ee, UPos::Det, "la", &[("la", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(ee, UPos::Noun, "aƒe", &[("aƒe", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        ee,
                        UPos::Adj,
                        "lolo",
                        &[("lolo", &[]), ("melolo", &["Polarity=Neg"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ee, UPos::Noun, "avu", &[("avu", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ee, UPos::Noun, "agbalẽ", &[("agbalẽ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ee, UPos::Noun, "ɖevi", &[("ɖevi", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ee,
                        UPos::Verb,
                        "kpɔ",
                        &[
                            ("kpɔa", &["Tense=Pres"]),
                            ("mekpɔa", &["Polarity=Neg", "Tense=Pres"]),
                            ("kpɔ", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ee,
                        UPos::Verb,
                        "xlẽ",
                        &[
                            ("xlẽa", &["Tense=Pres"]),
                            ("mexlẽa", &["Polarity=Neg", "Tense=Pres"]),
                            ("xlẽ", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Yakut (Sakha) seed catalog (Siberian Turkic SOV in Cyrillic with `буолбатах` and `-бөт` negation).
    pub fn seed_yakut() -> Self {
        let sah = "sah";
        Self {
            languages: vec![language_record(sah).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        sah,
                        UPos::Part,
                        "буолбатах",
                        &[("буолбатах", &["Polarity=Neg"])],
                    ),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        sah,
                        UPos::Noun,
                        "дьиэ",
                        &[("дьиэ", &["Case=Nom"]), ("дьиэни", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(sah, UPos::Adj, "улахан", &[("улахан", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        sah,
                        UPos::Noun,
                        "ыт",
                        &[("ыт", &["Case=Nom"]), ("ыты", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        sah,
                        UPos::Noun,
                        "кинигэ",
                        &[("кинигэ", &["Case=Nom"]), ("кинигэни", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        sah,
                        UPos::Noun,
                        "оҕо",
                        &[("оҕо", &["Case=Nom"]), ("оҕону", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sah,
                        UPos::Verb,
                        "көр",
                        &[
                            ("көрөр", &["Tense=Pres"]),
                            ("көрбөт", &["Polarity=Neg", "Tense=Pres"]),
                            ("көрбүтэ", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sah,
                        UPos::Verb,
                        "аах",
                        &[
                            ("ааҕар", &["Tense=Pres"]),
                            ("аахпат", &["Polarity=Neg", "Tense=Pres"]),
                            ("аахпыта", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Ossetian seed catalog (Northeastern Iranian SOV in Cyrillic `ӕ` with `у`/`нӕу` copula and `нӕ` negation).
    pub fn seed_ossetian() -> Self {
        let os = "os";
        Self {
            languages: vec![language_record(os).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        os,
                        UPos::Aux,
                        "уын",
                        &[
                            ("у", &["Tense=Pres"]),
                            ("нӕу", &["Polarity=Neg", "Tense=Pres"]),
                            ("уыди", &["Tense=Past"]),
                            ("уыдзӕн", &["Tense=Fut"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(os, UPos::Part, "нӕ", &[("нӕ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(os, UPos::Noun, "хӕдзар", &[("хӕдзар", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(os, UPos::Adj, "стыр", &[("стыр", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(os, UPos::Noun, "куыдз", &[("куыдз", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(os, UPos::Noun, "чиныг", &[("чиныг", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(os, UPos::Noun, "сывӕллон", &[("сывӕллон", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        os,
                        UPos::Verb,
                        "уынын",
                        &[
                            ("уыны", &["Tense=Pres"]),
                            ("федта", &["Tense=Past"]),
                            ("уындзӕн", &["Tense=Fut"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        os,
                        UPos::Verb,
                        "кӕсын",
                        &[("кӕсы", &["Tense=Pres"]), ("бакасти", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Yiddish seed catalog (Germanic SVO in Hebrew script with `דער`/`דעם`/`דאָס`/`די` articles and `נישט`).
    pub fn seed_yiddish() -> Self {
        let yi = "yi";
        Self {
            languages: vec![language_record(yi).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        yi,
                        UPos::Det,
                        "דער",
                        &[
                            ("דער", &["Case=Nom", "Gender=Masc"]),
                            ("דעם", &["Case=Acc", "Gender=Masc"]),
                            ("דאָס", &["Case=Acc,Nom", "Gender=Neut"]),
                            ("די", &["Case=Acc,Nom", "Gender=Fem"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(yi, UPos::Aux, "זײַן", &[("איז", &["Tense=Pres"])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(yi, UPos::Part, "נישט", &[("נישט", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        yi,
                        UPos::Noun,
                        "הויז",
                        &[("הויז", &["Case=Acc,Nom", "Gender=Neut"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(yi, UPos::Adj, "גרויס", &[("גרויס", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        yi,
                        UPos::Noun,
                        "הונט",
                        &[("הונט", &["Case=Acc,Nom", "Gender=Masc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        yi,
                        UPos::Noun,
                        "בוך",
                        &[("בוך", &["Case=Acc,Nom", "Gender=Neut"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        yi,
                        UPos::Noun,
                        "קינד",
                        &[("קינד", &["Case=Acc,Nom", "Gender=Neut"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(yi, UPos::Verb, "זען", &[("זעט", &["Tense=Pres"])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        yi,
                        UPos::Verb,
                        "לייענען",
                        &[("לייענט", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Romansh seed catalog (Rhaeto-Romance SVO with `il`/`la`, `è`, and `betg` negation).
    pub fn seed_romansh() -> Self {
        let rm = "rm";
        Self {
            languages: vec![language_record(rm).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        rm,
                        UPos::Det,
                        "il",
                        &[("il", &["Gender=Masc"]), ("la", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        rm,
                        UPos::Aux,
                        "esser",
                        &[("è", &["Tense=Pres"]), ("era", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(rm, UPos::Part, "betg", &[("betg", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(rm, UPos::Noun, "chasa", &[("chasa", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        rm,
                        UPos::Adj,
                        "grond",
                        &[("grond", &["Gender=Masc"]), ("gronda", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(rm, UPos::Noun, "chaun", &[("chaun", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(rm, UPos::Noun, "cudesch", &[("cudesch", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(rm, UPos::Noun, "uffant", &[("uffant", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        rm,
                        UPos::Verb,
                        "vesair",
                        &[("vesa", &["Tense=Pres"]), ("veseva", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        rm,
                        UPos::Verb,
                        "leger",
                        &[("legia", &["Tense=Pres"]), ("legeva", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Corsican seed catalog (Italo-Dalmatian Romance SVO with `u`/`a`, `hè`, and `ùn` negation).
    pub fn seed_corsican() -> Self {
        let co = "co";
        Self {
            languages: vec![language_record(co).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        co,
                        UPos::Det,
                        "u",
                        &[("u", &["Gender=Masc"]), ("a", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        co,
                        UPos::Aux,
                        "esse",
                        &[("hè", &["Tense=Pres"]), ("era", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(co, UPos::Part, "ùn", &[("ùn", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(co, UPos::Noun, "casa", &[("casa", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(co, UPos::Adj, "grande", &[("grande", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(co, UPos::Noun, "cane", &[("cane", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(co, UPos::Noun, "libru", &[("libru", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(co, UPos::Noun, "zitellu", &[("zitellu", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        co,
                        UPos::Verb,
                        "vede",
                        &[("vede", &["Tense=Pres"]), ("vedia", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        co,
                        UPos::Verb,
                        "leghje",
                        &[("leghje", &["Tense=Pres"]), ("leghjia", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Manx seed catalog (Goidelic Celtic VSO with `ta`/`cha nel` copula and `yn` article).
    pub fn seed_manx() -> Self {
        let gv = "gv";
        Self {
            languages: vec![language_record(gv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(gv, UPos::Det, "yn", &[("yn", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        gv,
                        UPos::Aux,
                        "ve",
                        &[
                            ("ta", &["Tense=Pres"]),
                            ("nel", &["Polarity=Neg", "Tense=Pres"]),
                            ("va", &["Tense=Past"]),
                            ("row", &["Polarity=Neg", "Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(gv, UPos::Part, "cha", &[("cha", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(gv, UPos::Noun, "thie", &[("thie", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(gv, UPos::Adj, "mooar", &[("mooar", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(gv, UPos::Noun, "moddey", &[("moddey", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(gv, UPos::Noun, "lioar", &[("lioar", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(gv, UPos::Noun, "paitchey", &[("paitchey", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        gv,
                        UPos::Verb,
                        "fakin",
                        &[
                            ("hee", &["Tense=Fut"]),
                            ("vaik", &["Polarity=Neg", "Tense=Past"]),
                            ("honnick", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        gv,
                        UPos::Verb,
                        "lhaih",
                        &[("lhaihee", &["Tense=Fut"]), ("lhaih", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Cornish seed catalog (Brythonic Celtic SVO with `an`, `yw`, and `nyns` negation).
    pub fn seed_cornish() -> Self {
        let kw = "kw";
        Self {
            languages: vec![language_record(kw).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(kw, UPos::Det, "an", &[("an", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(
                        kw,
                        UPos::Aux,
                        "bos",
                        &[("yw", &["Tense=Pres"]), ("o", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(kw, UPos::Part, "nyns", &[("nyns", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(kw, UPos::Noun, "chi", &[("chi", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(kw, UPos::Adj, "bras", &[("bras", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(kw, UPos::Noun, "ki", &[("ki", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(kw, UPos::Noun, "lyver", &[("lyver", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(kw, UPos::Noun, "flogh", &[("flogh", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        kw,
                        UPos::Verb,
                        "gweles",
                        &[("gwel", &["Tense=Pres"]), ("gwelas", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kw,
                        UPos::Verb,
                        "redya",
                        &[("red", &["Tense=Pres"]), ("redyas", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Mari seed catalog (Uralic SOV in Cyrillic with `огыл` negation and `-ым` accusative).
    pub fn seed_mari() -> Self {
        let chm = "chm";
        Self {
            languages: vec![language_record(chm).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(chm, UPos::Part, "огыл", &[("огыл", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        chm,
                        UPos::Noun,
                        "пӧрт",
                        &[("пӧрт", &["Case=Nom"]), ("пӧртым", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(chm, UPos::Adj, "кугу", &[("кугу", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        chm,
                        UPos::Noun,
                        "пий",
                        &[("пий", &["Case=Nom"]), ("пийым", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        chm,
                        UPos::Noun,
                        "книга",
                        &[("книга", &["Case=Nom"]), ("книгам", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        chm,
                        UPos::Noun,
                        "йоча",
                        &[("йоча", &["Case=Nom"]), ("йочам", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        chm,
                        UPos::Verb,
                        "ужаш",
                        &[("ужеш", &["Tense=Pres"]), ("ужын", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        chm,
                        UPos::Verb,
                        "лудаш",
                        &[("лудеш", &["Tense=Pres"]), ("лудын", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Udmurt seed catalog (Permic Uralic SOV in Cyrillic with `ӧвӧл` negation and `-ез` accusative).
    pub fn seed_udmurt() -> Self {
        let udm = "udm";
        Self {
            languages: vec![language_record(udm).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(udm, UPos::Part, "ӧвӧл", &[("ӧвӧл", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        udm,
                        UPos::Noun,
                        "корка",
                        &[("корка", &["Case=Nom"]), ("коркаез", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(udm, UPos::Adj, "бадӟым", &[("бадӟым", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        udm,
                        UPos::Noun,
                        "пуны",
                        &[("пуны", &["Case=Nom"]), ("пуныез", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        udm,
                        UPos::Noun,
                        "книга",
                        &[("книга", &["Case=Nom"]), ("книгаез", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        udm,
                        UPos::Noun,
                        "пинал",
                        &[("пинал", &["Case=Nom"]), ("пиналэз", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        udm,
                        UPos::Verb,
                        "адӟыны",
                        &[("адӟе", &["Tense=Pres"]), ("адӟиз", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        udm,
                        UPos::Verb,
                        "лыдӟыны",
                        &[("лыдӟе", &["Tense=Pres"]), ("лыдӟиз", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Komi seed catalog (Permic Uralic SVO in Cyrillic with `абу` negation).
    pub fn seed_komi() -> Self {
        let kv = "kv";
        Self {
            languages: vec![language_record(kv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(kv, UPos::Part, "абу", &[("абу", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(kv, UPos::Noun, "керка", &[("керка", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(kv, UPos::Adj, "ыджыд", &[("ыджыд", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(kv, UPos::Noun, "пон", &[("пон", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(kv, UPos::Noun, "небӧг", &[("небӧг", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(kv, UPos::Noun, "кага", &[("кага", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        kv,
                        UPos::Verb,
                        "аддзыны",
                        &[("аддзӧ", &["Tense=Pres"]), ("аддзис", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kv,
                        UPos::Verb,
                        "лыддьыны",
                        &[("лыддьӧ", &["Tense=Pres"]), ("лыддис", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Buryat seed catalog (Mongolic SOV in Cyrillic with `бэшэ` negation).
    pub fn seed_buryat() -> Self {
        let bua = "bua";
        Self {
            languages: vec![language_record(bua).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(bua, UPos::Part, "бэшэ", &[("бэшэ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(bua, UPos::Noun, "гэр", &[("гэр", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(bua, UPos::Adj, "томо", &[("томо", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(bua, UPos::Noun, "нохой", &[("нохой", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(bua, UPos::Noun, "ном", &[("ном", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(bua, UPos::Noun, "үхибүүн", &[("үхибүүн", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        bua,
                        UPos::Verb,
                        "хараха",
                        &[("харана", &["Tense=Pres"]), ("хараа", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        bua,
                        UPos::Verb,
                        "уншаха",
                        &[("уншана", &["Tense=Pres"]), ("уншаа", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Fula (Fulfulde) seed catalog (Atlantic Niger-Congo SVO with bare predicates and `wonaa` negation).
    pub fn seed_fula() -> Self {
        let ff = "ff";
        Self {
            languages: vec![language_record(ff).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ff, UPos::Part, "wonaa", &[("wonaa", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ff,
                        UPos::Noun,
                        "suudu",
                        &[("suudu", &["Number=Sing"]), ("cuuɗi", &["Number=Plur"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ff, UPos::Adj, "mawndu", &[("mawndu", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ff,
                        UPos::Noun,
                        "rawaandu",
                        &[
                            ("rawaandu", &["Number=Sing"]),
                            ("dawaaɗi", &["Number=Plur"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ff,
                        UPos::Noun,
                        "deftere",
                        &[("deftere", &["Number=Sing"]), ("defte", &["Number=Plur"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ff,
                        UPos::Noun,
                        "suka",
                        &[("suka", &["Number=Sing"]), ("sukaaɓe", &["Number=Plur"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ff,
                        UPos::Verb,
                        "yiyude",
                        &[("yiyata", &["Tense=Pres"]), ("yiyii", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ff,
                        UPos::Verb,
                        "jangude",
                        &[("jangata", &["Tense=Pres"]), ("jangii", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Nahuatl seed catalog (Uto-Aztecan SVO with bare predicates, `amo` negation, and object-prefixed verbs).
    pub fn seed_nahuatl() -> Self {
        let nah = "nah";
        Self {
            languages: vec![language_record(nah).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(nah, UPos::Part, "amo", &[("amo", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(nah, UPos::Noun, "kalli", &[("kalli", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(nah, UPos::Adj, "weyi", &[("weyi", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(nah, UPos::Noun, "chichi", &[("chichi", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(nah, UPos::Noun, "amoxtli", &[("amoxtli", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(nah, UPos::Noun, "konetl", &[("konetl", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        nah,
                        UPos::Verb,
                        "itta",
                        &[("kitta", &["Tense=Pres"]), ("kittak", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        nah,
                        UPos::Verb,
                        "powa",
                        &[("kipowa", &["Tense=Pres"]), ("kipowak", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Asturian seed catalog (Ibero-Romance SVO with `el`/`la`, `ye`/`yera`, and `nun`).
    pub fn seed_asturian() -> Self {
        let ast = "ast";
        Self {
            languages: vec![language_record(ast).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ast,
                        UPos::Det,
                        "el",
                        &[
                            ("el", &["Gender=Masc", "Number=Sing"]),
                            ("la", &["Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(ast, UPos::Part, "nun", &[("nun", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ast,
                        UPos::Aux,
                        "ser",
                        &[("ye", &["Tense=Pres"]), ("yera", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        ast,
                        UPos::Noun,
                        "casa",
                        &[("casa", &["Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ast, UPos::Adj, "grande", &[("grande", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ast,
                        UPos::Noun,
                        "perru",
                        &[("perru", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ast,
                        UPos::Noun,
                        "llibru",
                        &[("llibru", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ast,
                        UPos::Noun,
                        "neñu",
                        &[("neñu", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ast,
                        UPos::Verb,
                        "ver",
                        &[("ve", &["Tense=Pres"]), ("vio", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ast,
                        UPos::Verb,
                        "lleer",
                        &[("llee", &["Tense=Pres"]), ("lleyó", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Upper Sorbian seed catalog (West Slavic SVO with `je`/`njeje` and accusative marking).
    pub fn seed_upper_sorbian() -> Self {
        let hsb = "hsb";
        Self {
            languages: vec![language_record(hsb).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(hsb, UPos::Part, "nje", &[("nje", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        hsb,
                        UPos::Aux,
                        "być",
                        &[
                            ("je", &["Tense=Pres"]),
                            ("njeje", &["Polarity=Neg", "Tense=Pres"]),
                            ("bě", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        hsb,
                        UPos::Noun,
                        "chěža",
                        &[
                            ("chěža", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("chěžu", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        hsb,
                        UPos::Adj,
                        "wulki",
                        &[
                            ("wulki", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("wulka", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("wulku", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        hsb,
                        UPos::Noun,
                        "pos",
                        &[("pos", &["Case=Nom", "Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        hsb,
                        UPos::Noun,
                        "kniha",
                        &[
                            ("kniha", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("knihu", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        hsb,
                        UPos::Noun,
                        "dźěćo",
                        &[("dźěćo", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        hsb,
                        UPos::Verb,
                        "widźeć",
                        &[("widźi", &["Tense=Pres"]), ("widźeše", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        hsb,
                        UPos::Verb,
                        "čitać",
                        &[("čita", &["Tense=Pres"]), ("čitaše", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tetum seed catalog (Austronesian SVO with bare predicates and `la` negation).
    pub fn seed_tetum() -> Self {
        let tet = "tet";
        Self {
            languages: vec![language_record(tet).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(tet, UPos::Part, "la", &[("la", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(tet, UPos::Noun, "uma", &[("uma", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(tet, UPos::Adj, "boot", &[("boot", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(tet, UPos::Noun, "asu", &[("asu", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(tet, UPos::Noun, "livru", &[("livru", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(tet, UPos::Noun, "labarik", &[("labarik", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        tet,
                        UPos::Verb,
                        "haree",
                        &[("haree", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        tet,
                        UPos::Verb,
                        "lee",
                        &[("lee", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Bemba seed catalog (Bantu SVO with noun-class concord and `te` predicate negation).
    pub fn seed_bemba() -> Self {
        let bem = "bem";
        Self {
            languages: vec![language_record(bem).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(bem, UPos::Part, "te", &[("te", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        bem,
                        UPos::Noun,
                        "iŋanda",
                        &[("iŋanda", &["NounClass=Bantu9"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        bem,
                        UPos::Adj,
                        "ikalamba",
                        &[("ikalamba", &["NounClass=Bantu9"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        bem,
                        UPos::Noun,
                        "imbwa",
                        &[("imbwa", &["NounClass=Bantu9"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        bem,
                        UPos::Noun,
                        "icitabo",
                        &[("icitabo", &["NounClass=Bantu7"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        bem,
                        UPos::Noun,
                        "umwana",
                        &[("umwana", &["NounClass=Bantu1"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        bem,
                        UPos::Verb,
                        "mona",
                        &[
                            ("imona", &["NounClass=Bantu9", "Tense=Pres"]),
                            ("amona", &["NounClass=Bantu1", "Tense=Pres"]),
                            ("yamwene", &["NounClass=Bantu9", "Tense=Past"]),
                            ("amwene", &["NounClass=Bantu1", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        bem,
                        UPos::Verb,
                        "belenga",
                        &[
                            ("ibelenga", &["NounClass=Bantu9", "Tense=Pres"]),
                            ("abelenga", &["NounClass=Bantu1", "Tense=Pres"]),
                            ("abelengele", &["NounClass=Bantu1", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tumbuka seed catalog (Bantu SVO with noun-class concord and post-predicate `yayi`).
    pub fn seed_tumbuka() -> Self {
        let tum = "tum";
        Self {
            languages: vec![language_record(tum).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(tum, UPos::Part, "yayi", &[("yayi", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        tum,
                        UPos::Noun,
                        "nyumba",
                        &[("nyumba", &["NounClass=Bantu9"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        tum,
                        UPos::Adj,
                        "njikuru",
                        &[("njikuru", &["NounClass=Bantu9"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        tum,
                        UPos::Noun,
                        "ntcheŵe",
                        &[("ntcheŵe", &["NounClass=Bantu9"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(tum, UPos::Noun, "buku", &[("buku", &["NounClass=Bantu5"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        tum,
                        UPos::Noun,
                        "mwana",
                        &[("mwana", &["NounClass=Bantu1"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        tum,
                        UPos::Verb,
                        "wona",
                        &[
                            ("yikuwona", &["NounClass=Bantu9", "Tense=Pres"]),
                            ("wakuwona", &["NounClass=Bantu1", "Tense=Pres"]),
                            ("yikawona", &["NounClass=Bantu9", "Tense=Past"]),
                            ("wakawona", &["NounClass=Bantu1", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        tum,
                        UPos::Verb,
                        "ŵazga",
                        &[
                            ("yikuŵazga", &["NounClass=Bantu9", "Tense=Pres"]),
                            ("wakuŵazga", &["NounClass=Bantu1", "Tense=Pres"]),
                            ("wakaŵazga", &["NounClass=Bantu1", "Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Uyghur seed catalog (Turkic Arabic-script SOV with `-نى` accusative,
    /// `ئەمەس` adjectival negation, and synthetic verbal negation).
    pub fn seed_uyghur() -> Self {
        let ug = "ug";
        Self {
            languages: vec![language_record(ug).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ug, UPos::Part, "ئەمەس", &[("ئەمەس", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ug,
                        UPos::Noun,
                        "ئۆي",
                        &[("ئۆي", &["Case=Nom"]), ("ئۆينى", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ug, UPos::Adj, "چوڭ", &[("چوڭ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ug,
                        UPos::Noun,
                        "ئىت",
                        &[("ئىت", &["Case=Nom"]), ("ئىتنى", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        ug,
                        UPos::Noun,
                        "كىتاب",
                        &[("كىتاب", &["Case=Nom"]), ("كىتابنى", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ug,
                        UPos::Noun,
                        "بالا",
                        &[("بالا", &["Case=Nom"]), ("بالىنى", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ug,
                        UPos::Verb,
                        "كۆرمەك",
                        &[
                            ("كۆرىدۇ", &["Tense=Pres"]),
                            ("كۆرمەيدۇ", &["Polarity=Neg", "Tense=Pres"]),
                            ("كۆردى", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ug,
                        UPos::Verb,
                        "ئوقۇماق",
                        &[
                            ("ئوقۇيدۇ", &["Tense=Pres"]),
                            ("ئوقۇمايدۇ", &["Polarity=Neg", "Tense=Pres"]),
                            ("ئوقۇدى", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Chechen seed catalog (Nakh-Dagestanian Cyrillic SOV with ergative
    /// transitive subjects, dative experiencer `га`, and copula `ду`/`дац`).
    pub fn seed_chechen() -> Self {
        let ce = "ce";
        Self {
            languages: vec![language_record(ce).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ce,
                        UPos::Aux,
                        "ду",
                        &[
                            ("ду", &["Tense=Pres"]),
                            ("дац", &["Polarity=Neg", "Tense=Pres"]),
                            ("дара", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ce, UPos::Noun, "цӏа", &[("цӏа", &["Case=Abs"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ce, UPos::Adj, "доккха", &[("доккха", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        ce,
                        UPos::Noun,
                        "жӏаьла",
                        &[
                            ("жӏаьла", &["Case=Abs"]),
                            ("жӏаьло", &["Case=Erg"]),
                            ("жӏаьлина", &["Case=Dat"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ce, UPos::Noun, "книга", &[("книга", &["Case=Abs"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        ce,
                        UPos::Noun,
                        "бер",
                        &[
                            ("бер", &["Case=Abs"]),
                            ("беро", &["Case=Erg"]),
                            ("берана", &["Case=Dat"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ce,
                        UPos::Verb,
                        "га",
                        &[("го", &["Tense=Pres"]), ("гира", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ce,
                        UPos::Verb,
                        "деша",
                        &[("йоьшу", &["Tense=Pres"]), ("йийшира", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Abkhaz seed catalog (Northwest Caucasian Cyrillic SOV with synthetic
    /// stative & verbal negation).
    pub fn seed_abkhaz() -> Self {
        let ab = "ab";
        Self {
            languages: vec![language_record(ab).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ab, UPos::Noun, "аҩны", &[("аҩны", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        ab,
                        UPos::Adj,
                        "дууп",
                        &[("дууп", &[]), ("дуӡам", &["Polarity=Neg"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ab, UPos::Noun, "ала", &[("ала", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ab, UPos::Noun, "ашәҟәы", &[("ашәҟәы", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ab, UPos::Noun, "ахәыҷы", &[("ахәыҷы", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ab,
                        UPos::Verb,
                        "абара",
                        &[
                            ("абоит", &["Tense=Pres"]),
                            ("абом", &["Polarity=Neg", "Tense=Pres"]),
                            ("абеит", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ab,
                        UPos::Verb,
                        "аԥхьара",
                        &[
                            ("даԥхьоит", &["Tense=Pres"]),
                            ("даԥхьом", &["Polarity=Neg", "Tense=Pres"]),
                            ("даԥхьеит", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tuvan seed catalog (Siberian Turkic Cyrillic SOV with `-ны` accusative,
    /// `эвес` adjectival negation, and synthetic verbal negation).
    pub fn seed_tuvan() -> Self {
        let tyv = "tyv";
        Self {
            languages: vec![language_record(tyv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(tyv, UPos::Part, "эвес", &[("эвес", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        tyv,
                        UPos::Noun,
                        "бажың",
                        &[("бажың", &["Case=Nom"]), ("бажыңны", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(tyv, UPos::Adj, "улуг", &[("улуг", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        tyv,
                        UPos::Noun,
                        "ыт",
                        &[("ыт", &["Case=Nom"]), ("ытты", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        tyv,
                        UPos::Noun,
                        "ном",
                        &[("ном", &["Case=Nom"]), ("номну", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        tyv,
                        UPos::Noun,
                        "уруг",
                        &[("уруг", &["Case=Nom"]), ("уругну", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        tyv,
                        UPos::Verb,
                        "көөр",
                        &[
                            ("көөр", &["Tense=Pres"]),
                            ("көрбес", &["Polarity=Neg", "Tense=Pres"]),
                            ("көрген", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        tyv,
                        UPos::Verb,
                        "номчуур",
                        &[
                            ("номчуур", &["Tense=Pres"]),
                            ("номчувас", &["Polarity=Neg", "Tense=Pres"]),
                            ("номчаан", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Erzya seed catalog (Mordvinic Uralic Cyrillic SVO with suffixal
    /// definite declension and `аволь` predicate negation).
    pub fn seed_erzya() -> Self {
        let myv = "myv";
        Self {
            languages: vec![language_record(myv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(myv, UPos::Part, "аволь", &[("аволь", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        myv,
                        UPos::Noun,
                        "кудо",
                        &[
                            ("кудо", &["Case=Acc,Nom", "Definite=Ind"]),
                            ("кудось", &["Case=Nom", "Definite=Def"]),
                            ("кудонть", &["Case=Acc", "Definite=Def"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(myv, UPos::Adj, "покш", &[("покш", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        myv,
                        UPos::Noun,
                        "киска",
                        &[
                            ("киска", &["Case=Acc,Nom", "Definite=Ind"]),
                            ("кискась", &["Case=Nom", "Definite=Def"]),
                            ("кисканть", &["Case=Acc", "Definite=Def"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        myv,
                        UPos::Noun,
                        "книга",
                        &[
                            ("книга", &["Case=Acc,Nom", "Definite=Ind"]),
                            ("книгась", &["Case=Nom", "Definite=Def"]),
                            ("книганть", &["Case=Acc", "Definite=Def"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        myv,
                        UPos::Noun,
                        "эйкакш",
                        &[
                            ("эйкакш", &["Case=Acc,Nom", "Definite=Ind"]),
                            ("эйкакшось", &["Case=Nom", "Definite=Def"]),
                            ("эйкакшонть", &["Case=Acc", "Definite=Def"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        myv,
                        UPos::Verb,
                        "неемс",
                        &[("неи", &["Tense=Pres"]), ("несь", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        myv,
                        UPos::Verb,
                        "ловномс",
                        &[("ловны", &["Tense=Pres"]), ("ловнось", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Aragonese seed catalog (Ibero-Romance SVO with `o`/`a`, `ye`/`yera`, and `no`).
    pub fn seed_aragonese() -> Self {
        let an = "an";
        Self {
            languages: vec![language_record(an).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        an,
                        UPos::Det,
                        "o",
                        &[
                            ("o", &["Gender=Masc", "Number=Sing"]),
                            ("a", &["Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(an, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        an,
                        UPos::Aux,
                        "estar",
                        &[("ye", &["Tense=Pres"]), ("yera", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        an,
                        UPos::Noun,
                        "casa",
                        &[("casa", &["Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(an, UPos::Adj, "gran", &[("gran", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        an,
                        UPos::Noun,
                        "can",
                        &[("can", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        an,
                        UPos::Noun,
                        "libro",
                        &[("libro", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        an,
                        UPos::Noun,
                        "nino",
                        &[("nino", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        an,
                        UPos::Verb,
                        "veyer",
                        &[("veye", &["Tense=Pres"]), ("veyió", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        an,
                        UPos::Verb,
                        "leyer",
                        &[("leye", &["Tense=Pres"]), ("leyió", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Sicilian seed catalog (Italo-Dalmatian Romance SVO with `u`/`a`, `è`/`era`, and `nun`).
    pub fn seed_sicilian() -> Self {
        let scn = "scn";
        Self {
            languages: vec![language_record(scn).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        scn,
                        UPos::Det,
                        "u",
                        &[
                            ("u", &["Gender=Masc", "Number=Sing"]),
                            ("a", &["Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(scn, UPos::Part, "nun", &[("nun", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        scn,
                        UPos::Aux,
                        "èssiri",
                        &[("è", &["Tense=Pres"]), ("era", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        scn,
                        UPos::Noun,
                        "casa",
                        &[("casa", &["Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(scn, UPos::Adj, "granni", &[("granni", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        scn,
                        UPos::Noun,
                        "cani",
                        &[("cani", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        scn,
                        UPos::Noun,
                        "libbru",
                        &[("libbru", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        scn,
                        UPos::Noun,
                        "picciriddu",
                        &[("picciriddu", &["Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        scn,
                        UPos::Verb,
                        "vidiri",
                        &[("vidi", &["Tense=Pres"]), ("vitti", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        scn,
                        UPos::Verb,
                        "lèggiri",
                        &[("leggi", &["Tense=Pres"]), ("lissi", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Lower Sorbian seed catalog (West Slavic SVO with `jo`/`njejo` and accusative marking).
    pub fn seed_lower_sorbian() -> Self {
        let dsb = "dsb";
        Self {
            languages: vec![language_record(dsb).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(dsb, UPos::Part, "nje", &[("nje", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        dsb,
                        UPos::Aux,
                        "byś",
                        &[
                            ("jo", &["Tense=Pres"]),
                            ("njejo", &["Polarity=Neg", "Tense=Pres"]),
                            ("běšo", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        dsb,
                        UPos::Noun,
                        "wjaža",
                        &[
                            ("wjaža", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("wjažu", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        dsb,
                        UPos::Adj,
                        "wjeliki",
                        &[
                            ("wjeliki", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("wjelika", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("wjeliku", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        dsb,
                        UPos::Noun,
                        "pjas",
                        &[("pjas", &["Case=Nom", "Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        dsb,
                        UPos::Noun,
                        "knigły",
                        &[("knigły", &["Case=Acc,Nom", "Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        dsb,
                        UPos::Noun,
                        "góle",
                        &[("góle", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        dsb,
                        UPos::Verb,
                        "wiźeś",
                        &[("wiźi", &["Tense=Pres"]), ("wiźešo", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        dsb,
                        UPos::Verb,
                        "cytaś",
                        &[("cyta", &["Tense=Pres"]), ("cytašo", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kashubian seed catalog (West Slavic SVO with `je`, `nie`, and accusative marking).
    pub fn seed_kashubian() -> Self {
        let csb = "csb";
        Self {
            languages: vec![language_record(csb).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(csb, UPos::Part, "nie", &[("nie", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        csb,
                        UPos::Aux,
                        "bëc",
                        &[("je", &["Tense=Pres"]), ("bëła", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        csb,
                        UPos::Noun,
                        "chëcz",
                        &[("chëcz", &["Case=Acc,Nom", "Gender=Fem", "Number=Sing"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        csb,
                        UPos::Adj,
                        "wiôldżi",
                        &[
                            ("wiôldżi", &["Case=Nom", "Gender=Masc", "Number=Sing"]),
                            ("wiôlgô", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("wiôlgą", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        csb,
                        UPos::Noun,
                        "pies",
                        &[("pies", &["Case=Nom", "Gender=Masc", "Number=Sing"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        csb,
                        UPos::Noun,
                        "ksążka",
                        &[
                            ("ksążka", &["Case=Nom", "Gender=Fem", "Number=Sing"]),
                            ("ksążkã", &["Case=Acc", "Gender=Fem", "Number=Sing"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        csb,
                        UPos::Noun,
                        "dzecko",
                        &[("dzecko", &["Case=Acc,Nom", "Gender=Neut", "Number=Sing"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        csb,
                        UPos::Verb,
                        "widzec",
                        &[("widzy", &["Tense=Pres"]), ("widzôł", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        csb,
                        UPos::Verb,
                        "czëtac",
                        &[("czëtô", &["Tense=Pres"]), ("czëtôł", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Karelian seed catalog (Finnic Uralic SVO with `on`/`ei ole` and object case).
    pub fn seed_karelian() -> Self {
        let krl = "krl";
        Self {
            languages: vec![language_record(krl).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(krl, UPos::Part, "ei", &[("ei", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        krl,
                        UPos::Aux,
                        "olla",
                        &[
                            ("on", &["Tense=Pres"]),
                            ("ole", &["Polarity=Neg", "Tense=Pres"]),
                            ("oli", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        krl,
                        UPos::Noun,
                        "kodi",
                        &[("kodi", &["Case=Nom"]), ("kodii", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(krl, UPos::Adj, "suuri", &[("suuri", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        krl,
                        UPos::Noun,
                        "koiru",
                        &[("koiru", &["Case=Nom"]), ("koirua", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        krl,
                        UPos::Noun,
                        "kniigu",
                        &[("kniigu", &["Case=Nom"]), ("kniigua", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        krl,
                        UPos::Noun,
                        "lapsi",
                        &[("lapsi", &["Case=Nom"]), ("lastu", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        krl,
                        UPos::Verb,
                        "nähtä",
                        &[
                            ("nägöy", &["Tense=Pres"]),
                            ("näge", &["Polarity=Neg", "Tense=Pres"]),
                            ("nägi", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        krl,
                        UPos::Verb,
                        "lugie",
                        &[
                            ("lugou", &["Tense=Pres"]),
                            ("luve", &["Polarity=Neg", "Tense=Pres"]),
                            ("lugi", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Moksha seed catalog (Mordvinic Uralic Cyrillic SVO with suffixal definite declension and `аф`).
    pub fn seed_moksha() -> Self {
        let mdf = "mdf";
        Self {
            languages: vec![language_record(mdf).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(mdf, UPos::Part, "аф", &[("аф", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        mdf,
                        UPos::Noun,
                        "куд",
                        &[
                            ("куд", &["Case=Acc,Nom", "Definite=Ind"]),
                            ("кудсь", &["Case=Nom", "Definite=Def"]),
                            ("кудть", &["Case=Acc", "Definite=Def"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(mdf, UPos::Adj, "оцю", &[("оцю", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        mdf,
                        UPos::Noun,
                        "пине",
                        &[
                            ("пине", &["Case=Acc,Nom", "Definite=Ind"]),
                            ("пинесь", &["Case=Nom", "Definite=Def"]),
                            ("пинеть", &["Case=Acc", "Definite=Def"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        mdf,
                        UPos::Noun,
                        "книга",
                        &[
                            ("книга", &["Case=Acc,Nom", "Definite=Ind"]),
                            ("книгась", &["Case=Nom", "Definite=Def"]),
                            ("книгать", &["Case=Acc", "Definite=Def"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        mdf,
                        UPos::Noun,
                        "идь",
                        &[
                            ("идь", &["Case=Acc,Nom", "Definite=Ind"]),
                            ("идьсь", &["Case=Nom", "Definite=Def"]),
                            ("идть", &["Case=Acc", "Definite=Def"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        mdf,
                        UPos::Verb,
                        "няемс",
                        &[("няйсы", &["Tense=Pres"]), ("няезе", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        mdf,
                        UPos::Verb,
                        "морафтомс",
                        &[("морафты", &["Tense=Pres"]), ("морафтсь", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kalmyk seed catalog (Mongolic Cyrillic SOV with bare predicates and post-predicate `биш`).
    pub fn seed_kalmyk() -> Self {
        let xal = "xal";
        Self {
            languages: vec![language_record(xal).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(xal, UPos::Part, "биш", &[("биш", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(xal, UPos::Noun, "гер", &[("гер", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(xal, UPos::Adj, "ик", &[("ик", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(xal, UPos::Noun, "ноха", &[("ноха", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(xal, UPos::Noun, "дегтр", &[("дегтр", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(xal, UPos::Noun, "көвүн", &[("көвүн", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        xal,
                        UPos::Verb,
                        "үзх",
                        &[("үзнә", &["Tense=Pres"]), ("үзв", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        xal,
                        UPos::Verb,
                        "умшх",
                        &[("умшна", &["Tense=Pres"]), ("умшв", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Southern Altai seed catalog (Turkic Cyrillic SOV with `-ны` accusative, `эмес`, and synthetic verbal negation).
    pub fn seed_southern_altai() -> Self {
        let alt = "alt";
        Self {
            languages: vec![language_record(alt).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(alt, UPos::Part, "эмес", &[("эмес", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        alt,
                        UPos::Noun,
                        "тура",
                        &[("тура", &["Case=Nom"]), ("тураны", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(alt, UPos::Adj, "јаан", &[("јаан", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        alt,
                        UPos::Noun,
                        "ийт",
                        &[("ийт", &["Case=Nom"]), ("ийтти", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        alt,
                        UPos::Noun,
                        "бичик",
                        &[("бичик", &["Case=Nom"]), ("бичикти", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        alt,
                        UPos::Noun,
                        "бала",
                        &[("бала", &["Case=Nom"]), ("баланы", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        alt,
                        UPos::Verb,
                        "кӧрӧр",
                        &[
                            ("кӧрӧт", &["Tense=Pres"]),
                            ("кӧрбӧйт", &["Polarity=Neg", "Tense=Pres"]),
                            ("кӧргӧн", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        alt,
                        UPos::Verb,
                        "кычырар",
                        &[
                            ("кычырат", &["Tense=Pres"]),
                            ("кычырбайт", &["Polarity=Neg", "Tense=Pres"]),
                            ("кычырган", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Sango seed catalog (Ubangian Niger-Congo SVO with copula `ayeke` and clause-final `pepe`).
    pub fn seed_sango() -> Self {
        let sg = "sg";
        Self {
            languages: vec![language_record(sg).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(sg, UPos::Part, "pepe", &[("pepe", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(sg, UPos::Aux, "yeke", &[("ayeke", &["Tense=Pres"])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(sg, UPos::Noun, "da", &[("da", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(sg, UPos::Adj, "kota", &[("kota", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(sg, UPos::Noun, "mbo", &[("mbo", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(sg, UPos::Noun, "mbeti", &[("mbeti", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(sg, UPos::Noun, "molenge", &[("molenge", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sg,
                        UPos::Verb,
                        "baa",
                        &[("abaa", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sg,
                        UPos::Verb,
                        "diko",
                        &[("adiko", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Waray seed catalog (Philippine Austronesian VSO with `an`/`han` markers and `diri` negation).
    pub fn seed_waray() -> Self {
        let war = "war";
        Self {
            languages: vec![language_record(war).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        war,
                        UPos::Det,
                        "an",
                        &[("an", &["Case=Nom"]), ("han", &["Case=Acc"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(war, UPos::Part, "diri", &[("diri", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(war, UPos::Noun, "balay", &[("balay", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(war, UPos::Adj, "dako", &[("dako", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(war, UPos::Noun, "ayam", &[("ayam", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(war, UPos::Noun, "libro", &[("libro", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(war, UPos::Noun, "bata", &[("bata", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        war,
                        UPos::Verb,
                        "kita",
                        &[("nakakita", &["Tense=Pres"]), ("nakita", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        war,
                        UPos::Verb,
                        "basa",
                        &[("nagbabasa", &["Tense=Pres"]), ("nagbasa", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Venetian seed catalog (Venetan Romance SVO with `el`/`la`, `xe`, `no`).
    pub fn seed_venetian() -> Self {
        let vec_tag = "vec";
        Self {
            languages: vec![language_record(vec_tag).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        vec_tag,
                        UPos::Det,
                        "el",
                        &[("el", &["Gender=Masc"]), ("la", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(vec_tag, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        vec_tag,
                        UPos::Aux,
                        "èser",
                        &[("xe", &["Tense=Pres"]), ("gera", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(vec_tag, UPos::Noun, "casa", &[("casa", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        vec_tag,
                        UPos::Adj,
                        "grando",
                        &[("grando", &["Gender=Masc"]), ("granda", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(vec_tag, UPos::Noun, "can", &[("can", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(vec_tag, UPos::Noun, "libro", &[("libro", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(vec_tag, UPos::Noun, "toso", &[("toso", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        vec_tag,
                        UPos::Verb,
                        "védar",
                        &[("vede", &["Tense=Pres"]), ("vedeva", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        vec_tag,
                        UPos::Verb,
                        "lèxar",
                        &[("lexe", &["Tense=Pres"]), ("lexeva", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Walloon seed catalog (Oïl Romance SVO with `li`, `est`, post-verbal `nén`).
    pub fn seed_walloon() -> Self {
        let wa = "wa";
        Self {
            languages: vec![language_record(wa).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(wa, UPos::Det, "li", &[("li", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(wa, UPos::Part, "nén", &[("nén", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        wa,
                        UPos::Aux,
                        "esse",
                        &[("est", &["Tense=Pres"]), ("esteut", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(wa, UPos::Noun, "måjhon", &[("måjhon", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        wa,
                        UPos::Adj,
                        "grand",
                        &[("grand", &["Gender=Masc"]), ("grande", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(wa, UPos::Noun, "tchén", &[("tchén", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(wa, UPos::Noun, "live", &[("live", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(wa, UPos::Noun, "efant", &[("efant", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        wa,
                        UPos::Verb,
                        "vey",
                        &[("voet", &["Tense=Pres"]), ("veyeut", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        wa,
                        UPos::Verb,
                        "lére",
                        &[("lét", &["Tense=Pres"]), ("léjheut", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Silesian seed catalog (West Slavic SVO with `je`, `niy`, and accusative objects).
    pub fn seed_silesian() -> Self {
        let szl = "szl";
        Self {
            languages: vec![language_record(szl).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(szl, UPos::Part, "niy", &[("niy", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        szl,
                        UPos::Aux,
                        "być",
                        &[("je", &["Tense=Pres"]), ("bōł", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        szl,
                        UPos::Noun,
                        "chałpa",
                        &[
                            ("chałpa", &["Case=Nom", "Gender=Fem"]),
                            ("chałpã", &["Case=Acc", "Gender=Fem"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        szl,
                        UPos::Adj,
                        "wielgi",
                        &[("wielgi", &["Gender=Masc"]), ("wielgŏ", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        szl,
                        UPos::Noun,
                        "pies",
                        &[
                            ("pies", &["Case=Nom", "Gender=Masc"]),
                            ("psa", &["Case=Acc", "Gender=Masc"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        szl,
                        UPos::Noun,
                        "ksiōnżka",
                        &[
                            ("ksiōnżka", &["Case=Nom", "Gender=Fem"]),
                            ("ksiōnżkã", &["Case=Acc", "Gender=Fem"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        szl,
                        UPos::Noun,
                        "bajtel",
                        &[
                            ("bajtel", &["Case=Nom", "Gender=Masc"]),
                            ("bajtla", &["Case=Acc", "Gender=Masc"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        szl,
                        UPos::Verb,
                        "widzieć",
                        &[("widzi", &["Tense=Pres"]), ("widzioł", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        szl,
                        UPos::Verb,
                        "czytać",
                        &[("czytŏ", &["Tense=Pres"]), ("czytoł", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Rusyn seed catalog (East Slavic Cyrillic SVO with `є`, `не`, and accusative objects).
    pub fn seed_rusyn() -> Self {
        let rue = "rue";
        Self {
            languages: vec![language_record(rue).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(rue, UPos::Part, "не", &[("не", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        rue,
                        UPos::Aux,
                        "быти",
                        &[("є", &["Tense=Pres"]), ("была", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        rue,
                        UPos::Noun,
                        "хыжа",
                        &[
                            ("хыжа", &["Case=Nom", "Gender=Fem"]),
                            ("хыжу", &["Case=Acc", "Gender=Fem"]),
                        ],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        rue,
                        UPos::Adj,
                        "великый",
                        &[("великый", &["Gender=Masc"]), ("велика", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        rue,
                        UPos::Noun,
                        "пес",
                        &[
                            ("пес", &["Case=Nom", "Gender=Masc"]),
                            ("пса", &["Case=Acc", "Gender=Masc"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        rue,
                        UPos::Noun,
                        "книга",
                        &[
                            ("книга", &["Case=Nom", "Gender=Fem"]),
                            ("книгу", &["Case=Acc", "Gender=Fem"]),
                        ],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        rue,
                        UPos::Noun,
                        "дїтина",
                        &[
                            ("дїтина", &["Case=Nom", "Gender=Fem"]),
                            ("дїтину", &["Case=Acc", "Gender=Fem"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        rue,
                        UPos::Verb,
                        "видїти",
                        &[("видить", &["Tense=Pres"]), ("видїв", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        rue,
                        UPos::Verb,
                        "читати",
                        &[("читає", &["Tense=Pres"]), ("читав", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Avar seed catalog (Nakh-Dagestanian Cyrillic SOV with `буго`/`гьечӏо` and ergative/experiencer cases).
    pub fn seed_avar() -> Self {
        let av = "av";
        Self {
            languages: vec![language_record(av).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        av,
                        UPos::Aux,
                        "буго",
                        &[
                            ("буго", &["Tense=Pres"]),
                            ("гьечӏо", &["Polarity=Neg", "Tense=Pres"]),
                            ("букӏана", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(av, UPos::Noun, "рукъ", &[("рукъ", &["Case=Nom"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(av, UPos::Adj, "кӏудияб", &[("кӏудияб", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        av,
                        UPos::Noun,
                        "гьой",
                        &[
                            ("гьой", &["Case=Nom"]),
                            ("гьвеялъ", &["Case=Erg"]),
                            ("гьвеялда", &["Case=Dat"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(av, UPos::Noun, "тӏехь", &[("тӏехь", &["Case=Nom"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        av,
                        UPos::Noun,
                        "лъимер",
                        &[
                            ("лъимер", &["Case=Nom"]),
                            ("лъимаца", &["Case=Erg"]),
                            ("лъимада", &["Case=Dat"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        av,
                        UPos::Verb,
                        "бихьизе",
                        &[("бихьула", &["Tense=Pres"]), ("бихьана", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        av,
                        UPos::Verb,
                        "цӏализе",
                        &[("цӏалула", &["Tense=Pres"]), ("цӏалана", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Lezghian seed catalog (Nakh-Dagestanian Cyrillic SOV with `я`/`туш` and ergative/dative-experiencer cases).
    pub fn seed_lezghian() -> Self {
        let lez = "lez";
        Self {
            languages: vec![language_record(lez).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        lez,
                        UPos::Aux,
                        "я",
                        &[
                            ("я", &["Tense=Pres"]),
                            ("туш", &["Polarity=Neg", "Tense=Pres"]),
                            ("тир", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(lez, UPos::Noun, "кӏвал", &[("кӏвал", &["Case=Nom"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(lez, UPos::Adj, "чӏехи", &[("чӏехи", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        lez,
                        UPos::Noun,
                        "кицӏ",
                        &[
                            ("кицӏ", &["Case=Nom"]),
                            ("кицӏи", &["Case=Erg"]),
                            ("кицӏиз", &["Case=Dat"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(lez, UPos::Noun, "ктаб", &[("ктаб", &["Case=Nom"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        lez,
                        UPos::Noun,
                        "аял",
                        &[
                            ("аял", &["Case=Nom"]),
                            ("аялди", &["Case=Erg"]),
                            ("аялдиз", &["Case=Dat"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        lez,
                        UPos::Verb,
                        "акун",
                        &[("аквазва", &["Tense=Pres"]), ("акуна", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        lez,
                        UPos::Verb,
                        "кӏелун",
                        &[("кӏелзава", &["Tense=Pres"]), ("кӏелна", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Ingush seed catalog (Nakh-Dagestanian Cyrillic SOV with `да`/`дац` and ergative/dative-experiencer cases).
    pub fn seed_ingush() -> Self {
        let inh = "inh";
        Self {
            languages: vec![language_record(inh).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        inh,
                        UPos::Aux,
                        "да",
                        &[
                            ("да", &["Tense=Pres"]),
                            ("дац", &["Polarity=Neg", "Tense=Pres"]),
                            ("дар", &["Tense=Past"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(inh, UPos::Noun, "цӏа", &[("цӏа", &["Case=Nom"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(inh, UPos::Adj, "доккха", &[("доккха", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        inh,
                        UPos::Noun,
                        "жӏали",
                        &[
                            ("жӏали", &["Case=Nom"]),
                            ("жӏаьле", &["Case=Erg"]),
                            ("жӏаьлена", &["Case=Dat"]),
                        ],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(inh, UPos::Noun, "книжка", &[("книжка", &["Case=Nom"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        inh,
                        UPos::Noun,
                        "бер",
                        &[
                            ("бер", &["Case=Nom"]),
                            ("беро", &["Case=Erg"]),
                            ("бера", &["Case=Dat"]),
                        ],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        inh,
                        UPos::Verb,
                        "га",
                        &[("гу", &["Tense=Pres"]), ("дайра", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        inh,
                        UPos::Verb,
                        "деша",
                        &[("еш", &["Tense=Pres"]), ("дийшар", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Karakalpak seed catalog (Kipchak Turkic Latin SOV with `emes` and synthetic verbal negation).
    pub fn seed_karakalpak() -> Self {
        let kaa = "kaa";
        Self {
            languages: vec![language_record(kaa).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(kaa, UPos::Part, "emes", &[("emes", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        kaa,
                        UPos::Noun,
                        "úy",
                        &[("úy", &["Case=Nom"]), ("úydi", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(kaa, UPos::Adj, "úlken", &[("úlken", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        kaa,
                        UPos::Noun,
                        "iyt",
                        &[("iyt", &["Case=Nom"]), ("iytti", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        kaa,
                        UPos::Noun,
                        "kitap",
                        &[("kitap", &["Case=Nom"]), ("kitaptı", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        kaa,
                        UPos::Noun,
                        "bala",
                        &[("bala", &["Case=Nom"]), ("balanı", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        kaa,
                        UPos::Verb,
                        "kóriw",
                        &[
                            ("kóredi", &["Tense=Pres"]),
                            ("kórmeydi", &["Polarity=Neg", "Tense=Pres"]),
                            ("kórdi", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kaa,
                        UPos::Verb,
                        "oqıw",
                        &[
                            ("oqıydı", &["Tense=Pres"]),
                            ("oqımaydı", &["Polarity=Neg", "Tense=Pres"]),
                            ("oqıdı", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Gagauz seed catalog (Oghuz Turkic Latin SOV with `diil` and synthetic verbal negation).
    pub fn seed_gagauz() -> Self {
        let gag = "gag";
        Self {
            languages: vec![language_record(gag).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(gag, UPos::Part, "diil", &[("diil", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        gag,
                        UPos::Noun,
                        "ev",
                        &[("ev", &["Case=Nom"]), ("evi", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(gag, UPos::Adj, "büük", &[("büük", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        gag,
                        UPos::Noun,
                        "köpek",
                        &[("köpek", &["Case=Nom"]), ("köpee", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        gag,
                        UPos::Noun,
                        "kiyat",
                        &[("kiyat", &["Case=Nom"]), ("kiyadı", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        gag,
                        UPos::Noun,
                        "uşak",
                        &[("uşak", &["Case=Nom"]), ("uşaa", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        gag,
                        UPos::Verb,
                        "görmää",
                        &[
                            ("görer", &["Tense=Pres"]),
                            ("görmez", &["Polarity=Neg", "Tense=Pres"]),
                            ("gördü", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        gag,
                        UPos::Verb,
                        "okumaa",
                        &[
                            ("okur", &["Tense=Pres"]),
                            ("okumaz", &["Polarity=Neg", "Tense=Pres"]),
                            ("okudu", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Dhivehi / Maldivian seed catalog (Indo-Aryan Thaana-script SOV with bare predicates and `ނޫން`).
    pub fn seed_dhivehi() -> Self {
        let dv = "dv";
        Self {
            languages: vec![language_record(dv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(dv, UPos::Part, "ނޫން", &[("ނޫން", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(dv, UPos::Noun, "ގެ", &[("ގެ", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(dv, UPos::Adj, "ބޮޑު", &[("ބޮޑު", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(dv, UPos::Noun, "ކުއްތާ", &[("ކުއްތާ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(dv, UPos::Noun, "ފޮތް", &[("ފޮތް", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(dv, UPos::Noun, "ކުއްޖާ", &[("ކުއްޖާ", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        dv,
                        UPos::Verb,
                        "ދެކުން",
                        &[("ދެކޭ", &["Tense=Pres"]), ("ދުށް", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        dv,
                        UPos::Verb,
                        "ކިޔުން",
                        &[("ކިޔާ", &["Tense=Pres"]), ("ކިޔި", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Inuktitut seed catalog (Eskimo-Aleut Canadian Aboriginal Syllabics SOV
    /// with modalis objects and synthetic negative predicates).
    pub fn seed_inuktitut() -> Self {
        let iu = "iu";
        Self {
            languages: vec![language_record(iu).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        iu,
                        UPos::Noun,
                        "ᐃᒡᓗ",
                        &[("ᐃᒡᓗ", &["Case=Nom"]), ("ᐃᒡᓗᒥᒃ", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        iu,
                        UPos::Adj,
                        "ᐊᖏᔪᖅ",
                        &[("ᐊᖏᔪᖅ", &[]), ("ᐊᖏᙱᑦᑐᖅ", &["Polarity=Neg"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        iu,
                        UPos::Noun,
                        "ᕿᒻᒥᖅ",
                        &[("ᕿᒻᒥᖅ", &["Case=Nom"]), ("ᕿᒻᒥᒥᒃ", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        iu,
                        UPos::Noun,
                        "ᐅᖃᓕᒫᒐᖅ",
                        &[("ᐅᖃᓕᒫᒐᖅ", &["Case=Nom"]), ("ᐅᖃᓕᒫᒐᕐᒥᒃ", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        iu,
                        UPos::Noun,
                        "ᓱᕈᓯᖅ",
                        &[("ᓱᕈᓯᖅ", &["Case=Nom"]), ("ᓱᕈᓯᕐᒥᒃ", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        iu,
                        UPos::Verb,
                        "ᑕᑯᔪᖅ",
                        &[
                            ("ᑕᑯᔪᖅ", &["Tense=Pres"]),
                            ("ᑕᑯᙱᑦᑐᖅ", &["Polarity=Neg", "Tense=Pres"]),
                            ("ᑕᑯᓚᐅᖅᑐᖅ", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        iu,
                        UPos::Verb,
                        "ᐅᖃᓕᒫᖅᑐᖅ",
                        &[
                            ("ᐅᖃᓕᒫᖅᑐᖅ", &["Tense=Pres"]),
                            ("ᐅᖃᓕᒫᙱᑦᑐᖅ", &["Polarity=Neg", "Tense=Pres"]),
                            ("ᐅᖃᓕᒫᓚᐅᖅᑐᖅ", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Syriac seed catalog (Semitic Syriac-script SVO with bare predicates and `ܠܐ`).
    pub fn seed_syriac() -> Self {
        let syr = "syr";
        Self {
            languages: vec![language_record(syr).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(syr, UPos::Part, "ܠܐ", &[("ܠܐ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(syr, UPos::Noun, "ܒܝܬܐ", &[("ܒܝܬܐ", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(syr, UPos::Adj, "ܪܒܐ", &[("ܪܒܐ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(syr, UPos::Noun, "ܟܠܒܐ", &[("ܟܠܒܐ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(syr, UPos::Noun, "ܟܬܒܐ", &[("ܟܬܒܐ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(syr, UPos::Noun, "ܛܠܝܐ", &[("ܛܠܝܐ", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        syr,
                        UPos::Verb,
                        "ܚܙܐ",
                        &[("ܚܙܐ", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        syr,
                        UPos::Verb,
                        "ܩܪܐ",
                        &[("ܩܪܐ", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Neapolitan seed catalog (Italo-Dalmatian Romance SVO with `o`/`a`, `è`, `nun`).
    pub fn seed_neapolitan() -> Self {
        let nap = "nap";
        Self {
            languages: vec![language_record(nap).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        nap,
                        UPos::Det,
                        "o",
                        &[("o", &["Gender=Masc"]), ("a", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(nap, UPos::Part, "nun", &[("nun", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        nap,
                        UPos::Aux,
                        "essere",
                        &[("è", &["Tense=Pres"]), ("era", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(nap, UPos::Noun, "casa", &[("casa", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        nap,
                        UPos::Adj,
                        "gruosso",
                        &[("gruosso", &["Gender=Masc"]), ("grossa", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(nap, UPos::Noun, "cane", &[("cane", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(nap, UPos::Noun, "libbro", &[("libbro", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        nap,
                        UPos::Noun,
                        "guaglione",
                        &[("guaglione", &["Gender=Masc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        nap,
                        UPos::Verb,
                        "vedé",
                        &[("vede", &["Tense=Pres"]), ("vedeva", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        nap,
                        UPos::Verb,
                        "leggere",
                        &[("legge", &["Tense=Pres"]), ("leggeva", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Sranan Tongo seed catalog (Surinamese Creole SVO with `a`, bare predicates, and `no`).
    pub fn seed_sranan_tongo() -> Self {
        let srn = "srn";
        Self {
            languages: vec![language_record(srn).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(srn, UPos::Det, "a", &[("a", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(srn, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(srn, UPos::Noun, "oso", &[("oso", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(srn, UPos::Adj, "bigi", &[("bigi", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(srn, UPos::Noun, "dagu", &[("dagu", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(srn, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(srn, UPos::Noun, "pikin", &[("pikin", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(srn, UPos::Verb, "si", &[("si", &["Tense=Pres"])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        srn,
                        UPos::Verb,
                        "leisi",
                        &[("leisi", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Krio seed catalog (Sierra Leonean Creole SVO with `di`, bare predicates, and `no`).
    pub fn seed_krio() -> Self {
        let kri = "kri";
        Self {
            languages: vec![language_record(kri).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(kri, UPos::Det, "di", &[("di", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(kri, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(kri, UPos::Noun, "os", &[("os", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(kri, UPos::Adj, "big", &[("big", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(kri, UPos::Noun, "dog", &[("dog", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(kri, UPos::Noun, "buk", &[("buk", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(kri, UPos::Noun, "pikin", &[("pikin", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(kri, UPos::Verb, "si", &[("si", &["Tense=Pres"])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kri,
                        UPos::Verb,
                        "rid",
                        &[("rid", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Minangkabau seed catalog (Malayic Austronesian SVO with bare predicates and `indak`).
    pub fn seed_minangkabau() -> Self {
        let min = "min";
        Self {
            languages: vec![language_record(min).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(min, UPos::Part, "indak", &[("indak", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(min, UPos::Noun, "rumah", &[("rumah", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(min, UPos::Adj, "gadang", &[("gadang", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(min, UPos::Noun, "anjiang", &[("anjiang", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(min, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(min, UPos::Noun, "anak", &[("anak", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        min,
                        UPos::Verb,
                        "maliek",
                        &[("maliek", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        min,
                        UPos::Verb,
                        "mambaco",
                        &[("mambaco", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Achinese / Acehnese seed catalog (Chamic Austronesian SVO with bare predicates and `hana`).
    pub fn seed_achinese() -> Self {
        let ace = "ace";
        Self {
            languages: vec![language_record(ace).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ace, UPos::Part, "hana", &[("hana", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ace, UPos::Noun, "rumoh", &[("rumoh", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ace, UPos::Adj, "rayek", &[("rayek", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ace, UPos::Noun, "asèë", &[("asèë", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ace, UPos::Noun, "kitab", &[("kitab", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ace, UPos::Noun, "aneuk", &[("aneuk", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ace,
                        UPos::Verb,
                        "kalon",
                        &[("kalon", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ace,
                        UPos::Verb,
                        "beuet",
                        &[("beuet", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Balinese seed catalog (Malayo-Sumbawan Austronesian SVO with bare predicates and `sing`).
    pub fn seed_balinese() -> Self {
        let ban = "ban";
        Self {
            languages: vec![language_record(ban).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ban, UPos::Part, "sing", &[("sing", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ban, UPos::Noun, "umah", &[("umah", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ban, UPos::Adj, "gede", &[("gede", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ban, UPos::Noun, "cicing", &[("cicing", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ban, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ban, UPos::Noun, "panak", &[("panak", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ban,
                        UPos::Verb,
                        "ningalin",
                        &[("ningalin", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ban,
                        UPos::Verb,
                        "maca",
                        &[("maca", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Hiligaynon (Ilonggo) seed catalog (Visayan Philippine Austronesian VSO with `ang`/`sang` and `indi`).
    pub fn seed_hiligaynon() -> Self {
        let hil = "hil";
        Self {
            languages: vec![language_record(hil).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        hil,
                        UPos::Det,
                        "ang",
                        &[("ang", &["Case=Nom"]), ("sang", &["Case=Acc"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(hil, UPos::Part, "indi", &[("indi", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(hil, UPos::Noun, "balay", &[("balay", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(hil, UPos::Adj, "daku", &[("daku", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(hil, UPos::Noun, "ido", &[("ido", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(hil, UPos::Noun, "libro", &[("libro", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(hil, UPos::Noun, "bata", &[("bata", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        hil,
                        UPos::Verb,
                        "kita",
                        &[("nakakita", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        hil,
                        UPos::Verb,
                        "basa",
                        &[("nagabasa", &["Tense=Pres"]), ("nagbasa", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kapampangan seed catalog (Philippine Austronesian VSO with `ing`/`king` and `ali`).
    pub fn seed_kapampangan() -> Self {
        let pam = "pam";
        Self {
            languages: vec![language_record(pam).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        pam,
                        UPos::Det,
                        "ing",
                        &[("ing", &["Case=Nom"]), ("king", &["Case=Acc"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(pam, UPos::Part, "ali", &[("ali", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(pam, UPos::Noun, "bale", &[("bale", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(pam, UPos::Adj, "maragul", &[("maragul", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(pam, UPos::Noun, "asu", &[("asu", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(pam, UPos::Noun, "libru", &[("libru", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(pam, UPos::Noun, "anak", &[("anak", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        pam,
                        UPos::Verb,
                        "akit",
                        &[("manakit", &["Tense=Pres"]), ("menakit", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        pam,
                        UPos::Verb,
                        "basa",
                        &[("mamasa", &["Tense=Pres"]), ("memasa", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tibetan seed catalog (Sino-Tibetan unspaced Tibetan-script SOV ending
    /// in shad `།`, with ergative transitive subjects and `རེད`/`མ་རེད` copula).
    pub fn seed_tibetan() -> Self {
        let bo = "bo";
        Self {
            languages: vec![language_record(bo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        bo,
                        UPos::Aux,
                        "རེད",
                        &[
                            ("རེད", &["Tense=Pres"]),
                            ("མ་རེད", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        bo,
                        UPos::Noun,
                        "ཁང་པ་",
                        &[("ཁང་པ་", &["Case=Abs"]), ("ཁང་པས་", &["Case=Erg"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(bo, UPos::Adj, "ཆེན་པོ་", &[("ཆེན་པོ་", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        bo,
                        UPos::Noun,
                        "ཁྱི་",
                        &[("ཁྱི་", &["Case=Abs"]), ("ཁྱིས་", &["Case=Erg"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        bo,
                        UPos::Noun,
                        "དེབ་",
                        &[("དེབ་", &["Case=Abs"]), ("དེབ་ཀྱིས་", &["Case=Erg"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        bo,
                        UPos::Noun,
                        "ཕྲུ་གུ་",
                        &[("ཕྲུ་གུ་", &["Case=Abs"]), ("ཕྲུ་གུས་", &["Case=Erg"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        bo,
                        UPos::Verb,
                        "མཐོང",
                        &[("མཐོང", &["Tense=Pres"]), ("མཐོང་སོང", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        bo,
                        UPos::Verb,
                        "ཀློག",
                        &[("ཀློག", &["Tense=Pres"]), ("བཀླགས", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Iloko (Ilocano) seed catalog (Philippine Austronesian VSO with `ti` and `saan`).
    pub fn seed_iloko() -> Self {
        let ilo = "ilo";
        Self {
            languages: vec![language_record(ilo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ilo, UPos::Det, "ti", &[("ti", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(ilo, UPos::Part, "saan", &[("saan", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ilo, UPos::Noun, "balay", &[("balay", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ilo, UPos::Adj, "dakkel", &[("dakkel", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ilo, UPos::Noun, "aso", &[("aso", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ilo, UPos::Noun, "libro", &[("libro", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ilo, UPos::Noun, "ubing", &[("ubing", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ilo,
                        UPos::Verb,
                        "kita",
                        &[("makakita", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ilo,
                        UPos::Verb,
                        "basa",
                        &[("agbasa", &["Tense=Pres"]), ("nagbasa", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Bikol seed catalog (Philippine Austronesian VSO with `an`/`nin` and `dai`).
    pub fn seed_bikol() -> Self {
        let bik = "bik";
        Self {
            languages: vec![language_record(bik).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        bik,
                        UPos::Det,
                        "an",
                        &[("an", &["Case=Nom"]), ("nin", &["Case=Acc"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(bik, UPos::Part, "dai", &[("dai", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(bik, UPos::Noun, "harong", &[("harong", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(bik, UPos::Adj, "dakula", &[("dakula", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(bik, UPos::Noun, "ayam", &[("ayam", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(bik, UPos::Noun, "libro", &[("libro", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(bik, UPos::Noun, "aki", &[("aki", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        bik,
                        UPos::Verb,
                        "hiling",
                        &[("nakahiling", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        bik,
                        UPos::Verb,
                        "basa",
                        &[("nagbabasa", &["Tense=Pres"]), ("nagbasa", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Pangasinan seed catalog (Philippine Austronesian VSO with `say`/`na` and `ag`).
    pub fn seed_pangasinan() -> Self {
        let pag = "pag";
        Self {
            languages: vec![language_record(pag).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        pag,
                        UPos::Det,
                        "say",
                        &[("say", &["Case=Nom"]), ("na", &["Case=Acc"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(pag, UPos::Part, "ag", &[("ag", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(pag, UPos::Noun, "abong", &[("abong", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(pag, UPos::Adj, "baleg", &[("baleg", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(pag, UPos::Noun, "aso", &[("aso", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(pag, UPos::Noun, "libro", &[("libro", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(pag, UPos::Noun, "ugaw", &[("ugaw", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        pag,
                        UPos::Verb,
                        "nengneng",
                        &[("makanengneng", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        pag,
                        UPos::Verb,
                        "basa",
                        &[("manbabasa", &["Tense=Pres"]), ("nanbasa", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Madurese seed catalog (Malayo-Sumbawan Austronesian SVO with bare predicates and `benni`).
    pub fn seed_madurese() -> Self {
        let mad = "mad";
        Self {
            languages: vec![language_record(mad).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(mad, UPos::Part, "benni", &[("benni", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(mad, UPos::Noun, "roma", &[("roma", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(mad, UPos::Adj, "raja", &[("raja", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(mad, UPos::Noun, "patek", &[("patek", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(mad, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(mad, UPos::Noun, "anak", &[("anak", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        mad,
                        UPos::Verb,
                        "nangale",
                        &[("nangale", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        mad,
                        UPos::Verb,
                        "maca",
                        &[("maca", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Friulian seed catalog (Rhaeto-Romance SVO with `il`/`la`, `je`, `no`).
    pub fn seed_friulian() -> Self {
        let fur = "fur";
        Self {
            languages: vec![language_record(fur).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        fur,
                        UPos::Det,
                        "il",
                        &[("il", &["Gender=Masc"]), ("la", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(fur, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        fur,
                        UPos::Aux,
                        "jessi",
                        &[("je", &["Tense=Pres"]), ("jere", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(fur, UPos::Noun, "cjase", &[("cjase", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        fur,
                        UPos::Adj,
                        "grant",
                        &[("grant", &["Gender=Masc"]), ("grande", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(fur, UPos::Noun, "cjan", &[("cjan", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(fur, UPos::Noun, "libri", &[("libri", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(fur, UPos::Noun, "frut", &[("frut", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        fur,
                        UPos::Verb,
                        "viodi",
                        &[("viôt", &["Tense=Pres"]), ("viodeve", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        fur,
                        UPos::Verb,
                        "lei",
                        &[("lei", &["Tense=Pres"]), ("leieve", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Piedmontese seed catalog (Gallo-Italic Romance SVO with `ël`/`la`, `é`, post-verbal `nen`).
    pub fn seed_piedmontese() -> Self {
        let pms = "pms";
        Self {
            languages: vec![language_record(pms).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        pms,
                        UPos::Det,
                        "ël",
                        &[("ël", &["Gender=Masc"]), ("la", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(pms, UPos::Part, "nen", &[("nen", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        pms,
                        UPos::Aux,
                        "esse",
                        &[("é", &["Tense=Pres"]), ("era", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(pms, UPos::Noun, "ca", &[("ca", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        pms,
                        UPos::Adj,
                        "grand",
                        &[("grand", &["Gender=Masc"]), ("granda", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(pms, UPos::Noun, "can", &[("can", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(pms, UPos::Noun, "lìber", &[("lìber", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(pms, UPos::Noun, "masnà", &[("masnà", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        pms,
                        UPos::Verb,
                        "vëdde",
                        &[("vëd", &["Tense=Pres"]), ("vëdìa", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        pms,
                        UPos::Verb,
                        "lese",
                        &[("les", &["Tense=Pres"]), ("lesìa", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Lombard seed catalog (Gallo-Italic Romance SVO with `el`/`la`, `è`, post-verbal `minga`).
    pub fn seed_lombard() -> Self {
        let lmo = "lmo";
        Self {
            languages: vec![language_record(lmo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        lmo,
                        UPos::Det,
                        "el",
                        &[("el", &["Gender=Masc"]), ("la", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(lmo, UPos::Part, "minga", &[("minga", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        lmo,
                        UPos::Aux,
                        "vess",
                        &[("è", &["Tense=Pres"]), ("era", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(lmo, UPos::Noun, "cà", &[("cà", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        lmo,
                        UPos::Adj,
                        "grand",
                        &[("grand", &["Gender=Masc"]), ("granda", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(lmo, UPos::Noun, "can", &[("can", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(lmo, UPos::Noun, "liber", &[("liber", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(lmo, UPos::Noun, "fiolin", &[("fiolin", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        lmo,
                        UPos::Verb,
                        "vedè",
                        &[("ved", &["Tense=Pres"]), ("vedeva", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        lmo,
                        UPos::Verb,
                        "lesg",
                        &[("lesg", &["Tense=Pres"]), ("lesgeva", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Bambara seed catalog (Mande Niger-Congo SOV with `ka`/`man` qualitative copula).
    pub fn seed_bambara() -> Self {
        let bm = "bm";
        Self {
            languages: vec![language_record(bm).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        bm,
                        UPos::Aux,
                        "ka",
                        &[
                            ("ka", &["Tense=Pres"]),
                            ("man", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(bm, UPos::Noun, "so", &[("so", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(bm, UPos::Adj, "bon", &[("bon", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(bm, UPos::Noun, "wulu", &[("wulu", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(bm, UPos::Noun, "gafe", &[("gafe", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(bm, UPos::Noun, "den", &[("den", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(bm, UPos::Verb, "ye", &[("ye", &["Tense=Pres"])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        bm,
                        UPos::Verb,
                        "kalan",
                        &[("kalan", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tsonga seed catalog (Southern Bantu SVO with `i`/`ahi` copula).
    pub fn seed_tsonga() -> Self {
        let ts = "ts";
        Self {
            languages: vec![language_record(ts).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ts,
                        UPos::Aux,
                        "i",
                        &[
                            ("i", &["Tense=Pres"]),
                            ("ahi", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ts, UPos::Noun, "yindlu", &[("yindlu", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ts, UPos::Adj, "yikulu", &[("yikulu", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ts, UPos::Noun, "mbyana", &[("mbyana", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ts, UPos::Noun, "buku", &[("buku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ts, UPos::Noun, "nwana", &[("nwana", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ts,
                        UPos::Verb,
                        "vona",
                        &[("yivona", &["Tense=Pres"]), ("yivonile", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ts,
                        UPos::Verb,
                        "hlaya",
                        &[("uhlaya", &["Tense=Pres"]), ("uhlayile", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Santali seed catalog (Munda Austroasiatic Ol Chiki-script SOV with bare predicates and `ᱵᱟᱝ`).
    pub fn seed_santali() -> Self {
        let sat = "sat";
        Self {
            languages: vec![language_record(sat).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(sat, UPos::Part, "ᱵᱟᱝ", &[("ᱵᱟᱝ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(sat, UPos::Noun, "ᱚᱲᱟᱜ", &[("ᱚᱲᱟᱜ", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(sat, UPos::Adj, "ᱢᱟᱨᱟᱝ", &[("ᱢᱟᱨᱟᱝ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(sat, UPos::Noun, "ᱥᱮᱛᱟ", &[("ᱥᱮᱛᱟ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(sat, UPos::Noun, "ᱯᱚᱛᱚᱵ", &[("ᱯᱚᱛᱚᱵ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(sat, UPos::Noun, "ᱜᱤᱫᱽᱨᱟᱹ", &[("ᱜᱤᱫᱽᱨᱟᱹ", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        sat,
                        UPos::Verb,
                        "ᱧᱮᱞ",
                        &[("ᱧᱮᱞᱟ", &["Tense=Pres"]), ("ᱧᱮᱞᱠᱮᱫᱟ", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        sat,
                        UPos::Verb,
                        "ᱯᱟᱲᱦᱟᱣ",
                        &[
                            ("ᱯᱟᱲᱦᱟᱣᱟ", &["Tense=Pres"]),
                            ("ᱯᱟᱲᱦᱟᱣᱠᱮᱫᱟ", &["Tense=Past"]),
                        ],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Standard Moroccan Tamazight seed catalog (Berber Tifinagh-script VSO with bare predicates and `ⵓⵔ`).
    pub fn seed_tamazight() -> Self {
        let zgh = "zgh";
        Self {
            languages: vec![language_record(zgh).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(zgh, UPos::Part, "ⵓⵔ", &[("ⵓⵔ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(zgh, UPos::Noun, "ⵜⴰⴷⴷⴰⵔⵜ", &[("ⵜⴰⴷⴷⴰⵔⵜ", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(zgh, UPos::Adj, "ⵜⴰⵎⵇⵇⵔⴰⵏⵜ", &[("ⵜⴰⵎⵇⵇⵔⴰⵏⵜ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(zgh, UPos::Noun, "ⴰⵢⴷⵉ", &[("ⴰⵢⴷⵉ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(zgh, UPos::Noun, "ⴰⴷⵍⵉⵙ", &[("ⴰⴷⵍⵉⵙ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(zgh, UPos::Noun, "ⴰⵔⴱⴰ", &[("ⴰⵔⴱⴰ", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        zgh,
                        UPos::Verb,
                        "ⵥⵕ",
                        &[("ⵉⵥⵕⴰ", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        zgh,
                        UPos::Verb,
                        "ⵖⵕ",
                        &[("ⵉⵖⵕⴰ", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tswana seed catalog (Southern Bantu SVO with disjunctive subject concord `e`/`o`, copula `e`, and pre-copula `ga`).
    pub fn seed_tswana() -> Self {
        let tn = "tn";
        Self {
            languages: vec![language_record(tn).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(tn, UPos::Part, "ga", &[("ga", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(tn, UPos::Aux, "e", &[("e", &["Tense=Pres"])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        tn,
                        UPos::Aux,
                        "e",
                        &[
                            ("e", &["NounClass=Bantu9", "Tense=Pres"]),
                            ("o", &["NounClass=Bantu1", "Tense=Pres"]),
                        ],
                    ),
                    seed_concept("subj_concord"),
                ),
                concept(
                    entry_in(tn, UPos::Noun, "ntlo", &[("ntlo", &["NounClass=Bantu9"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(tn, UPos::Adj, "kgolo", &[("kgolo", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(tn, UPos::Noun, "ntša", &[("ntša", &["NounClass=Bantu9"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(tn, UPos::Noun, "buka", &[("buka", &["NounClass=Bantu9"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        tn,
                        UPos::Noun,
                        "ngwana",
                        &[("ngwana", &["NounClass=Bantu1"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        tn,
                        UPos::Verb,
                        "bona",
                        &[("bona", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        tn,
                        UPos::Verb,
                        "bala",
                        &[("bala", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Southern Sotho (Sesotho) seed catalog (Southern Bantu SVO with disjunctive subject concord `e`/`o`, copula `e`, and pre-copula `ha`).
    pub fn seed_southern_sotho() -> Self {
        let st = "st";
        Self {
            languages: vec![language_record(st).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(st, UPos::Part, "ha", &[("ha", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(st, UPos::Aux, "e", &[("e", &["Tense=Pres"])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        st,
                        UPos::Aux,
                        "e",
                        &[
                            ("e", &["NounClass=Bantu9", "Tense=Pres"]),
                            ("o", &["NounClass=Bantu1", "Tense=Pres"]),
                        ],
                    ),
                    seed_concept("subj_concord"),
                ),
                concept(
                    entry_in(st, UPos::Noun, "ntlo", &[("ntlo", &["NounClass=Bantu9"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(st, UPos::Adj, "kholo", &[("kholo", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(st, UPos::Noun, "ntja", &[("ntja", &["NounClass=Bantu9"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(st, UPos::Noun, "buka", &[("buka", &["NounClass=Bantu9"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        st,
                        UPos::Noun,
                        "ngwana",
                        &[("ngwana", &["NounClass=Bantu1"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        st,
                        UPos::Verb,
                        "bona",
                        &[("bona", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        st,
                        UPos::Verb,
                        "bala",
                        &[("bala", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Venda seed catalog (Southern Bantu SVO with disjunctive subject concord `i`/`u` and `ndi`/`asi` copula).
    pub fn seed_venda() -> Self {
        let ve = "ve";
        Self {
            languages: vec![language_record(ve).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ve,
                        UPos::Aux,
                        "ndi",
                        &[
                            ("ndi", &["Tense=Pres"]),
                            ("asi", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        ve,
                        UPos::Aux,
                        "i",
                        &[
                            ("i", &["NounClass=Bantu9", "Tense=Pres"]),
                            ("u", &["NounClass=Bantu1", "Tense=Pres"]),
                        ],
                    ),
                    seed_concept("subj_concord"),
                ),
                concept(
                    entry_in(ve, UPos::Noun, "nndu", &[("nndu", &["NounClass=Bantu9"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ve, UPos::Adj, "khulwane", &[("khulwane", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ve, UPos::Noun, "mmbwa", &[("mmbwa", &["NounClass=Bantu9"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ve, UPos::Noun, "bugu", &[("bugu", &["NounClass=Bantu9"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ve, UPos::Noun, "nwana", &[("nwana", &["NounClass=Bantu1"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ve,
                        UPos::Verb,
                        "vhona",
                        &[("vhona", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ve,
                        UPos::Verb,
                        "vhala",
                        &[("vhala", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Efik seed catalog (Cross River Niger-Congo SVO with bare predicates and `idighe`).
    pub fn seed_efik() -> Self {
        let efi = "efi";
        Self {
            languages: vec![language_record(efi).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(efi, UPos::Part, "idighe", &[("idighe", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(efi, UPos::Noun, "ufọk", &[("ufọk", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(efi, UPos::Adj, "okpon", &[("okpon", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(efi, UPos::Noun, "ebua", &[("ebua", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(efi, UPos::Noun, "ŋwed", &[("ŋwed", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(efi, UPos::Noun, "eyen", &[("eyen", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        efi,
                        UPos::Verb,
                        "kụt",
                        &[("okụt", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        efi,
                        UPos::Verb,
                        "kot",
                        &[("okot", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Mossi (Mooré) seed catalog (Gur Niger-Congo SVO with `yaa`/`ka` copula).
    pub fn seed_mossi() -> Self {
        let mos = "mos";
        Self {
            languages: vec![language_record(mos).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        mos,
                        UPos::Aux,
                        "yaa",
                        &[
                            ("yaa", &["Tense=Pres"]),
                            ("ka", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(mos, UPos::Noun, "roogo", &[("roogo", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(mos, UPos::Adj, "bedr", &[("bedr", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(mos, UPos::Noun, "baaga", &[("baaga", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(mos, UPos::Noun, "sebre", &[("sebre", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(mos, UPos::Noun, "biiga", &[("biiga", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        mos,
                        UPos::Verb,
                        "yãa",
                        &[("yãa", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        mos,
                        UPos::Verb,
                        "karme",
                        &[("karme", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Fon (Fongbe) seed catalog (Gbe Niger-Congo SVO with bare predicates and `ma`).
    pub fn seed_fon() -> Self {
        let fon = "fon";
        Self {
            languages: vec![language_record(fon).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(fon, UPos::Part, "ma", &[("ma", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(fon, UPos::Noun, "xwé", &[("xwé", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(fon, UPos::Adj, "kló", &[("kló", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(fon, UPos::Noun, "avǔn", &[("avǔn", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(fon, UPos::Noun, "wěma", &[("wěma", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(fon, UPos::Noun, "vǐ", &[("vǐ", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(fon, UPos::Verb, "mɔ", &[("mɔ", &["Tense=Pres"])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(fon, UPos::Verb, "xa", &[("xa", &["Tense=Pres"])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Buginese seed catalog (South Sulawesi Austronesian SVO with bare predicates and `deq`).
    pub fn seed_buginese() -> Self {
        let bug = "bug";
        Self {
            languages: vec![language_record(bug).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(bug, UPos::Part, "deq", &[("deq", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(bug, UPos::Noun, "bola", &[("bola", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(bug, UPos::Adj, "loppo", &[("loppo", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(bug, UPos::Noun, "asu", &[("asu", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(bug, UPos::Noun, "boku", &[("boku", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(bug, UPos::Noun, "anaq", &[("anaq", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        bug,
                        UPos::Verb,
                        "mita",
                        &[("mita", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        bug,
                        UPos::Verb,
                        "mabbaca",
                        &[("mabbaca", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Ligurian seed catalog (Gallo-Italic Romance SVO with `o`/`a`, `é`, `no`).
    pub fn seed_ligurian() -> Self {
        let lij = "lij";
        Self {
            languages: vec![language_record(lij).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        lij,
                        UPos::Det,
                        "o",
                        &[("o", &["Gender=Masc"]), ("a", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(lij, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        lij,
                        UPos::Aux,
                        "êse",
                        &[("é", &["Tense=Pres"]), ("ea", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(lij, UPos::Noun, "câ", &[("câ", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        lij,
                        UPos::Adj,
                        "grande",
                        &[("grande", &["Gender=Masc,Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(lij, UPos::Noun, "can", &[("can", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(lij, UPos::Noun, "libbro", &[("libbro", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(lij, UPos::Noun, "fìggio", &[("fìggio", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        lij,
                        UPos::Verb,
                        "vedde",
                        &[("vedde", &["Tense=Pres"]), ("veddeiva", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        lij,
                        UPos::Verb,
                        "lêze",
                        &[("lêze", &["Tense=Pres"]), ("lezeiva", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The N'Ko seed catalog (Manding Niger-Congo SOV in N'Ko script with `ߞߊ`/`ߡߊ߲` qualitative copula).
    pub fn seed_nko() -> Self {
        let nqo = "nqo";
        Self {
            languages: vec![language_record(nqo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(nqo, UPos::Part, "ߕߍ", &[("ߕߍ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        nqo,
                        UPos::Aux,
                        "ߞߊ",
                        &[
                            ("ߞߊ", &["Tense=Pres"]),
                            ("ߡߊ߲", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(nqo, UPos::Noun, "ߓߏ߲", &[("ߓߏ߲", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(nqo, UPos::Adj, "ߓߏ߲߬ߓߊ", &[("ߓߏ߲߬ߓߊ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(nqo, UPos::Noun, "ߥߎ߬ߟߎ", &[("ߥߎ߬ߟߎ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(nqo, UPos::Noun, "ߞߝߊ", &[("ߞߝߊ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(nqo, UPos::Noun, "ߘߋ߲", &[("ߘߋ߲", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(nqo, UPos::Verb, "ߦߋ", &[("ߦߋ", &["Tense=Pres"])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        nqo,
                        UPos::Verb,
                        "ߞߊ߬ߙߊ߲",
                        &[("ߞߊ߬ߙߊ߲", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Sichuan Yi (Nuosu) seed catalog (Sino-Tibetan unspaced Yi-script SOV with bare predicates and `ꀋ` negation).
    pub fn seed_sichuan_yi() -> Self {
        let ii = "ii";
        Self {
            languages: vec![language_record(ii).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(ii, UPos::Part, "ꀋ", &[("ꀋ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(ii, UPos::Noun, "ꑳ", &[("ꑳ", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(ii, UPos::Adj, "ꃆ", &[("ꃆ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ii, UPos::Noun, "ꈌ", &[("ꈌ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ii, UPos::Noun, "ꌠꁱ", &[("ꌠꁱ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ii, UPos::Noun, "ꀻꑋ", &[("ꀻꑋ", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(ii, UPos::Verb, "ꂿ", &[("ꂿ", &["Tense=Pres"])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(ii, UPos::Verb, "ꇑ", &[("ꇑ", &["Tense=Pres"])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Dzongkha seed catalog (Bhutanese Sino-Tibetan unspaced Tibetan-script SOV ending in shad `།`, with `ཨིན`/`མེན` copula).
    pub fn seed_dzongkha() -> Self {
        let dz = "dz";
        Self {
            languages: vec![language_record(dz).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        dz,
                        UPos::Aux,
                        "ཨིན",
                        &[
                            ("ཨིན", &["Tense=Pres"]),
                            ("མེན", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(dz, UPos::Noun, "ཁྱིམ་", &[("ཁྱིམ་", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(dz, UPos::Adj, "སྦོམ་", &[("སྦོམ་", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(dz, UPos::Noun, "རོ་ཁྱི་", &[("རོ་ཁྱི་", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(dz, UPos::Noun, "ཀི་དེབ་", &[("ཀི་དེབ་", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(dz, UPos::Noun, "ཨ་ལོ་", &[("ཨ་ལོ་", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        dz,
                        UPos::Verb,
                        "མཐོང་ཨིན",
                        &[("མཐོང་ཨིན", &["Tense=Pres"]), ("མཐོང་ཡི", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        dz,
                        UPos::Verb,
                        "ལྷག་ཨིན",
                        &[("ལྷག་ཨིན", &["Tense=Pres"]), ("ལྷག་ཡི", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Extremaduran seed catalog (Asturleonese Romance SVO with `el`/`la`, `es`, `nu`).
    pub fn seed_extremaduran() -> Self {
        let ext = "ext";
        Self {
            languages: vec![language_record(ext).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        ext,
                        UPos::Det,
                        "el",
                        &[("el", &["Gender=Masc"]), ("la", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(ext, UPos::Part, "nu", &[("nu", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        ext,
                        UPos::Aux,
                        "ser",
                        &[("es", &["Tense=Pres"]), ("era", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(ext, UPos::Noun, "casa", &[("casa", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        ext,
                        UPos::Adj,
                        "grandi",
                        &[("grandi", &["Gender=Masc,Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(ext, UPos::Noun, "perru", &[("perru", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(ext, UPos::Noun, "libru", &[("libru", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(ext, UPos::Noun, "zagal", &[("zagal", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        ext,
                        UPos::Verb,
                        "ver",
                        &[("vei", &["Tense=Pres"]), ("viu", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        ext,
                        UPos::Verb,
                        "leel",
                        &[("lei", &["Tense=Pres"]), ("leyó", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Papiamento seed catalog (Iberian Creole SVO with `e`, `ta`/`tabata` copula, pre-verbal `ta` TAM auxiliary, and `no`).
    pub fn seed_papiamento() -> Self {
        let pap = "pap";
        Self {
            languages: vec![language_record(pap).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(pap, UPos::Det, "e", &[("e", &[])]),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(pap, UPos::Part, "no", &[("no", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        pap,
                        UPos::Aux,
                        "ta",
                        &[("ta", &["Tense=Pres"]), ("tabata", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(
                        pap,
                        UPos::Aux,
                        "ta",
                        &[("ta", &["Tense=Pres"]), ("tabata", &["Tense=Past"])],
                    ),
                    seed_concept("subj_concord"),
                ),
                concept(
                    entry_in(pap, UPos::Noun, "kas", &[("kas", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(pap, UPos::Adj, "grandi", &[("grandi", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(pap, UPos::Noun, "kachó", &[("kachó", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(pap, UPos::Noun, "buki", &[("buki", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(pap, UPos::Noun, "mucha", &[("mucha", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        pap,
                        UPos::Verb,
                        "mira",
                        &[("mira", &["Tense=Pres,Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        pap,
                        UPos::Verb,
                        "lesa",
                        &[("lesa", &["Tense=Pres,Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Luo (Dholuo) seed catalog (Nilotic SVO with bare predicates and pre-predicate `ok`).
    pub fn seed_luo() -> Self {
        let luo = "luo";
        Self {
            languages: vec![language_record(luo).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(luo, UPos::Part, "ok", &[("ok", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(luo, UPos::Noun, "ot", &[("ot", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(luo, UPos::Adj, "duong", &[("duong", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(luo, UPos::Noun, "guok", &[("guok", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(luo, UPos::Noun, "buk", &[("buk", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(luo, UPos::Noun, "nyathi", &[("nyathi", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        luo,
                        UPos::Verb,
                        "neno",
                        &[("neno", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        luo,
                        UPos::Verb,
                        "somo",
                        &[("somo", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Dinka (Thuɔŋjäŋ) seed catalog (Nilotic SVO with `ee`/`acie` copula and pre-verbal `acï`).
    pub fn seed_dinka() -> Self {
        let din = "din";
        Self {
            languages: vec![language_record(din).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(din, UPos::Part, "acï", &[("acï", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        din,
                        UPos::Aux,
                        "ee",
                        &[
                            ("ee", &["Tense=Pres"]),
                            ("acie", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(din, UPos::Noun, "ɣöt", &[("ɣöt", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(din, UPos::Adj, "dït", &[("dït", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(din, UPos::Noun, "jɔŋ", &[("jɔŋ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(din, UPos::Noun, "athör", &[("athör", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(din, UPos::Noun, "meth", &[("meth", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        din,
                        UPos::Verb,
                        "tïŋ",
                        &[("tïŋ", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        din,
                        UPos::Verb,
                        "kuen",
                        &[("kuen", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kimbundu seed catalog (Angolan Bantu SVO with bare predicates and pre-predicate `ki`).
    pub fn seed_kimbundu() -> Self {
        let kmb = "kmb";
        Self {
            languages: vec![language_record(kmb).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(kmb, UPos::Part, "ki", &[("ki", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(kmb, UPos::Noun, "inzo", &[("inzo", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(kmb, UPos::Adj, "ionene", &[("ionene", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(kmb, UPos::Noun, "imbwa", &[("imbwa", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(kmb, UPos::Noun, "divulu", &[("divulu", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(kmb, UPos::Noun, "mona", &[("mona", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        kmb,
                        UPos::Verb,
                        "imona",
                        &[("imona", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kmb,
                        UPos::Verb,
                        "itanga",
                        &[("itanga", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Umbundu seed catalog (Angolan Bantu SVO with bare predicates and pre-predicate `hayi`).
    pub fn seed_umbundu() -> Self {
        let umb = "umb";
        Self {
            languages: vec![language_record(umb).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(umb, UPos::Part, "hayi", &[("hayi", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(umb, UPos::Noun, "onjo", &[("onjo", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(umb, UPos::Adj, "yinene", &[("yinene", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(umb, UPos::Noun, "ombwa", &[("ombwa", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(umb, UPos::Noun, "elivulu", &[("elivulu", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(umb, UPos::Noun, "omõla", &[("omõla", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        umb,
                        UPos::Verb,
                        "yimola",
                        &[("yimola", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        umb,
                        UPos::Verb,
                        "yitanga",
                        &[("yitanga", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Tiv seed catalog (Nigerian Bantoid Niger-Congo SVO with bare predicates and clause-final `ga`).
    pub fn seed_tiv() -> Self {
        let tiv = "tiv";
        Self {
            languages: vec![language_record(tiv).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(tiv, UPos::Part, "ga", &[("ga", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(tiv, UPos::Noun, "iyou", &[("iyou", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(tiv, UPos::Adj, "vese", &[("vese", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(tiv, UPos::Noun, "iwa", &[("iwa", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(tiv, UPos::Noun, "takerada", &[("takerada", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(tiv, UPos::Noun, "wan", &[("wan", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        tiv,
                        UPos::Verb,
                        "nenge",
                        &[("nenge", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(tiv, UPos::Verb, "ôr", &[("ôr", &["Tense=Pres"])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Coptic seed catalog (Afro-Asiatic Egyptian SVO in Coptic script with `ⲡⲓ`/`ϯ`, clause-final `ⲡⲉ`, and `ⲙⲡⲉ`).
    pub fn seed_coptic() -> Self {
        let cop = "cop";
        Self {
            languages: vec![language_record(cop).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        cop,
                        UPos::Det,
                        "ⲡⲓ",
                        &[("ⲡⲓ", &["Gender=Masc"]), ("ϯ", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(cop, UPos::Part, "ⲁⲛ", &[("ⲁⲛ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(cop, UPos::Aux, "ⲡⲉ", &[("ⲡⲉ", &["Tense=Pres"])]),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(cop, UPos::Noun, "ⲏⲓ", &[("ⲏⲓ", &["Gender=Masc"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(cop, UPos::Adj, "ⲛⲓϣϯ", &[("ⲛⲓϣϯ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(cop, UPos::Noun, "ⲟⲩϩⲟⲣ", &[("ⲟⲩϩⲟⲣ", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(cop, UPos::Noun, "ϫⲱⲙ", &[("ϫⲱⲙ", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(cop, UPos::Noun, "ⲁⲗⲟⲩ", &[("ⲁⲗⲟⲩ", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        cop,
                        UPos::Verb,
                        "ⲛⲁⲩ",
                        &[("ⲛⲁⲩ", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(cop, UPos::Verb, "ⲱϣ", &[("ⲱϣ", &["Tense=Pres"])])),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Vai seed catalog (Mande Niger-Congo SOV in Vai syllabary with `ꖃ`/`ꕮꖃ` copula).
    pub fn seed_vai() -> Self {
        let vai = "vai";
        Self {
            languages: vec![language_record(vai).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(vai, UPos::Part, "ꕮ", &[("ꕮ", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        vai,
                        UPos::Aux,
                        "ꖃ",
                        &[
                            ("ꖃ", &["Tense=Pres"]),
                            ("ꕮꖃ", &["Polarity=Neg", "Tense=Pres"]),
                        ],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(vai, UPos::Noun, "ꗬꘋ", &[("ꗬꘋ", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(vai, UPos::Adj, "ꕑꕌ", &[("ꕑꕌ", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(vai, UPos::Noun, "ꖕꖨ", &[("ꖕꖨ", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(vai, UPos::Noun, "ꗷꗞ", &[("ꗷꗞ", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(vai, UPos::Noun, "ꗋꘋ", &[("ꗋꘋ", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(vai, UPos::Verb, "ꗟ", &[("ꗟ", &["Tense=Pres"])])),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        vai,
                        UPos::Verb,
                        "ꕪꕟꘋ",
                        &[("ꕪꕟꘋ", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Mapudungun seed catalog (Araucanian SVO with bare predicates and post-predicate `ngelay`).
    pub fn seed_mapudungun() -> Self {
        let arn = "arn";
        Self {
            languages: vec![language_record(arn).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(arn, UPos::Part, "ngelay", &[("ngelay", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(arn, UPos::Noun, "ruka", &[("ruka", &[])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(arn, UPos::Adj, "fütra", &[("fütra", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(arn, UPos::Noun, "trewa", &[("trewa", &[])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(arn, UPos::Noun, "chillka", &[("chillka", &[])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(arn, UPos::Noun, "pichiche", &[("pichiche", &[])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        arn,
                        UPos::Verb,
                        "pefi",
                        &[("pefi", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        arn,
                        UPos::Verb,
                        "chillkatufi",
                        &[("chillkatufi", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Low German (Plattdüütsch) seed catalog (West Germanic SVO with `de`/`dat`, `is`/`weer`, `nich`).
    pub fn seed_low_german() -> Self {
        let nds = "nds";
        Self {
            languages: vec![language_record(nds).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        nds,
                        UPos::Det,
                        "de",
                        &[("de", &["Gender=Masc,Fem"]), ("dat", &["Gender=Neut"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(nds, UPos::Part, "nich", &[("nich", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        nds,
                        UPos::Aux,
                        "wesen",
                        &[("is", &["Tense=Pres"]), ("weer", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(nds, UPos::Noun, "Huus", &[("Huus", &["Gender=Neut"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(nds, UPos::Adj, "groot", &[("groot", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(nds, UPos::Noun, "Hund", &[("Hund", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(nds, UPos::Noun, "Book", &[("Book", &["Gender=Neut"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(nds, UPos::Noun, "Kind", &[("Kind", &["Gender=Neut"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        nds,
                        UPos::Verb,
                        "sehn",
                        &[("süht", &["Tense=Pres"]), ("seeg", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        nds,
                        UPos::Verb,
                        "lesen",
                        &[("leest", &["Tense=Pres"]), ("lees", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Swiss German (Schwiizerdütsch) seed catalog (Alemannic West Germanic SVO with `dr`/`di`/`ds`, `isch`, `nid`).
    pub fn seed_swiss_german() -> Self {
        let gsw = "gsw";
        Self {
            languages: vec![language_record(gsw).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        gsw,
                        UPos::Det,
                        "dr",
                        &[
                            ("dr", &["Gender=Masc"]),
                            ("di", &["Gender=Fem"]),
                            ("ds", &["Gender=Neut"]),
                        ],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(gsw, UPos::Part, "nid", &[("nid", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        gsw,
                        UPos::Aux,
                        "sii",
                        &[("isch", &["Tense=Pres"]), ("war", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(gsw, UPos::Noun, "Huus", &[("Huus", &["Gender=Neut"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(gsw, UPos::Adj, "gross", &[("gross", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(gsw, UPos::Noun, "Hund", &[("Hund", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(gsw, UPos::Noun, "Buech", &[("Buech", &["Gender=Neut"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(gsw, UPos::Noun, "Chind", &[("Chind", &["Gender=Neut"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        gsw,
                        UPos::Verb,
                        "gseh",
                        &[("gseht", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        gsw,
                        UPos::Verb,
                        "läse",
                        &[("list", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Picard seed catalog (Oïl Gallo-Romance SVO with `ech`/`el`, `est`, `point`).
    pub fn seed_picard() -> Self {
        let pcd = "pcd";
        Self {
            languages: vec![language_record(pcd).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        pcd,
                        UPos::Det,
                        "ech",
                        &[("ech", &["Gender=Masc"]), ("el", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(pcd, UPos::Part, "point", &[("point", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        pcd,
                        UPos::Aux,
                        "ète",
                        &[("est", &["Tense=Pres"]), ("étoét", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(pcd, UPos::Noun, "moaison", &[("moaison", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        pcd,
                        UPos::Adj,
                        "grand",
                        &[("grand", &["Gender=Masc"]), ("grande", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(pcd, UPos::Noun, "quien", &[("quien", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(pcd, UPos::Noun, "live", &[("live", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(pcd, UPos::Noun, "éfant", &[("éfant", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        pcd,
                        UPos::Verb,
                        "vir",
                        &[("voét", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        pcd,
                        UPos::Verb,
                        "lire",
                        &[("lit", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Arpitan (Franco-Provençal) seed catalog (Gallo-Romance SVO with `lo`/`la`, `est`, `pas`).
    pub fn seed_arpitan() -> Self {
        let frp = "frp";
        Self {
            languages: vec![language_record(frp).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        frp,
                        UPos::Det,
                        "lo",
                        &[("lo", &["Gender=Masc"]), ("la", &["Gender=Fem"])],
                    ),
                    ConceptId::DEFINITE_ARTICLE,
                ),
                concept(
                    entry_in(frp, UPos::Part, "pas", &[("pas", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        frp,
                        UPos::Aux,
                        "étre",
                        &[("est", &["Tense=Pres"]), ("ére", &["Tense=Past"])],
                    ),
                    ConceptId::COPULA,
                ),
                concept(
                    entry_in(frp, UPos::Noun, "mêson", &[("mêson", &["Gender=Fem"])]),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(
                        frp,
                        UPos::Adj,
                        "grant",
                        &[("grant", &["Gender=Masc"]), ("granda", &["Gender=Fem"])],
                    ),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(frp, UPos::Noun, "chin", &[("chin", &["Gender=Masc"])]),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(frp, UPos::Noun, "lévro", &[("lévro", &["Gender=Masc"])]),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(frp, UPos::Noun, "enfant", &[("enfant", &["Gender=Masc"])]),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        frp,
                        UPos::Verb,
                        "vêre",
                        &[("vêt", &["Tense=Pres"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        frp,
                        UPos::Verb,
                        "liére",
                        &[("liét", &["Tense=Pres"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Karachay-Balkar seed catalog (Kipchak Turkic Cyrillic SOV with `юй`/`юйню` and `тюйюлдю`).
    pub fn seed_karachay_balkar() -> Self {
        let krc = "krc";
        Self {
            languages: vec![language_record(krc).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(
                        krc,
                        UPos::Part,
                        "тюйюлдю",
                        &[("тюйюлдю", &["Polarity=Neg"])],
                    ),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        krc,
                        UPos::Noun,
                        "юй",
                        &[("юй", &["Case=Nom"]), ("юйню", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(krc, UPos::Adj, "уллу", &[("уллу", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        krc,
                        UPos::Noun,
                        "ит",
                        &[("ит", &["Case=Nom"]), ("итни", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        krc,
                        UPos::Noun,
                        "китаб",
                        &[("китаб", &["Case=Nom"]), ("китабны", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        krc,
                        UPos::Noun,
                        "сабий",
                        &[("сабий", &["Case=Nom"]), ("сабийни", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        krc,
                        UPos::Verb,
                        "кёрюрге",
                        &[("кёреди", &["Tense=Pres"]), ("кёрдю", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        krc,
                        UPos::Verb,
                        "окъургъа",
                        &[("окъуйду", &["Tense=Pres"]), ("окъуду", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Kumyk seed catalog (Kipchak Turkic Cyrillic SOV with `уьй`/`уьйню` and `тюгюл`).
    pub fn seed_kumyk() -> Self {
        let kum = "kum";
        Self {
            languages: vec![language_record(kum).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(kum, UPos::Part, "тюгюл", &[("тюгюл", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        kum,
                        UPos::Noun,
                        "уьй",
                        &[("уьй", &["Case=Nom"]), ("уьйню", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(kum, UPos::Adj, "уллу", &[("уллу", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        kum,
                        UPos::Noun,
                        "ит",
                        &[("ит", &["Case=Nom"]), ("итни", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        kum,
                        UPos::Noun,
                        "китап",
                        &[("китап", &["Case=Nom"]), ("китапны", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        kum,
                        UPos::Noun,
                        "яш",
                        &[("яш", &["Case=Nom"]), ("яшны", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        kum,
                        UPos::Verb,
                        "гёрмек",
                        &[("гёре", &["Tense=Pres"]), ("гёрдю", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        kum,
                        UPos::Verb,
                        "охумакъ",
                        &[("охуй", &["Tense=Pres"]), ("охуду", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The Nogai seed catalog (Kipchak Turkic Cyrillic SOV with `уьй`/`уьйди` and `тувыл`).
    pub fn seed_nogai() -> Self {
        let nog = "nog";
        Self {
            languages: vec![language_record(nog).expect("a recorded language")],
            lexicon: vec![
                concept(
                    entry_in(nog, UPos::Part, "тувыл", &[("тувыл", &["Polarity=Neg"])]),
                    seed_concept("not"),
                ),
                concept(
                    entry_in(
                        nog,
                        UPos::Noun,
                        "уьй",
                        &[("уьй", &["Case=Nom"]), ("уьйди", &["Case=Acc"])],
                    ),
                    seed_concept("house"),
                ),
                concept(
                    entry_in(nog, UPos::Adj, "уьйкен", &[("уьйкен", &[])]),
                    seed_concept("big"),
                ),
                concept(
                    entry_in(
                        nog,
                        UPos::Noun,
                        "ийт",
                        &[("ийт", &["Case=Nom"]), ("ийтти", &["Case=Acc"])],
                    ),
                    seed_concept("dog"),
                ),
                concept(
                    entry_in(
                        nog,
                        UPos::Noun,
                        "китап",
                        &[("китап", &["Case=Nom"]), ("китапти", &["Case=Acc"])],
                    ),
                    seed_concept("book"),
                ),
                concept(
                    entry_in(
                        nog,
                        UPos::Noun,
                        "бала",
                        &[("бала", &["Case=Nom"]), ("баланы", &["Case=Acc"])],
                    ),
                    seed_concept("child"),
                ),
                concept(
                    transitive(entry_in(
                        nog,
                        UPos::Verb,
                        "коьруьв",
                        &[("коьреди", &["Tense=Pres"]), ("коьрди", &["Tense=Past"])],
                    )),
                    seed_concept("see"),
                ),
                concept(
                    transitive(entry_in(
                        nog,
                        UPos::Verb,
                        "окув",
                        &[("окыйды", &["Tense=Pres"]), ("окыды", &["Tense=Past"])],
                    )),
                    seed_concept("read"),
                ),
            ],
        }
    }

    /// The demonstration lexicon for a profiled language or dialect.
    ///
    /// Seed data is deliberately small; an absent catalog is not an empty
    /// translation dictionary or a claim that the language is unsupported.
    pub fn seed_for(language: &uast_core::LanguageTag) -> Option<Self> {
        Some(match language.as_str().split('-').next()? {
            "en" => Self::seed_english(),
            "fr" => Self::seed_french(),
            "es" => Self::seed_spanish(),
            "ca" => Self::seed_catalan(),
            "pt" => Self::seed_portuguese(),
            "ro" => Self::seed_romanian(),
            "de" => Self::seed_german(),
            "nl" => Self::seed_dutch(),
            "af" => Self::seed_afrikaans(),
            "sv" => Self::seed_swedish(),
            "nb" => Self::seed_norwegian(),
            "da" => Self::seed_danish(),
            "is" => Self::seed_icelandic(),
            "cy" => Self::seed_welsh(),
            "ga" => Self::seed_irish(),
            "eu" => Self::seed_basque(),
            "pl" => Self::seed_polish(),
            "cs" => Self::seed_czech(),
            "sk" => Self::seed_slovak(),
            "sl" => Self::seed_slovenian(),
            "hr" => Self::seed_croatian(),
            "sr" => Self::seed_serbian(),
            "bg" => Self::seed_bulgarian(),
            "mk" => Self::seed_macedonian(),
            "uk" => Self::seed_ukrainian(),
            "be" => Self::seed_belarusian(),
            "ru" => Self::seed_russian(),
            "lt" => Self::seed_lithuanian(),
            "lv" => Self::seed_latvian(),
            "sq" => Self::seed_albanian(),
            "el" => Self::seed_greek(),
            "hy" => Self::seed_armenian(),
            "ka" => Self::seed_georgian(),
            "fi" => Self::seed_finnish(),
            "et" => Self::seed_estonian(),
            "hu" => Self::seed_hungarian(),
            "tr" => Self::seed_turkish(),
            "az" => Self::seed_azerbaijani(),
            "kk" => Self::seed_kazakh(),
            "ky" => Self::seed_kyrgyz(),
            "uz" => Self::seed_uzbek(),
            "tk" => Self::seed_turkmen(),
            "tt" => Self::seed_tatar(),
            "mn" => Self::seed_mongolian(),
            "hi" => Self::seed_hindi(),
            "mr" => Self::seed_marathi(),
            "gu" => Self::seed_gujarati(),
            "pa" => Self::seed_punjabi(),
            "ne" => Self::seed_nepali(),
            "or" => Self::seed_odia(),
            "ur" => Self::seed_urdu(),
            "bn" => Self::seed_bengali(),
            "si" => Self::seed_sinhala(),
            "ta" => Self::seed_tamil(),
            "te" => Self::seed_telugu(),
            "ml" => Self::seed_malayalam(),
            "kn" => Self::seed_kannada(),
            "fa" => Self::seed_persian(),
            "tg" => Self::seed_tajik(),
            "ps" => Self::seed_pashto(),
            "ku" => Self::seed_kurdish(),
            "ar" => Self::seed_arabic(),
            "mt" => Self::seed_maltese(),
            "he" => Self::seed_hebrew(),
            "am" => Self::seed_amharic(),
            "so" => Self::seed_somali(),
            "om" => Self::seed_oromo(),
            "ja" => Self::seed_japanese(),
            "zh" => Self::seed_chinese(),
            "ko" => Self::seed_korean(),
            "my" => Self::seed_burmese(),
            "th" => Self::seed_thai(),
            "lo" => Self::seed_lao(),
            "km" => Self::seed_khmer(),
            "vi" => Self::seed_vietnamese(),
            "id" => Self::seed_indonesian(),
            "ms" => Self::seed_malay(),
            "tl" => Self::seed_tagalog(),
            "ceb" => Self::seed_cebuano(),
            "jv" => Self::seed_javanese(),
            "su" => Self::seed_sundanese(),
            "mg" => Self::seed_malagasy(),
            "mi" => Self::seed_maori(),
            "sm" => Self::seed_samoan(),
            "to" => Self::seed_tongan(),
            "fj" => Self::seed_fijian(),
            "qu" => Self::seed_quechua(),
            "gn" => Self::seed_guarani(),
            "ht" => Self::seed_haitian_creole(),
            "sw" => Self::seed_swahili(),
            "zu" => Self::seed_zulu(),
            "rw" => Self::seed_kinyarwanda(),
            "sn" => Self::seed_shona(),
            "ny" => Self::seed_chichewa(),
            "ln" => Self::seed_lingala(),
            "yo" => Self::seed_yoruba(),
            "ig" => Self::seed_igbo(),
            "wo" => Self::seed_wolof(),
            "sc" => Self::seed_sardinian(),
            "fy" => Self::seed_west_frisian(),
            "fo" => Self::seed_faroese(),
            "oc" => Self::seed_occitan(),
            "br" => Self::seed_breton(),
            "ba" => Self::seed_bashkir(),
            "cv" => Self::seed_chuvash(),
            "lg" => Self::seed_luganda(),
            "kl" => Self::seed_kalaallisut(),
            "ay" => Self::seed_aymara(),
            "gd" => Self::seed_scottish_gaelic(),
            "gl" => Self::seed_galician(),
            "se" => Self::seed_northern_sami(),
            "kab" => Self::seed_kabyle(),
            "ki" => Self::seed_kikuyu(),
            "ak" => Self::seed_akan(),
            "ee" => Self::seed_ewe(),
            "sah" => Self::seed_yakut(),
            "os" => Self::seed_ossetian(),
            "yi" => Self::seed_yiddish(),
            "rm" => Self::seed_romansh(),
            "co" => Self::seed_corsican(),
            "gv" => Self::seed_manx(),
            "kw" => Self::seed_cornish(),
            "chm" => Self::seed_mari(),
            "udm" => Self::seed_udmurt(),
            "kv" => Self::seed_komi(),
            "bua" => Self::seed_buryat(),
            "ff" => Self::seed_fula(),
            "nah" => Self::seed_nahuatl(),
            "ast" => Self::seed_asturian(),
            "hsb" => Self::seed_upper_sorbian(),
            "tet" => Self::seed_tetum(),
            "bem" => Self::seed_bemba(),
            "tum" => Self::seed_tumbuka(),
            "ug" => Self::seed_uyghur(),
            "ce" => Self::seed_chechen(),
            "ab" => Self::seed_abkhaz(),
            "tyv" => Self::seed_tuvan(),
            "myv" => Self::seed_erzya(),
            "an" => Self::seed_aragonese(),
            "scn" => Self::seed_sicilian(),
            "dsb" => Self::seed_lower_sorbian(),
            "csb" => Self::seed_kashubian(),
            "krl" => Self::seed_karelian(),
            "mdf" => Self::seed_moksha(),
            "xal" => Self::seed_kalmyk(),
            "alt" => Self::seed_southern_altai(),
            "sg" => Self::seed_sango(),
            "war" => Self::seed_waray(),
            "vec" => Self::seed_venetian(),
            "wa" => Self::seed_walloon(),
            "szl" => Self::seed_silesian(),
            "rue" => Self::seed_rusyn(),
            "av" => Self::seed_avar(),
            "lez" => Self::seed_lezghian(),
            "inh" => Self::seed_ingush(),
            "kaa" => Self::seed_karakalpak(),
            "gag" => Self::seed_gagauz(),
            "dv" => Self::seed_dhivehi(),
            "iu" => Self::seed_inuktitut(),
            "syr" => Self::seed_syriac(),
            "nap" => Self::seed_neapolitan(),
            "srn" => Self::seed_sranan_tongo(),
            "kri" => Self::seed_krio(),
            "min" => Self::seed_minangkabau(),
            "ace" => Self::seed_achinese(),
            "ban" => Self::seed_balinese(),
            "hil" => Self::seed_hiligaynon(),
            "pam" => Self::seed_kapampangan(),
            "bo" => Self::seed_tibetan(),
            "ilo" => Self::seed_iloko(),
            "bik" => Self::seed_bikol(),
            "pag" => Self::seed_pangasinan(),
            "mad" => Self::seed_madurese(),
            "fur" => Self::seed_friulian(),
            "pms" => Self::seed_piedmontese(),
            "lmo" => Self::seed_lombard(),
            "bm" => Self::seed_bambara(),
            "ts" => Self::seed_tsonga(),
            "sat" => Self::seed_santali(),
            "zgh" => Self::seed_tamazight(),
            "tn" => Self::seed_tswana(),
            "st" => Self::seed_southern_sotho(),
            "ve" => Self::seed_venda(),
            "efi" => Self::seed_efik(),
            "mos" => Self::seed_mossi(),
            "fon" => Self::seed_fon(),
            "bug" => Self::seed_buginese(),
            "lij" => Self::seed_ligurian(),
            "nqo" => Self::seed_nko(),
            "ii" => Self::seed_sichuan_yi(),
            "dz" => Self::seed_dzongkha(),
            "ext" => Self::seed_extremaduran(),
            "pap" => Self::seed_papiamento(),
            "luo" => Self::seed_luo(),
            "din" => Self::seed_dinka(),
            "kmb" => Self::seed_kimbundu(),
            "umb" => Self::seed_umbundu(),
            "tiv" => Self::seed_tiv(),
            "cop" => Self::seed_coptic(),
            "vai" => Self::seed_vai(),
            "arn" => Self::seed_mapudungun(),
            "nds" => Self::seed_low_german(),
            "gsw" => Self::seed_swiss_german(),
            "pcd" => Self::seed_picard(),
            "frp" => Self::seed_arpitan(),
            "krc" => Self::seed_karachay_balkar(),
            "kum" => Self::seed_kumyk(),
            "nog" => Self::seed_nogai(),
            "ha" => Self::seed_hausa(),
            "eo" => Self::seed_esperanto(),
            _ => return None,
        })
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
