use crate::language::{ConceptId, Feature, Inflection, LanguageTag, LexemeMatch, Spelling, UPos};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// Whether a word takes a direct object.
///
/// A reader needs to know more than what a word *is*: a relative clause whose
/// subject is dropped is read by what its verb wants, so the difference between
/// *cantar* and *comprar* is a fact about the entry, not about the sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Valency {
    /// Nothing is known: every word of a lexicon built from forms alone.
    #[default]
    Unknown,
    /// The word governs a direct object when it has one to govern.
    Transitive,
    /// The word does not take a direct object.
    Intransitive,
}

impl Valency {
    /// Whether the word takes an object, when that is known.
    pub fn takes_an_object(&self) -> Option<bool> {
        match self {
            Valency::Unknown => None,
            Valency::Transitive => Some(true),
            Valency::Intransitive => Some(false),
        }
    }
}

/// A dictionary entry: a headword with its regional spellings and inflected
/// forms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lexeme {
    pub headword: String,
    pub language: LanguageTag,
    /// What part of speech the entry is, when the dictionary says. A generator
    /// does not need it -- a lemma and features are enough to write a word --
    /// but a reader does: it is what tells a subject from its verb.
    #[serde(default)]
    pub upos: Option<UPos>,
    /// How often the word was seen: a count of observed occurrences, not a
    /// probability, so it is an integer and the entry keeps its `Eq`.
    ///
    /// It exists because a word that *fits* a definition is not necessarily the
    /// word a speaker would use. `casa` is a house, and so is `premises`; a
    /// translator that knows only that both fit reaches for whichever it finds
    /// first, and an obscure word "merely fits" while being wrong for the
    /// sentence. A count of how often each was seen is evidence of which one
    /// people actually write, and nothing more.
    ///
    /// `0` means *no evidence*, not *impossible*: a word nobody has counted yet
    /// is not a word nobody says, so an entry with no count is still a word the
    /// translator may choose. `#[serde(default)]` keeps a lexicon written before
    /// counts existed loadable -- every one of its entries is simply uncounted.
    #[serde(default)]
    pub frequency: u64,
    /// What the word governs, when the dictionary says. Absent from most
    /// entries, and never guessed from a single sentence.
    #[serde(default)]
    pub valency: Valency,
    /// Language-neutral concepts this lexeme can express.
    ///
    /// A monosemous entry lists one concept; a polysemous entry lists several
    /// so source analysis does not silently guess between senses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub concepts: Vec<ConceptId>,
    pub spellings: Vec<Spelling>,
    pub inflections: Vec<Inflection>,
}

impl Default for Lexeme {
    /// An entry with nothing said about it: no headword, no language, no forms.
    /// It exists so that a field added to the schema does not have to be
    /// written into every literal that builds one -- a caller says what it
    /// knows and takes the rest from here.
    fn default() -> Self {
        Self {
            headword: String::new(),
            language: LanguageTag::undetermined(),
            upos: None,
            frequency: 0,
            valency: Valency::Unknown,
            concepts: Vec::new(),
            spellings: Vec::new(),
            inflections: Vec::new(),
        }
    }
}

impl Lexeme {
    /// Whether this lexeme is linked to `concept`.
    pub fn expresses(&self, concept: &ConceptId) -> bool {
        self.concepts.contains(concept)
    }

    /// The sole concept this lexeme expresses, or `None` when it has none or
    /// several (polysemy must not be collapsed by guessing).
    pub fn unique_concept(&self) -> Option<&ConceptId> {
        match self.concepts.as_slice() {
            [concept] => Some(concept),
            _ => None,
        }
    }
}

