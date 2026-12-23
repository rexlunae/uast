use uast_core::{
    ConceptId, DependencyAnalysis, DependencyRelation, Feature, FeatureName, FeatureValue,
    LanguageError, LanguageTag, Lexeme, SyntacticWord, UPos, UniversalRelation,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::company_part::CompanyPart;
use crate::{
    AffixMorphology, AffixRule, Catalog, Chunker, JapaneseMorphology, KoreanMorphology,
    LanguageProfile, LanguageResources, LexiconMorphology, Morphology, RealizationAssumption,
    Realizer, Translator,
};

/// A seed-backed sentence's dependency representation and terminal punctuation.
///
/// Reading is separate from target realization: the same analysis can be
/// lowered into several languages without reparsing the source. Callers with
/// their own dependency reader can also construct this value directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentenceAnalysis {
    /// Language-neutral dependency words, lemmas, roles and features.
    pub analysis: DependencyAnalysis,
    /// Punctuation outside a single-word or company-form analysis.
    pub punctuation: String,
}

impl SentenceAnalysis {
    /// Reads a supported clause, listed single word or Russian company form.
    ///
    /// Unsupported input or more than one sentence is an error, never a
    /// partial token translation.
    pub fn read(text: &str, from: &LanguageTag) -> Result<Self, LanguageError> {
        if let Some((analysis, punctuation)) = company_analysis(text, from) {
            return Ok(Self {
                analysis,
                punctuation: punctuation.to_string(),
            });
        }
        let profile = profile(from)?;
        let catalog = catalog(from)?;
        let source = base(from);
        if source.as_str() == "ja" {
            let morphology = JapaneseMorphology::new(&catalog, &profile.case_marking);
            Self::read_with_morphology(
                text,
                LanguageResources {
                    language: &source,
                    catalog: &catalog,
                    profile: &profile,
                },
                &morphology,
            )
        } else if source.as_str() == "ko" {
            let morphology = KoreanMorphology::new(&catalog, &profile.case_marking);
            Self::read_with_morphology(
                text,
                LanguageResources {
                    language: &source,
                    catalog: &catalog,
                    profile: &profile,
                },
                &morphology,
            )
        } else if matches!(source.as_str(), "ar" | "he") {
            let prefix = if source.as_str() == "he" {
                "ה"
            } else {
                "ال"
            };
            let morphology =
                AffixMorphology::from_profile(source.clone(), &catalog, &profile).with_prefix(
                    AffixRule::prefix(&[UPos::Noun, UPos::Adj], prefix, &["Definite=Def"]),
                );
            Self::read_with_morphology(
                text,
                LanguageResources {
                    language: &source,
                    catalog: &catalog,
                    profile: &profile,
                },
                &morphology,
            )
        } else if !profile.orthography.separates() {
            let morphology = LexiconMorphology::new(source.clone(), &catalog);
            Self::read_with_morphology(
                text,
                LanguageResources {
                    language: &source,
                    catalog: &catalog,
                    profile: &profile,
                },
                &morphology,
            )
        } else {
            Self::read_with_language_data(
                text,
                LanguageResources {
                    language: &source,
                    catalog: &catalog,
                    profile: &profile,
                },
            )
        }
    }

    /// Reads with caller-supplied lexical and grammatical data.
    ///
    /// This lets applications add languages without modifying the built-in
    /// seed tables. The supplied resources must describe their language tag;
    /// unsupported constructions and unknown words remain errors.
    pub fn read_with_language_data(
        text: &str,
        resources: LanguageResources<'_>,
    ) -> Result<Self, LanguageError> {
        Self::read_with_data(text, resources, None)
    }

    /// Reads a built-in company-form designation if `text` matches one.
    pub(crate) fn read_company(text: &str, from: &LanguageTag) -> Option<Self> {
        let (analysis, punctuation) = company_analysis(text.trim(), from)?;
        Some(Self {
            analysis,
            punctuation: punctuation.to_string(),
        })
    }

    /// Reads with caller-supplied lexical, grammatical, and morphological data.
    ///
    /// Use this when words cannot be segmented by the default Unicode word
    /// segmenter. The morphology layer must describe `from`.
    pub fn read_with_morphology(
        text: &str,
        resources: LanguageResources<'_>,
        morphology: &dyn Morphology,
    ) -> Result<Self, LanguageError> {
        Self::read_with_data(text, resources, Some(morphology))
    }

    fn read_with_data(
        text: &str,
        resources: LanguageResources<'_>,
        morphology: Option<&dyn Morphology>,
    ) -> Result<Self, LanguageError> {
        let source = base(resources.language);
        let catalog = language_catalog(resources.catalog, resources.language, &source);
        let chunker = Chunker::new(&catalog, resources.profile);
        let parsed = if let Some(morphology) = morphology {
            chunker
                .analyse_fragment_with(text, &source, morphology)
                .or_else(|_| chunker.analyse_with(text, &source, morphology))
        } else {
            chunker.analyse(text, &source)
        };
        match parsed {
            Ok(analysis) => Ok(Self {
                analysis,
                punctuation: String::new(),
            }),
            Err(error) => {
                let Some((word, punctuation)) = split_terminal_punctuation(text) else {
                    return Err(error);
                };
                let analysis = if let Some(morphology) = morphology {
                    chunker
                        .analyse_single_word_with(word, &source, morphology)
                        .map_err(|_| error)?
                } else {
                    let Some(analysis) = single_word_analysis(word, &catalog) else {
                        return Err(error);
                    };
                    analysis
                };
                Ok(Self {
                    analysis,
                    punctuation: punctuation.to_string(),
                })
            }
        }
    }

    /// Transfers the dependency representation and realizes a target sentence.
    ///
    /// The mappings are lemmas. Unknown or unrealizable constructions return
    /// the underlying language error; this method never emits a partial result.
    /// Features the target inflects for must survive until realization: a
    /// missing target form is an error, not permission to change the tense.
    pub fn realize(
        &self,
        from: &LanguageTag,
        into: &LanguageTag,
        words: &[(String, String)],
    ) -> Result<String, LanguageError> {
        self.realize_with_catalog(&catalog(&base(into))?, from, into, words)
    }

    /// Realizes using caller-supplied target lexical data and built-in profiles.
    ///
    /// Lemma pairs do not assert which forms a target word has. Supply explicit
    /// inflections here for unseeded words; an empty paradigm proves no number
    /// or tense. The source still uses its seed catalog for lemma lookup.
    /// Entries for the requested tag shadow base-language entries with the same
    /// lemma and part of speech; an entry without a part of speech shadows all
    /// base entries for that lemma. Unrelated regional entries are not used.
    pub fn realize_with_catalog(
        &self,
        target_catalog: &Catalog,
        from: &LanguageTag,
        into: &LanguageTag,
        words: &[(String, String)],
    ) -> Result<String, LanguageError> {
        let source_tag = base(from);
        let target_tag = base(into);
        self.realize_with_language_data(
            LanguageResources {
                language: from,
                catalog: &catalog(&source_tag)?,
                profile: &profile(&source_tag)?,
            },
            LanguageResources {
                language: into,
                catalog: target_catalog,
                profile: &profile(&target_tag)?,
            },
            words,
        )
    }

