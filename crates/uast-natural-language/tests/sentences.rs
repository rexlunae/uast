use uast_core::{
    Feature, Inflection, LanguageTag, Lexeme, Morpheme, MorphemeKind, Span, UPos, Valency,
};
use uast_natural_language::{
    Catalog, Chunker, JapaneseMorphology, LanguageProfile, LanguageResources, Morphology,
    NaturalLanguageParser, Piece, Realizer, SentenceAnalysis, Translator, WordUnits, translation,
};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("a language tag")
}

fn lexical_entry(language: &str, upos: UPos, headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
    Lexeme {
        headword: headword.to_string(),
        language: tag(language),
        upos: Some(upos),
        inflections: forms
            .iter()
            .map(|(form, features)| Inflection {
                form: form.to_string(),
                features: features
                    .iter()
                    .map(|feature| feature.parse().unwrap())
                    .collect(),
                dialect: None,
            })
            .collect(),
        ..Lexeme::default()
    }
}

#[derive(Debug)]
struct TestMorphology {
    languages: Vec<LanguageTag>,
}

impl TestMorphology {
    fn new() -> Self {
        Self {
            languages: vec![tag("en")],
        }
    }
}

impl Morphology for TestMorphology {
    fn languages(&self) -> &[LanguageTag] {
        &self.languages
    }

    fn word_at(&self, sentence: &[Piece], at: usize) -> Option<WordUnits> {
        let piece = sentence.get(at)?;
        let form = piece.text.to_lowercase();
        let (lemma, upos) = match form.as_str() {
            "sang" => ("sing", "VERB"),
            "cats" => ("cat", "NOUN"),
            "dogs" => ("dog", "NOUN"),
            _ => return None,
        };
        let morphemes = if form == "dogs" {
            vec![
                Morpheme {
                    form: lemma.to_string(),
                    kind: MorphemeKind::Root,
                    segments: std::iter::once(0..3).collect(),
                    gloss: Some(upos.to_string()),
                },
                Morpheme {
                    form: "s".to_string(),
                    kind: MorphemeKind::Suffix,
                    segments: std::iter::once(3..4).collect(),
                    gloss: Some("PL".to_string()),
                },
            ]
        } else {
            vec![Morpheme {
                form: lemma.to_string(),
                kind: MorphemeKind::Root,
                segments: std::iter::once(0..piece.text.len()).collect(),
                gloss: Some(upos.to_string()),
            }]
        };
        Some(WordUnits {
            form: piece.text.clone(),
            span: piece.span,
            pieces: 1,
            morphemes,
        })
    }

    fn features(&self, word: &WordUnits) -> Vec<Feature> {
        match word.form.to_lowercase().as_str() {
            "sang" => vec!["Tense=Past".parse().unwrap()],
            "cats" | "dogs" => vec!["Number=Plur".parse().unwrap()],
            _ => Vec::new(),
        }
    }
}

#[derive(Debug)]
struct WholeWordMorphology {
    language: LanguageTag,
    form: String,
    lemma: String,
    upos: UPos,
    features: Vec<Feature>,
}

impl Morphology for WholeWordMorphology {
    fn languages(&self) -> &[LanguageTag] {
        std::slice::from_ref(&self.language)
    }

    fn word_at(&self, sentence: &[Piece], at: usize) -> Option<WordUnits> {
        let mut form = String::new();
        let mut end = at;
        while let Some(piece) = sentence.get(end) {
            if end > at && sentence[end - 1].span.end != piece.span.start {
                break;
            }
            form.push_str(&piece.text);
            if !self.form.starts_with(&form) {
                return None;
            }
            end += 1;
            if form == self.form {
                return Some(WordUnits {
                    form,
                    span: Span {
                        start: sentence[at].span.start,
                        end: sentence[end - 1].span.end,
                    },
                    pieces: end - at,
                    morphemes: vec![Morpheme {
                        form: self.lemma.clone(),
                        kind: MorphemeKind::Root,
                        segments: std::iter::once(0..self.form.len()).collect(),
                        gloss: Some(self.upos.to_string()),
                    }],
                });
            }
        }
        None
    }

    fn features(&self, word: &WordUnits) -> Vec<Feature> {
        if word.form == self.form {
            self.features.clone()
        } else {
            Vec::new()
        }
    }
}

fn german_frauen_catalog(accusative_first: bool, include_accusative: bool) -> Catalog {
    let nominative = &["Gender=Fem", "Number=Plur", "Case=Nom"][..];
    let accusative = &["Gender=Fem", "Number=Plur", "Case=Acc"][..];
    let mut plural_forms = if accusative_first {
        vec![("Frauen", accusative), ("Frauen", nominative)]
    } else {
        vec![("Frauen", nominative)]
    };
    if include_accusative && !accusative_first {
        plural_forms.push(("Frauen", accusative));
    }
    let mut frau = lexical_entry(
        "de",
        UPos::Noun,
        "Frau",
        &[("Frau", &["Gender=Fem", "Number=Sing"])],
    );
    frau.inflections
        .extend(plural_forms.iter().map(|(form, features)| {
            Inflection {
                form: (*form).to_string(),
                features: features
                    .iter()
                    .map(|feature| feature.parse().unwrap())
                    .collect(),
                dialect: None,
            }
        }));
    Catalog {
        languages: Vec::new(),
        lexicon: vec![
            lexical_entry(
                "de",
                UPos::Det,
                "der",
                &[("der", &["Gender=Masc", "Number=Sing", "Case=Nom"])],
            ),
            lexical_entry(
                "de",
                UPos::Noun,
                "Mann",
                &[("Mann", &["Gender=Masc", "Number=Sing"])],
            ),
            Lexeme {
                valency: Valency::Transitive,
                ..lexical_entry(
                    "de",
                    UPos::Verb,
                    "sehen",
                    &[("sieht", &["Number=Sing", "Person=3", "Tense=Pres"])],
                )
            },
            frau,
        ],
    }
    .with_languages()
}