impl Lexeme {
    /// Every inflection whose spelling matches `word`, using this language's
    /// Unicode case folding. Syncretic forms retain all their readings.
    pub fn matching_inflections<'a>(
        &'a self,
        word: &str,
    ) -> impl Iterator<Item = &'a Inflection> + use<'a> {
        let needle = fold_case(word, &self.language);
        self.inflections
            .iter()
            .filter(move |inflection| fold_case(&inflection.form, &self.language) == needle)
    }

    /// Matches `word` (case-folded) against the inflected forms, the headword
    /// and the recorded spellings, reporting the headword together with the
    /// dialect and features of the matched form.
    ///
    /// An inflection is looked at first because a form may *be* the headword
    /// and still carry features: English *run* is the citation form and the
    /// imperative, Spanish *me* is a clitic in every use, and a reader that
    /// stopped at the headword would lose that.
    pub fn match_word(&self, word: &str) -> Option<LexemeMatch> {
        if let Some(inflection) = self.matching_inflections(word).next() {
            return Some(LexemeMatch {
                headword: self.headword.clone(),
                language: self.language.clone(),
                dialect: inflection.dialect.clone(),
                features: inflection.features.clone(),
            });
        }

        let needle = fold_case(word, &self.language);
        if fold_case(&self.headword, &self.language) == needle {
            return Some(self.matched(None));
        }

        for spelling in &self.spellings {
            if fold_case(&spelling.form, &self.language) == needle {
                return Some(self.matched(spelling.dialect.clone()));
            }
        }

        None
    }

    fn matched(&self, dialect: Option<LanguageTag>) -> LexemeMatch {
        LexemeMatch {
            headword: self.headword.clone(),
            language: self.language.clone(),
            dialect,
            features: Vec::new(),
        }
    }
}

/// Folds text for caseless comparison with Unicode full case folding, so the
/// German sharp s matches "ss" and ligatures match their letters. Turkish and
/// Azerbaijani use the Turkic folding, where dotted İ folds to i and dotless I
/// folds to ı.
impl Lexeme {
    /// The form this lexeme writes when asked for `features`: the inflection
    /// whose features are exactly those, or, failing that, the one whose
    /// features include them and add the fewest (a form marked for more than
    /// was asked for is a specialization, such as a plural that also marks
    /// case). No features asked for gives the headword.
    /// Multi-valued listed features must cover every requested value.
    ///
    /// `None` when the paradigm has no such form. A generator says it cannot
    /// write the word rather than inventing one, which is what keeps a
    /// realized sentence honest: *casa* has no masculine form, so asking for
    /// one is an error and not a guess.
    pub fn form(&self, features: &[Feature]) -> Option<&str> {
        if features.is_empty() {
            return Some(&self.headword);
        }
        let mut best: Option<(usize, &str)> = None;
        for inflection in &self.inflections {
            if inflection.features.iter().any(|listed| {
                matches!(
                    listed.name.as_str(),
                    "Degree" | "Aspect" | "Voice" | "Polarity"
                ) && !features.iter().any(|wanted| wanted.name == listed.name)
            }) {
                continue;
            }
            if !features.iter().all(|wanted| {
                inflection
                    .features
                    .iter()
                    .any(|listed| listed.covers(wanted))
            }) {
                continue;
            }
            // Ranked by how much the form states beyond the request, so the
            // most specific form wins. The count of listed features is used
            // directly rather than the difference: one listed feature can cover
            // two requests -- German writes one `Case=Acc,Nom` plural -- and
            // subtracting would underflow. The request count is the same for
            // every candidate, so the ordering is unchanged.
            let stated = inflection.features.len();
            if best.is_none_or(|(fewest, _)| stated < fewest) {
                best = Some((stated, &inflection.form));
            }
        }
        best.map(|(_, form)| form)
    }
}

fn fold_case(text: &str, language: &LanguageTag) -> String {
    let normalized: String = text.nfc().collect();
    let mapper = icu_casemap::CaseMapper::new();
    let folded = if is_turkic(language) {
        mapper.fold_turkic_string(&normalized)
    } else {
        mapper.fold_string(&normalized)
    };
    folded.nfc().collect()
}

fn is_turkic(language: &LanguageTag) -> bool {
    let primary = language.as_str().split('-').next().unwrap_or_default();
    primary.eq_ignore_ascii_case("tr") || primary.eq_ignore_ascii_case("az")
}

#[cfg(test)]
mod tests {
    use super::Lexeme;
    use crate::language::{GrammaticalCategory, Inflection, LanguageTag, Spelling};

    #[test]
    fn syncretic_spellings_retain_each_inflectional_reading() {
        let lexeme = Lexeme {
            headword: "der".to_string(),
            language: "de".parse().unwrap(),
            inflections: ["Case=Nom", "Case=Acc"]
                .map(|case| Inflection {
                    form: "das".to_string(),
                    features: vec![case.parse().unwrap()],
                    dialect: None,
                })
                .into(),
            ..Lexeme::default()
        };
        let cases: Vec<_> = lexeme
            .matching_inflections("Das")
            .flat_map(|form| &form.features)
            .map(ToString::to_string)
            .collect();
        assert_eq!(cases, ["Case=Nom", "Case=Acc"]);
        assert!(lexeme.matching_inflections("den").next().is_none());
    }