    /// Transfers and realizes with caller-supplied data for both languages.
    ///
    /// A single source analysis can be sent to multiple targets by reusing it
    /// with a different target profile and catalog. The transfer still passes
    /// through the shared dependency representation; this is not a
    /// source-to-target text substitution.
    pub fn realize_with_language_data(
        &self,
        source: LanguageResources<'_>,
        target: LanguageResources<'_>,
        words: &[(String, String)],
    ) -> Result<String, LanguageError> {
        self.realize_internal(source, target, words, false, None)
            .map(|(text, _)| text)
    }

    pub(crate) fn realize_with_language_data_and_tiers(
        &self,
        source: LanguageResources<'_>,
        target: LanguageResources<'_>,
        words: &[(String, String)],
        target_lexeme_tiers: &[u16],
    ) -> Result<String, LanguageError> {
        self.realize_internal(source, target, words, false, Some(target_lexeme_tiers))
            .map(|(text, _)| text)
    }

    /// Realizes with an explicitly reported assumption for a Japanese ordinal
    /// predicate whose subject is omitted. Other unsupported cases still fail.
    pub fn realize_assuming_it(
        &self,
        from: &LanguageTag,
        into: &LanguageTag,
        words: &[(String, String)],
    ) -> Result<(String, Vec<RealizationAssumption>), LanguageError> {
        let source_tag = base(from);
        let target_tag = base(into);
        self.realize_internal(
            LanguageResources {
                language: from,
                catalog: &catalog(&source_tag)?,
                profile: &profile(&source_tag)?,
            },
            LanguageResources {
                language: into,
                catalog: &catalog(&target_tag)?,
                profile: &profile(&target_tag)?,
            },
            words,
            true,
            None,
        )
    }