#[test]
fn caller_supplied_language_data_reuses_one_analysis_for_multiple_targets() {
    let french = tag("fr-CA");
    let mut source_profile = LanguageProfile::english();
    source_profile.inflects.push("Gender".parse().unwrap());
    let source_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            lexical_entry(
                "fr",
                UPos::Det,
                "le",
                &[("le", &["Gender=Masc", "Number=Sing"])],
            ),
            lexical_entry(
                "fr",
                UPos::Noun,
                "chat",
                &[("chat", &["Gender=Masc", "Number=Sing"])],
            ),
            Lexeme {
                valency: Valency::Transitive,
                ..lexical_entry(
                    "fr",
                    UPos::Verb,
                    "voir",
                    &[("voit", &["Number=Sing", "Person=3", "Tense=Pres"])],
                )
            },
            lexical_entry(
                "fr",
                UPos::Noun,
                "livre",
                &[("livre", &["Gender=Masc", "Number=Sing"])],
            ),
        ],
    }
    .with_languages();
    let sentence = SentenceAnalysis::read_with_language_data(
        "Le chat voit le livre.",
        LanguageResources {
            language: &french,
            catalog: &source_catalog,
            profile: &source_profile,
        },
    )
    .expect("caller-supplied French data reads the clause");

    let english = tag("en");
    let english_profile = LanguageProfile::english();
    let mut english_catalog = Catalog::seed_english();
    english_catalog
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "see")
        .expect("the English see entry")
        .inflections
        .push(Inflection {
            form: "sees".to_string(),
            features: ["Number=Sing", "Person=3", "Tense=Pres"]
                .iter()
                .map(|feature| feature.parse().unwrap())
                .collect(),
            dialect: None,
        });
    assert_eq!(
        sentence
            .realize_with_language_data(
                LanguageResources {
                    language: &french,
                    catalog: &source_catalog,
                    profile: &source_profile,
                },
                LanguageResources {
                    language: &english,
                    catalog: &english_catalog,
                    profile: &english_profile,
                },
                &[
                    ("le".to_string(), "the".to_string()),
                    ("chat".to_string(), "cat".to_string()),
                    ("voir".to_string(), "see".to_string()),
                    ("livre".to_string(), "book".to_string()),
                ],
            )
            .as_deref(),
        Ok("The cat sees the book.")
    );

    let spanish = tag("es");
    let spanish_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            lexical_entry(
                "es",
                UPos::Det,
                "el",
                &[("el", &["Gender=Masc", "Number=Sing"])],
            ),
            lexical_entry(
                "es",
                UPos::Noun,
                "gato",
                &[("gato", &["Gender=Masc", "Number=Sing"])],
            ),
            Lexeme {
                valency: Valency::Transitive,
                ..lexical_entry(
                    "es",
                    UPos::Verb,
                    "ver",
                    &[("ve", &["Number=Sing", "Person=3", "Tense=Pres"])],
                )
            },
            lexical_entry(
                "es",
                UPos::Noun,
                "libro",
                &[("libro", &["Gender=Masc", "Number=Sing"])],
            ),
        ],
    }
    .with_languages();
    let spanish_profile = LanguageProfile::spanish();
    assert_eq!(
        sentence
            .realize_with_language_data(
                LanguageResources {
                    language: &french,
                    catalog: &source_catalog,
                    profile: &source_profile,
                },
                LanguageResources {
                    language: &spanish,
                    catalog: &spanish_catalog,
                    profile: &spanish_profile,
                },
                &[
                    ("le".to_string(), "el".to_string()),
                    ("chat".to_string(), "gato".to_string()),
                    ("voir".to_string(), "ver".to_string()),
                    ("livre".to_string(), "libro".to_string()),
                ],
            )
            .as_deref(),
        Ok("El gato ve el libro.")
    );
}