    #[test]
    fn a_default_entry_says_nothing_and_says_it_safely() {
        let entry = Lexeme::default();
        assert_eq!(entry.language.as_str(), "und");
        assert_eq!(entry.upos, None);
        assert_eq!(entry.valency, super::Valency::Unknown);
        assert!(entry.inflections.is_empty());
    }

    #[test]
    fn lexemes_match_headwords_spellings_and_inflections() {
        let lexeme = Lexeme {
            headword: "color".to_string(),
            language: "en".parse::<LanguageTag>().expect("valid language tag"),
            upos: None,
            spellings: vec![Spelling {
                form: "colour".to_string(),
                dialect: Some("en-GB".parse::<LanguageTag>().expect("valid language tag")),
            }],
            inflections: vec![Inflection::of(
                "colored",
                GrammaticalCategory::PastTense,
                None,
            )],
            ..Lexeme::default()
        };

        assert_eq!(
            lexeme.match_word("color").map(|matched| matched.headword),
            Some("color".to_string())
        );
        assert_eq!(
            lexeme.match_word("Colour").unwrap().dialect,
            Some("en-GB".parse::<LanguageTag>().expect("valid language tag"))
        );

        let inflected = lexeme
            .match_word("colored")
            .expect("expected an inflection");
        assert_eq!(inflected.headword, "color");
        assert_eq!(
            inflected.features,
            GrammaticalCategory::PastTense.features()
        );
        assert_eq!(inflected.dialect, None);

        assert!(lexeme.match_word("shade").is_none());
    }

    #[test]
    fn lexemes_case_fold_unicode_specials() {
        let lexeme = Lexeme {
            headword: "straße".to_string(),
            language: "de".parse::<LanguageTag>().expect("valid language tag"),
            upos: None,
            spellings: vec![Spelling {
                form: "STRASSE".to_string(),
                dialect: Some("de-CH".parse::<LanguageTag>().expect("valid language tag")),
            }],
            inflections: vec![],
            ..Lexeme::default()
        };

        assert!(lexeme.match_word("STRASSE").is_some());
        assert!(lexeme.match_word("Straße").is_some());
        assert!(lexeme.match_word("strasse").is_some());
    }

    #[test]
    fn turkish_lexemes_fold_dotted_and_dotless_i() {
        let lexeme = Lexeme {
            headword: "istanbul".to_string(),
            language: "tr".parse::<LanguageTag>().expect("valid language tag"),
            upos: None,
            spellings: vec![],
            inflections: vec![],
            ..Lexeme::default()
        };

        assert!(lexeme.match_word("İSTANBUL").is_some());
        assert!(lexeme.match_word("ISTANBUL").is_none());

        let english = Lexeme {
            language: "en".parse::<LanguageTag>().expect("valid language tag"),
            ..lexeme
        };
        assert!(english.match_word("ISTANBUL").is_some());
    }

    #[test]
    fn lexeme_unique_concept_preserves_polysemy() {
        let bank_river: crate::ConceptId = "uast:river_bank".parse().unwrap();
        let bank_finance: crate::ConceptId = "uast:financial_bank".parse().unwrap();
        let monosemous = Lexeme {
            headword: "house".to_string(),
            language: "en".parse().unwrap(),
            concepts: vec!["uast:house".parse().unwrap()],
            ..Lexeme::default()
        };
        assert_eq!(
            monosemous.unique_concept(),
            Some(&"uast:house".parse().unwrap())
        );
        assert!(monosemous.expresses(&"uast:house".parse().unwrap()));

        let polysemous = Lexeme {
            headword: "bank".to_string(),
            language: "en".parse().unwrap(),
            concepts: vec![bank_river.clone(), bank_finance.clone()],
            ..Lexeme::default()
        };
        assert!(polysemous.expresses(&bank_river));
        assert!(polysemous.expresses(&bank_finance));
        assert_eq!(
            polysemous.unique_concept(),
            None,
            "polysemous entries must not collapse to one concept"
        );
    }