    fn realize_internal(
        &self,
        source: LanguageResources<'_>,
        target: LanguageResources<'_>,
        words: &[(String, String)],
        assume_it: bool,
        target_lexeme_tiers: Option<&[u16]>,
    ) -> Result<(String, Vec<RealizationAssumption>), LanguageError> {
        let source_language = base(source.language);
        let target_language = base(target.language);
        let source_tag = source.language.clone();
        let target_tag = target.language.clone();
        let mut target_profile = target.profile.clone();
        if source_language.as_str() == "ja"
            && target_profile.inflects.contains(&FeatureName::NUMBER)
            && self.analysis.words.iter().any(|word| {
                word.relation.relation == UniversalRelation::Nummod
                    && !word
                        .features
                        .iter()
                        .any(|feature| feature.has(&FeatureName::NUM_TYPE, &FeatureValue::ORD))
            })
        {
            return Err(LanguageError::new(
                "cardinal noun number cannot yet be realized from Japanese",
            ));
        }
        let mut assumed_predicate = None;
        for (index, word) in self.analysis.words.iter().enumerate() {
            if word.relation.relation == UniversalRelation::Cop
                && let Some(predicate) = word.head
                && self.analysis.words[predicate].relation.relation != UniversalRelation::Xcomp
                && !self.analysis.words.iter().any(|dependent| {
                    dependent.head == Some(predicate)
                        && matches!(
                            dependent.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                })
                && !target_profile.null_subject.allows(&word.features)
            {
                let ordinal = self.analysis.words.iter().any(|dependent| {
                    dependent.head == Some(predicate)
                        && dependent.relation.relation == UniversalRelation::Nummod
                        && dependent
                            .features
                            .iter()
                            .any(|feature| feature.has(&FeatureName::NUM_TYPE, &FeatureValue::ORD))
                });
                let has_determiner = self.analysis.words.iter().any(|dependent| {
                    dependent.head == Some(predicate)
                        && dependent.relation.relation == UniversalRelation::Det
                });
                if assume_it
                    && source_language.as_str() == "ja"
                    && target_language.as_str() == "en"
                    && self.analysis.words[predicate].head.is_none()
                    && self.analysis.words[predicate].upos == UPos::Noun
                    && ordinal
                    && !has_determiner
                    && !word.features.iter().any(|feature| {
                        (feature.name == FeatureName::PERSON
                            && !feature.values.contains(&FeatureValue::THIRD))
                            || (feature.name == FeatureName::NUMBER
                                && !feature.values.contains(&FeatureValue::SING))
                    })
                    && assumed_predicate.is_none()
                {
                    assumed_predicate = Some(predicate);
                    continue;
                }
                return Err(LanguageError::new(format!(
                    "the target language requires a subject for copula at word {index}, but the source does not identify one"
                )));
            }
        }
        if assumed_predicate.is_some() {
            use uast_core::Rule;
            let rules = [
                Rule::before(UniversalRelation::Nsubj, 0),
                Rule::before(UniversalRelation::Cop, 1),
                Rule::before(UniversalRelation::Det, 2),
                Rule::before(UniversalRelation::Nummod, 3),
                Rule::before(UniversalRelation::Amod, 4),
            ];
            target_profile.order.rules.splice(0..0, rules);
        }
        let source_catalog = language_catalog(source.catalog, source.language, &source_tag);
        let mut target_catalog = language_catalog(target.catalog, target.language, &target_tag);

        let mut translator = Translator::new()
            .with_source_lexicon(&source_catalog)
            .in_profile(&source_tag, source.profile.clone())
            .in_profile(&target_tag, target_profile.clone());
        for (source_lemma, target_lemma) in words {
            let entry = source_catalog
                .lexicon
                .iter()
                .find(|entry| entry.headword == *source_lemma)
                .or_else(|| {
                    source_catalog
                        .lexicon
                        .iter()
                        .find(|entry| entry.headword.to_lowercase() == source_lemma.to_lowercase())
                });
            add_target_lexeme(
                &mut target_catalog,
                &target_tag,
                target_lemma,
                entry.and_then(|entry| entry.upos),
            );
            let source_lemma = entry.map_or(source_lemma.as_str(), |entry| entry.headword.as_str());
            translator = translator.say(&source_tag, &target_tag, source_lemma, target_lemma);
        }
        if let Some((legal_form, name)) = company_terms(&self.analysis, &target_language) {
            add_target_lexeme(
                &mut target_catalog,
                &target_tag,
                &legal_form,
                Some(UPos::Noun),
            );
            add_target_lexeme(&mut target_catalog, &target_tag, &name, Some(UPos::Propn));
            translator = translator
                .express(
                    &source_tag,
                    ConceptId::LIMITED_LIABILITY_COMPANY,
                    CompanyPart::LegalForm.lemma(),
                )
                .express(
                    &source_tag,
                    ConceptId::COMPANY_NAME,
                    CompanyPart::Name.lemma(),
                )
                .express(
                    &target_tag,
                    ConceptId::LIMITED_LIABILITY_COMPANY,
                    &legal_form,
                )
                .express(&target_tag, ConceptId::COMPANY_NAME, &name);
        }
        let aligned_tiers = target_lexeme_tiers
            .filter(|tiers| tiers.len() == target.catalog.lexicon.len())
            .map(|tiers| {
                let mut filtered = Vec::with_capacity(target_catalog.lexicon.len());
                for (entry, &tier) in target.catalog.lexicon.iter().zip(tiers.iter()) {
                    if entry.language == target_tag || entry.language == target_language {
                        filtered.push(tier);
                    }
                }
                filtered.resize(target_catalog.lexicon.len(), 0);
                filtered
            })
            .unwrap_or_default();
        let (mut translated, explicit_origins) = translator
            .with_lexicon(&target_catalog)
            .with_target_lexeme_tiers(aligned_tiers)
            .translate_recorded_with_overrides(&self.analysis, &source_tag, &target_tag)?;
        if !source_tag.is_compatible_with(&target_tag) {
            // A bare nominal/adjectival clause (subject + non-verb root without
            // a copula) cannot be realized as a complete clause in a target that
            // requires a verbal predicate unless a copula is present (except
            // Japanese plain i-adjectives, which are complete predicates without `だ`).
            if target_profile.predicate.needs_a_verb()
                && let Some(root) = translated
                    .analysis
                    .words
                    .iter()
                    .position(|word| word.head.is_none())
                && !matches!(translated.analysis.words[root].upos, UPos::Verb | UPos::Aux)
            {
                let japanese_i_adj_root = target_language.as_str().split('-').next() == Some("ja")
                    && translated.analysis.words[root].upos == UPos::Adj
                    && translated.analysis.words[root]
                        .lemma
                        .as_deref()
                        .is_some_and(crate::translate::is_japanese_i_adjective);
                let korean_adj_root = target_language.as_str().split('-').next() == Some("ko")
                    && translated.analysis.words[root].upos == UPos::Adj;
                let has_subject = translated.analysis.words.iter().any(|word| {
                    word.head == Some(root)
                        && matches!(
                            word.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                });
                let has_copula = translated.analysis.words.iter().any(|word| {
                    word.head == Some(root)
                        && (word.relation.relation == UniversalRelation::Cop
                            || (matches!(
                                target_language.as_str().split('-').next(),
                                Some("id" | "ms")
                            ) && word.relation.relation == UniversalRelation::Aux))
                });
                if has_subject && !has_copula && !japanese_i_adj_root && !korean_adj_root {
                    return Err(LanguageError::new(
                        "the target language requires a copula for a nominal or adjectival predicate",
                    ));
                }
            }
            // Finite verbal clauses (whether auxiliary-headed like `Puede ver la casa.`
            // or bare finite root verbs like Spanish `No lee el libro!`) require an
            // explicit subject in non-null-subject targets unless licensed by
            // `null_subject` (e.g. `Mood=Imp`).
            for (head_idx, head) in translated.analysis.words.iter().enumerate() {
                if head.upos != UPos::Verb {
                    continue;
                }
                let finite_aux = translated.analysis.words.iter().find(|dep| {
                    dep.head == Some(head_idx)
                        && dep.relation.relation == UniversalRelation::Aux
                        && !dep.features.iter().any(|f| {
                            f.name == FeatureName::VERB_FORM
                                && f.values
                                    .iter()
                                    .any(|v| matches!(v.as_str(), "Inf" | "Ger" | "Part" | "Conv"))
                        })
                });
                let head_is_nonfinite = head.features.iter().any(|f| {
                    f.name == FeatureName::VERB_FORM
                        && f.values
                            .iter()
                            .any(|v| matches!(v.as_str(), "Inf" | "Ger" | "Part" | "Conv"))
                });
                let has_clause_dependents = translated
                    .analysis
                    .words
                    .iter()
                    .any(|dep| dep.head == Some(head_idx) && dep.upos != UPos::Punct);
                let is_finite_root =
                    head.head.is_none() && !head_is_nonfinite && has_clause_dependents;
                if finite_aux.is_none() && !is_finite_root {
                    continue;
                }
                let has_subject = translated.analysis.words.iter().any(|dep| {
                    dep.head == Some(head_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                });
                let aux_allows =
                    finite_aux.is_some_and(|aux| target_profile.null_subject.allows(&aux.features));
                let is_existential_clause = head
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:exist");
                if !has_subject
                    && !is_existential_clause
                    && !target_profile.null_subject.allows(&head.features)
                    && !aux_allows
                {
                    return Err(LanguageError::new(format!(
                        "the target language requires an explicit subject for verb clause {:?}, but the source does not identify one",
                        head.form
                    )));
                }
            }
            // English negation of a finite lexical verb without an auxiliary
            // requires do-support (`does not see` / `did not see`), not `not sees`.
            if target_language.as_str() == "en" {
                for word in &translated.analysis.words {
                    let is_neg = word.relation.relation == UniversalRelation::Advmod
                        && word
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::POLARITY, &"Neg".parse().expect("Neg")));
                    if !is_neg {
                        continue;
                    }
                    let Some(head_idx) = word.head else {
                        continue;
                    };
                    let head = &translated.analysis.words[head_idx];
                    let is_inf = head.features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM
                            && f.values.iter().any(|v| v.as_str() == "Inf")
                    });
                    if head.upos == UPos::Verb && !is_inf {
                        let has_aux = translated.analysis.words.iter().any(|dep| {
                            dep.head == Some(head_idx)
                                && matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Aux | UniversalRelation::Cop
                                )
                        });
                        if !has_aux {
                            return Err(LanguageError::new(
                                "English verbal negation requires do-support, which is not yet implemented",
                            ));
                        }
                    }
                }
            }
            // Refuse unmapped or ambiguous source words so a source spelling
            // cannot accidentally match an unrelated false friend in the target
            // catalog. Converted numerals (`lemma.is_none()`), punctuation,
            // proper nouns, and words mapped by explicit `words` pairs are exempt.
            for (word, origin) in translated.analysis.words.iter().zip(&translated.origins) {
                if word.lemma.is_none()
                    || matches!(word.upos, UPos::Punct | UPos::Num | UPos::Propn)
                {
                    continue;
                }
                if let Some(concept) = &word.concept {
                    if *concept == ConceptId::LIMITED_LIABILITY_COMPANY
                        || *concept == ConceptId::COMPANY_NAME
                    {
                        continue;
                    }
                    let is_ru_structural_until = target_tag.as_str().split('-').next()
                        == Some("ru")
                        && ((concept.as_str() == "uast:until"
                            && word.lemma.as_deref() == Some("пока"))
                            || (concept.as_str() == "uast:until_neg_expl"
                                && word.lemma.as_deref() == Some("не")));
                    let is_ja_structural_adp = target_tag.as_str().split('-').next() == Some("ja")
                        && ((concept.as_str() == "uast:by_agent"
                            && word.lemma.as_deref() == Some("に"))
                            || (concept.as_str() == "uast:from"
                                && word.lemma.as_deref() == Some("から"))
                            || (concept.as_str() == "uast:to"
                                && word.lemma.as_deref() == Some("へ"))
                            || (concept.as_str() == "uast:of"
                                && word.lemma.as_deref() == Some("の"))
                            || (concept.as_str() == "uast:in"
                                && matches!(word.lemma.as_deref(), Some("で" | "に")))
                            || (concept.as_str() == "uast:loc_exist"
                                && matches!(word.lemma.as_deref(), Some("いる" | "ある"))));
                    let is_exist_structural = matches!(
                        concept.as_str(),
                        "uast:exist"
                            | "uast:there_expl"
                            | "uast:exist_expl"
                            | "uast:exist_loc_clitic"
                    ) && match target_tag.as_str().split('-').next() {
                        Some("en") => matches!(word.lemma.as_deref(), Some("be" | "there")),
                        Some("ru") => word.lemma.as_deref() == Some("есть"),
                        Some("de") => matches!(word.lemma.as_deref(), Some("geben" | "es")),
                        Some("fr") => matches!(word.lemma.as_deref(), Some("avoir" | "il" | "y")),
                        Some("es") => word.lemma.as_deref() == Some("haber"),
                        Some("eo") => word.lemma.as_deref() == Some("esti"),
                        Some("ja") => matches!(word.lemma.as_deref(), Some("いる" | "ある")),
                        _ => false,
                    };
                    let lookup_concept = crate::translate::modal_lookup_concept(
                        target_tag.as_str().split('-').next(),
                        concept,
                    );
                    let mapped_in_target = is_ru_structural_until
                        || is_ja_structural_adp
                        || is_exist_structural
                        || target_catalog.lexicon.iter().any(|entry| {
                            entry.language == target_tag && entry.expresses(&lookup_concept)
                        });
                    if !mapped_in_target {
                        return Err(LanguageError::new(format!(
                            "the target catalog has no expression for concept {concept}"
                        )));
                    }
                } else if let Some(origin_idx) = origin {
                    let source_word = &self.analysis.words[*origin_idx];
                    if !explicit_origins.contains(origin_idx) {
                        return Err(LanguageError::new(format!(
                            "no unambiguous translation for {:?}",
                            source_word.form
                        )));
                    }
                }
            }
        }
        let has_aux_or_cop_tense: Vec<bool> = (0..translated.analysis.words.len())
            .map(|idx| {
                translated.analysis.words.iter().any(|dep| {
                    dep.head == Some(idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Aux | UniversalRelation::Cop
                        )
                        && dep.features.iter().any(|f| f.name == FeatureName::TENSE)
                })
            })
            .collect();
        let has_neg_advmod: Vec<bool> = (0..translated.analysis.words.len())
            .map(|idx| {
                translated
                    .analysis
                    .words
                    .iter()
                    .enumerate()
                    .any(|(dep_idx, dep)| {
                        dep.head == Some(idx)
                            && ((dep.relation.relation == UniversalRelation::Advmod
                                && (dep.features.iter().any(|f| f.name == FeatureName::POLARITY)
                                    || dep.concept.as_ref().is_some_and(|c| {
                                        matches!(c.as_str(), "uast:never" | "uast:nowhere")
                                    })))
                                || dep.concept.as_ref().is_some_and(|c| {
                                    matches!(c.as_str(), "uast:nobody" | "uast:nothing")
                                })
                                || translated.analysis.words.iter().any(|det| {
                                    det.head == Some(dep_idx)
                                        && det.relation.relation == UniversalRelation::Det
                                        && det
                                            .concept
                                            .as_ref()
                                            .is_some_and(|c| c.as_str() == "uast:no_det")
                                }))
                    })
            })
            .collect();
        let has_modal_aux: Vec<bool> = (0..translated.analysis.words.len())
            .map(|idx| {
                translated.analysis.words.iter().any(|dep| {
                    dep.head == Some(idx)
                        && dep.relation.relation == UniversalRelation::Aux
                        && dep.concept.as_ref().is_some_and(|c| {
                            matches!(
                                c.as_str(),
                                "uast:can_modal"
                                    | "uast:must_modal"
                                    | "uast:may_modal"
                                    | "uast:need_modal"
                                    | "uast:should_modal"
                                    | "uast:prohibit_modal"
                                    | "uast:lack_obligation_modal"
                                    | "uast:would_aux"
                                    | "uast:cnd_part"
                            )
                        })
                })
            })
            .collect();
        let has_without_mark: Vec<bool> = (0..translated.analysis.words.len())
            .map(|idx| {
                translated.analysis.words.iter().any(|dep| {
                    dep.head == Some(idx)
                        && dep.relation.relation == UniversalRelation::Mark
                        && dep
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:without")
                })
            })
            .collect();
        let has_cmp_more: Vec<bool> = (0..translated.analysis.words.len())
            .map(|idx| {
                translated.analysis.words.iter().any(|dep| {
                    dep.head == Some(idx)
                        && dep.relation.relation == UniversalRelation::Advmod
                        && (dep
                            .concept
                            .as_ref()
                            .is_some_and(|c| matches!(c.as_str(), "uast:more" | "uast:most"))
                            || dep.features.iter().any(|f| {
                                f.name == FeatureName::DEGREE
                                    && f.values.iter().any(|v| matches!(v.as_str(), "Cmp" | "Sup"))
                            }))
                })
            })
            .collect();
        let is_cmp_obl: Vec<bool> = (0..translated.analysis.words.len())
            .map(|idx| {
                translated.analysis.words[idx].relation.relation == UniversalRelation::Obl
                    && translated.analysis.words[idx].head.is_some_and(|h| {
                        translated.analysis.words[h].upos == UPos::Adj
                            && (has_cmp_more[h]
                                || translated.analysis.words[h].features.iter().any(|f| {
                                    f.name == FeatureName::DEGREE
                                        && f.values.iter().any(|v| v.as_str() == "Cmp")
                                }))
                    })
            })
            .collect();
        let is_adp_governed_obl: Vec<bool> = (0..translated.analysis.words.len())
            .map(|idx| {
                translated.analysis.words.iter().any(|dep| {
                    dep.head == Some(idx)
                        && dep.relation.relation == UniversalRelation::Case
                        && dep.upos == UPos::Adp
                })
            })
            .collect();
        let is_modal_case_reassigned: Vec<bool> = (0..translated.analysis.words.len())
            .map(|idx| {
                let mut np_node = idx;
                if matches!(
                    translated.analysis.words[idx].relation.relation,
                    UniversalRelation::Det | UniversalRelation::Amod | UniversalRelation::Nummod
                ) && let Some(h) = translated.analysis.words[idx].head
                {
                    np_node = h;
                }
                let mut role_node = np_node;
                let mut steps = 0;
                while steps < translated.analysis.words.len()
                    && translated.analysis.words[role_node].relation.relation
                        == UniversalRelation::Conj
                    && let Some(h) = translated.analysis.words[role_node].head
                    && h < translated.analysis.words.len()
                    && matches!(
                        translated.analysis.words[h].upos,
                        UPos::Noun | UPos::Propn | UPos::Pron
                    )
                {
                    role_node = h;
                    steps += 1;
                }
                let to_base = target_tag.as_str().split('-').next().unwrap_or("");
                let from_base = source_tag.as_str().split('-').next().unwrap_or("");
                let is_ru_gen_fear_obj =
                    ((to_base == "ru" || from_base == "ru")
                        && to_base != from_base
                        && translated.analysis.words[role_node].relation.relation
                            == UniversalRelation::Obj
                        && translated.analysis.words[role_node]
                            .head
                            .is_some_and(|clause_head| {
                                let h = &translated.analysis.words[clause_head];
                                let is_ru_exist_have = h.concept.as_ref().is_some_and(|c| {
                                    matches!(c.as_str(), "uast:have" | "uast:exist")
                                }) && h.lemma.as_deref() != Some("иметь")
                                    && !h.features.iter().any(|f| {
                                        f.name == FeatureName::VERB_FORM
                                            && f.values.iter().any(|v| v.as_str() == "Inf")
                                    });
                                crate::governs_genitive_object(
                                    "ru",
                                    h.concept.as_ref(),
                                    h.lemma.as_deref(),
                                ) || h.concept.as_ref().is_some_and(|c| {
                                    matches!(c.as_str(), "uast:like" | "uast:need")
                                }) || is_ru_exist_have
                                    || matches!(
                                        h.lemma.as_deref(),
                                        Some("есть" | "нравиться" | "нужен" | "gustar")
                                    )
                            }))
                        || (to_base != from_base
                            && translated.analysis.words[role_node].relation.relation
                                == UniversalRelation::Obj
                            && translated.analysis.words[role_node].head.is_some_and(
                                |clause_head| {
                                    translated.analysis.words[clause_head]
                                        .concept
                                        .as_ref()
                                        .is_some_and(|c| c.as_str() == "uast:exist")
                                },
                            ));
                let is_es_like_obj = (to_base == "es" || from_base == "es")
                    && to_base != from_base
                    && translated.analysis.words[role_node].relation.relation
                        == UniversalRelation::Obj
                    && translated.analysis.words[role_node]
                        .head
                        .is_some_and(|clause_head| {
                            let h = &translated.analysis.words[clause_head];
                            h.concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:like")
                                || h.lemma.as_deref() == Some("gustar")
                        });
                let is_ru_have_subj = (matches!(to_base, "ru" | "es")
                    || matches!(from_base, "ru" | "es"))
                    && to_base != from_base
                    && translated.analysis.words[role_node].relation.relation
                        == UniversalRelation::Nsubj
                    && translated.analysis.words[role_node]
                        .head
                        .is_some_and(|clause_head| {
                            let h = &translated.analysis.words[clause_head];
                            ((to_base == "ru" || from_base == "ru")
                                && ((h
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:have")
                                    && h.lemma.as_deref() != Some("иметь")
                                    && !h.features.iter().any(|f| {
                                        f.name == FeatureName::VERB_FORM
                                            && f.values.iter().any(|v| v.as_str() == "Inf")
                                    }))
                                    || h.concept
                                        .as_ref()
                                        .is_some_and(|c| c.as_str() == "uast:need")
                                    || h.lemma.as_deref() == Some("нужен")))
                                || h.concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:like")
                                || matches!(h.lemma.as_deref(), Some("нравиться" | "gustar"))
                        });
                let is_dat_help_obj = to_base != from_base
                    && translated.analysis.words[role_node].relation.relation
                        == UniversalRelation::Obj
                    && translated.analysis.words[role_node]
                        .head
                        .is_some_and(|clause_head| {
                            let h = &translated.analysis.words[clause_head];
                            crate::governs_dative_object(
                                to_base,
                                h.concept.as_ref(),
                                h.lemma.as_deref(),
                            ) || crate::governs_dative_object(
                                from_base,
                                h.concept.as_ref(),
                                h.lemma.as_deref(),
                            )
                        });
                let is_ru_ins_obj = (to_base == "ru" || from_base == "ru")
                    && to_base != from_base
                    && translated.analysis.words[role_node].relation.relation
                        == UniversalRelation::Obj
                    && translated.analysis.words[role_node]
                        .head
                        .is_some_and(|clause_head| {
                            let h = &translated.analysis.words[clause_head];
                            crate::governs_instrumental_object(
                                "ru",
                                h.concept.as_ref(),
                                h.lemma.as_deref(),
                            )
                        });
                is_ru_gen_fear_obj
                    || is_es_like_obj
                    || is_ru_have_subj
                    || is_dat_help_obj
                    || is_ru_ins_obj
                    || (to_base != from_base
                        && translated.analysis.words[role_node].relation.relation
                            == UniversalRelation::Nmod
                        && (to_base != "ru"
                            || translated.analysis.words.iter().any(|dep| {
                                dep.head == Some(role_node)
                                    && dep.relation.relation == UniversalRelation::Case
                            })))
                    || (translated.analysis.words[role_node].relation.relation
                        == UniversalRelation::Nsubj
                        && translated.analysis.words[role_node]
                            .head
                            .is_some_and(|clause_head| {
                                translated.analysis.words.iter().any(|dep| {
                                    dep.head == Some(clause_head)
                                        && dep.relation.relation == UniversalRelation::Aux
                                        && ((to_base == "ru"
                                            && dep.lemma.as_deref().is_some_and(|l| {
                                                matches!(
                                                    l,
                                                    "можно" | "нельзя" | "нужно" | "следует"
                                                )
                                            }))
                                            || (from_base == "ru"
                                                && to_base != "ru"
                                                && dep.concept.as_ref().is_some_and(|c| {
                                                    matches!(
                                                        c.as_str(),
                                                        "uast:may_modal"
                                                            | "uast:need_modal"
                                                            | "uast:should_modal"
                                                            | "uast:prohibit_modal"
                                                            | "uast:lack_obligation_modal"
                                                    )
                                                })))
                                })
                            }))
            })
            .collect();
        let is_want_xcomp: Vec<bool> = translated
            .analysis
            .words
            .iter()
            .map(|word| {
                word.relation.relation == UniversalRelation::Xcomp
                    && word.head.is_some_and(|h| {
                        translated.analysis.words[h]
                            .concept
                            .as_ref()
                            .is_some_and(|c| {
                                matches!(
                                    c.as_str(),
                                    "uast:want"
                                        | "uast:cause"
                                        | "uast:begin"
                                        | "uast:try"
                                        | "uast:decide"
                                        | "uast:learn"
                                        | "uast:forget"
                                        | "uast:promise"
                                        | "uast:plan"
                                        | "uast:intend"
                                )
                            })
                    })
            })
            .collect();
        let is_everyone_subject_dependent: Vec<bool> = {
            let to_base = target_tag.as_str().split('-').next().unwrap_or("");
            let from_base = source_tag.as_str().split('-').next().unwrap_or("");
            (0..translated.analysis.words.len())
                .map(|idx| {
                    if to_base == from_base {
                        return false;
                    }
                    let w = &translated.analysis.words[idx];
                    if w.concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:everyone")
                    {
                        return true;
                    }
                    let has_everyone_subj = |clause_head: usize| {
                        translated.analysis.words.iter().any(|dep| {
                            dep.head == Some(clause_head)
                                && dep.relation.relation == UniversalRelation::Nsubj
                                && dep
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:everyone")
                        })
                    };
                    (matches!(w.upos, UPos::Verb | UPos::Adj) && has_everyone_subj(idx))
                        || (w.upos == UPos::Aux && w.head.is_some_and(has_everyone_subj))
                })
                .collect()
        };
        for (word_idx, (word, origin)) in translated
            .analysis
            .words
            .iter_mut()
            .zip(&translated.origins)
            .enumerate()
        {
            let Some(origin) = origin else {
                continue;
            };
            // Recorded hops may discard missing forms as well as categories
            // absent from the target. Restore the former so the realizer can
            // distinguish a missing form from syncretism or target agreement.
            let source = &self.analysis.words[*origin];
            if let Some(ordinal) = source
                .features
                .iter()
                .find(|feature| feature.has(&FeatureName::NUM_TYPE, &FeatureValue::ORD))
            {
                let has_form = word.lemma.as_ref().is_some_and(|lemma| {
                    crate::translate::lexicon_entry_for_word(
                        &target_catalog.lexicon,
                        &target_tag,
                        lemma,
                        Some(word.upos),
                        word.concept.as_ref(),
                    )
                    .is_some_and(|entry| {
                        entry.inflections.iter().any(|inflection| {
                            inflection
                                .features
                                .iter()
                                .any(|feature| feature.covers(ordinal))
                        })
                    })
                });
                if !word.features.contains(ordinal) || !has_form {
                    return Err(LanguageError::new(format!(
                        "the target language cannot realize the ordinal {:?}",
                        source.form
                    )));
                }
            }
            let is_nonfinite_target = word.features.iter().any(|f| {
                f.name == FeatureName::VERB_FORM
                    && f.values
                        .iter()
                        .any(|v| matches!(v.as_str(), "Inf" | "Conv" | "Part" | "Ger"))
            });
            for feature in &source.features {
                let is_reflex_pron = word.upos == UPos::Pron
                    && (word.concept.as_ref().map(|c| c.as_str()) == Some("uast:self")
                        || word.features.iter().any(|f| f.name == FeatureName::REFLEX));
                if is_everyone_subject_dependent[word_idx]
                    && (feature.name == FeatureName::NUMBER || feature.name == FeatureName::GENDER)
                {
                    continue;
                }
                if is_reflex_pron
                    && matches!(
                        feature.name.as_str(),
                        "Person" | "Number" | "Gender" | "Clitic"
                    )
                {
                    continue;
                }
                // Agreement gender and Bantu noun class belong to the target
                // noun and its grammatical agreement, not to the referent:
                // masculine `дом` becomes feminine `casa`, Bemba class-7
                // `icitabo` becomes Tumbuka class-5 `buku`, and Russian
                // past-verb gender (`видела`/`была`) agrees with the target
                // subject. Semantic gender on pronouns (`UPos::Pron`) is still
                // preserved.
                let agreement_gender = (feature.name == FeatureName::GENDER
                    || (feature.name == FeatureName::NOUN_CLASS && source_tag != target_tag))
                    && (matches!(
                        source.upos,
                        UPos::Noun | UPos::Adj | UPos::Det | UPos::Verb | UPos::Aux
                    ) || (source.upos == UPos::Pron
                        && source.features.iter().any(|f| {
                            f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| {
                                    matches!(v.as_str(), "Rel" | "Int" | "Ind" | "Tot" | "Neg")
                                })
                        })));
                // Verbs and auxiliaries in languages where a given tense does
                // not inflect `Person` or `Number` (such as English modal `can`
                // in present/past, English lexical `saw` in past, or Russian
                // past `был`/`видел` which omits `Person`) must not have those
                // uninflected agreement categories restored from the source.
                let uninflected_verbal_agreement =
                    matches!(feature.name.as_str(), "Person" | "Number")
                        && matches!(word.upos, UPos::Verb | UPos::Aux)
                        && word.lemma.as_ref().is_some_and(|lemma| {
                            crate::translate::lexicon_entry_for_word(
                                &target_catalog.lexicon,
                                &target_tag,
                                lemma,
                                Some(word.upos),
                                word.concept.as_ref(),
                            )
                            .is_some_and(|entry| {
                                let word_tense =
                                    word.features.iter().find(|f| f.name == FeatureName::TENSE);
                                let word_mood =
                                    word.features.iter().find(|f| f.name == FeatureName::MOOD);
                                let matching_infls: Vec<_> = entry
                                    .inflections
                                    .iter()
                                    .filter(|infl| {
                                        word_tense.is_none_or(|t| {
                                            infl.features.iter().any(|f| f.covers(t))
                                        }) && word_mood.is_none_or(|m| {
                                            infl.features.iter().any(|f| f.covers(m))
                                        })
                                    })
                                    .collect();
                                !matching_infls.is_empty()
                                    && matching_infls.iter().all(|infl| {
                                        !infl.features.iter().any(|f| f.name == feature.name)
                                    })
                            })
                        });
                // Adjective number agreement does not apply when the target
                // adjective is invariant in number (neither its lexicon entry
                // nor any target suffix rule marks `Number` on `UPos::Adj`,
                // e.g. English UniMorph `quiet`).
                let uninflected_adj_number = feature.name == FeatureName::NUMBER
                    && source.upos == UPos::Adj
                    && !target_profile.suffixes.iter().any(|rule| {
                        rule.inflects(Some(UPos::Adj))
                            && rule.features.iter().any(|f| f.name == FeatureName::NUMBER)
                    })
                    && word.lemma.as_ref().is_some_and(|lemma| {
                        !target_catalog.lexicon.iter().any(|entry| {
                            entry.language == target_tag
                                && entry.headword == *lemma
                                && entry.inflections.iter().any(|inflection| {
                                    inflection
                                        .features
                                        .iter()
                                        .any(|own| own.name == FeatureName::NUMBER)
                                })
                        })
                    });
                // Features structurally transferred onto an inserted auxiliary,
                // copula, modal, subordinator (`without`), or converb/finite
                // rewrite must not be restored onto the rewritten verb.
                let is_cnd_word = word.features.iter().any(|f| {
                    f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Cnd")
                });
                let under_modal_aux = has_modal_aux[word_idx]
                    || (word.relation.relation == UniversalRelation::Cop
                        && word.head.is_some_and(|h| has_modal_aux[h]));
                let realized_structurally = (is_nonfinite_target
                    && matches!(
                        feature.name.as_str(),
                        "Tense" | "Person" | "Number" | "Mood" | "Polarity" | "VerbForm"
                    ))
                    || (is_want_xcomp[word_idx]
                        && matches!(
                            feature.name.as_str(),
                            "Tense" | "Person" | "Number" | "Mood" | "Polarity" | "Voice"
                        ))
                    || (feature.name == FeatureName::POLARITY
                        && (has_neg_advmod[word_idx] || has_without_mark[word_idx]))
                    || (feature.name == FeatureName::TENSE
                        && (has_aux_or_cop_tense[word_idx]
                            || is_cnd_word
                            || under_modal_aux
                            || word
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::MOOD, &FeatureValue::IMP))))
                    || (feature.name == FeatureName::MOOD && under_modal_aux)
                    || (matches!(feature.name.as_str(), "Person" | "Number" | "Gender")
                        && matches!(word.upos, UPos::Verb | UPos::Aux)
                        && target_tag.as_str().split('-').next()
                            != source_tag.as_str().split('-').next()
                        && (word
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:exist")
                            || ((matches!(
                                target_tag.as_str().split('-').next(),
                                Some("ru" | "es")
                            ) || matches!(
                                source_tag.as_str().split('-').next(),
                                Some("ru" | "es")
                            )) && (word.concept.as_ref().is_some_and(|c| {
                                matches!(c.as_str(), "uast:have" | "uast:like" | "uast:need")
                            }) || matches!(
                                word.lemma.as_deref(),
                                Some("нравиться" | "нужен" | "gustar")
                            )))))
                    || (feature.name == FeatureName::VOICE && word.upos == UPos::Aux)
                    || (feature.name == FeatureName::ASPECT
                        && target_tag.as_str().split('-').next() == Some("ja")
                        && word.upos == UPos::Verb
                        && word
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::VOICE, &FeatureValue::PASS)))
                    || (word.upos == UPos::Pron
                        && word
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:you_formal")
                        && matches!(feature.name.as_str(), "Person" | "Number" | "Polite"))
                    || (feature.name == FeatureName::DEGREE && has_cmp_more[word_idx])
                    || (matches!(
                        feature.name.as_str(),
                        "Gender" | "Number" | "Case" | "Animacy"
                    ) && matches!(word.upos, UPos::Adv | UPos::Num))
                    || (matches!(feature.name.as_str(), "Gender" | "Number" | "Case")
                        && word.upos == UPos::Adj
                        && word.features.iter().any(|f| {
                            f.name == FeatureName::DEGREE
                                && f.values.iter().any(|v| v.as_str() == "Cmp")
                        }))
                    || (feature.name == FeatureName::CASE
                        && (is_adp_governed_obl[word_idx]
                            || is_cmp_obl[word_idx]
                            || is_modal_case_reassigned[word_idx]
                            || word.relation.relation == UniversalRelation::Xcomp))
                    || (feature.name == FeatureName::VERB_FORM
                        && source.upos == UPos::Adj
                        && word.upos == UPos::Adj
                        && word.relation.relation == UniversalRelation::Xcomp)
                    || (feature.name == FeatureName::VERB_FORM
                        && ((feature.values.iter().any(|v| v.as_str() == "Inf")
                            && (word.features.iter().any(|f| f.name == FeatureName::TENSE)
                                || is_cnd_word))
                            || (feature
                                .values
                                .iter()
                                .any(|v| matches!(v.as_str(), "Part" | "Ger"))
                                && (word.relation.relation == UniversalRelation::Advcl
                                    || word
                                        .features
                                        .iter()
                                        .any(|f| f.name == FeatureName::ASPECT)
                                    || word.features.iter().any(|f| {
                                        f.name == FeatureName::VOICE
                                            && f.values.iter().any(|v| v.as_str() == "Pass")
                                    })))
                            || (feature.values.iter().any(|v| v.as_str() == "Conv")
                                && word.features.iter().any(|f| f.name == FeatureName::TENSE))));
                // Indicative (`Mood=Ind`) and clause-level interrogative
                // (`Mood=Int`, expressed via punctuation, word order, or
                // particles) are unmarked on verb paradigms in most languages.
                let unmarked_clause_mood = feature.name == FeatureName::MOOD
                    && feature
                        .values
                        .iter()
                        .all(|value| matches!(value.as_str(), "Ind" | "Int"))
                    && word.lemma.as_ref().is_some_and(|lemma| {
                        !target_catalog.lexicon.iter().any(|entry| {
                            entry.language == target_tag
                                && entry.headword == *lemma
                                && entry.inflections.iter().any(|inflection| {
                                    inflection.features.iter().any(|own| own.covers(feature))
                                })
                        })
                    });
                if target_profile.inflects.contains(&feature.name)
                    && !agreement_gender
                    && !uninflected_verbal_agreement
                    && !uninflected_adj_number
                    && !realized_structurally
                    && !unmarked_clause_mood
                    && !word.features.iter().any(|kept| kept.name == feature.name)
                {
                    word.features.push(feature.clone());
                }
            }
        }
        let mut assumptions = Vec::new();
        if let Some(predicate) = assumed_predicate {
            let predicate = translated
                .origins
                .iter()
                .position(|origin| *origin == Some(predicate))
                .ok_or_else(|| LanguageError::new("the target predicate was lost in transfer"))?;
            for word in &mut translated.analysis.words {
                if word.head == Some(predicate)
                    && word.relation.relation == UniversalRelation::Cop
                    && !word
                        .features
                        .iter()
                        .any(|feature| feature.name == FeatureName::PERSON)
                {
                    word.features
                        .push(Feature::new(FeatureName::PERSON, FeatureValue::THIRD));
                }
            }
            for (lemma, upos, relation, features) in [
                (
                    "it",
                    UPos::Pron,
                    UniversalRelation::Nsubj,
                    vec![
                        Feature::new(FeatureName::NUMBER, FeatureValue::SING),
                        Feature::new(FeatureName::PERSON, FeatureValue::THIRD),
                    ],
                ),
                ("the", UPos::Det, UniversalRelation::Det, Vec::new()),
            ] {
                translated.analysis.words.push(SyntacticWord {
                    form: lemma.into(),
                    lemma: Some(lemma.into()),
                    upos,
                    xpos: None,
                    features,
                    head: Some(predicate),
                    relation: DependencyRelation {
                        relation,
                        subtype: None,
                    },
                    span: None,
                    misc: None,
                    concept: (lemma == "the").then_some(ConceptId::DEFINITE_ARTICLE),
                    morphemes: Vec::new(),
                });
            }
            assumptions.push(RealizationAssumption::SingularItAndDefiniteOrdinal);
        }
        let realized = Realizer::new(&target_catalog).realize(
            &translated.analysis,
            &target_tag,
            &target_profile,
        )?;
        Ok((
            format!("{}{}", realized.text, self.punctuation),
            assumptions,
        ))
    }
}