#[test]
fn supplied_morphology_survives_clause_and_fragment_reading() {
    let english = tag("en-US");
    let source_profile = LanguageProfile::english();
    let source_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            lexical_entry("en", UPos::Propn, "Mary", &[("Mary", &["Number=Sing"])]),
            Lexeme {
                valency: Valency::Intransitive,
                ..lexical_entry("en", UPos::Verb, "sing", &[("sing", &[]), ("sang", &[])])
            },
            lexical_entry("en", UPos::Noun, "cat", &[("cat", &[]), ("cats", &[])]),
            lexical_entry("en", UPos::Noun, "dog", &[("dog", &[]), ("dogs", &[])]),
        ],
    }
    .with_languages();
    let morphology = TestMorphology::new();
    let sentence = SentenceAnalysis::read_with_morphology(
        "Mary sang.",
        LanguageResources {
            language: &english,
            catalog: &source_catalog,
            profile: &source_profile,
        },
        &morphology,
    )
    .expect("custom past morphology reads the clause");
    assert!(
        sentence.analysis.words.iter().any(|word| {
            word.lemma.as_deref() == Some("sing")
                && word.features.contains(&"Tense=Past".parse().unwrap())
        }),
        "{:?}",
        sentence.analysis.words
    );
    let plural_clause = SentenceAnalysis::read_with_morphology(
        "Cats sang.",
        LanguageResources {
            language: &english,
            catalog: &source_catalog,
            profile: &source_profile,
        },
        &morphology,
    )
    .expect("morphological number survives nominal case resolution");
    let subject = plural_clause
        .analysis
        .words
        .iter()
        .find(|word| word.lemma.as_deref() == Some("cat"))
        .expect("the subject");
    assert!(
        subject.features.contains(&"Number=Plur".parse().unwrap()),
        "{subject:?}"
    );

    let spanish = tag("es-MX");
    let spanish_profile = LanguageProfile::spanish();
    let spanish_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            lexical_entry("es", UPos::Propn, "María", &[("María", &["Number=Sing"])]),
            lexical_entry("es", UPos::Noun, "cantar", &[("cantar", &[])]),
            lexical_entry(
                "es",
                UPos::Verb,
                "cantar",
                &[("cantó", &["Number=Sing", "Person=3", "Tense=Past"])],
            ),
            lexical_entry(
                "es",
                UPos::Noun,
                "gato",
                &[("gato", &["Number=Sing"]), ("gatos", &["Number=Plur"])],
            ),
        ],
    }
    .with_languages();
    let mappings = [("Mary", "María"), ("sing", "cantar"), ("cat", "gato")]
        .map(|(from, into)| (from.to_string(), into.to_string()));
    assert_eq!(
        sentence
            .realize_with_language_data(
                LanguageResources {
                    language: &english,
                    catalog: &source_catalog,
                    profile: &source_profile,
                },
                LanguageResources {
                    language: &spanish,
                    catalog: &spanish_catalog,
                    profile: &spanish_profile,
                },
                &mappings,
            )
            .as_deref(),
        Ok("María cantó.")
    );

    let fragment = SentenceAnalysis::read_with_morphology(
        "cats",
        LanguageResources {
            language: &english,
            catalog: &source_catalog,
            profile: &source_profile,
        },
        &morphology,
    )
    .expect("custom plural morphology reads a nominal fragment");
    assert!(
        fragment.analysis.words[0]
            .features
            .contains(&"Number=Plur".parse().unwrap())
    );
    assert_eq!(
        fragment
            .realize_with_language_data(
                LanguageResources {
                    language: &english,
                    catalog: &source_catalog,
                    profile: &source_profile,
                },
                LanguageResources {
                    language: &spanish,
                    catalog: &spanish_catalog,
                    profile: &spanish_profile,
                },
                &mappings,
            )
            .as_deref(),
        Ok("Gatos")
    );
    let segmented = SentenceAnalysis::read_with_morphology(
        "dogs",
        LanguageResources {
            language: &english,
            catalog: &source_catalog,
            profile: &source_profile,
        },
        &morphology,
    )
    .expect("a root and suffix form can be read as one isolated word");
    assert_eq!(segmented.analysis.words[0].morphemes.len(), 2);
    assert!(
        segmented.analysis.words[0]
            .features
            .contains(&"Number=Plur".parse().unwrap())
    );

    let mut conflicting_catalog = source_catalog.clone();
    conflicting_catalog
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "cat")
        .unwrap()
        .inflections
        .iter_mut()
        .find(|form| form.form == "cats")
        .unwrap()
        .features = vec!["Number=Sing".parse().unwrap()];
    let error = SentenceAnalysis::read_with_morphology(
        "cats.",
        LanguageResources {
            language: &english,
            catalog: &conflicting_catalog,
            profile: &source_profile,
        },
        &morphology,
    )
    .expect_err("conflicting lexical and morphological readings are rejected");
    assert!(error.to_string().contains("disagree on Number"), "{error}");
}

#[test]
fn an_uninflected_spelling_keeps_invariant_lemma_features() {
    let spanish = tag("es");
    let source_profile = LanguageProfile::spanish();
    let source_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![Lexeme {
            headword: "hierba".to_string(),
            language: spanish.clone(),
            upos: Some(UPos::Noun),
            inflections: [
                ("hierba", ["Gender=Fem", "Number=Sing"].as_slice()),
                ("hierbas", ["Gender=Fem", "Number=Plur"].as_slice()),
            ]
            .into_iter()
            .map(|(form, features)| Inflection {
                form: form.to_string(),
                features: features
                    .iter()
                    .map(|feature| feature.parse().unwrap())
                    .collect(),
                dialect: None,
            })
            .collect(),
            ..Lexeme::default()
        }],
    }
    .with_languages();
    assert!(
        source_catalog.lexicon[0]
            .match_word("hierba")
            .expect("the citation inflection")
            .features
            .contains(&"Gender=Fem".parse().unwrap())
    );
    let morphology = WholeWordMorphology {
        language: spanish.clone(),
        form: "yerbas".to_string(),
        lemma: "hierba".to_string(),
        upos: UPos::Noun,
        features: vec!["Number=Plur".parse().unwrap()],
    };

    let sentence = SentenceAnalysis::read_with_morphology(
        "yerbas",
        LanguageResources {
            language: &spanish,
            catalog: &source_catalog,
            profile: &source_profile,
        },
        &morphology,
    )
    .expect("an uninflected spelling can take morphology's plural reading");
    assert!(
        sentence.analysis.words[0]
            .features
            .contains(&"Number=Plur".parse().unwrap()),
        "{:?}",
        sentence.analysis.words[0].features
    );
    assert!(
        sentence.analysis.words[0]
            .features
            .contains(&"Gender=Fem".parse().unwrap()),
        "{:?}",
        sentence.analysis.words[0].features
    );

    let morphology = WholeWordMorphology {
        language: spanish.clone(),
        form: "yerbas".to_string(),
        lemma: "hierba".to_string(),
        upos: UPos::Noun,
        features: Vec::new(),
    };
    let sentence = SentenceAnalysis::read_with_morphology(
        "yerbas",
        LanguageResources {
            language: &spanish,
            catalog: &source_catalog,
            profile: &source_profile,
        },
        &morphology,
    )
    .expect("paradigm-invariant gender survives normalization without number");
    assert!(
        sentence.analysis.words[0]
            .features
            .contains(&"Gender=Fem".parse().unwrap()),
        "{:?}",
        sentence.analysis.words[0].features
    );
    assert!(
        !sentence.analysis.words[0]
            .features
            .iter()
            .any(|feature| feature.name.as_str() == "Number"),
        "{:?}",
        sentence.analysis.words[0].features
    );
}