    #[test]
    fn lexemes_fold_scripts_beyond_latin() {
        let lexeme = Lexeme {
            headword: "σοφία".to_string(),
            language: "el".parse::<LanguageTag>().expect("valid language tag"),
            upos: None,
            spellings: vec![],
            inflections: vec![],
            ..Lexeme::default()
        };

        assert!(lexeme.match_word("ΣΟΦΊΑ").is_some());
    }
}

#[cfg(test)]
mod form_tests {
    use super::Lexeme;
    use crate::{Feature, Inflection, Spelling};

    fn feature(text: &str) -> Feature {
        text.parse().expect("a UD feature")
    }

    fn lexeme(headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
        Lexeme {
            headword: headword.to_string(),
            language: "es".parse().expect("a language tag"),
            upos: None,
            spellings: Vec::<Spelling>::new(),
            inflections: forms
                .iter()
                .map(|(form, features)| Inflection {
                    form: form.to_string(),
                    features: features.iter().map(|text| feature(text)).collect(),
                    dialect: None,
                })
                .collect(),
            ..Lexeme::default()
        }
    }

    /// *blanco*, which inflects for both gender and number.
    fn blanco() -> Lexeme {
        lexeme(
            "blanco",
            &[
                ("blanca", &["Gender=Fem", "Number=Sing"]),
                ("blancas", &["Gender=Fem", "Number=Plur"]),
                ("blanco", &["Gender=Masc", "Number=Sing"]),
                ("blancos", &["Gender=Masc", "Number=Plur"]),
            ],
        )
    }

    #[test]
    fn a_form_is_chosen_by_the_features_it_carries() {
        assert_eq!(
            blanco().form(&[feature("Gender=Fem"), feature("Number=Plur")]),
            Some("blancas")
        );
        assert_eq!(
            blanco().form(&[feature("Gender=Masc"), feature("Number=Sing")]),
            Some("blanco")
        );
    }

    #[test]
    fn syncretic_forms_cover_requested_values_without_guessing_an_alternative() {
        let article = lexeme("der", &[("das", &["Case=Acc,Nom"])]);
        assert_eq!(article.form(&[feature("Case=Nom")]), Some("das"));
        assert_eq!(article.form(&[feature("Case=Acc")]), Some("das"));
        assert_eq!(article.form(&[feature("Case=Dat")]), None);
        assert_eq!(blanco().form(&[feature("Number=Plur,Sing")]), None);
    }

    #[test]
    fn a_feature_the_paradigm_does_not_carry_has_no_form() {
        // *casa* has no masculine form, and nothing has a dual: a generator
        // says so rather than writing one of the forms it does have.
        assert_eq!(blanco().form(&[feature("Gender=Neut")]), None);
        assert_eq!(
            blanco().form(&[feature("Gender=Fem"), feature("Number=Dual")]),
            None
        );
    }

    #[test]
    fn no_features_asked_for_gives_the_headword() {
        assert_eq!(blanco().form(&[]), Some("blanco"));
    }

    #[test]
    fn a_form_marked_for_more_than_was_asked_for_serves_the_smaller_request() {
        // A Latin paradigm that records case only together with number: asked
        // for the accusative alone, the accusative plural is the form there is.
        let rosa = lexeme(
            "rosa",
            &[
                ("rosa", &["Case=Nom", "Number=Sing"]),
                ("rosae", &["Case=Gen", "Number=Sing"]),
                ("rosas", &["Case=Acc", "Number=Plur"]),
            ],
        );
        assert_eq!(rosa.form(&[feature("Case=Acc")]), Some("rosas"));
        assert_eq!(
            rosa.form(&[feature("Case=Acc"), feature("Number=Plur")]),
            Some("rosas")
        );
    }

    #[test]
    fn match_word_matches_nfd_input_against_nfc_headword() {
        let lexeme = Lexeme {
            headword: "über".to_string(),
            language: "de"
                .parse::<crate::language::LanguageTag>()
                .expect("valid language tag"),
            ..Lexeme::default()
        };
        assert!(lexeme.match_word("über").is_some());
        assert!(lexeme.match_word("u\u{0308}ber").is_some());
        assert!(lexeme.match_word("U\u{0308}BER").is_some());
    }
}