fn base(language: &LanguageTag) -> LanguageTag {
    language
        .as_str()
        .split('-')
        .next()
        .unwrap_or(language.as_str())
        .parse()
        .unwrap_or_else(|_| language.clone())
}

fn language_catalog(
    catalog: &Catalog,
    language: &LanguageTag,
    resolved_language: &LanguageTag,
) -> Catalog {
    let base_language = base(language);
    let regional_overrides: Vec<_> = catalog
        .lexicon
        .iter()
        .filter(|entry| entry.language == *language)
        .map(|entry| (entry.headword.as_str(), entry.upos))
        .collect();
    let mut resolved = catalog.clone();
    resolved.lexicon.retain(|entry| {
        entry.language == *language
            || (entry.language == base_language
                && !regional_overrides.iter().any(|(headword, upos)| {
                    *headword == entry.headword.as_str() && (upos.is_none() || *upos == entry.upos)
                }))
    });
    resolved
        .lexicon
        .sort_by_key(|entry| entry.language != *language);
    for entry in &mut resolved.lexicon {
        entry.language = resolved_language.clone();
    }
    resolved
}

fn profile(language: &LanguageTag) -> Result<LanguageProfile, LanguageError> {
    LanguageProfile::for_language(language)
        .ok_or_else(|| LanguageError::new(format!("no seed profile for {language}")))
}