#[test]
fn morphology_reads_multi_piece_and_decomposed_isolated_words() {
    let english = tag("en");
    let blue_green = "blue-green";
    let english_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![lexical_entry(
            "en",
            UPos::Adj,
            blue_green,
            &[(blue_green, &[])],
        )],
    }
    .with_languages();
    let composite = WholeWordMorphology {
        language: english.clone(),
        form: blue_green.to_string(),
        lemma: blue_green.to_string(),
        upos: UPos::Adj,
        features: Vec::new(),
    };
    let joined = SentenceAnalysis::read_with_morphology(
        blue_green,
        LanguageResources {
            language: &english,
            catalog: &english_catalog,
            profile: &LanguageProfile::english(),
        },
        &composite,
    )
    .expect("morphology joins the hyphenated word's pieces");
    assert_eq!(joined.analysis.words[0].form, blue_green);

    let french = tag("fr");
    let decomposed = "sale\u{301}";
    let french_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![lexical_entry("fr", UPos::Adj, "salé", &[(decomposed, &[])])],
    }
    .with_languages();
    let accent = WholeWordMorphology {
        language: french.clone(),
        form: decomposed.to_string(),
        lemma: "salé".to_string(),
        upos: UPos::Adj,
        features: Vec::new(),
    };
    for text in [decomposed.to_string(), format!("{decomposed}.")] {
        let sentence = SentenceAnalysis::read_with_morphology(
            &text,
            LanguageResources {
                language: &french,
                catalog: &french_catalog,
                profile: &LanguageProfile::english(),
            },
            &accent,
        )
        .expect("the decomposed accent remains part of the word");
        assert_eq!(sentence.analysis.words[0].lemma.as_deref(), Some("salé"));
        assert_eq!(sentence.analysis.words[0].form, decomposed);
    }
}

#[test]
fn morphology_constraints_select_any_compatible_surface_reading() {
    let german = tag("de");
    let profile = LanguageProfile::german();
    let morphology = WholeWordMorphology {
        language: german.clone(),
        form: "Frauen".to_string(),
        lemma: "Frau".to_string(),
        upos: UPos::Noun,
        features: vec!["Number=Plur".parse().unwrap(), "Case=Acc".parse().unwrap()],
    };
    for catalog in [
        german_frauen_catalog(false, true),
        german_frauen_catalog(true, true),
    ] {
        let sentence = SentenceAnalysis::read_with_morphology(
            "Der Mann sieht Frauen.",
            LanguageResources {
                language: &german,
                catalog: &catalog,
                profile: &profile,
            },
            &morphology,
        )
        .expect("the accusative reading survives either inflection order");
        let object = sentence
            .analysis
            .words
            .iter()
            .find(|word| word.lemma.as_deref() == Some("Frau"))
            .expect("the object");
        assert_eq!(object.relation.relation, "obj".parse().unwrap());
        assert!(object.features.contains(&"Case=Acc".parse().unwrap()));
    }

    let conflicting = german_frauen_catalog(false, false);
    let error = SentenceAnalysis::read_with_morphology(
        "Der Mann sieht Frauen.",
        LanguageResources {
            language: &german,
            catalog: &conflicting,
            profile: &profile,
        },
        &morphology,
    )
    .expect_err("morphology conflicts when no surface reading has accusative case");
    assert!(error.to_string().contains("disagree on Case"), "{error}");
}

#[test]
fn predicate_agreement_preserves_morphology_and_selects_compatible_readings() {
    let english = tag("en");
    let profile = LanguageProfile::english();
    let morphology = TestMorphology::new();
    for past_number in ["Number=Sing", "Number=Plur"] {
        let catalog = Catalog {
            languages: Vec::new(),
            lexicon: vec![
                lexical_entry("en", UPos::Propn, "Mary", &[("Mary", &["Number=Sing"])]),
                Lexeme {
                    valency: Valency::Intransitive,
                    ..lexical_entry(
                        "en",
                        UPos::Verb,
                        "sing",
                        &[
                            ("sang", &["Tense=Pres", "Number=Sing"]),
                            ("sang", &["Tense=Past", past_number]),
                        ],
                    )
                },
            ],
        }
        .with_languages();
        let result = SentenceAnalysis::read_with_morphology(
            "Mary sang.",
            LanguageResources {
                language: &english,
                catalog: &catalog,
                profile: &profile,
            },
            &morphology,
        );
        if past_number == "Number=Sing" {
            let sentence = result.expect("the compatible past reading is selected");
            let verb = sentence
                .analysis
                .words
                .iter()
                .find(|word| word.lemma.as_deref() == Some("sing"))
                .unwrap();
            assert!(verb.features.contains(&"Tense=Past".parse().unwrap()));
            assert!(verb.features.contains(&"Number=Sing".parse().unwrap()));
        } else {
            assert!(
                result.is_err(),
                "the past reading disagrees with the subject"
            );
        }
    }
}

#[test]
fn a_sentence_is_read_once_and_lowered_to_several_targets() {
    let sentence = SentenceAnalysis::read(
        "Общество с ограниченной ответственностью «ИБС Экспертиза»!",
        &tag("ru-RU"),
    )
    .expect("a supported company form");
    sentence.analysis.check().expect("a valid dependency tree");
    assert_eq!(
        sentence.analysis.words[0].lemma.as_deref(),
        Some("limited_liability_company")
    );
    for (target, expected) in [
        ("en", "Company with limited liability «IBS Expertise»!"),
        (
            "es",
            "Sociedad de responsabilidad limitada «IBS Expertise»!",
        ),
        (
            "de",
            "Gesellschaft mit beschränkter Haftung «IBS Expertise»!",
        ),
        ("ja", "有限責任会社«IBS Expertise»!"),
        ("zh", "有限责任公司«IBS Expertise»!"),
        ("ko", "유한책임회사 «IBS Expertise»!"),
        ("id", "Perseroan terbatas «IBS Expertise»!"),
        ("sw", "Kampuni yenye dhima ndogo «IBS Expertise»!"),
        ("ar", "شركة ذات مسؤولية محدودة «IBS Expertise»!"),
    ] {
        assert_eq!(
            sentence
                .realize(&tag("ru"), &tag(target), &[])
                .expect(target),
            expected
        );
    }
}