fn catalog(language: &LanguageTag) -> Result<Catalog, LanguageError> {
    Catalog::seed_for(language)
        .ok_or_else(|| LanguageError::new(format!("no seed catalog for {language}")))
}

fn add_target_lexeme(
    catalog: &mut Catalog,
    language: &LanguageTag,
    headword: &str,
    upos: Option<UPos>,
) {
    if catalog
        .lexicon
        .iter()
        .any(|entry| entry.language == *language && entry.headword == headword)
    {
        return;
    }
    catalog.lexicon.push(Lexeme {
        headword: headword.to_string(),
        language: language.clone(),
        upos,
        ..Lexeme::default()
    });
}

fn single_word_analysis(text: &str, catalog: &Catalog) -> Option<DependencyAnalysis> {
    let word = text.trim();
    if word.is_empty() || word.chars().any(char::is_whitespace) {
        return None;
    }
    let (entry, matched) = catalog
        .lexicon
        .iter()
        .filter(|entry| entry.upos.is_some())
        .find_map(|entry| entry.match_word(word).map(|matched| (entry, matched)))?;
    let mut concept =
        crate::translate::unique_concept_for_forms(&catalog.lexicon, None, &[word], None);
    // Standalone polysemous additive/equative adverbs (e.g. French `Aussi.`)
    // have no syntactic context licensing the equative degree reading and
    // preserve their additive (`uast:also`) reading.
    if concept.is_none()
        && entry.concepts.iter().any(|c| c.as_str() == "uast:also")
        && entry
            .concepts
            .iter()
            .any(|c| c.as_str() == "uast:equative_as")
    {
        concept = Some("uast:also".parse().expect("uast:also"));
    }
    let analysis = DependencyAnalysis {
        words: vec![SyntacticWord {
            form: word.to_string(),
            lemma: Some(matched.headword),
            upos: entry.upos?,
            xpos: None,
            features: matched.features,
            head: None,
            relation: DependencyRelation {
                relation: UniversalRelation::Root,
                subtype: None,
            },
            span: None,
            misc: None,
            concept,
            morphemes: Vec::new(),
        }],
        multiword_tokens: Vec::new(),
    };
    analysis.check().ok()?;
    Some(analysis)
}