#[test]
fn seed_translation_uses_lemmas_and_refuses_unsupported_prose() {
    let mappings = translation::BUILTIN_PHRASES
        .iter()
        .find(|(from, into, _)| *from == "en" && *into == "es")
        .expect("an English to Spanish demo");
    let words: Vec<_> = mappings
        .2
        .iter()
        .map(|(from, into)| (from.to_string(), into.to_string()))
        .collect();
    assert_eq!(
        translation::translate_sentence("The house is big.", &tag("en-US"), &tag("es"), &words),
        Some("La casa es grande.".to_string()),
    );
    assert!(SentenceAnalysis::read("С понедельника", &tag("ru")).is_err());
    assert!(
        translation::translate_sentence("С понедельника", &tag("ru"), &tag("en"), &[]).is_none()
    );
}

#[test]
fn seeded_discovery_preserves_builtin_decisions_and_recognizes_company_forms() {
    assert_eq!(
        translation::detected_language("The house is big."),
        Some(tag("en"))
    );
    assert_eq!(
        translation::detected_language("Общество с ограниченной ответственностью «ИБС Экспертиза»"),
        Some(tag("ru"))
    );
    assert_eq!(translation::detected_language("ыъэ"), None);
    assert_eq!(
        LanguageProfile::for_language(&tag("es-ES")),
        LanguageProfile::for_language(&tag("es"))
    );
    assert_eq!(
        Catalog::seed_for(&tag("ru-RU")),
        Some(Catalog::seed_russian())
    );
    assert_eq!(Catalog::seed_for(&tag("fr")), Some(Catalog::seed_french()));
    assert_eq!(translation::detected_language("Haus"), Some(tag("de")));
    assert_eq!(translation::detected_language("qzxwv"), None);
    assert_eq!(translation::detected_language("Haus perro"), None);
    assert!(!translation::supports_pair(&tag("ru"), &tag("ru-RU")));
}