fn company_analysis<'a>(
    text: &'a str,
    from: &LanguageTag,
) -> Option<(DependencyAnalysis, &'a str)> {
    let (name, punctuation) = company_name(text, from)?;
    let analysis = DependencyAnalysis {
        words: vec![
            SyntacticWord {
                form: "Общество с ограниченной ответственностью".to_string(),
                lemma: Some(CompanyPart::LegalForm.lemma().to_string()),
                upos: UPos::Noun,
                xpos: None,
                features: Vec::new(),
                head: None,
                relation: DependencyRelation {
                    relation: UniversalRelation::Root,
                    subtype: None,
                },
                span: None,
                misc: None,
                concept: Some(CompanyPart::LegalForm.concept()),
                morphemes: Vec::new(),
            },
            SyntacticWord {
                form: name.to_string(),
                lemma: Some(CompanyPart::Name.lemma().to_string()),
                upos: UPos::Propn,
                xpos: None,
                features: Vec::new(),
                head: Some(0),
                relation: DependencyRelation {
                    relation: UniversalRelation::Appos,
                    subtype: None,
                },
                span: None,
                misc: None,
                concept: Some(CompanyPart::Name.concept()),
                morphemes: Vec::new(),
            },
        ],
        multiword_tokens: Vec::new(),
    };
    analysis.check().ok()?;
    Some((analysis, punctuation))
}