#[test]
fn demonstration_articles_are_realized_by_the_target_paradigm() {
    for (from, into, source, expected) in [
        ("en", "de", "The house is big.", "Das Haus ist groß."),
        ("es", "en", "La casa es grande.", "The house is big."),
        ("de", "en", "Das Haus ist groß.", "The house is big."),
        (
            "de",
            "en",
            "Der Hund sieht den Mann.",
            "The dog sees the man.",
        ),
    ] {
        let (_, _, pairs) = translation::BUILTIN_PHRASES
            .iter()
            .find(|(source, target, _)| *source == from && *target == into)
            .unwrap();
        let words: Vec<_> = pairs
            .iter()
            .map(|(from, into)| (from.to_string(), into.to_string()))
            .collect();
        assert_eq!(
            translation::translate_sentence(source, &tag(from), &tag(into), &words).as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn case_folded_mapping_keys_use_the_source_catalogs_canonical_lemma() {
    assert_eq!(
        translation::translate_sentence(
            "Haus",
            &tag("de"),
            &tag("en"),
            &[("haus".to_string(), "house".to_string())],
        )
        .as_deref(),
        Some("House"),
    );
}

#[test]
fn sentence_readers_reject_a_second_sentence_but_allow_trailing_whitespace() {
    let english = tag("en");
    let catalog = Catalog::seed_english();
    let profile = LanguageProfile::english();
    let chunker = Chunker::new(&catalog, &profile);
    for source in [
        "The house is big. The house is big.",
        "The house is big.\n\nThe house is big.",
    ] {
        assert!(chunker.analyse(source, &english).is_err(), "{source:?}");
        assert!(
            SentenceAnalysis::read(source, &english).is_err(),
            "{source:?}"
        );
        assert!(
            translation::translate_sentence(source, &english, &tag("es"), &[]).is_none(),
            "{source:?}"
        );
    }
    let source = "The house is big. \n\t";
    assert!(chunker.analyse(source, &english).is_ok());
    assert!(SentenceAnalysis::read(source, &english).is_ok());

    let catalog = Catalog::seed_japanese();
    let profile = LanguageProfile::japanese();
    let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
    let chunker = Chunker::new(&catalog, &profile);
    assert!(
        chunker
            .analyse_with("富士山は活火山だ。 \n", &tag("ja"), &morphology)
            .is_ok()
    );
    assert!(
        chunker
            .analyse_with(
                "富士山は活火山だ。富士山は活火山だ。",
                &tag("ja"),
                &morphology
            )
            .is_err()
    );
}

#[test]
fn a_missing_target_tense_is_not_replaced_by_the_present() {
    let english = tag("en");
    let german = tag("de");
    let words = vec![("see".to_string(), "sehen".to_string())];
    let sentence = SentenceAnalysis::read("saw", &english).expect("a seeded past form");
    let mut present_only_german = Catalog::seed_german();
    for entry in &mut present_only_german.lexicon {
        if entry.headword == "sehen" {
            entry.inflections.retain(|inf| {
                !inf.features.iter().any(|f| {
                    f.name.as_str() == "Tense" && f.values.iter().any(|v| v.as_str() == "Past")
                })
            });
        }
    }
    let error = sentence
        .realize_with_catalog(&present_only_german, &english, &german, &words)
        .expect_err("a German lexicon without a past form must refuse Tense=Past");
    assert!(error.to_string().contains("Tense=Past"), "{error}");
    assert!(translation::translate_sentence("seeing", &english, &german, &words).is_none());
    assert_eq!(
        translation::translate_sentence(
            "is",
            &english,
            &german,
            &[("be".to_string(), "sein".to_string())],
        )
        .as_deref(),
        Some("Ist")
    );

    let recorded = Translator::new()
        .in_profile(&english, LanguageProfile::english())
        .in_profile(&german, LanguageProfile::german())
        .with_lexicon(&present_only_german)
        .say(&english, &german, "see", "sehen")
        .translate_recorded(&sentence.analysis, &english, &german)
        .expect("low-level callers can still inspect deliberate losses");
    assert!(
        recorded
            .losses
            .iter()
            .any(|loss| loss.feature.as_str() == "Tense")
    );
}

#[test]
fn seeded_homographs_remain_ambiguous_until_context_identifies_a_language() {
    assert_eq!(translation::detected_language("me"), None);
    assert_eq!(translation::detected_language("me saw"), Some(tag("en")));
    assert_eq!(translation::detected_language("me perro"), Some(tag("es")));
}

#[test]
fn homograph_votes_do_not_depend_on_catalog_order_or_duplicate_entries() {
    let mut catalog = Catalog::seed_english();
    let spanish = Catalog::seed_spanish();
    catalog.languages.extend(spanish.languages);
    catalog.lexicon.extend(spanish.lexicon);
    catalog.lexicon.extend(Catalog::seed_english().lexicon);
    for _ in 0..2 {
        let analysis = NaturalLanguageParser::parse_with(&catalog, "me");
        assert!(!analysis.is_decided());
        assert_eq!(analysis.hypotheses.len(), 2);
        assert!(
            analysis
                .hypotheses
                .iter()
                .all(|hypothesis| hypothesis.lexicon_matches == 1)
        );
        let contextual = NaturalLanguageParser::parse_with(&catalog, "me perro");
        assert!(!contextual.is_decided());
        assert_eq!(
            contextual.fits.leader().map(|fit| &fit.language),
            Some(&tag("es"))
        );
        assert!(contextual.fits.fit_ppm(&tag("es")) > contextual.fits.fit_ppm(&tag("en")));
        assert_eq!(contextual.best().unwrap().tag(), &tag("es"));
        assert_eq!(
            contextual.words[0].lexeme.as_ref().unwrap().language,
            tag("es")
        );
        catalog.lexicon.reverse();
        catalog.languages.reverse();
    }
}

#[test]
fn target_nouns_and_agreement_choose_grammatical_gender_not_source_noun_classes() {
    assert_eq!(
        translation::translate_sentence(
            "Дом.",
            &tag("ru"),
            &tag("es"),
            &[("дом".to_string(), "casa".to_string())],
        )
        .as_deref(),
        Some("Casa.")
    );
    let words = [
        ("el", "der"),
        ("casa", "Haus"),
        ("ser", "sein"),
        ("grande", "groß"),
    ]
    .map(|(source, target)| (source.to_string(), target.to_string()));
    assert_eq!(
        translation::translate_sentence("La casa es grande.", &tag("es"), &tag("de"), &words)
            .as_deref(),
        Some("Das Haus ist groß.")
    );
}

#[test]
fn unsupported_object_fronting_is_refused_instead_of_reversing_german_roles() {
    let (_, _, pairs) = translation::BUILTIN_PHRASES
        .iter()
        .find(|(source, target, _)| *source == "de" && *target == "en")
        .unwrap();
    let words: Vec<_> = pairs
        .iter()
        .map(|(source, target)| (source.to_string(), target.to_string()))
        .collect();
    assert_eq!(
        translation::translate_sentence(
            "Der Mann sieht den Hund.",
            &tag("de"),
            &tag("en"),
            &words,
        )
        .as_deref(),
        Some("The man sees the dog.")
    );
    let source = "Den Hund sieht der Mann.";
    let error = SentenceAnalysis::read(source, &tag("de"))
        .expect_err("the positional reader cannot read a fronted object yet");
    assert!(
        error.to_string().contains("no subject-case reading"),
        "{error}"
    );
    assert!(translation::translate_sentence(source, &tag("de"), &tag("en"), &words).is_none());
    assert!(
        SentenceAnalysis::read("Der Hund sieht der Mann.", &tag("de")).is_err(),
        "a second nominative is not an accusative object"
    );
}

#[test]
fn an_unseeded_nouns_number_requires_explicit_target_lexical_data() {
    let sentence = SentenceAnalysis::read("flor", &tag("es")).expect("a seeded Spanish noun");
    let words = vec![("flor".to_string(), "flower".to_string())];
    assert!(sentence.realize(&tag("es"), &tag("en"), &words).is_err());
    let mut target = Catalog::seed_english();
    target.lexicon.push(Lexeme {
        headword: "flower".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        inflections: vec![Inflection {
            form: "flower".to_string(),
            features: vec!["Number=Sing".parse().unwrap()],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    assert_eq!(
        sentence
            .realize_with_catalog(&target, &tag("es"), &tag("en"), &words)
            .as_deref(),
        Ok("Flower")
    );
}

#[test]
fn german_syncretic_articles_admit_subject_and_object_slots() {
    let (_, _, pairs) = translation::BUILTIN_PHRASES
        .iter()
        .find(|(source, target, _)| *source == "de" && *target == "en")
        .unwrap();
    let words: Vec<_> = pairs
        .iter()
        .map(|(source, target)| (source.to_string(), target.to_string()))
        .collect();
    for (source, expected, case) in [
        ("Das Haus ist groß.", "The house is big.", "Case=Nom"),
        (
            "Der Mann sieht das Haus.",
            "The man sees the house.",
            "Case=Acc",
        ),
    ] {
        let sentence = SentenceAnalysis::read(source, &tag("de")).expect(source);
        assert_eq!(
            sentence.realize(&tag("de"), &tag("en"), &words).as_deref(),
            Ok(expected)
        );
        let article = sentence
            .analysis
            .words
            .iter()
            .find(|word| word.form.eq_ignore_ascii_case("das"))
            .unwrap();
        assert!(
            article.features.contains(&case.parse().unwrap()),
            "{article:?}"
        );
    }
    for source in [
        "Der Hund sieht der Mann.",
        "Den Hund sieht der Mann.",
        "Das Haus sieht der Mann.",
        "Der Mann sieht das Hund.",
    ] {
        assert!(
            SentenceAnalysis::read(source, &tag("de")).is_err(),
            "{source}"
        );
    }
}

#[test]
fn an_unrecorded_english_lemma_does_not_assert_singular_number() {
    let words = [
        ("el", "the"),
        ("casa", "premises"),
        ("ser", "be"),
        ("grande", "big"),
    ]
    .map(|(source, target)| (source.to_string(), target.to_string()));
    let sentence = SentenceAnalysis::read("La casa es grande.", &tag("es")).unwrap();
    let error = sentence
        .realize(&tag("es"), &tag("en"), &words)
        .expect_err("no target number information was supplied");
    assert!(error.to_string().contains("Number=Sing"), "{error}");
    let mut target = Catalog::seed_english();
    target.lexicon.push(Lexeme {
        headword: "premises".to_string(),
        language: tag("en"),
        upos: Some(UPos::Noun),
        inflections: vec![Inflection {
            form: "premises".to_string(),
            features: vec!["Number=Plur".parse().unwrap()],
            dialect: None,
        }],
        ..Lexeme::default()
    });
    assert!(
        sentence
            .realize_with_catalog(&target, &tag("es"), &tag("en"), &words)
            .is_err(),
        "a recorded plural does not supply a singular"
    );
}

#[test]
fn regional_target_entries_precede_base_entries_without_cross_region_fallback() {
    let sentence = SentenceAnalysis::read("flor", &tag("es")).unwrap();
    let words = vec![("flor".to_string(), "flower".to_string())];
    let singular = &[("flower", &["Number=Sing"][..])][..];
    let plural = &[("flowers", &["Number=Plur"][..])][..];
    for (entries, succeeds) in [
        (
            vec![
                lexical_entry("en", UPos::Noun, "flower", plural),
                lexical_entry("en-GB", UPos::Noun, "flower", singular),
            ],
            true,
        ),
        (
            vec![
                lexical_entry("en-US", UPos::Noun, "flower", plural),
                lexical_entry("en", UPos::Noun, "flower", singular),
            ],
            true,
        ),
        (
            vec![lexical_entry("en-US", UPos::Noun, "flower", singular)],
            false,
        ),
        (
            vec![
                lexical_entry("en", UPos::Noun, "flower", singular),
                lexical_entry("en-GB", UPos::Noun, "flower", plural),
            ],
            false,
        ),
    ] {
        let mut catalog = Catalog::seed_english();
        catalog.lexicon.extend(entries);
        let result = sentence.realize_with_catalog(&catalog, &tag("es"), &tag("en-GB"), &words);
        if succeeds {
            assert_eq!(result.as_deref(), Ok("Flower"));
        } else {
            assert!(result.is_err(), "{result:?}");
        }
    }
}

#[test]
fn regional_mappings_are_transferred_and_source_overrides_shadow_base_forms() {
    let source_tag = tag("en-US");
    let target_tag = tag("en-GB");
    let source_profile = LanguageProfile::english();
    let target_profile = LanguageProfile::english();
    let source_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![lexical_entry(
            "en-US",
            UPos::Noun,
            "truck",
            &[("truck", &["Number=Sing"])],
        )],
    }
    .with_languages();
    let target_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![lexical_entry(
            "en-GB",
            UPos::Noun,
            "lorry",
            &[("lorry", &["Number=Sing"])],
        )],
    }
    .with_languages();
    let sentence = SentenceAnalysis::read_with_language_data(
        "truck",
        LanguageResources {
            language: &source_tag,
            catalog: &source_catalog,
            profile: &source_profile,
        },
    )
    .expect("the regional source lexicon reads truck");
    assert_eq!(
        sentence
            .realize_with_language_data(
                LanguageResources {
                    language: &source_tag,
                    catalog: &source_catalog,
                    profile: &source_profile,
                },
                LanguageResources {
                    language: &target_tag,
                    catalog: &target_catalog,
                    profile: &target_profile,
                },
                &[("truck".to_string(), "lorry".to_string())],
            )
            .as_deref(),
        Ok("Lorry")
    );

    let french_tag = tag("fr-CA");
    let french_profile = LanguageProfile::english();
    let french_catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            lexical_entry("fr", UPos::Verb, "voir", &[("voit", &["Tense=Pres"])]),
            lexical_entry("fr-CA", UPos::Verb, "voir", &[("voient", &["Tense=Pres"])]),
            lexical_entry("fr", UPos::Verb, "parler", &[("parle", &["Tense=Pres"])]),
        ],
    }
    .with_languages();
    let resources = LanguageResources {
        language: &french_tag,
        catalog: &french_catalog,
        profile: &french_profile,
    };
    assert!(
        SentenceAnalysis::read_with_language_data("voit", resources).is_err(),
        "the regional paradigm excludes base-language forms for an overridden lemma"
    );
    assert!(
        SentenceAnalysis::read_with_language_data("parle", resources).is_ok(),
        "base-language entries remain a fallback for lemmas absent from the region"
    );
}

#[test]
fn regional_entries_do_not_hide_base_homographs_of_other_parts_of_speech() {
    let language = tag("en-GB");
    let profile = LanguageProfile::english();
    let catalog = Catalog {
        languages: Vec::new(),
        lexicon: vec![
            lexical_entry("en-GB", UPos::Noun, "park", &[("park", &["Number=Sing"])]),
            lexical_entry("en", UPos::Propn, "Mary", &[("Mary", &["Number=Sing"])]),
            lexical_entry(
                "en",
                UPos::Verb,
                "park",
                &[("park", &[]), ("parked", &["Tense=Past"])],
            ),
        ],
    }
    .with_languages();
    let sentence = SentenceAnalysis::read_with_language_data(
        "Mary parked.",
        LanguageResources {
            language: &language,
            catalog: &catalog,
            profile: &profile,
        },
    )
    .expect("the regional noun does not shadow a base-language verb");
    assert!(
        sentence
            .analysis
            .words
            .iter()
            .any(|word| word.lemma.as_deref() == Some("park") && word.upos == UPos::Verb)
    );
    assert_eq!(
        sentence
            .realize_with_language_data(
                LanguageResources {
                    language: &language,
                    catalog: &catalog,
                    profile: &profile,
                },
                LanguageResources {
                    language: &language,
                    catalog: &catalog,
                    profile: &profile,
                },
                &[],
            )
            .as_deref(),
        Ok("Mary parked.")
    );
}

#[test]
fn japanese_morphology_can_read_a_listed_word_without_a_clause() {
    let japanese = tag("ja");
    let sentence = SentenceAnalysis::read("大きい", &japanese)
        .expect("a listed Japanese adjective is an isolated word");
    assert_eq!(
        sentence
            .realize(&japanese, &tag("en"), &[("大きい".into(), "big".into())])
            .as_deref(),
        Ok("Big")
    );
}

#[test]
fn nominal_agreement_selects_a_joint_noun_and_modifier_reading() {
    let mut catalog = Catalog::seed_german();
    catalog.lexicon.extend([
        lexical_entry(
            "de",
            UPos::Noun,
            "Lehrer",
            &[
                ("Lehrer", &["Gender=Masc", "Number=Sing", "Case=Nom"]),
                ("Lehrer", &["Gender=Masc", "Number=Plur", "Case=Nom"]),
                ("Lehrer", &["Gender=Masc", "Number=Sing", "Case=Acc"]),
                ("Lehrer", &["Gender=Masc", "Number=Plur", "Case=Acc"]),
            ],
        ),
        lexical_entry(
            "de",
            UPos::Adj,
            "klug",
            &[
                ("kluge", &["Gender=Masc", "Number=Sing", "Case=Nom"]),
                ("klugen", &["Gender=Masc", "Number=Plur", "Case=Nom"]),
            ],
        ),
    ]);
    catalog
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "der")
        .unwrap()
        .inflections
        .push(Inflection {
            form: "die".to_string(),
            features: ["Gender=Masc", "Number=Plur", "Case=Nom"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        });
    catalog
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "sehen")
        .unwrap()
        .inflections
        .push(Inflection {
            form: "sehen".to_string(),
            features: ["Number=Plur", "Person=3", "Tense=Pres"]
                .map(|feature| feature.parse().unwrap())
                .into(),
            dialect: None,
        });
    let profile = LanguageProfile::german();
    let source = "Die klugen Lehrer sehen den Mann.";
    for _ in 0..2 {
        let chunker = Chunker::new(&catalog, &profile);
        let analysis = chunker
            .analyse(source, &tag("de"))
            .expect("a coherent plural phrase");
        for form in ["Die", "klugen", "Lehrer"] {
            let word = analysis
                .words
                .iter()
                .find(|word| word.form == form)
                .unwrap();
            assert!(
                word.features.contains(&"Number=Plur".parse().unwrap()),
                "{word:?}"
            );
            assert!(
                word.features.contains(&"Case=Nom".parse().unwrap()),
                "{word:?}"
            );
        }
        assert_eq!(
            Realizer::new(&catalog)
                .realize(&analysis, &tag("de"), &profile)
                .unwrap()
                .text,
            source
        );
        assert!(
            chunker
                .analyse("Die kluge Lehrer sehen den Mann.", &tag("de"))
                .is_err()
        );
        let ambiguous = chunker
            .analyse("Der Mann sieht Lehrer.", &tag("de"))
            .unwrap_err();
        assert!(ambiguous.to_string().contains("ambiguous"), "{ambiguous}");
        for entry in &mut catalog.lexicon {
            entry.inflections.reverse();
        }
    }
    let mut invariant_catalog = catalog.clone();
    let article = invariant_catalog
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "der")
        .unwrap();
    let invariant = article
        .inflections
        .iter_mut()
        .find(|reading| reading.form == "die")
        .unwrap();
    invariant
        .features
        .retain(|feature| feature.name.as_str() != "Number");
    let mut singular = invariant.clone();
    singular.features = ["Gender=Fem", "Number=Sing", "Case=Acc"]
        .map(|feature| feature.parse().unwrap())
        .into();
    article.inflections.insert(0, singular);
    let analysis = Chunker::new(&invariant_catalog, &profile)
        .analyse(source, &tag("de"))
        .unwrap();
    let article = analysis
        .words
        .iter()
        .find(|word| word.form == "Die")
        .unwrap();
    assert!(
        !article.features.contains(&"Number=Sing".parse().unwrap()),
        "the discarded reading must not leave its number behind"
    );
    assert_eq!(
        Realizer::new(&invariant_catalog)
            .realize(&analysis, &tag("de"), &profile)
            .unwrap()
            .text,
        source
    );
    catalog
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "Lehrer")
        .unwrap()
        .inflections
        .clear();
    assert!(
        Chunker::new(&catalog, &profile)
            .analyse("Die kluge Lehrer sehen den Mann.", &tag("de"))
            .is_err(),
        "dependent readings must agree with each other even when the head is unmarked"
    );
}

#[test]
fn combined_case_values_are_narrowed_to_the_selected_role() {
    let mut catalog = Catalog::seed_german();
    let article = catalog
        .lexicon
        .iter_mut()
        .find(|entry| entry.headword == "der")
        .unwrap();
    article.inflections.retain(|form| form.form != "das");
    article.inflections.push(Inflection {
        form: "das".to_string(),
        features: ["Gender=Neut", "Number=Sing", "Case=Acc,Nom"]
            .map(|feature| feature.parse().unwrap())
            .into(),
        dialect: None,
    });
    let profile = LanguageProfile::german();
    for (source, case) in [
        ("Das Haus ist groß.", "Case=Nom"),
        ("Der Mann sieht das Haus.", "Case=Acc"),
    ] {
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("de"))
            .expect(source);
        let article = analysis
            .words
            .iter()
            .find(|word| word.form.eq_ignore_ascii_case("das"))
            .unwrap();
        let selected = article
            .features
            .iter()
            .find(|feature| feature.name.as_str() == "Case")
            .unwrap();
        assert_eq!(selected.to_string(), case);
        assert_eq!(
            Realizer::new(&catalog)
                .realize(&analysis, &tag("de"), &profile)
                .unwrap()
                .text,
            source
        );
    }
}