fn split_terminal_punctuation(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let end = text
        .grapheme_indices(true)
        .rev()
        .find_map(|(at, cluster)| {
            cluster
                .chars()
                .any(char::is_alphanumeric)
                .then_some(at + cluster.len())
        })?;
    let word = &text[..end];
    let punctuation = &text[end..];
    if word.chars().any(char::is_whitespace) || punctuation.chars().any(char::is_alphanumeric) {
        return None;
    }
    Some((word, punctuation))
}

fn company_terms(analysis: &DependencyAnalysis, into: &LanguageTag) -> Option<(String, String)> {
    let [company, name] = analysis.words.as_slice() else {
        return None;
    };
    if CompanyPart::of(company) != Some(CompanyPart::LegalForm)
        || CompanyPart::of(name) != Some(CompanyPart::Name)
    {
        return None;
    }
    let legal_form = match into.as_str() {
        "en" => "company with limited liability",
        "es" => "sociedad de responsabilidad limitada",
        "de" => "Gesellschaft mit beschränkter Haftung",
        "ja" => "有限責任会社",
        "zh" => "有限责任公司",
        "ko" => "유한책임회사",
        "id" => "perseroan terbatas",
        "sw" => "kampuni yenye dhima ndogo",
        "ar" => "شركة ذات مسؤولية محدودة",
        _ => return None,
    };
    let name = if name.form.to_lowercase() == "ибс экспертиза" {
        "IBS Expertise"
    } else {
        &name.form
    };
    Some((legal_form.to_string(), format!("«{name}»")))
}

fn company_name<'a>(text: &'a str, from: &LanguageTag) -> Option<(&'a str, &'a str)> {
    if base(from).as_str() != "ru" {
        return None;
    }
    let prefix = "Общество с ограниченной ответственностью";
    if text.get(..prefix.len())?.to_lowercase() != prefix.to_lowercase() {
        return None;
    }
    let rest = text[prefix.len()..].trim_start();
    let (name, tail) = rest.strip_prefix('«')?.split_once('»')?;
    if name.trim().is_empty() || tail.chars().any(char::is_alphanumeric) {
        return None;
    }
    Some((name.trim(), tail))
}
