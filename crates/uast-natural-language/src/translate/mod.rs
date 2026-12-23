use uast_core::{
    ConceptId, DependencyAnalysis, DependencyRelation, Feature, FeatureName, FeatureValue,
    LanguageError, LanguageTag, Loss, SyntacticWord, Translation, UPos, UniversalRelation,
};

mod expression;
mod phrase;

use crate::{ArticleSystem, CaseMarking, LanguageProfile, Number, Realizer};
use expression::Expression;
use phrase::Phrase;

type HopOutcome = (DependencyAnalysis, Vec<Option<usize>>, Vec<uast_core::Loss>);

/// Whether `lang_base`'s `Polarity=Neg` inflections are dependent connegatives
/// (or bipartite/clitic negative verb forms) that still require an explicit
/// separate negator word alongside the inflected form.
fn needs_separate_negator_with_connegative(lang_base: &str) -> bool {
    matches!(
        lang_base,
        "fi" | "et"
            | "krl"
            | "vep"
            | "liv"
            | "izh"
            | "vot"
            | "olo"
            | "lud"
            | "yrk"
            | "evn"
            | "nio"
            | "eve"
            | "se"
            | "smn"
            | "sma"
            | "smj"
            | "sms"
            | "br"
            | "gd"
            | "gv"
    )
}

/// Translation as this crate can do it: a tree in one language becomes a tree
/// in another, and every hop is a tree.
///
/// The model's part is the words -- what a lemma is in another language -- and
/// it is given here as a phrase table, which is all a demonstration needs. The
/// pipeline's part is the rest, and it is the rest that used to be a `String`:
///
/// - **Read**: the source is a [`DependencyAnalysis`], not text, so what
///   crosses a hop is a structure -- morphemes, features, relations -- and not
///   a joining of words;
/// - **Transfer**: each word's lemma is replaced by its target lemma, and what
///   the target does differently is said on the word: a number's spelling is
///   the target's, because a number's value crosses and its spelling does not;
/// - **Order**: the target's [`LanguageProfile`] puts the words where the
///   target speaks them, which is the [`Realizer`]'s first step.
///
/// A hop is [`translate`](Self::translate); a chain is two hops, and the
/// second reads what the first wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translator {
    phrases: Vec<(LanguageTag, LanguageTag, Phrase)>,
    /// One-sided language-to-concept bindings so each language maps once to
    /// the shared semantic layer (`O(N)`) rather than pairwise (`O(N^2)`).
    expressions: Vec<(LanguageTag, Expression)>,
    profiles: Vec<(LanguageTag, LanguageProfile)>,
    /// The lexicon the target can draw on, when a caller gave one. It says
    /// which forms exist, as the profile says which forms can be made: a
    /// language with no productive rule for a plural may still list one.
    lexicon: Vec<uast_core::Lexeme>,
    /// Optional source lexicon used to lift source lemmas without an attached
    /// [`ConceptId`] to their unambiguous concept.
    source_lexicon: Vec<uast_core::Lexeme>,
    /// Optional precedence tier per entry in [`Self::lexicon`] (`0` = highest
    /// precedence, e.g. explicit `--pack`, larger values = lower-priority
    /// auto-discovered or built-in tiers).
    target_lexeme_tiers: Vec<u16>,
}

impl Translator {
    /// No words and no profiles yet.
    pub fn new() -> Self {
        Self {
            phrases: Vec::new(),
            expressions: Vec::new(),
            profiles: Vec::new(),
            lexicon: Vec::new(),
            source_lexicon: Vec::new(),
            target_lexeme_tiers: Vec::new(),
        }
    }

    /// Associates a precedence tier with each entry in [`Self::lexicon`].
    /// Lower tier numbers outrank higher tier numbers when choosing among
    /// equally viable lexical expressions for a concept.
    pub(crate) fn with_target_lexeme_tiers(mut self, tiers: Vec<u16>) -> Self {
        self.target_lexeme_tiers = tiers;
        self
    }

    /// The lexicon the translations can draw on.
    ///
    /// A profile says which forms a language can *make*; a lexicon says which
    /// forms it *has*. Swahili has no productive noun-class rule and can still
    /// list a plural, so a hop that only asked the profile would lose a plural
    /// the target could have written. With the lexicon given, a feature the
    /// target's own entry records crosses and is not reported lost.
    pub fn with_lexicon(mut self, catalog: &crate::Catalog) -> Self {
        self.lexicon = catalog.lexicon.clone();
        self
    }

    /// The source lexicon used to lift source words lacking an attached
    /// [`ConceptId`] (such as trees read from CoNLL-U) to their unambiguous
    /// semantic concept.
    pub fn with_source_lexicon(mut self, catalog: &crate::Catalog) -> Self {
        self.source_lexicon = catalog.lexicon.clone();
        self
    }

    /// Registers `lemma` as `language`'s lexical expression of `concept`.
    ///
    /// Because each language binds to shared [`ConceptId`] values independently,
    /// adding a language does not require pairwise tables against every other
    /// language.
    pub fn express(mut self, language: &LanguageTag, concept: ConceptId, lemma: &str) -> Self {
        self.expressions.push((
            language.clone(),
            Expression {
                concept,
                lemma: lemma.to_string(),
                upos: None,
                features: Vec::new(),
            },
        ));
        self
    }

    /// The same, specifying the target part of speech and grammatical features
    /// when realizing `concept` in `language` changes word class (such as a
    /// copula that is an auxiliary in one language and a verb in another).
    pub fn express_with(
        self,
        language: &LanguageTag,
        concept: ConceptId,
        lemma: &str,
        upos: UPos,
        features: &[&str],
    ) -> Self {
        let mut expressed = self.express(language, concept, lemma);
        if let Some((_, expression)) = expressed.expressions.last_mut() {
            expression.upos = Some(upos);
            expression.features.extend(
                features
                    .iter()
                    .map(|feature| feature.parse().expect("a UD feature")),
            );
        }
        expressed
    }

    /// The phrase table says `from` is `to` when crossing from `source` into
    /// `target`, as the lemmas a lexicon keys both on.
    pub fn say(mut self, source: &LanguageTag, target: &LanguageTag, from: &str, to: &str) -> Self {
        self.phrases.push((
            source.clone(),
            target.clone(),
            Phrase {
                from: from.to_string(),
                to: to.to_string(),
                upos: None,
                features: Vec::new(),
            },
        ));
        self
    }

    /// The same, for a word whose class changes in the target -- a copula
    /// that is an auxiliary in one language and a verb in another.
    pub fn say_with(
        self,
        source: &LanguageTag,
        target: &LanguageTag,
        from: &str,
        to: &str,
        upos: UPos,
        features: &[&str],
    ) -> Self {
        let mut said = self.say(source, target, from, to);
        if let Some((_, _, phrase)) = said.phrases.last_mut() {
            phrase.upos = Some(upos);
            phrase.features.extend(
                features
                    .iter()
                    .map(|feature| feature.parse().expect("a UD feature")),
            );
        }
        said
    }

    /// `language`'s words are placed and marked as `profile` says.
    pub fn in_profile(mut self, language: &LanguageTag, profile: LanguageProfile) -> Self {
        self.profiles.push((language.clone(), profile));
        self
    }

    /// The profile `language` is written by, when this translator was told it.
    pub fn profile(&self, language: &LanguageTag) -> Option<&LanguageProfile> {
        self.profiles
            .iter()
            .find(|(tag, _)| tag.is_compatible_with(language))
            .map(|(_, profile)| profile)
    }

    /// The phrase this translator says `lemma` is, hopping `from` into `to`.
    ///
    /// **A word that fits a definition is not necessarily the word a speaker
    /// would use.** Spanish `casa` is a house, and English `premises` is a
    /// building that a house can be described as -- the definition admits both,
    /// and only usage separates them. A phrase table filled in by a model is
    /// full of such entries, and reading the table in order hands back whichever
    /// was written first: the obscure word, because it was as good a fit as the
    /// common one. So when several entries say the same source lemma, the one
    /// whose **target** lemma the target lexicon has seen most often wins. The
    /// count is evidence of what the target actually writes; picking on it is
    /// how the translator reaches for the common word instead of the merely
    /// admissible one.
    ///
    /// The frequency is the entry's own count of occurrences, not a
    /// probability. An unseen word counts `0`, which is *no evidence* and not
    /// *impossible*: it still beats having nothing to say, so a single entry is
    /// chosen however rare it is, and a candidate nobody counted ties with every
    /// other uncounted candidate.
    ///
    /// Ties break by the table's own order -- the earlier entry wins -- so the
    /// same table and the same lexicon always give the same translation, and two
    /// words the lexicon cannot separate are chosen as they were before
    /// frequencies were looked at.
    fn choose<'a>(
        &'a self,
        from: &LanguageTag,
        to: &LanguageTag,
        lemma: &str,
        features: &[uast_core::Feature],
        lexicon: &[uast_core::Lexeme],
    ) -> Option<&'a (LanguageTag, LanguageTag, Phrase)> {
        // `max_by_key` keeps the *last* of equal keys, which would let a later
        // entry win a tie; asking for the maximum over a reversed index keeps
        // the first instead, without a second pass.
        self.phrases
            .iter()
            .enumerate()
            .filter(|(_, (s, t, phrase))| {
                s.is_compatible_with(from) && t.is_compatible_with(to) && phrase.from == lemma
            })
            .max_by_key(|(index, (_, _table_tag, phrase))| {
                // A mapping that cannot express what the source word asks for is
                // no use however common it is: `saw` needs a past form, and a
                // frequent lemma with only a present one ends the translation
                // even when another mapping has the form. So writability comes
                // first, and frequency ranks only among the candidates that
                // could actually be written.
                //
                // The frequency is read under the tag actually asked for, not
                // the phrase's own: a generic `en` entry serving an `en-GB`
                // request must be judged by how often British English writes the
                // word, or a regional count never enters and order decides.
                let writes_it = self.profile(to).is_none_or(|profile| {
                    let says = Says {
                        lexicon,
                        profile,
                        language: to,
                        lemma: &phrase.to,
                        upos: phrase.upos,
                        concept: None,
                        entry: None,
                    };
                    // Every feature the source word carries must survive. A
                    // mapping that drops one -- a past tense it has no form for
                    // -- would write the wrong word, so it is not a candidate
                    // while another mapping can say it.
                    features.is_empty() || says.writeable(features).len() == features.len()
                });
                (
                    writes_it,
                    frequent(lexicon, to, &phrase.to),
                    std::cmp::Reverse(*index),
                )
            })
            .map(|(_, entry)| entry)
    }

    /// Lifts a source lemma without an attached concept to all compatible
    /// [`ConceptId`]s in source expressions and `source_lexicon`.
    ///
    /// Returns an empty list if any matching source entry is unannotated, so
    /// unknown senses are never falsely equated with an annotated target.
    fn source_concepts(
        &self,
        from: &LanguageTag,
        lemma: &str,
        upos: UPos,
        relation: UniversalRelation,
    ) -> Vec<ConceptId> {
        let mut exact: Vec<ConceptId> = Vec::new();
        let mut compatible: Vec<ConceptId> = Vec::new();
        let mut exact_unannotated = false;
        let mut compatible_unannotated = false;
        let mut record = |concept: &ConceptId, entry_upos: Option<UPos>| {
            if !upos_compatible(upos, relation, concept, entry_upos) {
                return;
            }
            if entry_upos == Some(upos) {
                if !exact.contains(concept) {
                    exact.push(concept.clone());
                }
            } else if !compatible.contains(concept) {
                compatible.push(concept.clone());
            }
        };
        for (language, expression) in &self.expressions {
            if language.is_compatible_with(from) && expression.lemma == lemma {
                record(&expression.concept, expression.upos);
            }
        }
        for entry in &self.source_lexicon {
            if entry.language.is_compatible_with(from) && entry.headword == lemma {
                if entry.concepts.is_empty() {
                    if entry.upos == Some(upos) {
                        exact_unannotated = true;
                    } else if entry.upos.is_none() {
                        compatible_unannotated = true;
                    }
                    continue;
                }
                for concept in &entry.concepts {
                    record(concept, entry.upos);
                }
            }
        }
        if !exact.is_empty() {
            if exact_unannotated {
                return Vec::new();
            }
            return exact;
        }
        if compatible_unannotated {
            return Vec::new();
        }
        compatible
    }

    /// Lifts a source lemma without an attached concept to its unambiguous
    /// [`ConceptId`], using source expressions and `source_lexicon`.
    ///
    /// Multiple distinct concepts mean polysemy and return `None` rather than
    /// guessing a sense.
    fn source_concept(
        &self,
        from: &LanguageTag,
        lemma: &str,
        upos: UPos,
        relation: UniversalRelation,
    ) -> Option<ConceptId> {
        match self.source_concepts(from, lemma, upos, relation).as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        }
    }

    /// Finds a unique target lexical expression that carries the exact same
    /// polysemous sense set as an unresolved source word (for example English
    /// `while`, German `während`, and Esperanto `dum`, which all share
    /// `{uast:while, uast:whereas}`), so ambiguity is preserved across targets
    /// that share it while single-sense targets (like temporal-only Russian
    /// `пока` or Spanish `mientras`) still refuse.
    fn choose_shared_polysemy(
        &self,
        to: &LanguageTag,
        concepts: &[ConceptId],
        upos: UPos,
        target: &LanguageProfile,
        lexicon: &[uast_core::Lexeme],
    ) -> Option<Expression> {
        if concepts.len() < 2 {
            return None;
        }
        // Adpositions in case-marking targets can distinguish senses via object
        // case (e.g. German `in` + Dat vs Acc for `in`/`into`), so never equate
        // polysemous adpositions without disambiguating their sense.
        if upos == UPos::Adp && !matches!(target.case_marking, CaseMarking::None) {
            return None;
        }
        let mut matched: Option<String> = None;
        for entry in lexicon {
            if !entry.language.is_compatible_with(to) || entry.upos != Some(upos) {
                continue;
            }
            let same_set = entry.concepts.len() == concepts.len()
                && concepts.iter().all(|c| entry.concepts.contains(c))
                && entry.concepts.iter().all(|c| concepts.contains(c));
            if !same_set {
                continue;
            }
            match &matched {
                Some(existing) if existing != &entry.headword => return None,
                None => matched = Some(entry.headword.clone()),
                _ => {}
            }
        }
        let lemma = matched?;
        // Concept-free realization looks up target entries by `(language, lemma,
        // upos)`: refuse when an unrelated same-POS homograph shares `lemma` so
        // realization cannot silently select the wrong gender or inflections.
        let has_unrelated_homograph = lexicon.iter().any(|entry| {
            entry.language.is_compatible_with(to)
                && entry.upos == Some(upos)
                && entry.headword == lemma
                && !(entry.concepts.len() == concepts.len()
                    && concepts.iter().all(|c| entry.concepts.contains(c))
                    && entry.concepts.iter().all(|c| concepts.contains(c)))
        });
        if has_unrelated_homograph {
            return None;
        }
        Some(Expression {
            concept: concepts[0].clone(),
            lemma,
            upos: Some(upos),
            features: Vec::new(),
        })
    }

    /// Resolves `concept` into the best target lexical expression in `to`,
    /// consulting explicit [`Self::express`] bindings and target `lexicon`
    /// entries tagged with `concept`.
    fn choose_concept(
        &self,
        to: &LanguageTag,
        concept: &ConceptId,
        source_upos: UPos,
        relation: UniversalRelation,
        features: &[Feature],
        lexicon: &[uast_core::Lexeme],
    ) -> Option<Expression> {
        self.choose_concept_with_valency(
            to,
            concept,
            source_upos,
            relation,
            features,
            lexicon,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn choose_concept_with_valency(
        &self,
        to: &LanguageTag,
        concept: &ConceptId,
        source_upos: UPos,
        relation: UniversalRelation,
        features: &[Feature],
        lexicon: &[uast_core::Lexeme],
        preferred_valency: Option<uast_core::Valency>,
    ) -> Option<Expression> {
        let mut candidates: Vec<(bool, usize, Option<&uast_core::Lexeme>, Expression)> = Vec::new();
        for (index, (language, expression)) in self.expressions.iter().enumerate() {
            if language.is_compatible_with(to)
                && expression.concept == *concept
                && upos_compatible(source_upos, relation, concept, expression.upos)
            {
                let entry = lexicon_entry_for_word(
                    lexicon,
                    to,
                    &expression.lemma,
                    expression.upos.or(Some(source_upos)),
                    Some(concept),
                );
                candidates.push((true, index, entry, expression.clone()));
            }
        }
        let mut seen_lexicon: Vec<(&str, Option<UPos>)> = Vec::new();
        for (index, entry) in lexicon.iter().enumerate() {
            if entry.language.is_compatible_with(to)
                && entry.expresses(concept)
                && upos_compatible(source_upos, relation, concept, entry.upos)
            {
                let key = (entry.headword.as_str(), entry.upos);
                if seen_lexicon.contains(&key) {
                    continue;
                }
                seen_lexicon.push(key);
                // Score the exact entry `Realizer` will select via
                // `lexicon_entry_for_word` so ranking and realization agree.
                let resolved = lexicon_entry_for_word(
                    lexicon,
                    to,
                    &entry.headword,
                    entry.upos.or(Some(source_upos)),
                    Some(concept),
                )
                .unwrap_or(entry);
                candidates.push((
                    false,
                    index,
                    Some(resolved),
                    Expression {
                        concept: concept.clone(),
                        lemma: resolved.headword.clone(),
                        upos: resolved.upos,
                        features: Vec::new(),
                    },
                ));
            }
        }
        let mut ranked: Vec<_> = candidates
            .into_iter()
            .map(|(is_explicit, index, candidate_entry, expression)| {
                let exact_upos = expression.upos == Some(source_upos);
                let (satisfies_required, matched_required, exact_all) = match self.profile(to) {
                    None => (true, features.len(), true),
                    Some(profile) => {
                        let says = Says {
                            lexicon,
                            profile,
                            language: to,
                            lemma: &expression.lemma,
                            upos: expression.upos.or(Some(source_upos)),
                            concept: Some(concept),
                            entry: candidate_entry,
                        };
                        // Rank against features the target actually requires:
                        // skip features the target never grammaticalises and
                        // exclude source-specific nominal gender (target nouns
                        // carry their own lexical gender).
                        let mut required: Vec<Feature> = features
                            .iter()
                            .filter(|feature| {
                                let nominal_gender = (feature.name == FeatureName::GENDER
                                    || feature.name == FeatureName::NOUN_CLASS)
                                    && (matches!(source_upos, UPos::Noun | UPos::Adj | UPos::Det)
                                        || (source_upos == UPos::Pron
                                            && features.iter().any(|f| {
                                                f.name == FeatureName::PRON_TYPE
                                                    && f.values.iter().any(|v| {
                                                        matches!(
                                                            v.as_str(),
                                                            "Rel" | "Int" | "Ind" | "Tot" | "Neg"
                                                        )
                                                    })
                                            })));
                                !nominal_gender
                                    && (profile.inflects.contains(&feature.name)
                                        || order_uses(profile, feature)
                                        || feature.name == FeatureName::NUM_TYPE)
                            })
                            .cloned()
                            .collect();
                        for extra in &expression.features {
                            if !required.iter().any(|own| own.name == extra.name) {
                                required.push(extra.clone());
                            }
                        }
                        let matched_required = says.writeable(&required).len();
                        let satisfies_required =
                            required.is_empty() || matched_required == required.len();
                        let exact_all =
                            features.is_empty() || says.writeable(features).len() == features.len();
                        (satisfies_required, matched_required, exact_all)
                    }
                };
                let tier = if is_explicit {
                    0
                } else {
                    self.target_lexeme_tiers.get(index).copied().unwrap_or(0)
                };
                let freq = candidate_entry.map_or_else(
                    || frequent(lexicon, to, &expression.lemma),
                    |entry| entry.frequency,
                );
                let valency_match = match preferred_valency {
                    Some(req) => candidate_entry.is_some_and(|entry| entry.valency == req),
                    None => true,
                };
                let rank = (
                    satisfies_required,
                    valency_match,
                    matched_required,
                    is_explicit,
                    exact_upos,
                    exact_all,
                    std::cmp::Reverse(tier),
                    freq,
                );
                (rank, std::cmp::Reverse(index), expression)
            })
            .collect();
        let best_rank = ranked.iter().map(|(rank, _, _)| *rank).max()?;
        // Never break a tie by dictionary index between competing pronoun
        // lemmas (for example French masculine `il`/`le` vs. feminine
        // `elle`/`la` when translating gender-neutral English `it`).
        if source_upos == UPos::Pron {
            let mut tied_lemmas: Vec<&str> = ranked
                .iter()
                .filter(|(rank, _, _)| *rank == best_rank)
                .map(|(_, _, expr)| expr.lemma.as_str())
                .collect();
            tied_lemmas.sort_unstable();
            tied_lemmas.dedup();
            if tied_lemmas.len() > 1 {
                return None;
            }
        }
        ranked.sort_by(|(r1, i1, _), (r2, i2, _)| r1.cmp(r2).then_with(|| i1.cmp(i2)));
        ranked.pop().map(|(_, _, expression)| expression)
    }
}

impl Default for Translator {
    fn default() -> Self {
        Self::new()
    }
}

impl Translator {
    /// `source`, a tree in `from`, as a tree in `to`.
    ///
    /// Every word the table lists changes its lemma, and takes the class and
    /// features the table gives it; every word the table does not list keeps
    /// the lemma it had, because a word whose meaning the table does not know
    /// is not a word to invent a meaning for. A number changes its spelling and
    /// not its value: `3775.56` is `3775,56` in Spanish, and the same value
    /// again in English. Every word stays in the tree.
    ///
    /// **A feature the target does not grammaticalise is lost**, and that is the
    /// right answer rather than a failure: Japanese marks no gender and no
    /// number on any word, so a chain Spanish into Japanese into French cannot
    /// carry them, and the middle hop spends them. This method returns the tree
    /// alone; [`translate_recorded`](Self::translate_recorded) also returns what
    /// was lost, so a caller can report it and a later hop does not believe the
    /// feature survived.
    ///
    /// Fails when the source is not a tree, and when no profile was given for
    /// `from` or for `to`. The target's profile says where a word stands, how it
    /// is written and what it grammaticalises; the source's says how its numbers
    /// were spelled, so without it the hop could read Spanish `12,50` as `1250`.
    /// Both languages must be named, even when the text holds no number, because
    /// a hop that guesses is not a hop that keeps the value. A hop between
    /// compatible tags -- `es` into `es-ES` -- returns the source unchanged and
    /// needs no profile at all.
    pub fn translate(
        &self,
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        self.hop(source, from, to).map(|(analysis, _, _)| analysis)
    }

    /// The hop itself: the tree, its word origins, and what the target could not say.
    fn hop(
        &self,
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
    ) -> Result<HopOutcome, LanguageError> {
        self.hop_with(source, from, to, &self.lexicon)
    }

    fn hop_with(
        &self,
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
        lexicon: &[uast_core::Lexeme],
    ) -> Result<HopOutcome, LanguageError> {
        let (outcome, _) = self.hop_with_overrides(source, from, to, lexicon)?;
        Ok(outcome)
    }

    /// The same, also returning the set of source word indices where an
    /// explicit `say` phrase override was applied.
    fn hop_with_overrides(
        &self,
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
        lexicon: &[uast_core::Lexeme],
    ) -> Result<(HopOutcome, std::collections::HashSet<usize>), LanguageError> {
        // A hop between compatible tags -- `es` into `es-ES` -- changes
        // nothing, so it needs neither profile. It is still a hop, so what it
        // returns must still be a tree.
        if from.is_compatible_with(to) {
            source.check()?;
            let origins = (0..source.words.len()).map(Some).collect();
            return Ok((
                (source.clone(), origins, Vec::new()),
                std::collections::HashSet::new(),
            ));
        }
        let target = self.profile(to).ok_or_else(|| {
            LanguageError::new(format!(
                "no profile was given for {to}, so its words have nowhere to stand"
            ))
        })?;
        // Where the source spelled its numbers, and which of its features were
        // its agreement's rather than the word's. Reading a source with no
        // profile means guessing at its fraction, and a guess is not a
        // translation -- Spanish `12,50` read as English is `1250` -- so the
        // hop names what it cannot read rather than changing a value.
        let source_profile = self.profile(from).ok_or_else(|| {
            LanguageError::new(format!(
                "no profile was given for {from}, so its numbers and words cannot be read"
            ))
        })?;
        let source_numbers = source_profile.numbers;
        source.check()?;

        let mut out = source.clone();
        let from_base = from.as_str().split('-').next().unwrap_or("");
        let to_base = to.as_str().split('-').next().unwrap_or("");
        let not_concept: ConceptId = "uast:not".parse().expect("uast:not");
        let not_pre_concept: ConceptId = "uast:not_pre".parse().expect("uast:not_pre");
        let personal_a_concept: ConceptId = "uast:personal_a".parse().expect("uast:personal_a");
        let dat_a_concept: ConceptId = "uast:dat_a".parse().expect("uast:dat_a");
        let dat_clitic_concept: ConceptId = "uast:dat_clitic".parse().expect("uast:dat_clitic");
        let direct_obj_marker_concept: ConceptId = "uast:direct_object_marker"
            .parse()
            .expect("uast:direct_object_marker");
        let by_agent_concept: ConceptId = "uast:by_agent".parse().expect("uast:by_agent");
        let loc_copula_concept: ConceptId = "uast:loc_copula".parse().expect("uast:loc_copula");
        let pass_aux_concept: ConceptId = "uast:pass_aux".parse().expect("uast:pass_aux");
        let have_aux_concept: ConceptId = "uast:have_aux".parse().expect("uast:have_aux");
        let voice_pass_feature: Feature = "Voice=Pass".parse().expect("Voice=Pass");
        let aspect_perf_feature: Feature = "Aspect=Perf".parse().expect("Aspect=Perf");
        let sup_feature: Feature = "Degree=Sup".parse().expect("Degree=Sup");
        let most_concept: ConceptId = "uast:most".parse().expect("uast:most");
        let do_aux_concept: ConceptId = "uast:do_aux".parse().expect("uast:do_aux");
        let can_modal_concept: ConceptId = "uast:can_modal".parse().expect("uast:can_modal");
        let will_aux_concept: ConceptId = "uast:will_aux".parse().expect("uast:will_aux");
        let would_aux_concept: ConceptId = "uast:would_aux".parse().expect("uast:would_aux");
        let cnd_part_concept: ConceptId = "uast:cnd_part".parse().expect("uast:cnd_part");
        let cnd_feature: Feature = "Mood=Cnd".parse().expect("Mood=Cnd");
        let indef_article_concept: ConceptId = "uast:indefinite_article"
            .parse()
            .expect("uast:indefinite_article");
        let q_particle_concept: ConceptId = "uast:q_particle".parse().expect("uast:q_particle");
        let if_concept: ConceptId = "uast:if".parse().expect("uast:if");
        let after_concept: ConceptId = "uast:after".parse().expect("uast:after");
        let without_concept: ConceptId = "uast:without".parse().expect("uast:without");
        let neg_feature: Feature = "Polarity=Neg".parse().expect("Polarity=Neg");
        let clitic_feature: Feature = "Clitic=Yes".parse().expect("Clitic=Yes");
        let int_feature: Feature = "Mood=Int".parse().expect("Mood=Int");
        let pot_feature: Feature = "Mood=Pot".parse().expect("Mood=Pot");
        let des_feature: Feature = "Mood=Des".parse().expect("Mood=Des");
        let want_concept: ConceptId = "uast:want".parse().expect("uast:want");
        let cau_feature: Feature = "Voice=Cau".parse().expect("Voice=Cau");
        let cause_concept: ConceptId = "uast:cause".parse().expect("uast:cause");
        let mut drop_want_verb = std::collections::HashSet::new();
        let past_feature: Feature = "Tense=Past".parse().expect("Tense=Past");
        let fut_feature: Feature = "Tense=Fut".parse().expect("Tense=Fut");
        let pres_feature: Feature = "Tense=Pres".parse().expect("Tense=Pres");
        let part_feature: Feature = "VerbForm=Part".parse().expect("VerbForm=Part");
        let conv_feature: Feature = "VerbForm=Conv".parse().expect("VerbForm=Conv");
        let loc_exist_concept: ConceptId = "uast:loc_exist".parse().expect("uast:loc_exist");
        let exist_concept: ConceptId = "uast:exist".parse().expect("uast:exist");

        // Cross-lingual existential (`uast:exist`: `There is` / `В саду есть` /
        // `Es gibt` / `Il y a` / `Hay` / `Estas` / `庭に犬がいる`): normalize
        // Japanese theme `Nsubj` -> `Obj` when leaving Japanese, and mark
        // source expletive children (`there`, `es`, `il`, `y`) to drop when
        // crossing languages.
        let mut drop_exist_expl = std::collections::HashSet::new();
        if to_base != from_base {
            let exist_verbs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| out.words[idx].concept.as_ref() == Some(&exist_concept))
                .collect();
            for verb_idx in exist_verbs {
                for (dep_idx, dep) in out.words.iter().enumerate() {
                    if dep.head == Some(verb_idx)
                        && dep.relation.relation == UniversalRelation::Expl
                        && !(0..out.words.len()).any(|j| out.words[j].head == Some(dep_idx))
                    {
                        drop_exist_expl.insert(dep_idx);
                    }
                }
                if from_base == "ja" {
                    for dep in &mut out.words {
                        if dep.head == Some(verb_idx)
                            && dep.relation.relation == UniversalRelation::Nsubj
                        {
                            dep.relation.relation = UniversalRelation::Obj;
                        }
                    }
                }
            }
        }

        // Japanese locative existence (`犬が家にいる。`, `本が部屋にある。`) into
        // non-Japanese targets: re-root onto the `に`-marked (`uast:in`) location
        // oblique and turn `いる`/`ある` into `Cop` (`ConceptId::COPULA`) carrying
        // `Tense`/`Polarity` so Spanish `estar`, Russian zero-copula/locative,
        // German `in + Dat`, French `dans`/`ne...pas`, English `is`/`was`, and
        // Esperanto `estas` all lower through the standard locative copula path.
        if from_base == "ja" && to_base != "ja" {
            let loc_exist_verbs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| out.words[idx].concept.as_ref() == Some(&loc_exist_concept))
                .collect();
            for verb_idx in loc_exist_verbs {
                let loc_obl_idx = (0..out.words.len()).find(|&obl_idx| {
                    out.words[obl_idx].head == Some(verb_idx)
                        && out.words[obl_idx].relation.relation == UniversalRelation::Obl
                        && out.words.iter().any(|dep| {
                            dep.head == Some(obl_idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:in")
                        })
                });
                let Some(loc_idx) = loc_obl_idx else {
                    continue;
                };
                let orig_head = out.words[verb_idx].head;
                let orig_rel = out.words[verb_idx].relation.clone();
                for idx in 0..out.words.len() {
                    if idx != loc_idx && out.words[idx].head == Some(verb_idx) {
                        out.words[idx].head = Some(loc_idx);
                    }
                }
                out.words[loc_idx].head = orig_head;
                out.words[loc_idx].relation = orig_rel;
                out.words[verb_idx].head = Some(loc_idx);
                out.words[verb_idx].relation = DependencyRelation {
                    relation: UniversalRelation::Cop,
                    subtype: None,
                };
                out.words[verb_idx].upos = UPos::Aux;
                out.words[verb_idx].concept = Some(ConceptId::COPULA);
            }
        }

        // Pre-pass: detect structural cross-lingual auxiliaries/negation:
        // 1. English dummy `do`-support (`do`/`does`/`did`) heading a lexical
        //    verb transfers its tense onto the main verb and drops in
        //    non-English targets.
        // 2. Analytic negation (`not`/`no`/`nicht`/`не`) modifying a verb or
        //    i-adjective folds into Japanese inflectional `Polarity=Neg` when
        //    targeting Japanese.
        let subj_concord_concept: ConceptId =
            "uast:subj_concord".parse().expect("uast:subj_concord");
        let target_has_subj_concord = lexicon.iter().any(|lex| {
            lex.language.is_compatible_with(to) && lex.concepts.contains(&subj_concord_concept)
        });
        let mut drop_subj_concord = std::collections::HashSet::new();
        if !target_has_subj_concord {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation == UniversalRelation::Aux
                    && word.concept.as_ref() == Some(&subj_concord_concept)
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                {
                    drop_subj_concord.insert(idx);
                }
            }
        }
        let mut drop_dummy_do = std::collections::HashSet::new();
        let mut carried_from_do: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        if from_base == "en" && to_base != "en" {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation != UniversalRelation::Aux {
                    continue;
                }
                let lemma = word.lemma.as_deref().unwrap_or(&word.form);
                let is_do = word.concept.as_ref() == Some(&do_aux_concept)
                    || (word.upos == UPos::Aux && lemma == "do");
                if is_do
                    && let Some(head) = word.head
                    && out.words.get(head).is_some_and(|h| h.upos == UPos::Verb)
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                {
                    drop_dummy_do.insert(idx);
                    let subject_idx = out.words.iter().position(|dep| {
                        dep.head == Some(head)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Nsubj | UniversalRelation::Csubj
                            )
                    });
                    let is_imp_do = subject_idx.is_none()
                        && (word
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::MOOD, &FeatureValue::IMP))
                            || out.words[head]
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::MOOD, &FeatureValue::IMP)));
                    let mut carried: Vec<Feature> = if is_imp_do {
                        vec![
                            Feature::new(FeatureName::MOOD, FeatureValue::IMP),
                            Feature::new(FeatureName::PERSON, FeatureValue::SECOND),
                            Feature::new(FeatureName::NUMBER, FeatureValue::SING),
                        ]
                    } else {
                        word.features
                            .iter()
                            .filter(|f| f.name == FeatureName::TENSE)
                            .cloned()
                            .collect()
                    };
                    if !is_imp_do {
                        // Resolve Person/Number from the clause's subject rather
                        // than from ambiguous surface `do` (which matches 1st, 2nd,
                        // and plural 3rd person). Only fall back to `do`'s own
                        // features when the surface spelling unambiguously fixes
                        // them (`does` -> 3rd singular).
                        let (mut subj_person, mut subj_number) = subject_idx
                            .map(|idx| {
                                subject_agreement(&out.words, idx, from, &self.source_lexicon)
                            })
                            .unwrap_or((None, None));
                        if word.form.eq_ignore_ascii_case("does") {
                            if subj_person.is_none() {
                                subj_person =
                                    Some(Feature::new(FeatureName::PERSON, FeatureValue::THIRD));
                            }
                            if subj_number.is_none() {
                                subj_number =
                                    Some(Feature::new(FeatureName::NUMBER, FeatureValue::SING));
                            }
                        }
                        if let Some(person) = subj_person {
                            carried.push(person);
                        }
                        if let Some(number) = subj_number {
                            carried.push(number);
                        }
                    }
                    if !carried.is_empty() {
                        carried_from_do.insert(head, carried);
                    }
                }
            }
        }
        let mut drop_progressive_be = std::collections::HashSet::new();
        let mut carried_from_be: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        if (from_base == "en" && to_base != "en") || (from_base == "es" && to_base != "es") {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation != UniversalRelation::Aux {
                    continue;
                }
                let lemma = word.lemma.as_deref().unwrap_or(&word.form);
                let is_prog_aux = if from_base == "en" {
                    word.concept.as_ref() == Some(&ConceptId::COPULA)
                        || (word.upos == UPos::Aux && lemma == "be")
                } else {
                    word.concept.as_ref() == Some(&loc_copula_concept)
                        || (word.upos == UPos::Aux && lemma == "estar")
                };
                if is_prog_aux
                    && let Some(head) = word.head
                    && out.words.get(head).is_some_and(|h| {
                        h.upos == UPos::Verb
                            && h.features.iter().any(|f| {
                                f.name == FeatureName::ASPECT
                                    && f.values.iter().any(|v| v.as_str() == "Prog")
                            })
                    })
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                {
                    drop_progressive_be.insert(idx);
                    let mut carried: Vec<Feature> = word
                        .features
                        .iter()
                        .filter(|f| f.name == FeatureName::TENSE)
                        .cloned()
                        .collect();
                    let subject_idx = out.words.iter().position(|dep| {
                        dep.head == Some(head)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Nsubj | UniversalRelation::Csubj
                            )
                    });
                    let (mut subj_person, mut subj_number) = subject_idx
                        .map(|s| subject_agreement(&out.words, s, from, &self.source_lexicon))
                        .unwrap_or((None, None));
                    if from_base == "es" && subject_idx.is_none() {
                        if subj_person.is_none() {
                            subj_person = word
                                .features
                                .iter()
                                .find(|f| f.name == FeatureName::PERSON)
                                .cloned();
                        }
                        if subj_number.is_none() {
                            subj_number = word
                                .features
                                .iter()
                                .find(|f| f.name == FeatureName::NUMBER)
                                .cloned();
                        }
                    }
                    if let Some(person) = subj_person {
                        carried.push(person);
                    }
                    if let Some(number) = subj_number {
                        carried.push(number);
                    }
                    if !carried.is_empty() {
                        carried_from_be.insert(head, carried);
                    }
                }
            }
        }
        let mut drop_quotative_marks = std::collections::HashSet::new();
        let mut dropped_definite_article_heads = std::collections::HashSet::new();
        let def_feature: Feature = "Definite=Def".parse().expect("Definite=Def");
        let ind_feature: Feature = "Definite=Ind".parse().expect("Definite=Ind");
        let source_definite_noun_origins: std::collections::HashSet<usize> = source
            .words
            .iter()
            .enumerate()
            .filter_map(|(idx, word)| {
                (word.upos == UPos::Noun
                    && word.features.contains(&def_feature)
                    && !source.words.iter().any(|dep| {
                        dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Det
                    }))
                .then_some(idx)
            })
            .collect();
        let source_indefinite_noun_origins: std::collections::HashSet<usize> = source
            .words
            .iter()
            .enumerate()
            .filter_map(|(idx, word)| {
                (word.upos == UPos::Noun
                    && (word.features.contains(&ind_feature)
                        || source.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Det
                                && (dep.features.contains(&ind_feature)
                                    || dep.concept.as_ref() == Some(&indef_article_concept))
                        })))
                .then_some(idx)
            })
            .collect();
        let source_bare_indefinite_noun_origins: std::collections::HashSet<usize> = source
            .words
            .iter()
            .enumerate()
            .filter_map(|(idx, word)| {
                let is_plur = word.features.iter().any(|f| {
                    f.name == FeatureName::NUMBER && f.values.iter().any(|v| v.as_str() == "Plur")
                });
                (word.upos == UPos::Noun
                    && !is_plur
                    && word.features.contains(&ind_feature)
                    && !source.words.iter().any(|dep| {
                        dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Det
                    }))
                .then_some(idx)
            })
            .collect();
        let target_has_indef_article = lexicon.iter().any(|lex| {
            lex.language.is_compatible_with(to)
                && lex.upos == Some(UPos::Det)
                && lex.concepts.contains(&indef_article_concept)
        });
        if from_base == "ja" && target.case_marking == CaseMarking::None {
            for (idx, word) in out.words.iter().enumerate() {
                let lemma = word.lemma.as_deref().unwrap_or(&word.form);
                if word.relation.relation == UniversalRelation::Mark
                    && lemma == "と"
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                    && word.head.is_some_and(|head| {
                        out.words
                            .get(head)
                            .is_some_and(|h| h.relation.relation == UniversalRelation::Ccomp)
                            && out.words.iter().any(|dep| {
                                dep.head == Some(head)
                                    && dep.relation.relation == UniversalRelation::Punct
                                    && dep.features.iter().any(|f| f.name.as_str() == "PunctSide")
                            })
                    })
                {
                    drop_quotative_marks.insert(idx);
                }
            }
        }
        let mut drop_hindi_habitual_auxes = std::collections::HashSet::new();
        let mut carried_from_hindi_aux: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        if matches!(from_base, "hi" | "ur") && !matches!(to_base, "hi" | "ur") {
            for (idx, word) in out.words.iter().enumerate() {
                let is_hi_cop_aux = word.relation.relation == UniversalRelation::Aux
                    && word.concept.as_ref() == Some(&ConceptId::COPULA)
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                    && word.head.is_some_and(|head_idx| {
                        out.words
                            .get(head_idx)
                            .is_some_and(|head| head.upos == UPos::Verb)
                    });
                if is_hi_cop_aux && let Some(head_idx) = word.head {
                    drop_hindi_habitual_auxes.insert(idx);
                    let entry = carried_from_hindi_aux.entry(head_idx).or_default();
                    for feat in &word.features {
                        if feat.name == FeatureName::TENSE || feat.name == FeatureName::NUMBER {
                            entry.retain(|own| own.name != feat.name);
                            entry.push(feat.clone());
                        }
                    }
                }
            }
        }
        let mut fold_neg_words = std::collections::HashSet::new();
        let mut fold_neg_heads = std::collections::HashSet::new();
        let mut drop_modal_can = std::collections::HashSet::new();
        let mut carried_from_can: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        let mut drop_future_aux = std::collections::HashSet::new();
        let mut carried_from_future_aux: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        // Record clause heads carrying future tense (directly or via an
        // analytic future auxiliary / future copula) so `Tense=Fut` crosses
        // cleanly between analytic (`will`/`werden`/`будет`/`会`/`akan`/`sẽ`)
        // and synthetic (`verra`/`verá`/`görecek`/`sera`/`будет`) targets.
        let mut source_future_origins: std::collections::HashSet<usize> =
            std::collections::HashSet::new();
        for (idx, word) in out.words.iter().enumerate() {
            if word.features.contains(&fut_feature) {
                if matches!(
                    word.relation.relation,
                    UniversalRelation::Aux | UniversalRelation::Cop
                ) && let Some(head) = word.head
                {
                    source_future_origins.insert(head);
                } else {
                    source_future_origins.insert(idx);
                }
            }
            if word.relation.relation == UniversalRelation::Aux
                && word.concept.as_ref() == Some(&will_aux_concept)
                && !word.features.contains(&voice_pass_feature)
                && let Some(head) = word.head
            {
                source_future_origins.insert(head);
            }
        }
        let imp_feature: Feature = Feature::new(FeatureName::MOOD, FeatureValue::IMP);
        let source_imperative_origins: std::collections::HashSet<usize> = out
            .words
            .iter()
            .enumerate()
            .filter_map(|(idx, word)| {
                if word.features.contains(&imp_feature) {
                    if matches!(
                        word.relation.relation,
                        UniversalRelation::Aux | UniversalRelation::Cop
                    ) && let Some(head) = word.head
                    {
                        Some(head)
                    } else {
                        Some(idx)
                    }
                } else {
                    None
                }
            })
            .collect();
        for (idx, word) in out.words.iter().enumerate() {
            let Some(head) = word.head else {
                continue;
            };
            let Some(head_word) = out.words.get(head) else {
                continue;
            };
            let head_is_passive = head_word.features.contains(&voice_pass_feature);
            let is_fut_aux = word.relation.relation == UniversalRelation::Aux
                && !word.features.contains(&voice_pass_feature)
                && (word.concept.as_ref() == Some(&will_aux_concept)
                    || (!head_is_passive
                        && word.concept.as_ref() == Some(&ConceptId::COPULA)
                        && word.features.contains(&fut_feature)));
            if !is_fut_aux || (0..out.words.len()).any(|j| out.words[j].head == Some(idx)) {
                continue;
            }
            if head_word.upos == UPos::Verb && head_is_passive {
                // Analytic future auxiliary (`will`) on an analytic passive
                // (`will be seen`): into a language whose passive copula has a
                // synthetic future (`fr` `sera vue`, `es` `será vista`, `eo`
                // `estos vidata`), drop `will` and carry `Tense=Fut` onto the
                // passive auxiliary (`be`).
                let pass_aux_idx = out.words.iter().position(|dep| {
                    dep.head == Some(head)
                        && dep.relation.relation == UniversalRelation::Aux
                        && dep.concept.as_ref() == Some(&ConceptId::COPULA)
                });
                let target_cop_has_synth_fut = lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.concepts.contains(&ConceptId::COPULA)
                        && lex
                            .inflections
                            .iter()
                            .any(|inf| inf.features.contains(&fut_feature))
                });
                if target_cop_has_synth_fut && let Some(pass_aux_idx) = pass_aux_idx {
                    drop_future_aux.insert(idx);
                    carried_from_future_aux.insert(pass_aux_idx, vec![fut_feature.clone()]);
                }
            } else if head_word.upos == UPos::Verb {
                let subject_idx = out.words.iter().position(|dep| {
                    dep.head == Some(head)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                });
                let (subj_person, subj_number) = subject_idx
                    .map(|s| subject_agreement(&out.words, s, from, &self.source_lexicon))
                    .unwrap_or((None, None));
                let target_has_will_aux = lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.upos == Some(UPos::Aux)
                        && lex.concepts.contains(&will_aux_concept)
                });
                let target_has_slavic_cop_fut =
                    matches!(to_base, "ru" | "uk" | "be" | "pl" | "cs" | "sk")
                        && lexicon.iter().any(|lex| {
                            lex.language.is_compatible_with(to)
                                && lex.upos == Some(UPos::Aux)
                                && lex.concepts.contains(&ConceptId::COPULA)
                                && lex
                                    .inflections
                                    .iter()
                                    .any(|inf| inf.features.contains(&fut_feature))
                        });
                let source_is_perf = head_word
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF));
                let lexeme_has_synth_fut = |lex: &uast_core::Lexeme| {
                    lex.inflections.iter().any(|inf| {
                        let inf_is_perf = inf
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF));
                        inf.features.contains(&fut_feature)
                            && (!inf_is_perf || source_is_perf)
                            && subj_person.as_ref().is_none_or(|p| {
                                !target.inflects.contains(&FeatureName::PERSON)
                                    || !inf.features.iter().any(|f| f.name == FeatureName::PERSON)
                                    || inf.features.iter().any(|f| f.covers(p))
                            })
                            && subj_number.as_ref().is_none_or(|n| {
                                !target.inflects.contains(&FeatureName::NUMBER)
                                    || !inf.features.iter().any(|f| f.name == FeatureName::NUMBER)
                                    || inf.features.iter().any(|f| f.covers(n))
                            })
                    })
                };
                let head_lemma = head_word.lemma.as_deref().unwrap_or(&head_word.form);
                let override_has_synth_fut = self
                    .choose(from, to, head_lemma, &head_word.features, lexicon)
                    .is_some_and(|(_, _, phrase)| {
                        lexicon_entry_for_word(
                            lexicon,
                            to,
                            &phrase.to,
                            phrase.upos.or(Some(UPos::Verb)),
                            None,
                        )
                        .is_some_and(lexeme_has_synth_fut)
                    });
                let target_verb_has_synth_fut = override_has_synth_fut
                    || (to_base == "ru"
                        && head_word
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:have"))
                    || head_word.concept.as_ref().is_some_and(|c| {
                        lexicon.iter().any(|lex| {
                            lex.language.is_compatible_with(to)
                                && lex.upos == Some(UPos::Verb)
                                && lex.concepts.contains(c)
                                && lexeme_has_synth_fut(lex)
                        })
                    });
                if !target_verb_has_synth_fut && !target_has_will_aux && !target_has_slavic_cop_fut
                {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express future tense for {:?}",
                        head_word.form
                    )));
                }
                let source_is_slavic_cop_aux = word.concept.as_ref() == Some(&ConceptId::COPULA);
                if target_verb_has_synth_fut
                    || (!target_has_will_aux && !source_is_slavic_cop_aux)
                    || (source_is_slavic_cop_aux && target_has_will_aux)
                {
                    drop_future_aux.insert(idx);
                    let mut carried = vec![fut_feature.clone()];
                    if let Some(p) = subj_person {
                        carried.push(p);
                    }
                    if let Some(n) = subj_number {
                        carried.push(n);
                    }
                    carried_from_future_aux.insert(head, carried);
                }
            } else if matches!(head_word.upos, UPos::Adj | UPos::Noun | UPos::Propn) {
                let target_cop_has_synth_fut = lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.concepts.contains(&ConceptId::COPULA)
                        && lex
                            .inflections
                            .iter()
                            .any(|inf| inf.features.contains(&fut_feature))
                });
                let cop_idx = out.words.iter().position(|dep| {
                    dep.head == Some(head) && dep.relation.relation == UniversalRelation::Cop
                });
                if target_cop_has_synth_fut {
                    drop_future_aux.insert(idx);
                    if let Some(cop_idx) = cop_idx {
                        carried_from_future_aux.insert(cop_idx, vec![fut_feature.clone()]);
                    }
                }
            }
        }
        // Conditional mood (`Mood=Cnd`) normalization across analytic auxiliaries
        // (`en` `would`, `de` `würde`), Russian irrealis particle (`ru` `бы` +
        // past morphology), and synthetic conditional paradigms (`fr` `-rait`,
        // `es` `-ría`, `eo` `-us`, `de` copula `wäre`).
        let has_cnd = |feats: &[Feature]| -> bool {
            feats.iter().any(|f| {
                f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Cnd")
            })
        };
        let mut source_cnd_origins: std::collections::HashSet<usize> =
            std::collections::HashSet::new();
        let mut drop_cnd_aux: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let mut carried_from_cnd_aux: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        let mut strip_cnd_mood: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let mut ru_cnd_strip_past: std::collections::HashSet<usize> =
            std::collections::HashSet::new();
        for (idx, word) in out.words.iter().enumerate() {
            let is_cnd = has_cnd(&word.features)
                || word.concept.as_ref() == Some(&would_aux_concept)
                || word.concept.as_ref() == Some(&cnd_part_concept);
            if is_cnd {
                if matches!(
                    word.relation.relation,
                    UniversalRelation::Aux | UniversalRelation::Cop
                ) && let Some(head) = word.head
                {
                    source_cnd_origins.insert(head);
                } else {
                    source_cnd_origins.insert(idx);
                }
            }
        }
        let target_has_would_aux = lexicon.iter().any(|lex| {
            lex.language.is_compatible_with(to)
                && lex.upos == Some(UPos::Aux)
                && lex.concepts.contains(&would_aux_concept)
        });
        let target_has_cnd_part = lexicon.iter().any(|lex| {
            lex.language.is_compatible_with(to)
                && lex.upos == Some(UPos::Aux)
                && lex.concepts.contains(&cnd_part_concept)
        });
        let target_cop_has_synth_cnd_for = |head_idx: usize| -> bool {
            let needs_es_loc_cop = to_base == "es"
                && out.words.iter().any(|dep| {
                    dep.head == Some(head_idx)
                        && dep.relation.relation == UniversalRelation::Case
                        && dep.upos == UPos::Adp
                        && dep
                            .concept
                            .as_ref()
                            .is_some_and(|c| matches!(c.as_str(), "uast:in" | "uast:with"))
                });
            let cop_concept = if needs_es_loc_cop {
                &loc_copula_concept
            } else {
                &ConceptId::COPULA
            };
            lexicon.iter().any(|lex| {
                lex.language.is_compatible_with(to)
                    && lex.concepts.contains(cop_concept)
                    && lex
                        .inflections
                        .iter()
                        .any(|inf| inf.features.contains(&cnd_feature))
            })
        };
        for (idx, word) in out.words.iter().enumerate() {
            let is_cnd_aux = word.relation.relation == UniversalRelation::Aux
                && (word.concept.as_ref() == Some(&would_aux_concept)
                    || word.concept.as_ref() == Some(&cnd_part_concept));
            if !is_cnd_aux || (0..out.words.len()).any(|j| out.words[j].head == Some(idx)) {
                continue;
            }
            let Some(head) = word.head else {
                continue;
            };
            let Some(head_word) = out.words.get(head) else {
                continue;
            };
            let is_ru_part = word.concept.as_ref() == Some(&cnd_part_concept);
            if is_ru_part && to_base != "ru" {
                let has_sibling_modal = out.words.iter().enumerate().any(|(j, dep)| {
                    j != idx
                        && dep.head == Some(head)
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
                            )
                        })
                });
                if has_sibling_modal {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot yet express conditional modals such as {:?}",
                        head_word.form
                    )));
                }
                if head_word.upos == UPos::Verb {
                    ru_cnd_strip_past.insert(head);
                } else if let Some(cop_idx) = out.words.iter().position(|dep| {
                    dep.head == Some(head) && dep.relation.relation == UniversalRelation::Cop
                }) {
                    ru_cnd_strip_past.insert(cop_idx);
                }
            }
            let subject_idx = out.words.iter().position(|dep| {
                dep.head == Some(head)
                    && matches!(
                        dep.relation.relation,
                        UniversalRelation::Nsubj | UniversalRelation::Csubj
                    )
            });
            let (subj_person, subj_number) = subject_idx
                .map(|s| subject_agreement(&out.words, s, from, &self.source_lexicon))
                .unwrap_or((None, None));
            if head_word.upos == UPos::Verb {
                let lexeme_has_synth_cnd = |lex: &uast_core::Lexeme| {
                    lex.inflections.iter().any(|inf| {
                        inf.features.contains(&cnd_feature)
                            && subj_person.as_ref().is_none_or(|p| {
                                !target.inflects.contains(&FeatureName::PERSON)
                                    || !inf.features.iter().any(|f| f.name == FeatureName::PERSON)
                                    || inf.features.iter().any(|f| f.covers(p))
                            })
                            && subj_number.as_ref().is_none_or(|n| {
                                !target.inflects.contains(&FeatureName::NUMBER)
                                    || !inf.features.iter().any(|f| f.name == FeatureName::NUMBER)
                                    || inf.features.iter().any(|f| f.covers(n))
                            })
                    })
                };
                let target_verb_has_synth_cnd = head_word.concept.as_ref().is_some_and(|c| {
                    lexicon.iter().any(|lex| {
                        lex.language.is_compatible_with(to)
                            && lex.upos == Some(UPos::Verb)
                            && lex.concepts.contains(c)
                            && lexeme_has_synth_cnd(lex)
                    })
                });
                if !target_verb_has_synth_cnd && !target_has_would_aux && !target_has_cnd_part {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express conditional mood for {:?}",
                        head_word.form
                    )));
                }
                if target_verb_has_synth_cnd {
                    drop_cnd_aux.insert(idx);
                    let mut carried = vec![cnd_feature.clone()];
                    if let Some(p) = subj_person {
                        carried.push(p);
                    }
                    if let Some(n) = subj_number {
                        carried.push(n);
                    }
                    carried_from_cnd_aux.insert(head, carried);
                } else if (target_has_cnd_part && !is_ru_part)
                    || (target_has_would_aux && is_ru_part)
                {
                    drop_cnd_aux.insert(idx);
                }
            } else if matches!(head_word.upos, UPos::Adj | UPos::Noun | UPos::Propn) {
                let target_cop_has_synth_cnd = target_cop_has_synth_cnd_for(head);
                if !target_cop_has_synth_cnd && !target_has_would_aux && !target_has_cnd_part {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express conditional mood for {:?}",
                        head_word.form
                    )));
                }
                let cop_idx = out.words.iter().position(|dep| {
                    dep.head == Some(head) && dep.relation.relation == UniversalRelation::Cop
                });
                if target_cop_has_synth_cnd {
                    drop_cnd_aux.insert(idx);
                    if let Some(cop_idx) = cop_idx {
                        let mut carried = vec![cnd_feature.clone()];
                        if let Some(p) = subj_person {
                            carried.push(p);
                        }
                        if let Some(n) = subj_number {
                            carried.push(n);
                        }
                        carried_from_cnd_aux.insert(cop_idx, carried);
                    }
                } else if (target_has_cnd_part && !is_ru_part)
                    || (target_has_would_aux && is_ru_part)
                {
                    drop_cnd_aux.insert(idx);
                }
            }
        }
        // Synthetic conditional sources (`fr`, `es`, `eo`, German `wäre`): when
        // the target cannot realize `Mood=Cnd` synthetically on that verb or
        // copula, strip `Mood=Cnd` before lexical transfer so the structural
        // pass can insert `would` / `würde` / `бы` — or refuse honestly if the
        // target has no conditional mechanism at all.
        for (idx, word) in out.words.iter().enumerate() {
            if !has_cnd(&word.features)
                || word.concept.as_ref() == Some(&would_aux_concept)
                || word.concept.as_ref() == Some(&cnd_part_concept)
            {
                continue;
            }
            if word.upos == UPos::Verb {
                let target_verb_has_synth_cnd = word.concept.as_ref().is_some_and(|c| {
                    lexicon.iter().any(|lex| {
                        lex.language.is_compatible_with(to)
                            && lex.upos == Some(UPos::Verb)
                            && lex.concepts.contains(c)
                            && lex
                                .inflections
                                .iter()
                                .any(|inf| inf.features.contains(&cnd_feature))
                    })
                });
                if !target_verb_has_synth_cnd {
                    if !target_has_would_aux && !target_has_cnd_part {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot express conditional mood for {:?}",
                            word.form
                        )));
                    }
                    strip_cnd_mood.insert(idx);
                }
            } else if (word.relation.relation == UniversalRelation::Cop
                || (word.relation.relation == UniversalRelation::Aux
                    && word.concept.as_ref() == Some(&ConceptId::COPULA)))
                && let Some(head) = word.head
            {
                let target_cop_has_synth_cnd = target_cop_has_synth_cnd_for(head);
                if !target_cop_has_synth_cnd {
                    if !target_has_would_aux && !target_has_cnd_part {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot express conditional mood for {:?}",
                            word.form
                        )));
                    }
                    strip_cnd_mood.insert(idx);
                }
            }
        }
        // English, French, and Spanish disallow conditional mood (`would`,
        // `-rait`, `-ría`) directly inside an `if`/`si`-clause (requiring past
        // subjunctive / imperfect instead); refuse honestly rather than
        // emitting ungrammatical `*if ... would` / `*si ... lirait` / `*si ... leería`.
        if matches!(to_base, "en" | "fr" | "es") {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation != UniversalRelation::Advcl {
                    continue;
                }
                let has_if_mark = out.words.iter().any(|dep| {
                    dep.head == Some(idx)
                        && dep.relation.relation == UniversalRelation::Mark
                        && (dep
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:if")
                            || dep
                                .lemma
                                .as_deref()
                                .unwrap_or(&dep.form)
                                .eq_ignore_ascii_case("if"))
                });
                let advcl_is_cnd = has_cnd(&word.features)
                    || out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && (has_cnd(&dep.features)
                                || dep.concept.as_ref() == Some(&would_aux_concept)
                                || dep.concept.as_ref() == Some(&cnd_part_concept))
                    });
                if has_if_mark && advcl_is_cnd {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express conditional mood directly inside an if-clause"
                    )));
                }
            }
        }
        let mut drop_french_neg_clitics = std::collections::HashSet::new();
        let mut promote_sole_french_ne = std::collections::HashSet::new();
        if from_base == "fr" && to_base != "fr" {
            for (idx, word) in out.words.iter().enumerate() {
                let lemma = word.lemma.as_deref().unwrap_or(&word.form);
                let is_fr_ne = word.relation.relation == UniversalRelation::Advmod
                    && (word.concept.as_ref() == Some(&not_pre_concept)
                        || (lemma == "ne"
                            && word.features.contains(&neg_feature)
                            && word.features.contains(&clitic_feature)));
                if is_fr_ne && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx)) {
                    let head_has_other_neg = word.head.is_some_and(|head_idx| {
                        out.words.iter().enumerate().any(|(other_idx, dep)| {
                            other_idx != idx
                                && dep.head == Some(head_idx)
                                && (is_neg_concord_pronoun(dep)
                                    || is_neg_concord_adv(dep)
                                    || has_neg_concord_det(&out.words, other_idx)
                                    || (dep.relation.relation == UniversalRelation::Advmod
                                        && (dep.concept.as_ref() == Some(&not_concept)
                                            || (dep.features.contains(&neg_feature)
                                                && !dep.features.contains(&clitic_feature)))))
                        })
                    });
                    if head_has_other_neg {
                        drop_french_neg_clitics.insert(idx);
                    } else {
                        // Literary French `ne` alone (`Le chien ne peut voir la
                        // maison.`) is the clause's sole negator and must carry
                        // `uast:not` into the target rather than flipping polarity.
                        promote_sole_french_ne.insert(idx);
                    }
                }
            }
        }
        for idx in promote_sole_french_ne {
            out.words[idx].concept = Some(not_concept.clone());
            out.words[idx].upos = UPos::Part;
            out.words[idx]
                .features
                .retain(|f| f.name != FeatureName::CLITIC);
        }
        let mut drop_spanish_personal_a = std::collections::HashSet::new();
        if from_base == "es" && to_base != "es" {
            for (idx, word) in out.words.iter().enumerate() {
                let lemma = word.lemma.as_deref().unwrap_or(&word.form);
                let is_personal_a = word.relation.relation == UniversalRelation::Case
                    && (word.concept.as_ref() == Some(&personal_a_concept)
                        || (word.upos == UPos::Adp && lemma.eq_ignore_ascii_case("a")))
                    && word.head.is_some_and(|h| {
                        out.words
                            .get(h)
                            .is_some_and(|head| head.relation.relation == UniversalRelation::Obj)
                    })
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx));
                let is_dat_a = word.relation.relation == UniversalRelation::Case
                    && (word.concept.as_ref() == Some(&dat_a_concept)
                        || (word.upos == UPos::Adp && lemma.eq_ignore_ascii_case("a")))
                    && word.head.is_some_and(|h| {
                        out.words.get(h).is_some_and(|head| {
                            head.relation.relation == UniversalRelation::Nsubj
                                || head.relation.relation == UniversalRelation::Conj
                        })
                    })
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx));
                let is_dat_clitic = word.relation.relation == UniversalRelation::Expl
                    && word.concept.as_ref() == Some(&dat_clitic_concept)
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx));
                if is_personal_a || is_dat_a || is_dat_clitic {
                    drop_spanish_personal_a.insert(idx);
                }
            }
        }
        let mut drop_hebrew_et = std::collections::HashSet::new();
        if from_base == "he" && to_base != "he" {
            for (idx, word) in out.words.iter().enumerate() {
                let lemma = word.lemma.as_deref().unwrap_or(&word.form);
                let is_he_et = word.relation.relation == UniversalRelation::Case
                    && (word.concept.as_ref() == Some(&direct_obj_marker_concept)
                        || (word.upos == UPos::Adp && lemma == "את"))
                    && word.head.is_some_and(|h| {
                        out.words
                            .get(h)
                            .is_some_and(|head| head.relation.relation == UniversalRelation::Obj)
                    })
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx));
                if is_he_et {
                    drop_hebrew_et.insert(idx);
                }
            }
        }
        // Drop recipient `uast:to` (`to`/`à`/`a`/`al`) on `Iobj` (or coordinated
        // `Conj` of `Iobj`) of `uast:give` when crossing languages; prepositional
        // recipient targets (`fr`/`es`/`eo`) re-insert their own `uast:to` on
        // non-clitic recipients while bare-dative targets (`en`/`ru`/`de`/...)
        // realize the recipient directly via word order or dative case.
        let to_adp_concept: ConceptId = "uast:to".parse().expect("uast:to");
        let mut drop_recipient_to = std::collections::HashSet::new();
        if from_base != to_base {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation != UniversalRelation::Case {
                    continue;
                }
                let lemma = word.lemma.as_deref().unwrap_or(&word.form);
                let is_to_adp = word.concept.as_ref() == Some(&to_adp_concept)
                    || (word.upos == UPos::Adp
                        && matches!(lemma.to_lowercase().as_str(), "to" | "à" | "a" | "al"));
                if !is_to_adp || (0..out.words.len()).any(|j| out.words[j].head == Some(idx)) {
                    continue;
                }
                if let Some(mut role_node) = word.head {
                    let mut steps = 0;
                    while steps < out.words.len()
                        && out.words[role_node].relation.relation == UniversalRelation::Conj
                        && let Some(h) = out.words[role_node].head
                        && h < out.words.len()
                    {
                        role_node = h;
                        steps += 1;
                    }
                    if out.words[role_node].relation.relation == UniversalRelation::Iobj
                        && out.words[role_node].head.is_some_and(|v_idx| {
                            out.words[v_idx].concept.as_ref().is_some_and(|c| {
                                matches!(c.as_str(), "uast:give" | "uast:send" | "uast:cause")
                            })
                        })
                    {
                        drop_recipient_to.insert(idx);
                    }
                }
            }
        }
        // Cross-lingual passive voice (`Voice=Pass`) pre-pass:
        // - Analytic passive (`be`/`werden`/`être`/`ser` + past participle) into
        //   a synthetic passive target (`ru`: `видится`/`читается`) drops the
        //   passive `Aux` (carrying its `Tense` onto the verb), drops the
        //   agent preposition (`uast:by_agent`), and marks `Case=Ins` on the
        //   agent `Obl`.
        // - Analytic passive across analytic targets maps `COPULA` <->
        //   `uast:pass_aux` (German `werden`).
        let mut source_passive_origins = std::collections::HashSet::new();
        let mut drop_passive_aux = std::collections::HashSet::new();
        let mut carried_from_passive_aux: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        let mut drop_by_agent = std::collections::HashSet::new();
        let mut passive_ins_agent_origins = std::collections::HashSet::new();
        let of_adp_concept: ConceptId = "uast:of".parse().expect("uast:of");
        let mut drop_of_adp = std::collections::HashSet::new();
        let mut ru_gen_nmod_origins = std::collections::HashSet::new();
        let mut en_saxon_gen_heads = std::collections::HashSet::new();
        if from_base == "en" && to_base != "en" {
            for idx in 0..out.words.len() {
                if out.words[idx].relation.relation == UniversalRelation::Case
                    && out.words[idx].lemma.as_deref() == Some("'s")
                    && out.words[idx].concept.as_ref() == Some(&of_adp_concept)
                {
                    out.words[idx].upos = UPos::Adp;
                    if let Some(nmod_idx) = out.words[idx].head
                        && out.words[nmod_idx].relation.relation == UniversalRelation::Nmod
                        && let Some(head_np) = out.words[nmod_idx].head
                    {
                        en_saxon_gen_heads.insert(head_np);
                    }
                }
            }
        }
        // Drop Japanese compound adnominal linker `の` (`での`, `からの`,
        // `との`, `への`) when leaving Japanese for non-Japanese targets; the
        // primary `Case` postposition (`uast:in`/`from`/`with`/`to`) carries
        // the full semantic relation.
        if from_base == "ja" && to_base != "ja" {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation == UniversalRelation::Case
                    && word.lemma.as_deref() == Some("の")
                    && word.concept.is_none()
                    && word.head.is_some_and(|nmod_idx| {
                        out.words[nmod_idx].relation.relation == UniversalRelation::Nmod
                            && out.words.iter().enumerate().any(|(j, other)| {
                                j != idx
                                    && other.head == Some(nmod_idx)
                                    && other.relation.relation == UniversalRelation::Case
                                    && other.concept.is_some()
                            })
                    })
                {
                    drop_of_adp.insert(idx);
                }
            }
        }
        if to_base == "ru" {
            for (nmod_idx, nmod) in out.words.iter().enumerate() {
                if nmod.relation.relation == UniversalRelation::Nmod {
                    let mut has_case_dep = false;
                    for (case_idx, dep) in out.words.iter().enumerate() {
                        if dep.head == Some(nmod_idx)
                            && dep.relation.relation == UniversalRelation::Case
                        {
                            has_case_dep = true;
                            if dep.concept.as_ref() == Some(&of_adp_concept)
                                && !(0..out.words.len())
                                    .any(|j| out.words[j].head == Some(case_idx))
                            {
                                drop_of_adp.insert(case_idx);
                                ru_gen_nmod_origins.insert(nmod_idx);
                            }
                        }
                    }
                    if !has_case_dep
                        && nmod.features.iter().any(|f| {
                            f.name == FeatureName::CASE
                                && f.values.iter().any(|v| v.as_str() == "Gen")
                        })
                    {
                        ru_gen_nmod_origins.insert(nmod_idx);
                    }
                }
            }
            let mut changed = true;
            while changed {
                changed = false;
                for (conj_idx, word) in out.words.iter().enumerate() {
                    if word.relation.relation == UniversalRelation::Conj
                        && matches!(word.upos, UPos::Noun | UPos::Propn | UPos::Pron)
                        && word.head.is_some_and(|h| ru_gen_nmod_origins.contains(&h))
                        && ru_gen_nmod_origins.insert(conj_idx)
                    {
                        changed = true;
                    }
                }
            }
        }
        let cmp_feature: Feature = "Degree=Cmp".parse().expect("Degree=Cmp");
        let more_concept: ConceptId = "uast:more".parse().expect("uast:more");
        let than_concept: ConceptId = "uast:than".parse().expect("uast:than");
        let mut source_cmp_origins = std::collections::HashSet::new();
        let mut drop_cmp_more = std::collections::HashSet::new();
        let mut carried_from_cmp_more: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        let mut drop_than_adp = std::collections::HashSet::new();
        let mut drop_inf_to = std::collections::HashSet::new();
        let inf_to_concept: ConceptId = "uast:inf_to".parse().expect("uast:inf_to");
        if to_base != from_base {
            for (idx, word) in out.words.iter().enumerate() {
                let is_adj_xcomp_mark = word.relation.relation == UniversalRelation::Mark
                    && word.head.is_some_and(|x_idx| {
                        out.words[x_idx].relation.relation == UniversalRelation::Xcomp
                            && out.words[x_idx].head.is_some_and(|adj_idx| {
                                out.words[adj_idx].concept.as_ref().is_some_and(|c| {
                                    matches!(
                                        c.as_str(),
                                        "uast:ready"
                                            | "uast:happy"
                                            | "uast:begin"
                                            | "uast:try"
                                            | "uast:decide"
                                    )
                                })
                            })
                    });
                if word.relation.relation == UniversalRelation::Mark
                    && (word.concept.as_ref() == Some(&inf_to_concept) || is_adj_xcomp_mark)
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                {
                    drop_inf_to.insert(idx);
                }
            }
        }
        // Drop French `what` expletive heads `ce` (`uast:ce_expl`) and
        // `qu'est-ce` (`uast:quest_ce_expl`) when lowering from French into
        // non-French targets; French targets re-insert `ce` before indirect
        // `que`/`qui` and `qu'est-ce` before direct subject `qui`.
        let fr_ce_expl_concept: ConceptId = "uast:ce_expl".parse().expect("uast:ce_expl");
        let fr_quest_ce_expl_concept: ConceptId =
            "uast:quest_ce_expl".parse().expect("uast:quest_ce_expl");
        if from_base == "fr" && to_base != "fr" {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation == UniversalRelation::Expl
                    && (word.concept.as_ref() == Some(&fr_ce_expl_concept)
                        || word.concept.as_ref() == Some(&fr_quest_ce_expl_concept))
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                {
                    drop_inf_to.insert(idx);
                }
            }
        }
        // Drop Russian `пока ... не` expletive negator (`uast:until_neg_expl`)
        // when lowering from Russian into non-Russian targets; the `Mark`
        // carries `uast:until`, which lowers directly to `until`/`bis`/`hasta
        // que`/`ĝis` without negating the subordinate predicate.
        let ru_until_neg_expl_concept: ConceptId =
            "uast:until_neg_expl".parse().expect("uast:until_neg_expl");
        let until_concept: ConceptId = "uast:until".parse().expect("uast:until");
        if from_base == "ru" && to_base != "ru" {
            let mut ru_until_perf_heads: Vec<usize> = Vec::new();
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation == UniversalRelation::Advmod
                    && word.concept.as_ref() == Some(&ru_until_neg_expl_concept)
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                {
                    drop_inf_to.insert(idx);
                    if let Some(head_idx) = word.head
                        && out.words[head_idx].relation.relation == UniversalRelation::Advcl
                        && out.words[head_idx].upos == UPos::Verb
                    {
                        ru_until_perf_heads.push(head_idx);
                    }
                }
            }
            // Drop concordant Russian `не` alongside `никогда` (`uast:never`:
            // `Ребёнок никогда не читает книгу.`) when targeting a language
            // outside Russian so non-concordant targets (`en`, `de`, `es`, `eo`)
            // do not double-negate while `fr` and `ja` emit their own concord.
            for (idx, word) in out.words.iter().enumerate() {
                let is_plain_ne = word.relation.relation == UniversalRelation::Advmod
                    && (word.concept.as_ref() == Some(&not_concept)
                        || word.features.contains(&neg_feature))
                    && word.concept.as_ref() != Some(&ru_until_neg_expl_concept)
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx));
                if is_plain_ne
                    && let Some(head_idx) = word.head
                    && out.words.iter().enumerate().any(|(sib_idx, sib)| {
                        sib.head == Some(head_idx)
                            && (is_neg_concord_pronoun(sib)
                                || is_neg_concord_adv(sib)
                                || has_neg_concord_det(&out.words, sib_idx))
                    })
                {
                    drop_inf_to.insert(idx);
                }
            }
            // Russian grammatically requires perfective aspect inside
            // `пока ... не` (`пока собака не увидит дом` = non-past endpoint,
            // `пока собака не увидела дом` = past endpoint). Strip that
            // construction-required `Aspect=Perf` when lowering out of Russian
            // so past endpoints stay simple past (`until the dog saw`, not
            // `has seen`) and perfective-future non-past endpoints shift back
            // to plain present (`until the dog sees`, not `will see`).
            let pres_feature = Feature::new(FeatureName::TENSE, FeatureValue::PRES);
            for head_idx in ru_until_perf_heads {
                out.words[head_idx]
                    .features
                    .retain(|f| !f.has(&FeatureName::ASPECT, &FeatureValue::PERF));
                if out.words[head_idx]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::TENSE, &FeatureValue::FUT))
                {
                    out.words[head_idx]
                        .features
                        .retain(|f| !f.has(&FeatureName::TENSE, &FeatureValue::FUT));
                    if !out.words[head_idx]
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::TENSE)
                    {
                        out.words[head_idx].features.push(pres_feature.clone());
                    }
                    source_future_origins.remove(&head_idx);
                }
            }
        }
        if from_base == "es" && to_base != "es" {
            // Drop concordant Spanish `no` alongside post-verbal `nadie`/`nada`
            // (`El niño no ve a nadie.`, `El niño no ve nada.`) when leaving
            // Spanish so non-concordant targets (`en`, `de`, `eo`) do not
            // double-negate while `ru`, `fr`, and `ja` emit their own concord.
            for (idx, word) in out.words.iter().enumerate() {
                let is_plain_no = word.relation.relation == UniversalRelation::Advmod
                    && (word.concept.as_ref() == Some(&not_concept)
                        || word.features.contains(&neg_feature))
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx));
                if is_plain_no
                    && let Some(head_idx) = word.head
                    && out.words.iter().enumerate().any(|(sib_idx, sib)| {
                        sib.head == Some(head_idx)
                            && ((matches!(
                                sib.relation.relation,
                                UniversalRelation::Obj
                                    | UniversalRelation::Iobj
                                    | UniversalRelation::Obl
                            ) && (is_neg_concord_pronoun(sib)
                                || has_neg_concord_det(&out.words, sib_idx)))
                                || is_nowhere_adv(sib))
                    })
                {
                    drop_inf_to.insert(idx);
                }
            }
        }
        if from_base == "ja" && to_base != "ja" {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation == UniversalRelation::Discourse
                    && word
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:no_det_mo")
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                {
                    drop_inf_to.insert(idx);
                }
            }
        }
        if to_base != "es" {
            for (idx, word) in out.words.iter().enumerate() {
                if word.upos == UPos::Punct
                    && matches!(word.form.as_str(), "¿" | "¡")
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                {
                    drop_inf_to.insert(idx);
                }
            }
        }
        let mut drop_poss_adp = std::collections::HashSet::new();
        let poss_adp_concept: ConceptId = "uast:poss_adp".parse().expect("uast:poss_adp");
        if to_base != "ru" {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation == UniversalRelation::Case
                    && word.concept.as_ref() == Some(&poss_adp_concept)
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                    && word.head.is_some_and(|subj_idx| {
                        out.words[subj_idx].relation.relation == UniversalRelation::Nsubj
                            && out.words[subj_idx].head.is_some_and(|v_idx| {
                                out.words[v_idx]
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:have")
                                    && out.words[v_idx].lemma.as_deref() != Some("иметь")
                            })
                    })
                {
                    drop_poss_adp.insert(idx);
                }
            }
        }
        let mut cmp_gen_obl_origins = std::collections::HashSet::new();
        let mut drop_sup_most = std::collections::HashSet::new();
        let mut drop_sup_det = std::collections::HashSet::new();
        let mut carried_from_sup_most: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        let mut source_sup_origins = std::collections::HashSet::new();
        let mut drop_perf_aux = std::collections::HashSet::new();
        let mut carried_from_perf_aux: std::collections::HashMap<usize, Vec<Feature>> =
            std::collections::HashMap::new();
        let mut source_perf_origins = std::collections::HashSet::new();
        let yesterday_concept: ConceptId = "uast:yesterday".parse().expect("uast:yesterday");
        for (idx, word) in out.words.iter().enumerate() {
            // English present perfect (`has written`) is ungrammatical with
            // definite past temporal adverbs (`yesterday`): keep simple past
            // (`wrote yesterday`) when lowering Russian `Aspect=Perf, Tense=Past`
            // with `вчера` into English.
            let en_definite_past_adv = to_base == "en"
                && from_base == "ru"
                && out.words.iter().any(|dep| {
                    dep.head == Some(idx)
                        && dep.relation.relation == UniversalRelation::Advmod
                        && dep.concept.as_ref() == Some(&yesterday_concept)
                });
            if word.upos == UPos::Verb
                && !word.features.contains(&voice_pass_feature)
                && !en_definite_past_adv
                && ((word.features.contains(&aspect_perf_feature)
                    && word.features.contains(&past_feature))
                    || out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.relation.relation == UniversalRelation::Aux
                            && dep.concept.as_ref() == Some(&have_aux_concept)
                    }))
            {
                source_perf_origins.insert(idx);
            }
        }
        // Standalone Russian perfective futures (`Собака увидит дом.`),
        // perfective imperatives (`Напиши книгу!`, `Открой дверь!`), and
        // perfective infinitives (`Человек хочет написать книгу.`) cross into
        // non-Slavic targets via their future/imperative/infinitive grammar
        // rather than failing as a Japanese-style nonpast completive.
        let target_has_finite_perf_fut = lexicon.iter().any(|lex| {
            lex.language.is_compatible_with(to)
                && lex.upos == Some(UPos::Verb)
                && lex.inflections.iter().any(|inf| {
                    inf.features.contains(&aspect_perf_feature)
                        && inf.features.contains(&fut_feature)
                        && !inf
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::VERB_FORM, &FeatureValue::PART))
                })
        });
        if from_base == "ru" && to_base != "ru" && !target_has_finite_perf_fut {
            for word in &mut out.words {
                let is_ru_nonpast_perf_form = word.features.contains(&fut_feature)
                    || word.features.iter().any(|f| {
                        f.has(&FeatureName::MOOD, &FeatureValue::IMP)
                            || f.has(&FeatureName::VERB_FORM, &FeatureValue::INF)
                    });
                if word.upos == UPos::Verb
                    && word.features.contains(&aspect_perf_feature)
                    && is_ru_nonpast_perf_form
                {
                    word.features
                        .retain(|f| !f.has(&FeatureName::ASPECT, &FeatureValue::PERF));
                }
            }
        }
        // Nonpast completive (`Aspect=Perf` without `Tense=Past` and without a
        // perfect auxiliary, e.g. Japanese `読んじゃう` = `Tense=Pres, Aspect=Perf`)
        // carries distinct completive meaning. Refuse rather than silently
        // dropping `Aspect=Perf` to plain present in a target that lacks it.
        if from_base != to_base {
            for (idx, word) in out.words.iter().enumerate() {
                if word.upos == UPos::Verb
                    && !word.features.contains(&voice_pass_feature)
                    && word.features.contains(&aspect_perf_feature)
                    && !word.features.contains(&past_feature)
                    && !source_perf_origins.contains(&idx)
                {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express nonpast completive aspect for {:?}",
                        word.form
                    )));
                }
            }
        }
        // Preserve genuine comparative/superlative surface ambiguity (e.g.
        // Spanish `la casa más grande` without an explicit `que` standard):
        // refuse when crossing into a target that forces a choice.
        let has_ambiguous_cmp_sup = out.words.iter().any(|word| {
            word.features.iter().any(|f| {
                f.name == FeatureName::DEGREE
                    && f.values.iter().any(|v| v.as_str() == "Cmp")
                    && f.values.iter().any(|v| v.as_str() == "Sup")
            })
        });
        if has_ambiguous_cmp_sup && from_base != to_base && to_base != "es" {
            return Err(LanguageError::new(format!(
                "ambiguous comparative/superlative degree in {from} cannot be disambiguated for {to}"
            )));
        }
        for &verb_idx in &source_perf_origins {
            let have_aux_idx = out.words.iter().position(|dep| {
                dep.head == Some(verb_idx)
                    && dep.relation.relation == UniversalRelation::Aux
                    && dep.concept.as_ref() == Some(&have_aux_concept)
            });
            let Some(aux_idx) = have_aux_idx else {
                continue;
            };
            let aux_tense = out.words[aux_idx]
                .features
                .iter()
                .find(|f| f.name == FeatureName::TENSE)
                .cloned()
                .unwrap_or_else(|| pres_feature.clone());
            let target_has_have_aux = lexicon.iter().any(|lex| {
                lex.language.is_compatible_with(to)
                    && lex.upos == Some(UPos::Aux)
                    && lex.concepts.contains(&have_aux_concept)
                    && lex
                        .inflections
                        .iter()
                        .any(|inf| inf.features.contains(&aux_tense))
            });
            let verb_concept = out.words[verb_idx].concept.clone();
            let target_verb_has_perf_part = verb_concept.as_ref().is_some_and(|c| {
                lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.upos == Some(UPos::Verb)
                        && lex.concepts.contains(c)
                        && lex.inflections.iter().any(|inf| {
                            inf.features.contains(&part_feature)
                                && (inf.features.contains(&aspect_perf_feature)
                                    || inf.features.contains(&past_feature))
                        })
                })
            });
            let target_verb_has_synth_perf = verb_concept.as_ref().is_some_and(|c| {
                lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.upos == Some(UPos::Verb)
                        && lex.concepts.contains(c)
                        && lex.inflections.iter().any(|inf| {
                            inf.features.contains(&aspect_perf_feature)
                                && inf.features.contains(&past_feature)
                                && !inf.features.contains(&part_feature)
                        })
                })
            });
            if target_has_have_aux && target_verb_has_perf_part {
                // Keep analytic perfect (`have`/`haben`/`avoir`/`haber` + past participle),
                // preserving present perfect vs. pluperfect via `aux_tense`.
            } else if !target_has_have_aux
                && target_verb_has_synth_perf
                && aux_tense == pres_feature
            {
                drop_perf_aux.insert(aux_idx);
                carried_from_perf_aux.insert(
                    verb_idx,
                    vec![aspect_perf_feature.clone(), past_feature.clone()],
                );
            } else {
                return Err(LanguageError::new(format!(
                    "target language {to} cannot express perfect aspect for {:?}",
                    out.words[verb_idx].form
                )));
            }
        }
        for (idx, word) in out.words.iter().enumerate() {
            if word.upos == UPos::Adj
                && (word.features.contains(&sup_feature)
                    || out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && (dep.concept.as_ref() == Some(&most_concept)
                                || dep.features.contains(&sup_feature))
                    }))
            {
                source_sup_origins.insert(idx);
            }
        }
        for &adj_idx in &source_sup_origins {
            let adj_concept = out.words[adj_idx].concept.clone();
            let target_has_synth_sup = adj_concept.as_ref().is_some_and(|c| {
                lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.upos == Some(UPos::Adj)
                        && lex.concepts.contains(c)
                        && lex
                            .inflections
                            .iter()
                            .any(|inf| inf.features.contains(&sup_feature))
                })
            });
            let target_has_most_adv = lexicon.iter().any(|lex| {
                lex.language.is_compatible_with(to)
                    && lex.upos == Some(UPos::Adv)
                    && lex.concepts.contains(&most_concept)
            });
            // Drop any French repeated definite article attached to a superlative
            // adjective (`la maison la plus grande`) when lowering into a
            // non-French target.
            if to_base != "fr" {
                for (det_idx, dep) in out.words.iter().enumerate() {
                    if dep.head == Some(adj_idx)
                        && dep.relation.relation == UniversalRelation::Det
                        && dep.concept.as_ref() == Some(&ConceptId::DEFINITE_ARTICLE)
                        && !(0..out.words.len()).any(|j| out.words[j].head == Some(det_idx))
                    {
                        drop_sup_det.insert(det_idx);
                    }
                }
            }
            if target_has_synth_sup
                || !target_has_most_adv
                || (matches!(from_base, "fr" | "es") && from_base != to_base)
            {
                for (adv_idx, dep) in out.words.iter().enumerate() {
                    if dep.head == Some(adj_idx)
                        && dep.relation.relation == UniversalRelation::Advmod
                        && (dep.concept.as_ref() == Some(&most_concept)
                            || dep.features.contains(&sup_feature))
                        && !(0..out.words.len()).any(|j| out.words[j].head == Some(adv_idx))
                    {
                        drop_sup_most.insert(adv_idx);
                        carried_from_sup_most.insert(adj_idx, vec![sup_feature.clone()]);
                    }
                }
            }
        }
        for (idx, word) in out.words.iter().enumerate() {
            if word.upos == UPos::Adj
                && (word.features.contains(&cmp_feature)
                    || out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && !dep.features.contains(&sup_feature)
                            && (dep.concept.as_ref() == Some(&more_concept)
                                || dep.features.contains(&cmp_feature))
                    }))
            {
                source_cmp_origins.insert(idx);
            }
        }
        for &adj_idx in &source_cmp_origins {
            let adj_concept = out.words[adj_idx].concept.clone();
            let target_has_synth_cmp = adj_concept.as_ref().is_some_and(|c| {
                lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.upos == Some(UPos::Adj)
                        && lex.concepts.contains(c)
                        && lex
                            .inflections
                            .iter()
                            .any(|inf| inf.features.contains(&cmp_feature))
                })
            });
            let has_cmp_standard = out.words.iter().enumerate().any(|(obl_idx, obl)| {
                obl.head == Some(adj_idx)
                    && obl.relation.relation == UniversalRelation::Obl
                    && (out.words.iter().any(|dep| {
                        dep.head == Some(obl_idx)
                            && dep.relation.relation == UniversalRelation::Case
                            && dep.concept.as_ref() == Some(&than_concept)
                    }) || (from_base == "ru"
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(obl_idx)
                                && dep.relation.relation == UniversalRelation::Case
                        })))
            });
            if target_has_synth_cmp || (to_base == "ja" && has_cmp_standard) {
                for (adv_idx, dep) in out.words.iter().enumerate() {
                    if dep.head == Some(adj_idx)
                        && dep.relation.relation == UniversalRelation::Advmod
                        && (dep.concept.as_ref() == Some(&more_concept)
                            || dep.features.contains(&cmp_feature))
                        && !(0..out.words.len()).any(|j| out.words[j].head == Some(adv_idx))
                    {
                        drop_cmp_more.insert(adv_idx);
                        if target_has_synth_cmp {
                            carried_from_cmp_more.insert(adj_idx, vec![cmp_feature.clone()]);
                        }
                    }
                }
            }
            if to_base == "ru" {
                for (obl_idx, obl) in out.words.iter().enumerate() {
                    if obl.head == Some(adj_idx) && obl.relation.relation == UniversalRelation::Obl
                    {
                        for (case_idx, dep) in out.words.iter().enumerate() {
                            if dep.head == Some(obl_idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep.concept.as_ref() == Some(&than_concept)
                                && !(0..out.words.len())
                                    .any(|j| out.words[j].head == Some(case_idx))
                            {
                                drop_than_adp.insert(case_idx);
                                cmp_gen_obl_origins.insert(obl_idx);
                            }
                        }
                    }
                }
            }
        }
        for (idx, word) in out.words.iter().enumerate() {
            if word.upos == UPos::Verb && word.features.contains(&voice_pass_feature) {
                source_passive_origins.insert(idx);
            }
        }
        let mut rewrite_pass_aux_to: Vec<(usize, ConceptId)> = Vec::new();
        for &verb_idx in &source_passive_origins {
            let pass_aux_idx = out.words.iter().position(|dep| {
                dep.head == Some(verb_idx)
                    && dep.relation.relation == UniversalRelation::Aux
                    && (dep.concept.as_ref() == Some(&ConceptId::COPULA)
                        || dep.concept.as_ref() == Some(&pass_aux_concept)
                        || (dep.concept.as_ref() == Some(&will_aux_concept)
                            && dep.features.contains(&voice_pass_feature)))
            });
            let clause_tense = if let Some(a) = pass_aux_idx {
                carried_from_future_aux
                    .get(&a)
                    .and_then(|feats| feats.iter().find(|f| f.name == FeatureName::TENSE).cloned())
                    .or_else(|| {
                        out.words[a]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::TENSE)
                            .cloned()
                    })
                    .unwrap_or_else(|| pres_feature.clone())
            } else {
                out.words[verb_idx]
                    .features
                    .iter()
                    .find(|f| f.name == FeatureName::TENSE)
                    .cloned()
                    .unwrap_or_else(|| pres_feature.clone())
            };
            let verb_concept = out.words[verb_idx].concept.clone();
            let target_has_synth_pass = verb_concept.as_ref().is_some_and(|c| {
                lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.upos == Some(UPos::Verb)
                        && lex.concepts.contains(c)
                        && (lex.inflections.iter().any(|inf| {
                            inf.features.contains(&voice_pass_feature)
                                && inf.features.contains(&clause_tense)
                                && !inf.features.iter().any(|f| {
                                    f.name == FeatureName::VERB_FORM
                                        && f.values.contains(&FeatureValue::PART)
                                })
                        }) || (to_base == "ja"
                            && crate::morphologies::japanese_inflect(
                                &lex.headword,
                                UPos::Verb,
                                &[clause_tense.clone(), voice_pass_feature.clone()],
                            )
                            .is_some()))
                })
            });
            let target_has_pass_part = verb_concept.as_ref().is_some_and(|c| {
                lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.upos == Some(UPos::Verb)
                        && lex.concepts.contains(c)
                        && lex.inflections.iter().any(|inf| {
                            inf.features.contains(&voice_pass_feature)
                                && inf
                                    .features
                                    .iter()
                                    .any(|f| f.has(&FeatureName::VERB_FORM, &FeatureValue::PART))
                        })
                })
            });
            if let Some(aux_idx) = pass_aux_idx {
                let aux_is_inf = out.words[aux_idx]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::VERB_FORM, &FeatureValue::INF))
                    && !carried_from_future_aux.contains_key(&aux_idx);
                let has_other_retained_aux = out.words.iter().enumerate().any(|(j, dep)| {
                    j != aux_idx
                        && dep.head == Some(verb_idx)
                        && dep.relation.relation == UniversalRelation::Aux
                        && !drop_future_aux.contains(&j)
                        && !drop_dummy_do.contains(&j)
                });
                let is_resultative_source = out.words[verb_idx]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF))
                    || (from_base == "de"
                        && out.words[aux_idx].concept.as_ref() == Some(&ConceptId::COPULA));
                let is_eventive_source = (from_base == "de"
                    && (out.words[aux_idx].concept.as_ref() == Some(&pass_aux_concept)
                        || (out.words[aux_idx].concept.as_ref() == Some(&will_aux_concept)
                            && out.words[aux_idx].features.contains(&voice_pass_feature))))
                    || (from_base == "eo" && !is_resultative_source);
                let use_ru_short_pass_part = to_base == "ru"
                    && target_has_pass_part
                    && (!is_eventive_source || aux_is_inf || has_other_retained_aux);
                if target_has_synth_pass
                    && !use_ru_short_pass_part
                    && !aux_is_inf
                    && !has_other_retained_aux
                {
                    drop_passive_aux.insert(aux_idx);
                    carried_from_passive_aux.insert(
                        verb_idx,
                        vec![clause_tense.clone(), voice_pass_feature.clone()],
                    );
                    if to_base != "ja" {
                        for (obl_idx, obl) in out.words.iter().enumerate() {
                            if obl.head == Some(verb_idx)
                                && obl.relation.relation == UniversalRelation::Obl
                            {
                                for (case_idx, dep) in out.words.iter().enumerate() {
                                    if dep.head == Some(obl_idx)
                                        && dep.relation.relation == UniversalRelation::Case
                                        && dep.concept.as_ref() == Some(&by_agent_concept)
                                        && !(0..out.words.len())
                                            .any(|j| out.words[j].head == Some(case_idx))
                                    {
                                        drop_by_agent.insert(case_idx);
                                        passive_ins_agent_origins.insert(obl_idx);
                                    }
                                }
                            }
                        }
                    }
                } else if use_ru_short_pass_part {
                    // Russian short-form past passive participles (`написан/а/о/ы`,
                    // `построен/а/о/ы`, `найден/а/о/ы`): bare instrumental agent,
                    // zero finite present copula (`Книга написана человеком.`),
                    // retained infinitive copula under modals (`Книга может быть
                    // написана.`), and overt past/future `быть` (`Книга была/будет
                    // написана человеком.`).
                    if clause_tense == pres_feature && !aux_is_inf && !has_other_retained_aux {
                        drop_passive_aux.insert(aux_idx);
                    } else if from_base == "de"
                        && (out.words[aux_idx].concept.as_ref() == Some(&pass_aux_concept)
                            || (out.words[aux_idx].concept.as_ref() == Some(&will_aux_concept)
                                && out.words[aux_idx].features.contains(&voice_pass_feature)))
                    {
                        rewrite_pass_aux_to.push((aux_idx, ConceptId::COPULA));
                    }
                    if !out.words[verb_idx]
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::ASPECT)
                    {
                        out.words[verb_idx]
                            .features
                            .push(Feature::new(FeatureName::ASPECT, FeatureValue::PERF));
                    }
                    if to_base != "ja" {
                        for (obl_idx, obl) in out.words.iter().enumerate() {
                            if obl.head == Some(verb_idx)
                                && obl.relation.relation == UniversalRelation::Obl
                            {
                                for (case_idx, dep) in out.words.iter().enumerate() {
                                    if dep.head == Some(obl_idx)
                                        && dep.relation.relation == UniversalRelation::Case
                                        && dep.concept.as_ref() == Some(&by_agent_concept)
                                        && !(0..out.words.len())
                                            .any(|j| out.words[j].head == Some(case_idx))
                                    {
                                        drop_by_agent.insert(case_idx);
                                        passive_ins_agent_origins.insert(obl_idx);
                                    }
                                }
                            }
                        }
                    }
                } else if to_base == "de"
                    && out.words[aux_idx].concept.as_ref() == Some(&ConceptId::COPULA)
                {
                    rewrite_pass_aux_to.push((aux_idx, will_aux_concept.clone()));
                } else if from_base == "de"
                    && to_base != "de"
                    && (out.words[aux_idx].concept.as_ref() == Some(&pass_aux_concept)
                        || (out.words[aux_idx].concept.as_ref() == Some(&will_aux_concept)
                            && out.words[aux_idx].features.contains(&voice_pass_feature)))
                {
                    rewrite_pass_aux_to.push((aux_idx, ConceptId::COPULA));
                }
            } else if to_base == "ru" && from_base != "ru" {
                // Synthetic passive from a postpositional language (e.g. Japanese
                // `本が子供に読まれた。` / `手紙は友達に書かれた。`) into Russian:
                // drop `uast:by_agent` (`に`) and mark `Case=Ins` on the agent `Obl`.
                let use_ru_short_pass = target_has_pass_part && !target_has_synth_pass;
                if use_ru_short_pass
                    && !out.words[verb_idx]
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::ASPECT)
                {
                    out.words[verb_idx]
                        .features
                        .push(Feature::new(FeatureName::ASPECT, FeatureValue::PERF));
                }
                for (obl_idx, obl) in out.words.iter().enumerate() {
                    if obl.head == Some(verb_idx) && obl.relation.relation == UniversalRelation::Obl
                    {
                        for (case_idx, dep) in out.words.iter().enumerate() {
                            if dep.head == Some(obl_idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep.concept.as_ref() == Some(&by_agent_concept)
                                && !(0..out.words.len())
                                    .any(|j| out.words[j].head == Some(case_idx))
                            {
                                drop_by_agent.insert(case_idx);
                                passive_ins_agent_origins.insert(obl_idx);
                            }
                        }
                    }
                }
            }
        }
        // Spanish locative copula (`estar`) alignment:
        // - Lowering from Spanish `estar` (`uast:loc_copula`) into non-Spanish
        //   targets maps back to `ConceptId::COPULA` (`is`/`ist`/`est`/`estas`).
        // - Lowering into Spanish maps a copula whose predicate head carries a
        //   `Case` adposition (`en la casa`) to `uast:loc_copula` (`está`/`están`).
        let mut rewritten_cop_indices = std::collections::HashSet::new();
        for idx in 0..out.words.len() {
            if out.words[idx].relation.relation != UniversalRelation::Cop {
                continue;
            }
            if from_base == "es"
                && to_base != "es"
                && out.words[idx].concept.as_ref() == Some(&loc_copula_concept)
            {
                out.words[idx].concept = Some(ConceptId::COPULA);
                rewritten_cop_indices.insert(idx);
            } else if to_base == "es"
                && out.words[idx].concept.as_ref() == Some(&ConceptId::COPULA)
                && out.words[idx]
                    .head
                    .is_some_and(|head| spanish_requires_estar(&out.words, head))
            {
                out.words[idx].concept = Some(loc_copula_concept.clone());
                rewritten_cop_indices.insert(idx);
            }
        }
        // Directional interrogative `uast:whither` (`куда`/`wohin`/`adónde`/`kien`)
        // lowers to `uast:where` (`where`/`où`) when the target language has no
        // dedicated directional `whither` adverb in its catalog.
        let whither_concept: ConceptId = "uast:whither".parse().expect("uast:whither");
        let where_concept: ConceptId = "uast:where".parse().expect("uast:where");
        let target_has_whither = lexicon.iter().any(|lex| {
            lex.language.is_compatible_with(to) && lex.concepts.contains(&whither_concept)
        });
        if !target_has_whither {
            for word in &mut out.words {
                if word.concept.as_ref() == Some(&whither_concept) {
                    word.concept = Some(where_concept.clone());
                }
            }
        }
        // Preserve semantic deontic negation scope concepts (`uast:prohibit_modal`,
        // `uast:lack_obligation_modal`, `uast:may_not_ambiguous`) on the
        // transferred words across chained hops, bypassing untyped phrase
        // overrides on these modal auxiliaries so target lexical choice always
        // flows through `modal_lookup_concept`.
        let rewritten_modal_indices: std::collections::HashSet<usize> = (0..out.words.len())
            .filter(|&idx| {
                out.words[idx].relation.relation == UniversalRelation::Aux
                    && out.words[idx].concept.as_ref().is_some_and(|c| {
                        matches!(
                            c.as_str(),
                            "uast:prohibit_modal"
                                | "uast:lack_obligation_modal"
                                | "uast:may_not_ambiguous"
                        )
                    })
            })
            .collect();
        let mut rewritten_pass_aux_indices = std::collections::HashSet::new();
        for (aux_idx, new_concept) in rewrite_pass_aux_to {
            rewritten_pass_aux_indices.insert(aux_idx);
            out.words[aux_idx].concept = Some(new_concept);
            if to_base == "de" {
                if !out.words[aux_idx].features.contains(&voice_pass_feature) {
                    out.words[aux_idx].features.push(voice_pass_feature.clone());
                }
            } else {
                out.words[aux_idx]
                    .features
                    .retain(|f| f.name != FeatureName::VOICE);
            }
        }
        if to_base == "ja" {
            // Fold analytic `want` + infinitive `Xcomp` (`I want to read the
            // book.`, `Я хочу читать книгу.`, `Ich will das Buch lesen.`,
            // `Je veux lire le livre.`, `Quiero leer el libro.`, `Mi volas legi
            // la libron.`) into Japanese synthetic desiderative (`Mood=Des`:
            // `読みたい`/`読みたかった`/`読みたくない`/`読みたくなかった`).
            let want_xcomps: Vec<(usize, usize)> = (0..out.words.len())
                .filter_map(|want_idx| {
                    if out.words[want_idx].concept.as_ref() != Some(&want_concept)
                        || out.words[want_idx].upos != UPos::Verb
                    {
                        return None;
                    }
                    let xcomp_idx = (0..out.words.len()).find(|&x| {
                        out.words[x].head == Some(want_idx)
                            && out.words[x].relation.relation == UniversalRelation::Xcomp
                            && out.words[x].upos == UPos::Verb
                    })?;
                    Some((want_idx, xcomp_idx))
                })
                .collect();
            for (want_idx, xcomp_idx) in want_xcomps {
                let xcomp_is_neg = out.words[xcomp_idx].features.contains(&neg_feature)
                    || out.words.iter().any(|dep| {
                        dep.head == Some(xcomp_idx)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Advmod | UniversalRelation::Aux
                            )
                            && (dep.concept.as_ref() == Some(&not_concept)
                                || dep.features.contains(&neg_feature))
                    });
                if xcomp_is_neg {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot preserve complement negation scope under synthetic desiderative for {:?}",
                        out.words[xcomp_idx].form
                    )));
                }
                let want_head = out.words[want_idx].head;
                let want_rel = out.words[want_idx].relation.clone();
                let want_tense = carried_from_do
                    .get(&want_idx)
                    .and_then(|fs| fs.iter().find(|f| f.name == FeatureName::TENSE).cloned())
                    .or_else(|| {
                        out.words[want_idx]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::TENSE)
                            .cloned()
                    })
                    .unwrap_or_else(|| pres_feature.clone());
                if want_tense == fut_feature || source_future_origins.contains(&want_idx) {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express future tense on synthetic desiderative for {:?}",
                        out.words[xcomp_idx].form
                    )));
                }
                let want_is_neg = out.words[want_idx].features.contains(&neg_feature);
                for dep_idx in 0..out.words.len() {
                    if dep_idx != xcomp_idx && out.words[dep_idx].head == Some(want_idx) {
                        out.words[dep_idx].head = Some(xcomp_idx);
                    }
                }
                out.words[xcomp_idx].head = want_head;
                out.words[xcomp_idx].relation = want_rel;
                out.words[xcomp_idx].features.retain(|f| {
                    !matches!(
                        f.name.as_str(),
                        "VerbForm" | "Tense" | "Person" | "Number" | "Gender" | "Mood"
                    )
                });
                out.words[xcomp_idx].features.push(des_feature.clone());
                out.words[xcomp_idx].features.push(want_tense);
                if want_is_neg && !out.words[xcomp_idx].features.contains(&neg_feature) {
                    out.words[xcomp_idx].features.push(neg_feature.clone());
                }
                drop_want_verb.insert(want_idx);
            }
            // Fold analytic causative `uast:cause` (`make`/`заставлять`/`lassen`/
            // `faire`/`hacer`/`igi`) + infinitive `Xcomp` into Japanese synthetic
            // causative (`Voice=Cau`: `走らせる`/`読ませる`/`走らせた`/`走らせない`),
            // marking an intransitive causee with `Obj` (`を`) and a transitive
            // causee with `Iobj` (`に`).
            let cause_xcomps: Vec<(usize, usize)> = (0..out.words.len())
                .filter_map(|cause_idx| {
                    if out.words[cause_idx].concept.as_ref() != Some(&cause_concept)
                        || out.words[cause_idx].upos != UPos::Verb
                    {
                        return None;
                    }
                    let xcomp_idx = (0..out.words.len()).find(|&x| {
                        out.words[x].head == Some(cause_idx)
                            && out.words[x].relation.relation == UniversalRelation::Xcomp
                            && out.words[x].upos == UPos::Verb
                    })?;
                    Some((cause_idx, xcomp_idx))
                })
                .collect();
            for (cause_idx, xcomp_idx) in cause_xcomps {
                if source_imperative_origins.contains(&cause_idx)
                    || source_cnd_origins.contains(&cause_idx)
                    || source_future_origins.contains(&cause_idx)
                {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express imperative, conditional, or future mood/tense on synthetic causative for {:?}",
                        out.words[xcomp_idx].form
                    )));
                }
                let cause_head = out.words[cause_idx].head;
                let cause_rel = out.words[cause_idx].relation.clone();
                let cause_tense = carried_from_do
                    .get(&cause_idx)
                    .and_then(|fs| fs.iter().find(|f| f.name == FeatureName::TENSE).cloned())
                    .or_else(|| {
                        out.words[cause_idx]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::TENSE)
                            .cloned()
                    })
                    .unwrap_or_else(|| pres_feature.clone());
                let cause_is_neg = out.words[cause_idx].features.contains(&neg_feature);
                let xcomp_has_theme = out.words.iter().any(|w| {
                    w.head == Some(xcomp_idx) && w.relation.relation == UniversalRelation::Obj
                });
                for dep_idx in 0..out.words.len() {
                    if dep_idx != xcomp_idx && out.words[dep_idx].head == Some(cause_idx) {
                        out.words[dep_idx].head = Some(xcomp_idx);
                        if matches!(
                            out.words[dep_idx].relation.relation,
                            UniversalRelation::Obj | UniversalRelation::Iobj
                        ) {
                            out.words[dep_idx].relation.relation = if xcomp_has_theme {
                                UniversalRelation::Iobj
                            } else {
                                UniversalRelation::Obj
                            };
                        }
                    }
                }
                out.words[xcomp_idx].head = cause_head;
                out.words[xcomp_idx].relation = cause_rel;
                out.words[xcomp_idx].features.retain(|f| {
                    !matches!(
                        f.name.as_str(),
                        "VerbForm" | "Tense" | "Person" | "Number" | "Gender" | "Mood" | "Voice"
                    )
                });
                out.words[xcomp_idx].features.push(cau_feature.clone());
                out.words[xcomp_idx].features.push(cause_tense);
                if cause_is_neg && !out.words[xcomp_idx].features.contains(&neg_feature) {
                    out.words[xcomp_idx].features.push(neg_feature.clone());
                }
                drop_want_verb.insert(cause_idx);
            }
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation == UniversalRelation::Aux
                    && word.concept.as_ref() == Some(&can_modal_concept)
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                    && let Some(head) = word.head
                    && out.words.get(head).is_some_and(|h| h.upos == UPos::Verb)
                {
                    drop_modal_can.insert(idx);
                    let mut carried = vec![pot_feature.clone()];
                    if let Some(tense) = word
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::TENSE)
                        .cloned()
                    {
                        carried.push(tense);
                    } else {
                        carried.push(pres_feature.clone());
                    }
                    carried_from_can.insert(head, carried);
                }
            }
            for (idx, word) in out.words.iter().enumerate() {
                let is_neg = word.relation.relation == UniversalRelation::Advmod
                    && (word.concept.as_ref() == Some(&not_concept)
                        || word.features.contains(&neg_feature));
                if !is_neg || (0..out.words.len()).any(|j| out.words[j].head == Some(idx)) {
                    continue;
                }
                if let Some(head) = word.head
                    && let Some(head_word) = out.words.get(head)
                    && (matches!(head_word.upos, UPos::Verb | UPos::Adj)
                        || head_word.concept.as_ref() == Some(&exist_concept))
                {
                    let neg_target = if head_word.upos == UPos::Adj {
                        out.words
                            .iter()
                            .position(|dep| {
                                dep.head == Some(head)
                                    && dep.relation.relation == UniversalRelation::Cop
                            })
                            .unwrap_or(head)
                    } else {
                        head
                    };
                    fold_neg_words.insert(idx);
                    fold_neg_heads.insert(neg_target);
                }
            }
            // Japanese negative-polarity adverbs (`決して` `uast:never`, `どこにも`
            // `uast:nowhere`) and negative indefinite pronouns (`誰も` `uast:nobody`,
            // `何も` `uast:nothing`) require concordant synthetic `Polarity=Neg` on
            // their head verb/adjective (`誰も家を見ない。`, `犬がどこにも寝ない。`).
            for (idx, word) in out.words.iter().enumerate() {
                if (is_neg_concord_adv(word)
                    || is_neg_concord_pronoun(word)
                    || has_neg_concord_det(&out.words, idx))
                    && let Some(head) = word.head
                    && let Some(head_word) = out.words.get(head)
                    && matches!(head_word.upos, UPos::Verb | UPos::Adj)
                {
                    let neg_target = if head_word.upos == UPos::Adj {
                        out.words
                            .iter()
                            .position(|dep| {
                                dep.head == Some(head)
                                    && dep.relation.relation == UniversalRelation::Cop
                            })
                            .unwrap_or(head)
                    } else {
                        head
                    };
                    fold_neg_heads.insert(neg_target);
                }
            }
        } else if matches!(to_base, "tr" | "sah" | "ug" | "tyv" | "alt" | "kaa" | "gag") {
            // Turkish, Yakut (Sakha), Uyghur, and Tuvan inflect negation
            // directly on finite verbs (`görüyor` -> `görmüyor`, `көрөр` ->
            // `көрбөт`, `كۆرىدۇ` -> `كۆرمەيدۇ`, `көөр` -> `көрбес`) while
            // keeping analytic negation (`değil`/`буолбатах`/`ئەمەس`/`эвес`)
            // on adjectival and nominal predicates.
            for (idx, word) in out.words.iter().enumerate() {
                let is_neg = word.relation.relation == UniversalRelation::Advmod
                    && (word.concept.as_ref() == Some(&not_concept)
                        || word.features.contains(&neg_feature));
                if !is_neg || (0..out.words.len()).any(|j| out.words[j].head == Some(idx)) {
                    continue;
                }
                if let Some(head) = word.head
                    && out.words.get(head).is_some_and(|h| h.upos == UPos::Verb)
                {
                    fold_neg_words.insert(idx);
                    fold_neg_heads.insert(head);
                }
            }
        } else if to_base == "fa" {
            // Persian folds negation directly onto verbs (`می‌بیند` -> `نمی‌بیند`)
            // and copulas (`است` -> `نیست`, `بود` -> `نبود`).
            for (idx, word) in out.words.iter().enumerate() {
                let is_neg = word.relation.relation == UniversalRelation::Advmod
                    && (word.concept.as_ref() == Some(&not_concept)
                        || word.features.contains(&neg_feature));
                if !is_neg || (0..out.words.len()).any(|j| out.words[j].head == Some(idx)) {
                    continue;
                }
                if let Some(head) = word.head
                    && let Some(head_word) = out.words.get(head)
                    && matches!(head_word.upos, UPos::Verb | UPos::Adj | UPos::Noun)
                {
                    let neg_target = if matches!(head_word.upos, UPos::Adj | UPos::Noun) {
                        out.words
                            .iter()
                            .position(|dep| {
                                dep.head == Some(head)
                                    && dep.relation.relation == UniversalRelation::Cop
                            })
                            .unwrap_or(head)
                    } else {
                        head
                    };
                    fold_neg_words.insert(idx);
                    fold_neg_heads.insert(neg_target);
                }
            }
        } else if !needs_separate_negator_with_connegative(to_base) {
            // Data-driven fused negative copula: whenever the target language's
            // copula paradigm explicitly lists a `Polarity=Neg` form for the
            // clause's tense (e.g. Gujarati `નથી`, Malayalam `അല്ല`, Kannada
            // `ಅಲ್ಲ`, Nepali `छैन`, Serbian `није`, Irish `níl`, Lithuanian
            // `nėra`, Kikuyu `ti`, Akan `nyɛ`, Ossetian `нӕу`), fold analytic
            // `not` onto the copula automatically.
            // Uralic connegative languages (`fi` `ei ole`, `et` `ei ole`,
            // `se` `ii leat`), Breton bipartite negation (`br` `n'eo ket`),
            // and Scottish Gaelic (`gd` `chan eil`) keep their negator
            // alongside the dependent negative copula form.
            for (idx, word) in out.words.iter().enumerate() {
                let is_neg = word.relation.relation == UniversalRelation::Advmod
                    && (word.concept.as_ref() == Some(&not_concept)
                        || word.features.contains(&neg_feature));
                if !is_neg || (0..out.words.len()).any(|j| out.words[j].head == Some(idx)) {
                    continue;
                }
                if let Some(head) = word.head
                    && let Some(cop_idx) = out.words.iter().position(|dep| {
                        dep.head == Some(head) && dep.relation.relation == UniversalRelation::Cop
                    })
                {
                    let cop_tense = out.words[cop_idx]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::TENSE)
                        .cloned()
                        .unwrap_or_else(|| pres_feature.clone());
                    let target_cop_has_neg = lexicon.iter().any(|lex| {
                        lex.language.is_compatible_with(to)
                            && lex.concepts.contains(&ConceptId::COPULA)
                            && lex.inflections.iter().any(|inf| {
                                inf.features.contains(&neg_feature)
                                    && inf.features.contains(&cop_tense)
                            })
                    });
                    if target_cop_has_neg {
                        fold_neg_words.insert(idx);
                        fold_neg_heads.insert(cop_idx);
                        continue;
                    }
                }
                // Fold analytic `not` into inflectional `Polarity=Neg` on
                // `Verb`/`Adj` only for languages without an independent
                // `uast:not` negator particle (e.g. Kalaallisut `anginngilaq`,
                // `takunngilaa`). Languages with a separate negator plus
                // dependent mutation/connegative morphology (e.g. Irish
                // `ní fheiceann`, Breton `n'eo ket`) keep their negator particle.
                let target_has_not_particle = lexicon.iter().any(|lex| {
                    lex.language.is_compatible_with(to) && lex.concepts.contains(&not_concept)
                });
                let neg_particle_allows_head = |upos: UPos| {
                    let neg_rules: Vec<_> = target
                        .order
                        .rules
                        .iter()
                        .filter(|rule| {
                            rule.relation == UniversalRelation::Advmod
                                && rule
                                    .when
                                    .iter()
                                    .any(|f| f.has(&FeatureName::POLARITY, &FeatureValue::NEG))
                        })
                        .collect();
                    neg_rules.is_empty()
                        || neg_rules.iter().any(|r| {
                            r.when_head_upos.is_empty() || r.when_head_upos.contains(&upos)
                        })
                };
                if let Some(head) = word.head
                    && let Some(head_word) = out.words.get(head)
                    && (matches!(head_word.upos, UPos::Verb | UPos::Adj)
                        || head_word.concept.as_ref() == Some(&exist_concept))
                {
                    let particle_disallowed =
                        target_has_not_particle && !neg_particle_allows_head(head_word.upos);
                    let target_head_has_neg_inflection = (to_base == "ja"
                        && head_word.concept.as_ref() == Some(&exist_concept))
                        || (target.inflects.contains(&FeatureName::POLARITY)
                            && head_word.concept.as_ref().is_some_and(|c| {
                                lexicon.iter().any(|lex| {
                                    lex.language.is_compatible_with(to)
                                        && lex.upos == Some(head_word.upos)
                                        && lex.concepts.contains(c)
                                        && lex.inflections.iter().any(|inf| {
                                            inf.features.iter().any(|f| {
                                                f.has(&FeatureName::POLARITY, &FeatureValue::NEG)
                                            })
                                        })
                                })
                            }));
                    if (!target_has_not_particle || particle_disallowed)
                        && target_head_has_neg_inflection
                    {
                        fold_neg_words.insert(idx);
                        fold_neg_heads.insert(head);
                    } else if particle_disallowed {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot negate {:?} predicate {:?} with its nominal/adjectival negator",
                            head_word.upos, head_word.form
                        )));
                    }
                }
            }
        }
        // Russian present-tense negated possession (`uast:have`) fuses `не` +
        // `есть` into `нет` (`У собаки нет дома.`), while past (`не было`) and
        // future (`не будет`) keep analytic `не`.
        if to_base == "ru" {
            for (idx, word) in out.words.iter().enumerate() {
                let is_neg = word.relation.relation == UniversalRelation::Advmod
                    && (word.concept.as_ref() == Some(&not_concept)
                        || word.features.contains(&neg_feature));
                if !is_neg || (0..out.words.len()).any(|j| out.words[j].head == Some(idx)) {
                    continue;
                }
                if let Some(head) = word.head
                    && let Some(head_word) = out.words.get(head)
                    && ((head_word.upos == UPos::Verb
                        && head_word
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:have"))
                        || head_word.concept.as_ref() == Some(&exist_concept))
                {
                    let head_is_past_or_fut = source_future_origins.contains(&head)
                        || head_word.features.contains(&past_feature)
                        || head_word.features.contains(&fut_feature)
                        || out.words.iter().any(|dep| {
                            dep.head == Some(head)
                                && dep.relation.relation == UniversalRelation::Aux
                                && (dep.features.contains(&past_feature)
                                    || dep.features.contains(&fut_feature))
                        })
                        || carried_from_do.get(&head).is_some_and(|feats| {
                            feats.contains(&past_feature) || feats.contains(&fut_feature)
                        })
                        || carried_from_future_aux.contains_key(&head);
                    if !head_is_past_or_fut {
                        fold_neg_words.insert(idx);
                        fold_neg_heads.insert(head);
                    }
                }
            }
        }

        // Pre-pass for cross-lingual converb / adverbial clause alignment:
        // 1. Japanese `Vてから` (`VerbForm=Conv` + `Mark` `uast:after`) ->
        //    finite verb in non-Japanese targets (inheriting matrix tense).
        // 2. Non-Japanese `after` / `nachdem` (`Mark` `uast:after`) ->
        //    Japanese `Vて` (`VerbForm=Conv`) + `から`.
        // 3. Japanese `Vずに` (`VerbForm=Conv` + `Polarity=Neg`, subjectless
        //    `Advcl`) -> English `without` + verified `-ing` participle.
        // 4. Non-Japanese `without V-ing` (`Mark` `uast:without`) ->
        //    Japanese `Vず` (`Polarity=Neg`, `VerbForm=Conv`) + `に`.
        let mut ja_gerund_en_verbs = std::collections::HashSet::new();
        let mut ja_without_en_marks = std::collections::HashSet::new();
        let mut to_ja_after_marks = std::collections::HashSet::new();
        let mut to_ja_without_marks = std::collections::HashSet::new();
        let mut to_ru_until_marks = std::collections::HashSet::new();
        let mut ru_until_advcl_origins = std::collections::HashSet::new();
        if to_base == "ru" {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation == UniversalRelation::Mark
                    && (word.concept.as_ref() == Some(&until_concept)
                        || self
                            .source_concept(
                                from,
                                word.lemma.as_deref().unwrap_or(&word.form),
                                word.upos,
                                word.relation.relation,
                            )
                            .as_ref()
                            == Some(&until_concept))
                    && let Some(advcl_head) = word.head
                    && out.words[advcl_head].relation.relation == UniversalRelation::Advcl
                {
                    to_ru_until_marks.insert(idx);
                    ru_until_advcl_origins.insert(advcl_head);
                }
            }
        }
        let inf_feature: Feature = "VerbForm=Inf".parse().expect("VerbForm=Inf");
        for idx in 0..out.words.len() {
            // Strip Japanese adverbial `VerbForm=Inf` (`大きく` -> `big`) when
            // lowering an i-adjective `Xcomp` out of Japanese.
            if from_base == "ja"
                && to_base != "ja"
                && out.words[idx].upos == UPos::Adj
                && out.words[idx].relation.relation == UniversalRelation::Xcomp
            {
                out.words[idx]
                    .features
                    .retain(|f| f.name != FeatureName::VERB_FORM);
            }
            if out.words[idx].relation.relation != UniversalRelation::Advcl
                || out.words[idx].upos != UPos::Verb
            {
                continue;
            }
            let mark_idx = out.words.iter().position(|dep| {
                dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Mark
            });
            let mark_is_after = mark_idx.is_some_and(|m| {
                let mword = &out.words[m];
                let mlemma = mword.lemma.as_deref().unwrap_or(&mword.form);
                mword.concept.as_ref() == Some(&after_concept)
                    || self
                        .source_concept(from, mlemma, mword.upos, mword.relation.relation)
                        .as_ref()
                        == Some(&after_concept)
            });
            let mark_is_without = mark_idx.is_some_and(|m| {
                let mword = &out.words[m];
                let mlemma = mword.lemma.as_deref().unwrap_or(&mword.form);
                mword.concept.as_ref() == Some(&without_concept)
                    || self
                        .source_concept(from, mlemma, mword.upos, mword.relation.relation)
                        .as_ref()
                        == Some(&without_concept)
            });
            let mark_is_in_order_to = out.words.iter().any(|dep| {
                dep.head == Some(idx)
                    && dep.relation.relation == UniversalRelation::Mark
                    && dep
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:in_order_to")
            });
            if to_base == "ja" && mark_is_in_order_to {
                out.words[idx]
                    .features
                    .retain(|f| f.name != FeatureName::VERB_FORM);
                if !out.words[idx]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::TENSE)
                {
                    out.words[idx].features.push(pres_feature.clone());
                }
                continue;
            }
            let has_sub_subject = out.words.iter().any(|dep| {
                dep.head == Some(idx)
                    && matches!(
                        dep.relation.relation,
                        UniversalRelation::Nsubj | UniversalRelation::Csubj
                    )
            });
            if from_base == "ja" && to_base != "ja" && mark_is_after {
                if has_sub_subject {
                    // A Japanese `-te` converb (`VerbForm=Conv`) is tenseless
                    // and inherits its tense from the matrix clause (stripping
                    // any citation-form `Tense=Pres` copied from a single-form
                    // lexicon entry).
                    out.words[idx].features.retain(|f| {
                        f.name != FeatureName::VERB_FORM && f.name != FeatureName::TENSE
                    });
                    // Resolve matrix tense from the matrix head OR its
                    // finite `Cop`/`Aux` dependent (`静かだった` carries
                    // `Tense=Past` on `だった`, not on `静か`).
                    let matrix_tense = out.words[idx]
                        .head
                        .and_then(|h| {
                            out.words[h]
                                .features
                                .iter()
                                .find(|f| f.name == FeatureName::TENSE)
                                .cloned()
                                .or_else(|| {
                                    out.words.iter().find_map(|dep| {
                                        (dep.head == Some(h)
                                            && matches!(
                                                dep.relation.relation,
                                                UniversalRelation::Cop | UniversalRelation::Aux
                                            ))
                                        .then(|| {
                                            dep.features
                                                .iter()
                                                .find(|f| f.name == FeatureName::TENSE)
                                                .cloned()
                                        })
                                        .flatten()
                                    })
                                })
                        })
                        .unwrap_or_else(|| pres_feature.clone());
                    out.words[idx].features.push(matrix_tense);
                } else if to_base == "en" {
                    // Subjectless Japanese `〜てから` lowers to English `after + V-ing`
                    // only when the matrix clause is a verbal predicate with an
                    // explicit subject (`本を読んでから、子供は家を見る。`,
                    // `走ってから、子供は本を読む。`). A stative/copular matrix
                    // clause (`走ってから、家は静かだった。`) does not establish
                    // that the matrix subject performed the action, so we refuse
                    // rather than inventing a dangling actor (*House was quiet
                    // after running.*).
                    let matrix_licenses_gerund = out.words[idx].head.is_some_and(|h| {
                        out.words[h].upos == UPos::Verb
                            && out.words.iter().any(|dep| {
                                dep.head == Some(h)
                                    && matches!(
                                        dep.relation.relation,
                                        UniversalRelation::Nsubj | UniversalRelation::Csubj
                                    )
                            })
                    });
                    if !matrix_licenses_gerund {
                        return Err(LanguageError::new(format!(
                            "cannot lower subjectless temporal verb {:?} to English gerund without a verbal matrix clause establishing the actor",
                            out.words[idx].form
                        )));
                    }
                    out.words[idx].features.retain(|f| {
                        f.name != FeatureName::VERB_FORM && f.name != FeatureName::TENSE
                    });
                    out.words[idx].features.push(pres_feature.clone());
                    out.words[idx].features.push(part_feature.clone());
                    ja_gerund_en_verbs.insert(idx);
                } else if !target.null_subject.allows(&out.words[idx].features) {
                    return Err(LanguageError::new(format!(
                        "target language {to} requires an explicit subject for temporal subordinate verb {:?}",
                        out.words[idx].form
                    )));
                }
            } else if from_base != "ja" && to_base == "ja" && mark_is_after {
                out.words[idx].features.retain(|f| {
                    !matches!(
                        f.name.as_str(),
                        "Tense" | "Person" | "Number" | "VerbForm" | "Mood"
                    )
                });
                out.words[idx].features.push(conv_feature.clone());
                if let Some(m) = mark_idx {
                    to_ja_after_marks.insert(m);
                }
            } else if !has_sub_subject
                && mark_is_after
                && to_base != "en"
                && to_base != "ja"
                && !target.null_subject.allows(&out.words[idx].features)
            {
                return Err(LanguageError::new(format!(
                    "target language {to} requires an explicit subject for temporal subordinate verb {:?}",
                    out.words[idx].form
                )));
            } else if from_base == "ja"
                && to_base == "en"
                && out.words[idx].features.contains(&conv_feature)
                && out.words[idx].features.contains(&neg_feature)
                && !has_sub_subject
            {
                out.words[idx].features.retain(|f| {
                    f.name != FeatureName::POLARITY
                        && f.name != FeatureName::VERB_FORM
                        && f.name != FeatureName::TENSE
                });
                out.words[idx].features.push(pres_feature.clone());
                out.words[idx].features.push(part_feature.clone());
                ja_gerund_en_verbs.insert(idx);
                if let Some(m) = mark_idx
                    && out.words[m].lemma.as_deref().unwrap_or(&out.words[m].form) == "に"
                {
                    ja_without_en_marks.insert(m);
                }
            } else if from_base != "ja" && to_base == "ja" && mark_is_without {
                out.words[idx].features.retain(|f| {
                    !matches!(
                        f.name.as_str(),
                        "Tense" | "Person" | "Number" | "VerbForm" | "Mood"
                    )
                });
                if !out.words[idx].features.contains(&neg_feature) {
                    out.words[idx].features.push(neg_feature.clone());
                }
                out.words[idx].features.push(conv_feature.clone());
                if let Some(m) = mark_idx {
                    to_ja_without_marks.insert(m);
                }
            }
        }

        // What a chain through this language cannot carry out of it. A caller
        // asks for it when it wants the loss, and a later hop would otherwise
        // believe the feature survived.
        let mut losses: Vec<uast_core::Loss> = Vec::new();
        let mut explicit_origins = std::collections::HashSet::new();
        let mut source_negated_origins = std::collections::HashSet::new();
        let mut source_potential_origins = std::collections::HashSet::new();
        // Cross-European causative causee relation mapping: French (`faire`)
        // and Spanish (`hacer`) mark a transitive causative's causee as `Iobj`
        // (`à l'enfant` / `al niño`), while EN/RU/DE/EO mark it as `Obj`.
        if to_base != "ja" {
            let cause_verbs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && out.words[idx].concept.as_ref() == Some(&cause_concept)
                })
                .collect();
            for cause_idx in cause_verbs {
                let xcomp_has_theme = out.words.iter().enumerate().any(|(x_idx, x)| {
                    x.head == Some(cause_idx)
                        && x.relation.relation == UniversalRelation::Xcomp
                        && out.words.iter().any(|t| {
                            t.head == Some(x_idx) && t.relation.relation == UniversalRelation::Obj
                        })
                });
                if matches!(to_base, "fr" | "es") && xcomp_has_theme {
                    for dep in &mut out.words {
                        if dep.head == Some(cause_idx)
                            && dep.relation.relation == UniversalRelation::Obj
                        {
                            dep.relation.relation = UniversalRelation::Iobj;
                        }
                    }
                } else if !matches!(to_base, "fr" | "es") {
                    for dep in &mut out.words {
                        if dep.head == Some(cause_idx)
                            && dep.relation.relation == UniversalRelation::Iobj
                        {
                            dep.relation.relation = UniversalRelation::Obj;
                        }
                    }
                }
            }
        }
        let mut source_desiderative_origins = std::collections::HashSet::new();
        let mut source_causative_origins = std::collections::HashSet::new();
        let mut source_progressive_origins = std::collections::HashSet::new();
        let mut source_interrogative_origins = std::collections::HashSet::new();
        let mut source_past_origins = std::collections::HashSet::new();
        for (idx, word) in source.words.iter().enumerate() {
            if word.features.iter().any(|f| {
                f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Int")
            }) {
                source_interrogative_origins.insert(idx);
            }
        }
        let mut drop_emp_zhe = std::collections::HashSet::new();
        if from_base == "ru" && to_base != "ru" {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation == UniversalRelation::Discourse
                    && word
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:emp_zhe")
                    && !(0..out.words.len()).any(|j| out.words[j].head == Some(idx))
                {
                    drop_emp_zhe.insert(idx);
                }
            }
        }
        let mut drop_mask = vec![false; out.words.len()];
        for (at, dropped) in drop_mask.iter_mut().enumerate() {
            if drop_dummy_do.contains(&at)
                || drop_subj_concord.contains(&at)
                || drop_progressive_be.contains(&at)
                || drop_quotative_marks.contains(&at)
                || drop_modal_can.contains(&at)
                || drop_future_aux.contains(&at)
                || drop_cnd_aux.contains(&at)
                || drop_french_neg_clitics.contains(&at)
                || drop_spanish_personal_a.contains(&at)
                || drop_hebrew_et.contains(&at)
                || drop_recipient_to.contains(&at)
                || drop_passive_aux.contains(&at)
                || drop_by_agent.contains(&at)
                || drop_of_adp.contains(&at)
                || drop_exist_expl.contains(&at)
                || drop_want_verb.contains(&at)
                || drop_cmp_more.contains(&at)
                || drop_than_adp.contains(&at)
                || drop_inf_to.contains(&at)
                || drop_poss_adp.contains(&at)
                || drop_sup_most.contains(&at)
                || drop_sup_det.contains(&at)
                || drop_perf_aux.contains(&at)
                || drop_emp_zhe.contains(&at)
                || fold_neg_words.contains(&at)
            {
                *dropped = true;
                continue;
            }
            if let Some(carried) = carried_from_do.get(&at) {
                out.words[at].features.retain(|f| {
                    f.name != FeatureName::VERB_FORM && !carried.iter().any(|c| c.name == f.name)
                });
                out.words[at].features.extend(carried.iter().cloned());
            }
            if let Some(carried) = carried_from_be.get(&at) {
                out.words[at].features.retain(|f| {
                    f.name != FeatureName::VERB_FORM && !carried.iter().any(|c| c.name == f.name)
                });
                out.words[at].features.extend(carried.iter().cloned());
            }
            if let Some(carried) = carried_from_can.get(&at) {
                out.words[at].features.retain(|f| {
                    f.name != FeatureName::VERB_FORM && !carried.iter().any(|c| c.name == f.name)
                });
                out.words[at].features.extend(carried.iter().cloned());
            }
            if let Some(carried) = carried_from_future_aux.get(&at) {
                out.words[at].features.retain(|f| {
                    f.name != FeatureName::VERB_FORM && !carried.iter().any(|c| c.name == f.name)
                });
                out.words[at].features.extend(carried.iter().cloned());
            }
            if let Some(carried) = carried_from_cnd_aux.get(&at) {
                let had_int = out.words[at].features.iter().any(|f| {
                    f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Int")
                });
                out.words[at].features.retain(|f| {
                    f.name != FeatureName::VERB_FORM
                        && f.name != FeatureName::TENSE
                        && !carried.iter().any(|c| c.name == f.name)
                });
                out.words[at].features.extend(carried.iter().cloned());
                if had_int {
                    if let Some(mood) = out.words[at]
                        .features
                        .iter_mut()
                        .find(|f| f.name == FeatureName::MOOD)
                    {
                        let int_val: FeatureValue = "Int".parse().expect("Int");
                        if !mood.values.contains(&int_val) {
                            mood.values.push(int_val);
                            mood.values.sort();
                        }
                    } else {
                        out.words[at].features.push(int_feature.clone());
                    }
                }
            }
            if ru_cnd_strip_past.contains(&at) {
                out.words[at]
                    .features
                    .retain(|f| f.name != FeatureName::TENSE);
            }
            if strip_cnd_mood.contains(&at) {
                for feature in &mut out.words[at].features {
                    if feature.name == FeatureName::MOOD {
                        feature.values.retain(|v| v.as_str() != "Cnd");
                    }
                }
                out.words[at].features.retain(|f| !f.values.is_empty());
                if to_base == "ru" {
                    out.words[at]
                        .features
                        .retain(|f| f.name != FeatureName::TENSE);
                    out.words[at].features.push(past_feature.clone());
                }
            }
            if let Some(carried) = carried_from_passive_aux.get(&at) {
                out.words[at].features.retain(|f| {
                    f.name != FeatureName::VERB_FORM
                        && !(to_base == "ja" && f.name == FeatureName::ASPECT)
                        && !carried.iter().any(|c| c.name == f.name)
                });
                out.words[at].features.extend(carried.iter().cloned());
            }
            if let Some(carried) = carried_from_cmp_more.get(&at) {
                out.words[at]
                    .features
                    .retain(|f| !carried.iter().any(|c| c.name == f.name));
                out.words[at].features.extend(carried.iter().cloned());
            }
            if let Some(carried) = carried_from_sup_most.get(&at) {
                out.words[at]
                    .features
                    .retain(|f| !carried.iter().any(|c| c.name == f.name));
                out.words[at].features.extend(carried.iter().cloned());
            }
            if let Some(carried) = carried_from_perf_aux.get(&at) {
                out.words[at].features.retain(|f| {
                    f.name != FeatureName::VERB_FORM && !carried.iter().any(|c| c.name == f.name)
                });
                out.words[at].features.extend(carried.iter().cloned());
            }
            if ((out.words[at].upos == UPos::Adv
                && out.words[at].concept.as_ref() == Some(&most_concept))
                || out.words[at].upos == UPos::Num)
                && to_base != "ru"
            {
                out.words[at].features.retain(|f| {
                    !matches!(f.name.as_str(), "Gender" | "Number" | "Case" | "Animacy")
                });
            }
            if out.words[at].upos == UPos::Adj
                && out.words[at].features.contains(&cmp_feature)
                && matches!(to_base, "ru" | "de")
            {
                out.words[at]
                    .features
                    .retain(|f| !matches!(f.name.as_str(), "Gender" | "Number" | "Case"));
            }
            if cmp_gen_obl_origins.contains(&at) {
                out.words[at]
                    .features
                    .retain(|f| f.name != FeatureName::CASE);
                out.words[at]
                    .features
                    .push("Case=Gen".parse().expect("Case=Gen"));
            }
            if passive_ins_agent_origins.contains(&at) {
                out.words[at]
                    .features
                    .retain(|f| f.name != FeatureName::CASE);
                out.words[at]
                    .features
                    .push("Case=Ins".parse().expect("Case=Ins"));
            }
            if ru_gen_nmod_origins.contains(&at) {
                out.words[at]
                    .features
                    .retain(|f| f.name != FeatureName::CASE);
                out.words[at]
                    .features
                    .push("Case=Gen".parse().expect("Case=Gen"));
            }
            // Strip source-governed `Case` on `Xcomp` adjectives/nouns (such as
            // Russian instrumental `большим` under `стать`) so the target
            // language assigns its own predicate case.
            if out.words[at].relation.relation == UniversalRelation::Xcomp {
                out.words[at]
                    .features
                    .retain(|f| f.name != FeatureName::CASE);
            }
            // Polite second-person pronouns (`uast:you_formal`: German 3pl
            // `Sie`, Spanish 3sg `usted`, French 2pl `vous`, English 2nd `you`)
            // carry language-specific syntactic `Person`/`Number`/`Polite`;
            // let the target pronoun supply its own grammatical agreement.
            if out.words[at].upos == UPos::Pron
                && out.words[at]
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:you_formal")
            {
                out.words[at]
                    .features
                    .retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Polite"));
            }
            if fold_neg_heads.contains(&at) && !out.words[at].features.contains(&neg_feature) {
                out.words[at].features.push(neg_feature.clone());
            }
            let lemma = out.words[at]
                .lemma
                .clone()
                .unwrap_or_else(|| out.words[at].form.clone());
            if let Some(carried) = carried_from_hindi_aux.get(&at) {
                for feature in carried {
                    out.words[at]
                        .features
                        .retain(|own| own.name != feature.name);
                    out.words[at].features.push(feature.clone());
                }
            }
            if drop_hindi_habitual_auxes.contains(&at) {
                *dropped = true;
                continue;
            }
            let word_features = out.words[at].features.clone();
            if word_features.contains(&past_feature) {
                source_past_origins.insert(at);
            }
            let entry = (!rewritten_pass_aux_indices.contains(&at)
                && !rewritten_cop_indices.contains(&at)
                && !rewritten_modal_indices.contains(&at))
            .then(|| self.choose(from, to, &lemma, &word_features, lexicon))
            .flatten()
            .filter(|(_, _, phrase)| {
                // Do not let an untyped phrase override (such as `de->en`
                // `("der", "the")` or `fr->en` `("le", "the")`) clobber a
                // different part of speech (e.g. relative/object pronoun
                // `UPos::Pron`) when the target lexicon knows `phrase.to`
                // exclusively under another UPos and the word carries a
                // semantic concept.
                if phrase.upos.is_some() || out.words[at].concept.is_none() {
                    return true;
                }
                let word_upos = out.words[at].upos;
                let mut saw_any = false;
                let mut saw_matching_upos = false;
                for lex in lexicon {
                    if lex.language.is_compatible_with(to)
                        && lex.headword.eq_ignore_ascii_case(&phrase.to)
                    {
                        saw_any = true;
                        if lex.upos.is_none() || lex.upos == Some(word_upos) {
                            saw_matching_upos = true;
                            break;
                        }
                    }
                }
                !saw_any || saw_matching_upos
            });
            let mut resolved_lexically = false;
            let mut drop_nara_copula = false;
            let mut drop_i_adj_copula = false;
            let mut drop_ko_adj_copula = false;
            if to_ja_after_marks.contains(&at) {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Sconj;
                out.words[at].lemma = Some("から".to_string());
                out.words[at].form = "から".to_string();
                out.words[at].concept = Some(after_concept.clone());
            } else if to_base == "ja"
                && out.words[at].relation.relation == UniversalRelation::Case
                && out.words[at].concept.as_ref() == Some(&by_agent_concept)
            {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Adp;
                out.words[at].lemma = Some("に".to_string());
                out.words[at].form = "に".to_string();
                out.words[at].features = vec!["Case=Dat".parse().expect("Case=Dat")];
                out.words[at].concept = Some(by_agent_concept.clone());
            } else if to_base == "ja"
                && out.words[at].relation.relation == UniversalRelation::Case
                && out.words[at]
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:to")
            {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Adp;
                out.words[at].lemma = Some("へ".to_string());
                out.words[at].form = "へ".to_string();
                out.words[at].features = vec!["Case=All".parse().expect("Case=All")];
                out.words[at].concept = Some("uast:to".parse().expect("uast:to"));
            } else if to_base == "ja"
                && out.words[at].relation.relation == UniversalRelation::Case
                && out.words[at].concept.as_ref() == Some(&of_adp_concept)
            {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Adp;
                out.words[at].lemma = Some("の".to_string());
                out.words[at].form = "の".to_string();
                out.words[at].features = vec!["Case=Gen".parse().expect("Case=Gen")];
                out.words[at].concept = Some(of_adp_concept.clone());
            } else if to_base == "ja"
                && out.words[at].relation.relation == UniversalRelation::Case
                && out.words[at]
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:from")
            {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Adp;
                out.words[at].lemma = Some("から".to_string());
                out.words[at].form = "から".to_string();
                out.words[at].features.clear();
                out.words[at].concept = Some("uast:from".parse().expect("uast:from"));
            } else if out.words[at].concept.as_ref() == Some(&exist_concept)
                && matches!(to_base, "en" | "ru" | "de" | "fr" | "es" | "eo" | "ja")
            {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].morphemes.clear();
                match to_base {
                    "en" => {
                        out.words[at].upos = UPos::Aux;
                        out.words[at].lemma = Some("be".to_string());
                        out.words[at].form = "be".to_string();
                        out.words[at]
                            .features
                            .retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Gender"));
                    }
                    "ru" => {
                        out.words[at].upos = UPos::Verb;
                        out.words[at].lemma = Some("есть".to_string());
                        out.words[at].form = "есть".to_string();
                        out.words[at]
                            .features
                            .retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Gender"));
                    }
                    "de" => {
                        out.words[at].upos = UPos::Verb;
                        out.words[at].lemma = Some("geben".to_string());
                        out.words[at].form = "geben".to_string();
                        out.words[at]
                            .features
                            .retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Gender"));
                        out.words[at]
                            .features
                            .push("Person=3".parse().expect("Person=3"));
                        out.words[at]
                            .features
                            .push("Number=Sing".parse().expect("Number=Sing"));
                    }
                    "fr" => {
                        out.words[at].upos = UPos::Verb;
                        out.words[at].lemma = Some("avoir".to_string());
                        out.words[at].form = "avoir".to_string();
                        out.words[at]
                            .features
                            .retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Gender"));
                        out.words[at]
                            .features
                            .push("Person=3".parse().expect("Person=3"));
                        out.words[at]
                            .features
                            .push("Number=Sing".parse().expect("Number=Sing"));
                    }
                    "es" => {
                        out.words[at].upos = UPos::Verb;
                        out.words[at].lemma = Some("haber".to_string());
                        out.words[at].form = "haber".to_string();
                        out.words[at]
                            .features
                            .retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Gender"));
                    }
                    "eo" => {
                        out.words[at].upos = UPos::Aux;
                        out.words[at].lemma = Some("esti".to_string());
                        out.words[at].form = "esti".to_string();
                        out.words[at]
                            .features
                            .retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Gender"));
                    }
                    "ja" => {
                        let theme_idx = (0..out.words.len()).find(|&j| {
                            out.words[j].head == Some(at)
                                && matches!(
                                    out.words[j].relation.relation,
                                    UniversalRelation::Obj | UniversalRelation::Nsubj
                                )
                        });
                        let animate = theme_idx.and_then(|t_idx| {
                            japanese_loc_exist_animacy(&out.words[t_idx], source.words.get(t_idx))
                        });
                        let Some(is_anim) = animate else {
                            return Err(LanguageError::new(
                                "Japanese existential `いる`/`ある` requires known subject animacy",
                            ));
                        };
                        let ja_verb = if is_anim { "いる" } else { "ある" };
                        out.words[at].upos = UPos::Verb;
                        out.words[at].lemma = Some(ja_verb.to_string());
                        out.words[at].form = ja_verb.to_string();
                        out.words[at].features.retain(|f| {
                            !matches!(
                                f.name.as_str(),
                                "Person" | "Number" | "Gender" | "Mood" | "VerbForm"
                            )
                        });
                    }
                    _ => unreachable!(),
                }
                out.words[at].concept = Some(exist_concept.clone());
            } else if to_base == "ja"
                && out.words[at].relation.relation == UniversalRelation::Case
                && out.words[at]
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:in")
                && out.words[at].head.is_some_and(|obl_idx| {
                    out.words[obl_idx].relation.relation == UniversalRelation::Nmod
                        || (out.words[obl_idx].relation.relation == UniversalRelation::Obl
                            && out.words[obl_idx].head.is_some_and(|pred_idx| {
                                out.words[pred_idx].upos == UPos::Verb
                                    && out.words[pred_idx].concept.as_ref() != Some(&exist_concept)
                            }))
                })
            {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Adp;
                out.words[at].lemma = Some("で".to_string());
                out.words[at].form = "で".to_string();
                out.words[at].features.clear();
                out.words[at].concept = Some("uast:in".parse().expect("uast:in"));
            } else if to_base == "ja"
                && out.words[at].relation.relation == UniversalRelation::Case
                && out.words[at]
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:in")
                && out.words[at].head.is_some_and(|loc_idx| {
                    (out.words[loc_idx].relation.relation == UniversalRelation::Obl
                        && out.words[loc_idx].head.is_some_and(|pred_idx| {
                            out.words[pred_idx].concept.as_ref() == Some(&exist_concept)
                        }))
                        || (matches!(
                            out.words[loc_idx].upos,
                            UPos::Noun | UPos::Propn | UPos::Pron
                        ) && out.words.iter().any(|dep| {
                            dep.head == Some(loc_idx)
                                && dep.relation.relation == UniversalRelation::Nsubj
                        }) && (out.words.iter().any(|dep| {
                            dep.head == Some(loc_idx)
                                && dep.relation.relation == UniversalRelation::Cop
                        }) || (from_base == "ru"
                            && out.words[loc_idx]
                                .head
                                .is_none_or(|h| out.words[h].upos != UPos::Verb))))
                })
            {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Adp;
                out.words[at].lemma = Some("に".to_string());
                out.words[at].form = "に".to_string();
                out.words[at].features.clear();
                out.words[at].concept = Some("uast:in".parse().expect("uast:in"));
            } else if to_ja_without_marks.contains(&at) {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Adp;
                out.words[at].lemma = Some("に".to_string());
                out.words[at].form = "に".to_string();
                out.words[at].concept = None;
            } else if ja_without_en_marks.contains(&at) {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Sconj;
                out.words[at].lemma = Some("without".to_string());
                out.words[at].form = "without".to_string();
                out.words[at].concept = Some(without_concept.clone());
            } else if let Some((_, _, phrase)) = entry {
                resolved_lexically = true;
                explicit_origins.insert(at);
                if let Some(upos) = phrase.upos {
                    out.words[at].upos = upos;
                }
                for feature in phrase.features.clone() {
                    if !out.words[at].features.contains(&feature) {
                        out.words[at].features.push(feature);
                    }
                }
                out.words[at].lemma = Some(phrase.to.clone());
                // Preserve the source concept when the overridden target lemma
                // explicitly expresses it (keeping target homograph
                // disambiguation intact); otherwise clear the stale concept so
                // target lookup and chained hops follow the new lemma.
                let target_expresses_carried =
                    out.words[at].concept.as_ref().is_some_and(|carried| {
                        lexicon.iter().any(|lex| {
                            lex.language.is_compatible_with(to)
                                && lex.headword == phrase.to
                                && lex.expresses(carried)
                        })
                    });
                if !target_expresses_carried {
                    out.words[at].concept = None;
                }
            } else if to_ru_until_marks.contains(&at) {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = UPos::Sconj;
                out.words[at].lemma = Some("пока".to_string());
                out.words[at].form = "пока".to_string();
                out.words[at].concept = Some(until_concept.clone());
            } else {
                let concept = out.words[at].concept.clone().or_else(|| {
                    self.source_concept(
                        from,
                        &lemma,
                        out.words[at].upos,
                        out.words[at].relation.relation,
                    )
                });
                if let Some(concept) = concept {
                    out.words[at].concept = Some(concept.clone());
                    // Japanese plain i-adjectives (e.g. `大きい`) do not take the
                    // copula `だ`, whereas na-adjectives (e.g. `静か`) and
                    // nominal predicates do. Refuse `だ` only on Japanese
                    // i-adjective heads.
                    let head_is_japanese_i_adj = to.as_str().split('-').next() == Some("ja")
                        && concept == ConceptId::COPULA
                        && out.words[at].relation.relation == UniversalRelation::Cop
                        && out.words[at]
                            .head
                            .and_then(|head| out.words.get(head))
                            .is_some_and(|head| {
                                if head.upos != UPos::Adj {
                                    return false;
                                }
                                let head_lemma = head.lemma.as_deref().unwrap_or(&head.form);
                                if is_japanese_i_adjective(head_lemma) {
                                    return true;
                                }
                                let head_concept = head.concept.clone().or_else(|| {
                                    self.source_concept(
                                        from,
                                        head_lemma,
                                        head.upos,
                                        head.relation.relation,
                                    )
                                });
                                head_concept
                                    .and_then(|c| {
                                        self.choose_concept(
                                            to,
                                            &c,
                                            head.upos,
                                            head.relation.relation,
                                            &head.features,
                                            lexicon,
                                        )
                                    })
                                    .is_some_and(|expr| is_japanese_i_adjective(&expr.lemma))
                            });
                    // In Japanese conditional `なら` clauses, a plain present
                    // affirmative `na`-adjective omits `だ` (`家が静かなら…`,
                    // not `*家が静かだなら…`), while past/negative keep `だった`
                    // / `ではない`.
                    let head_is_japanese_nara_na_adj = to_base == "ja"
                        && concept == ConceptId::COPULA
                        && out.words[at].relation.relation == UniversalRelation::Cop
                        && !word_features.contains(&neg_feature)
                        && !word_features.iter().any(|f| {
                            (f.name == FeatureName::TENSE
                                && f.values.iter().any(|v| v.as_str() != "Pres"))
                                || f.name.as_str() == "Polite"
                        })
                        && out.words[at].head.is_some_and(|head_idx| {
                            out.words.get(head_idx).is_some_and(|head| {
                                head.upos == UPos::Adj
                                    && head.relation.relation == UniversalRelation::Advcl
                                    && !head.features.contains(&neg_feature)
                            }) && out.words.iter().any(|dep| {
                                if dep.head != Some(head_idx)
                                    || dep.relation.relation != UniversalRelation::Mark
                                {
                                    return false;
                                }
                                let dep_lemma = dep.lemma.as_deref().unwrap_or(&dep.form);
                                dep.concept.as_ref() == Some(&if_concept)
                                    || dep_lemma == "なら"
                                    || self
                                        .source_concept(
                                            from,
                                            dep_lemma,
                                            dep.upos,
                                            dep.relation.relation,
                                        )
                                        .as_ref()
                                        == Some(&if_concept)
                            })
                        });
                    if head_is_japanese_i_adj {
                        if let Some(head_idx) = out.words[at].head {
                            if word_features.contains(&past_feature) {
                                out.words[head_idx]
                                    .features
                                    .retain(|f| f.name != FeatureName::TENSE);
                                out.words[head_idx].features.push(past_feature.clone());
                            }
                            if word_features.contains(&neg_feature)
                                && !out.words[head_idx].features.contains(&neg_feature)
                            {
                                out.words[head_idx].features.push(neg_feature.clone());
                            }
                        }
                        drop_i_adj_copula = true;
                    }
                    // Korean descriptive adjectives (`크다`, `컸다`, `컸냐`)
                    // conjugate directly without a copula (`이다`).
                    let head_is_korean_adj = to_base == "ko"
                        && concept == ConceptId::COPULA
                        && out.words[at].relation.relation == UniversalRelation::Cop
                        && out.words[at]
                            .head
                            .and_then(|head| out.words.get(head))
                            .is_some_and(|head| head.upos == UPos::Adj);
                    if head_is_korean_adj {
                        if let Some(head_idx) = out.words[at].head {
                            if word_features.contains(&past_feature) {
                                out.words[head_idx]
                                    .features
                                    .retain(|f| f.name != FeatureName::TENSE);
                                out.words[head_idx].features.push(past_feature.clone());
                            }
                            if word_features.contains(&int_feature)
                                && !out.words[head_idx].features.contains(&int_feature)
                            {
                                out.words[head_idx].features.push(int_feature.clone());
                            }
                            if word_features.contains(&neg_feature) {
                                source_negated_origins.insert(head_idx);
                            }
                        }
                        drop_ko_adj_copula = true;
                    }
                    let is_infinitive_or_under_aux = word_features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::INF)
                    }) || out.words[at].head.is_some_and(
                        |head_idx| {
                            out.words.iter().enumerate().any(|(j, dep)| {
                                j != at
                                    && !drop_future_aux.contains(&j)
                                    && !drop_modal_can.contains(&j)
                                    && dep.head == Some(head_idx)
                                    && dep.relation.relation == UniversalRelation::Aux
                            })
                        },
                    );
                    let drop_malay_aux_copula = matches!(to_base, "id" | "ms")
                        && concept == ConceptId::COPULA
                        && out.words[at].relation.relation == UniversalRelation::Cop
                        && is_infinitive_or_under_aux
                        && out.words[at]
                            .head
                            .and_then(|head| out.words.get(head))
                            .is_some_and(|head| head.upos == UPos::Adj);
                    let is_cnd_copula = has_cnd(&word_features)
                        || out.words[at]
                            .head
                            .is_some_and(|head| source_cnd_origins.contains(&head));
                    let is_bare_present_copula = !target.predicate.needs_a_verb()
                        && concept == ConceptId::COPULA
                        && out.words[at].relation.relation == UniversalRelation::Cop
                        && !is_infinitive_or_under_aux
                        && !is_cnd_copula
                        && !word_features.iter().any(|feature| {
                            feature.name == FeatureName::TENSE
                                && feature.values.iter().any(|value| value.as_str() != "Pres")
                        });
                    let drop_chinese_wh_q_particle = matches!(to_base, "zh" | "th")
                        && concept == q_particle_concept
                        && out.words[at].relation.relation == UniversalRelation::Discourse
                        && out.words[at].head.is_some_and(|head| {
                            source.words.iter().any(|dep| {
                                dep.head == Some(head)
                                    && dep.relation.relation == UniversalRelation::Advmod
                                    && dep.features.iter().any(|f| {
                                        f.name == FeatureName::PRON_TYPE
                                            && f.values.iter().any(|v| v.as_str() == "Int")
                                    })
                            })
                        });
                    if head_is_japanese_nara_na_adj {
                        drop_nara_copula = true;
                    }
                    let lookup_concept = modal_lookup_concept(Some(to_base), &concept);
                    let preferred_valency = if out.words[at].upos == UPos::Verb {
                        let has_obj_or_pass = out.words.iter().any(|dep| {
                            dep.head == Some(at) && dep.relation.relation == UniversalRelation::Obj
                        }) || out.words[at].features.iter().any(|f| {
                            f.name == FeatureName::VOICE
                                && f.values.contains(&uast_core::FeatureValue::PASS)
                        });
                        Some(if has_obj_or_pass {
                            uast_core::Valency::Transitive
                        } else {
                            uast_core::Valency::Intransitive
                        })
                    } else {
                        None
                    };
                    if !head_is_japanese_i_adj
                        && !head_is_korean_adj
                        && !head_is_japanese_nara_na_adj
                        && !is_bare_present_copula
                        && !drop_malay_aux_copula
                        && !drop_chinese_wh_q_particle
                        && let Some(target_expr) = self.choose_concept_with_valency(
                            to,
                            &lookup_concept,
                            out.words[at].upos,
                            out.words[at].relation.relation,
                            &word_features,
                            lexicon,
                            preferred_valency,
                        )
                    {
                        resolved_lexically = true;
                        if let Some(upos) = target_expr.upos {
                            out.words[at].upos = upos;
                        }
                        for feature in target_expr.features {
                            if !out.words[at].features.contains(&feature) {
                                out.words[at].features.push(feature);
                            }
                        }
                        out.words[at].lemma = Some(target_expr.lemma);
                    }
                } else {
                    let sense_set = self.source_concepts(
                        from,
                        &lemma,
                        out.words[at].upos,
                        out.words[at].relation.relation,
                    );
                    if let Some(target_expr) = self.choose_shared_polysemy(
                        to,
                        &sense_set,
                        out.words[at].upos,
                        target,
                        lexicon,
                    ) {
                        resolved_lexically = true;
                        explicit_origins.insert(at);
                        if let Some(upos) = target_expr.upos {
                            out.words[at].upos = upos;
                        }
                        out.words[at].lemma = Some(target_expr.lemma);
                    }
                }
            }
            // Structural omission for grammatical function words absent from
            // the target grammar:
            // - definite articles in an article-less, non-particle language
            //   (e.g., Russian);
            // - present-tense copulas in a bare-predicate language (e.g.,
            //   Russian *Книга большая*), while keeping past/future copulas;
            // - core grammatical case particles (`Nsubj`/`Obj`, such as Korean
            //   *가*/*을*) when lowering into a non-particle target.
            if !resolved_lexically
                && out.words[at].relation.relation == UniversalRelation::Case
                && let Some(src_marker) = source_profile.case_marking.marker(&lemma)
                && let CaseMarking::Particles(target_markers) = &target.case_marking
                && let Some(tgt_marker) = target_markers.iter().find(|m| {
                    (src_marker.relation.is_some() && m.relation == src_marker.relation)
                        || m.feature == src_marker.feature
                })
            {
                resolved_lexically = true;
                explicit_origins.insert(at);
                out.words[at].upos = tgt_marker.upos;
                out.words[at].lemma = Some(tgt_marker.particle.clone());
                out.words[at].form = tgt_marker.particle.clone();
            }
            if !resolved_lexically {
                let is_leaf_in_tree = !(0..out.words.len()).any(|j| out.words[j].head == Some(at));
                let drop_article = is_leaf_in_tree
                    && out.words[at].relation.relation == UniversalRelation::Det
                    && ((target.articles == ArticleSystem::None
                        && out.words[at].concept.as_ref() == Some(&ConceptId::DEFINITE_ARTICLE))
                        || (!target_has_indef_article
                            && out.words[at].concept.as_ref() == Some(&indef_article_concept)));
                let is_non_present_tense = word_features.iter().any(|feature| {
                    feature.name == FeatureName::TENSE
                        && feature.values.iter().any(|value| value.as_str() != "Pres")
                });
                let is_infinitive_or_under_aux = word_features.iter().any(|f| {
                    f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::INF)
                }) || out.words[at].head.is_some_and(|head_idx| {
                    out.words.iter().enumerate().any(|(j, dep)| {
                        j != at
                            && !drop_future_aux.contains(&j)
                            && !drop_modal_can.contains(&j)
                            && dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Aux
                    })
                });
                let drop_malay_aux_copula = is_leaf_in_tree
                    && matches!(to_base, "id" | "ms")
                    && out.words[at].relation.relation == UniversalRelation::Cop
                    && is_infinitive_or_under_aux
                    && out.words[at]
                        .head
                        .and_then(|head| out.words.get(head))
                        .is_some_and(|head| head.upos == UPos::Adj);
                let is_cnd_copula = has_cnd(&word_features)
                    || out.words[at]
                        .head
                        .is_some_and(|head| source_cnd_origins.contains(&head));
                let drop_present_copula = is_leaf_in_tree
                    && !target.predicate.needs_a_verb()
                    && out.words[at].relation.relation == UniversalRelation::Cop
                    && !is_non_present_tense
                    && !is_cnd_copula
                    && !is_infinitive_or_under_aux
                    && (out.words[at].concept.as_ref() == Some(&ConceptId::COPULA)
                        || out.words[at].upos == UPos::Aux);
                let drop_case_particle = is_leaf_in_tree
                    && target.case_marking == CaseMarking::None
                    && ((out.words[at].relation.relation == UniversalRelation::Case
                        && source_profile
                            .case_marking
                            .marker(&lemma)
                            .is_some_and(|marker| {
                                matches!(
                                    marker.relation,
                                    Some(UniversalRelation::Nsubj | UniversalRelation::Obj)
                                ) || (marker.relation == Some(UniversalRelation::Iobj)
                                    && out.words[at].concept.is_none()
                                    && out.words[at].head.is_some_and(|h| {
                                        out.words[h].relation.relation == UniversalRelation::Iobj
                                    }))
                            }))
                        || (out.words[at].relation.relation == UniversalRelation::Discourse
                            && (source_profile.case_marking.marker(&lemma).is_some_and(
                                |marker| marker.own == UniversalRelation::Discourse,
                            ) || (from_base == "ja"
                                && matches!(lemma.as_str(), "は" | "よ" | "ね" | "の" | "わ")))));
                let drop_question_particle = is_leaf_in_tree
                    && target.case_marking == CaseMarking::None
                    && matches!(from_base, "ja" | "zh" | "th")
                    && out.words[at].relation.relation == UniversalRelation::Discourse
                    && (matches!(lemma.as_str(), "か" | "吗" | "ไหม")
                        || out.words[at].concept.as_ref() == Some(&q_particle_concept))
                    && out.words[at].head.is_some_and(|head| {
                        let head_has_wh = source.words.iter().any(|dep| {
                            dep.head == Some(head)
                                && dep.relation.relation == UniversalRelation::Advmod
                                && dep.features.iter().any(|f| {
                                    f.name == FeatureName::PRON_TYPE
                                        && f.values.iter().any(|v| v.as_str() == "Int")
                                })
                        });
                        // Chinese/Thai wh-questions never take `吗`/`ไหม`;
                        // polar questions drop `か`/`吗`/`ไหม` whenever the target
                        // has no question particle of its own.
                        (matches!(to_base, "zh" | "th") && head_has_wh)
                            || (!matches!(to_base, "zh" | "th")
                                && source_interrogative_origins.contains(&head))
                    });
                let drop_quotative_mark = is_leaf_in_tree
                    && target.case_marking == CaseMarking::None
                    && from_base == "ja"
                    && out.words[at].relation.relation == UniversalRelation::Mark
                    && lemma == "と"
                    && out.words[at].head.is_some_and(|head| {
                        out.words
                            .get(head)
                            .is_some_and(|h| h.relation.relation == UniversalRelation::Ccomp)
                            && out.words.iter().any(|dep| {
                                dep.head == Some(head)
                                    && dep.relation.relation == UniversalRelation::Punct
                                    && dep.features.iter().any(|f| f.name.as_str() == "PunctSide")
                            })
                    });
                let drop_adverbial_particle = is_leaf_in_tree
                    && target.case_marking == CaseMarking::None
                    && from_base == "ja"
                    && out.words[at].relation.relation == UniversalRelation::Case
                    && lemma == "に"
                    && out.words[at]
                        .head
                        .and_then(|head| out.words.get(head))
                        .is_some_and(|head| {
                            matches!(
                                head.relation.relation,
                                UniversalRelation::Advmod | UniversalRelation::Xcomp
                            )
                        });
                if drop_article
                    || drop_present_copula
                    || drop_malay_aux_copula
                    || drop_i_adj_copula
                    || drop_ko_adj_copula
                    || drop_nara_copula
                    || drop_case_particle
                    || drop_question_particle
                    || drop_quotative_mark
                    || drop_adverbial_particle
                {
                    // Dropping a negated present-tense copula (e.g. Japanese
                    // `じゃない` -> Russian bare predicate) must still preserve
                    // clause polarity on the predicate head so Structural
                    // insertion 2 inserts `не`.
                    if drop_article
                        && out.words[at].concept.as_ref() == Some(&ConceptId::DEFINITE_ARTICLE)
                        && target.inflects.contains(&FeatureName::DEFINITE)
                        && let Some(head) = out.words[at].head
                    {
                        dropped_definite_article_heads.insert(head);
                    }
                    if drop_present_copula
                        && word_features.contains(&neg_feature)
                        && let Some(head) = out.words[at].head
                    {
                        source_negated_origins.insert(head);
                    }
                    *dropped = true;
                    continue;
                }
            }
            // A feature the target grammaticalises crosses; one it does not is
            // lost, and the loss is recorded. Japanese marks no `Number` and no
            // `Gender` on any word, so a chain Spanish into Japanese into French
            // cannot carry them: the middle language has no form that differs by
            // them, and a later hop that found them still on the word would be
            // believing in information the chain had already spent.
            //
            // What a profile declares is what it can *generate*; a lexicon also
            // says what it *has*. A form a lexicon records must not be dropped
            // because the profile has no rule to make another one: Swahili has
            // no productive noun-class rule and can still list a plural.
            //
            // Which features the target can say. The profile decides which
            // categories the language has at all; the lexicon and suffix rules
            // decide which *forms* exist. A feature is only crossable when the
            // target can write a form carrying it beside the others. Both
            // questions are asked of the whole bundle, not of one feature name
            // at a time: an entry with a past form and a present form has no
            // singular past, and an entry that lists only the present cannot
            // write the past at all. Each feature is evaluated against the full
            // original bundle, not against an accumulating subset, so the
            // answer does not change with input order.
            let target_lemma = out.words[at]
                .lemma
                .clone()
                .unwrap_or_else(|| out.words[at].form.clone());
            let says = Says {
                lexicon,
                profile: target,
                language: to,
                lemma: &target_lemma,
                upos: out.words[at].upos.into(),
                concept: if out.words[at].concept.as_ref() == Some(&exist_concept) {
                    None
                } else {
                    out.words[at].concept.as_ref()
                },
                entry: None,
            };
            // Grammatical gender on an agreeing determiner or adjective comes
            // from the source noun's lexical gender (e.g. feminine Spanish
            // *casa* -> *grande*), not from the referent; strip it when the
            // governing noun is present so the target realizes agreement with
            // the target noun's own gender (e.g. masculine Russian *дом* ->
            // *большой*).
            let mut carried = out.words[at].features.clone();
            let inherits_noun_gender = (matches!(out.words[at].upos, UPos::Det | UPos::Adj)
                && source_profile.agreement.agrees(&out.words[at].relation)
                && out.words[at].head.is_some())
                || (out.words[at].upos == UPos::Adj
                    && (out.words[at].relation.relation == UniversalRelation::Xcomp
                        || out.words.iter().any(|dep| {
                            dep.head == Some(at)
                                && matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Nsubj | UniversalRelation::Csubj
                                )
                        })))
                || matches!(out.words[at].upos, UPos::Verb | UPos::Aux)
                || (out.words[at].upos == UPos::Pron
                    && out.words[at].features.iter().any(|f| {
                        f.name == FeatureName::PRON_TYPE
                            && f.values.iter().any(|v| {
                                matches!(v.as_str(), "Rel" | "Int" | "Ind" | "Tot" | "Neg")
                            })
                    }));
            if inherits_noun_gender {
                carried.retain(|feature| feature.name != FeatureName::GENDER);
            }
            if to_base != from_base {
                carried.retain(|feature| {
                    feature.name != FeatureName::NOUN_CLASS && feature.name.as_str() != "Variant"
                });
            }
            // Adposition-governed nominal case (both obliques like `mit mir` and
            // locative predicates like `im Haus` / `в доме`) is governed by the
            // target adposition, not the source adposition — unless the oblique
            // is a bare instrumental passive agent (`Дом видится собакой.`).
            let is_adp_governed_obl = out.words.iter().any(|dep| {
                dep.head == Some(at)
                    && dep.relation.relation == UniversalRelation::Case
                    && dep.upos == UPos::Adp
                    && !drop_by_agent.contains(
                        &out.words
                            .iter()
                            .position(|w| std::ptr::eq(w, dep))
                            .unwrap_or(usize::MAX),
                    )
                    && !drop_of_adp.contains(
                        &out.words
                            .iter()
                            .position(|w| std::ptr::eq(w, dep))
                            .unwrap_or(usize::MAX),
                    )
                    && !drop_than_adp.contains(
                        &out.words
                            .iter()
                            .position(|w| std::ptr::eq(w, dep))
                            .unwrap_or(usize::MAX),
                    )
            });
            if is_adp_governed_obl {
                carried.retain(|feature| feature.name != FeatureName::CASE);
            }
            // Strip subject case when crossing between a nominative-subject
            // modal (`may`, `dürfen`, `müssen`, `must`) and a Russian
            // dative-experiencer modal (`можно`, `нельзя`, `нужно`) so the
            // target realizer assigns the target construction's case (`Case=Dat`
            // in Russian, `Case=Nom` in nominative-subject targets).
            let crosses_ru_dative_modal_subj = {
                let mut np_node = at;
                if matches!(
                    out.words[at].relation.relation,
                    UniversalRelation::Det | UniversalRelation::Amod | UniversalRelation::Nummod
                ) && let Some(h) = out.words[at].head
                {
                    np_node = h;
                }
                let mut role_node = np_node;
                let mut steps = 0;
                while steps < out.words.len()
                    && out.words[role_node].relation.relation == UniversalRelation::Conj
                    && let Some(h) = out.words[role_node].head
                    && h < out.words.len()
                    && matches!(out.words[h].upos, UPos::Noun | UPos::Propn | UPos::Pron)
                {
                    role_node = h;
                    steps += 1;
                }
                out.words[role_node].relation.relation == UniversalRelation::Nsubj
                    && out.words[role_node].head.is_some_and(|clause_head| {
                        out.words.iter().any(|dep| {
                            dep.head == Some(clause_head)
                                && dep.relation.relation == UniversalRelation::Aux
                                && ((to_base == "ru"
                                    && dep.concept.as_ref().is_some_and(|c| {
                                        matches!(
                                            c.as_str(),
                                            "uast:may_modal"
                                                | "uast:need_modal"
                                                | "uast:should_modal"
                                                | "uast:lack_obligation_modal"
                                        )
                                    }))
                                    || (from_base == "ru"
                                        && to_base != "ru"
                                        && dep.lemma.as_deref().is_some_and(|l| {
                                            matches!(l, "можно" | "нельзя" | "нужно" | "следует")
                                        })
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
                                            }))))
                        })
                    })
            };
            let crosses_ru_gen_fear_obj = {
                let mut np_node = at;
                if matches!(
                    out.words[at].relation.relation,
                    UniversalRelation::Det | UniversalRelation::Amod | UniversalRelation::Nummod
                ) && let Some(h) = out.words[at].head
                {
                    np_node = h;
                }
                let mut role_node = np_node;
                let mut steps = 0;
                while steps < out.words.len()
                    && out.words[role_node].relation.relation == UniversalRelation::Conj
                    && let Some(h) = out.words[role_node].head
                    && h < out.words.len()
                    && matches!(out.words[h].upos, UPos::Noun | UPos::Propn | UPos::Pron)
                {
                    role_node = h;
                    steps += 1;
                }
                ((to_base == "ru" || from_base == "ru")
                    && to_base != from_base
                    && out.words[role_node].relation.relation == UniversalRelation::Obj
                    && out.words[role_node].head.is_some_and(|head| {
                        let h = &out.words[head];
                        let is_ru_exist_have = h
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:have")
                            && h.lemma.as_deref() != Some("иметь")
                            && !h.features.iter().any(|f| {
                                f.name == FeatureName::VERB_FORM
                                    && f.values.iter().any(|v| v.as_str() == "Inf")
                            });
                        crate::governs_genitive_object("ru", h.concept.as_ref(), h.lemma.as_deref())
                            || h.concept
                                .as_ref()
                                .is_some_and(|c| matches!(c.as_str(), "uast:like" | "uast:need"))
                            || is_ru_exist_have
                            || matches!(h.lemma.as_deref(), Some("есть" | "нравиться" | "нужен"))
                    }))
                    || (to_base != from_base
                        && out.words[role_node].relation.relation == UniversalRelation::Obj
                        && out.words[role_node].head.is_some_and(|head| {
                            out.words[head].concept.as_ref() == Some(&exist_concept)
                        }))
                    || ((to_base == "es" || from_base == "es")
                        && to_base != from_base
                        && out.words[role_node].relation.relation == UniversalRelation::Obj
                        && out.words[role_node].head.is_some_and(|head| {
                            let h = &out.words[head];
                            h.concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:like")
                                || h.lemma.as_deref() == Some("gustar")
                        }))
            };
            let crosses_ru_have_subj = {
                let mut np_node = at;
                if matches!(
                    out.words[at].relation.relation,
                    UniversalRelation::Det | UniversalRelation::Amod | UniversalRelation::Nummod
                ) && let Some(h) = out.words[at].head
                {
                    np_node = h;
                }
                let mut role_node = np_node;
                let mut steps = 0;
                while steps < out.words.len()
                    && out.words[role_node].relation.relation == UniversalRelation::Conj
                    && let Some(h) = out.words[role_node].head
                    && h < out.words.len()
                    && matches!(out.words[h].upos, UPos::Noun | UPos::Propn | UPos::Pron)
                {
                    role_node = h;
                    steps += 1;
                }
                (matches!(to_base, "ru" | "es") || matches!(from_base, "ru" | "es"))
                    && to_base != from_base
                    && out.words[role_node].relation.relation == UniversalRelation::Nsubj
                    && out.words[role_node].head.is_some_and(|head| {
                        let h = &out.words[head];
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
                    })
            };
            let crosses_dat_help_obj = {
                let mut np_node = at;
                if matches!(
                    out.words[at].relation.relation,
                    UniversalRelation::Det | UniversalRelation::Amod | UniversalRelation::Nummod
                ) && let Some(h) = out.words[at].head
                {
                    np_node = h;
                }
                let mut role_node = np_node;
                let mut steps = 0;
                while steps < out.words.len()
                    && out.words[role_node].relation.relation == UniversalRelation::Conj
                    && let Some(h) = out.words[role_node].head
                    && h < out.words.len()
                    && matches!(out.words[h].upos, UPos::Noun | UPos::Propn | UPos::Pron)
                {
                    role_node = h;
                    steps += 1;
                }
                to_base != from_base
                    && out.words[role_node].relation.relation == UniversalRelation::Obj
                    && out.words[role_node].head.is_some_and(|head| {
                        crate::governs_dative_object(
                            to_base,
                            out.words[head].concept.as_ref(),
                            out.words[head].lemma.as_deref(),
                        ) || crate::governs_dative_object(
                            from_base,
                            out.words[head].concept.as_ref(),
                            out.words[head].lemma.as_deref(),
                        )
                    })
            };
            let crosses_ru_ins_obj = {
                let mut np_node = at;
                if matches!(
                    out.words[at].relation.relation,
                    UniversalRelation::Det | UniversalRelation::Amod | UniversalRelation::Nummod
                ) && let Some(h) = out.words[at].head
                {
                    np_node = h;
                }
                let mut role_node = np_node;
                let mut steps = 0;
                while steps < out.words.len()
                    && out.words[role_node].relation.relation == UniversalRelation::Conj
                    && let Some(h) = out.words[role_node].head
                    && h < out.words.len()
                    && matches!(out.words[h].upos, UPos::Noun | UPos::Propn | UPos::Pron)
                {
                    role_node = h;
                    steps += 1;
                }
                (to_base == "ru" || from_base == "ru")
                    && to_base != from_base
                    && out.words[role_node].relation.relation == UniversalRelation::Obj
                    && out.words[role_node].head.is_some_and(|head| {
                        crate::governs_instrumental_object(
                            "ru",
                            out.words[head].concept.as_ref(),
                            out.words[head].lemma.as_deref(),
                        )
                    })
            };
            let crosses_iobj = {
                let mut np_node = at;
                if matches!(
                    out.words[at].relation.relation,
                    UniversalRelation::Det | UniversalRelation::Amod | UniversalRelation::Nummod
                ) && let Some(h) = out.words[at].head
                {
                    np_node = h;
                }
                let mut role_node = np_node;
                let mut steps = 0;
                while steps < out.words.len()
                    && out.words[role_node].relation.relation == UniversalRelation::Conj
                    && let Some(h) = out.words[role_node].head
                    && h < out.words.len()
                    && matches!(out.words[h].upos, UPos::Noun | UPos::Propn | UPos::Pron)
                {
                    role_node = h;
                    steps += 1;
                }
                to_base != from_base
                    && (out.words[role_node].relation.relation == UniversalRelation::Iobj
                        || (out.words[role_node].relation.relation == UniversalRelation::Nmod
                            && (to_base != "ru"
                                || out.words.iter().any(|dep| {
                                    dep.head == Some(role_node)
                                        && dep.relation.relation == UniversalRelation::Case
                                        && dep.concept.as_ref() != Some(&of_adp_concept)
                                }))))
            };
            if crosses_ru_dative_modal_subj
                || crosses_ru_gen_fear_obj
                || crosses_ru_have_subj
                || crosses_dat_help_obj
                || crosses_ru_ins_obj
                || crosses_iobj
            {
                carried.retain(|feature| {
                    feature.name != FeatureName::CASE && feature.name != FeatureName::CLITIC
                });
            }
            // Universal human pronoun `uast:everyone` differs in grammatical
            // number across languages (`everyone`/`jeder`/`tout le monde`/`ĉiu`
            // are singular, while Russian `все` and Spanish `todos` are plural).
            // Strip carried `Number` and `Gender` on `uast:everyone` and its
            // agreeing predicate/copula/auxiliary when crossing languages so
            // the target realizer derives agreement from the target pronoun.
            if to_base != from_base {
                let is_everyone = out.words[at]
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:everyone");
                let agrees_with_everyone = (matches!(out.words[at].upos, UPos::Verb | UPos::Adj)
                    && out.words.iter().any(|dep| {
                        dep.head == Some(at)
                            && dep.relation.relation == UniversalRelation::Nsubj
                            && dep
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:everyone")
                    }))
                    || (matches!(out.words[at].upos, UPos::Aux)
                        && out.words[at].head.is_some_and(|h| {
                            out.words.iter().any(|dep| {
                                dep.head == Some(h)
                                    && dep.relation.relation == UniversalRelation::Nsubj
                                    && dep
                                        .concept
                                        .as_ref()
                                        .is_some_and(|c| c.as_str() == "uast:everyone")
                            })
                        }));
                if is_everyone || agrees_with_everyone {
                    carried.retain(|feature| {
                        feature.name != FeatureName::NUMBER && feature.name != FeatureName::GENDER
                    });
                }
            }
            // Russian `uast:have` (`был`/`была`/`были`/`будет`/`будут`) and
            // Russian/Spanish `uast:like` (`нравиться`/`gustar`) agree with
            // the stimulus (`Obj`), never the experiencer (`Nsubj`), so strip
            // agreement features when crossing into or out of them.
            if (matches!(to_base, "ru" | "es") || matches!(from_base, "ru" | "es"))
                && to_base != from_base
                && out.words[at].upos == UPos::Verb
                && (((to_base == "ru" || from_base == "ru")
                    && ((out.words[at]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:have")
                        && out.words[at].lemma.as_deref() != Some("иметь")
                        && !out.words[at].features.iter().any(|f| {
                            f.name == FeatureName::VERB_FORM
                                && f.values.iter().any(|v| v.as_str() == "Inf")
                        }))
                        || out.words[at]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:need")
                        || out.words[at].lemma.as_deref() == Some("нужен")))
                    || out.words[at]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:like")
                    || matches!(out.words[at].lemma.as_deref(), Some("нравиться" | "gustar")))
            {
                carried.retain(|feature| {
                    !matches!(feature.name.as_str(), "Person" | "Number" | "Gender")
                });
            }
            // Evaluate clause-level `Mood=Int` separately from inflectional
            // moods (`Mood=Cnd`, `Mood=Pot`) so a combined `Mood=Cnd,Int`
            // does not prevent `Says::writeable` from matching a synthetic
            // conditional row (`vería`, `verrait`, `vidus`).
            let writeable_query: Vec<uast_core::Feature> = carried
                .iter()
                .map(|feature| {
                    if feature.name == FeatureName::MOOD
                        && feature.values.len() > 1
                        && feature.values.iter().any(|v| v.as_str() == "Int")
                    {
                        let non_int: Vec<FeatureValue> = feature
                            .values
                            .iter()
                            .filter(|v| v.as_str() != "Int")
                            .cloned()
                            .collect();
                        if !non_int.is_empty() {
                            return Feature {
                                name: feature.name.clone(),
                                values: non_int,
                            };
                        }
                    }
                    feature.clone()
                })
                .collect();
            let writeable = says.writeable(&writeable_query);
            let mut kept: Vec<uast_core::Feature> = Vec::new();
            let mut lost: Vec<uast_core::FeatureName> = Vec::new();
            for feature in &carried {
                // A feature the target's order table reads is kept even where
                // no inflection writes it: `PronType=Rel` picks where a
                // relative pronoun stands, and dropping it puts `which` after
                // the verb it heads. It is structure, not spelling.
                // Compared by *value*, not by name: `Case=Nom` and
                // `Case=Acc,Nom` are different requests, and keeping one must
                // not restore the other. The hop once copied back every carried
                // feature whose name survived, so a rejected combined case came
                // back beside the explicit nominative it had been narrowed to.
                let used_by_order = order_uses(target, feature)
                    && !(feature.name == FeatureName::POLARITY
                        && matches!(out.words[at].upos, UPos::Verb | UPos::Aux | UPos::Adj));
                if writeable.contains(feature) {
                    kept.push(feature.clone());
                } else if feature.name == FeatureName::MOOD
                    && feature.values.len() > 1
                    && feature.values.iter().any(|v| v.as_str() == "Int")
                {
                    let non_int = Feature {
                        name: FeatureName::MOOD,
                        values: feature
                            .values
                            .iter()
                            .filter(|v| v.as_str() != "Int")
                            .cloned()
                            .collect(),
                    };
                    let mut kept_values: Vec<FeatureValue> = Vec::new();
                    if !non_int.values.is_empty() && writeable.contains(&non_int) {
                        kept_values.extend(non_int.values);
                    }
                    if order_uses(target, &int_feature) {
                        let int_val: FeatureValue = "Int".parse().expect("Int");
                        if !kept_values.contains(&int_val) {
                            kept_values.push(int_val);
                        }
                    }
                    if kept_values.is_empty() {
                        lost.push(feature.name.clone());
                    } else {
                        kept_values.sort();
                        kept.push(Feature {
                            name: FeatureName::MOOD,
                            values: kept_values,
                        });
                    }
                } else if used_by_order {
                    // When a multi-valued feature (e.g. `Mood=Int,Pot`) is kept
                    // solely for word order (`Mood=Int`), retain only the
                    // order-used value so other values (`Mood=Pot`) still
                    // trigger structural transfer (`can`) or loss accounting.
                    if feature.values.len() > 1 {
                        let narrowed_values: Vec<FeatureValue> = feature
                            .values
                            .iter()
                            .filter(|v| {
                                order_uses(
                                    target,
                                    &Feature::new(feature.name.clone(), (*v).clone()),
                                )
                            })
                            .cloned()
                            .collect();
                        if !narrowed_values.is_empty() {
                            kept.push(Feature {
                                name: feature.name.clone(),
                                values: narrowed_values,
                            });
                        }
                    } else {
                        kept.push(feature.clone());
                    }
                } else {
                    lost.push(feature.name.clone());
                }
            }
            // The narrowed set *is* the result. Retaining the original features
            // whose names survived would put back every value sharing a kept
            // name -- the combined `Case=Acc,Nom` beside the `Case=Nom` it was
            // narrowed to.
            // Targets whose `Polarity=Neg` forms are dependent connegatives
            // (e.g. Veps `näge`, Inari/Northern Sámi, Finnish/Estonian, Breton,
            // Scottish Gaelic) still require a separate negator particle when
            // lowering synthetic negation (e.g. Khakas `кӧрбинче` -> Veps `ei näge`).
            let target_keeps_dependent_neg = needs_separate_negator_with_connegative(to_base)
                && kept.contains(&neg_feature)
                && out.words[at].relation.relation != UniversalRelation::Advmod;
            if carried.contains(&neg_feature)
                && (!kept.contains(&neg_feature) || target_keeps_dependent_neg)
            {
                source_negated_origins.insert(at);
            }
            let carried_pot = carried.iter().any(|f| {
                f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Pot")
            });
            let kept_pot = kept.iter().any(|f| {
                f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Pot")
            });
            if carried_pot && !kept_pot {
                source_potential_origins.insert(at);
            }
            let carried_des = carried.iter().any(|f| {
                f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Des")
            });
            let kept_des = kept.iter().any(|f| {
                f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Des")
            });
            if carried_des && !kept_des {
                source_desiderative_origins.insert(at);
            }
            let carried_cau = carried.iter().any(|f| {
                f.name == FeatureName::VOICE && f.values.iter().any(|v| v.as_str() == "Cau")
            });
            let kept_cau = kept.iter().any(|f| {
                f.name == FeatureName::VOICE && f.values.iter().any(|v| v.as_str() == "Cau")
            });
            if carried_cau && !kept_cau {
                source_causative_origins.insert(at);
            }
            let carried_prog = carried.iter().any(|f| {
                f.name == FeatureName::ASPECT && f.values.iter().any(|v| v.as_str() == "Prog")
            });
            let kept_prog = kept.iter().any(|f| {
                f.name == FeatureName::ASPECT && f.values.iter().any(|v| v.as_str() == "Prog")
            });
            if carried_prog && !kept_prog {
                source_progressive_origins.insert(at);
            }
            // Refuse to silently drop an explicit requested `Number` when the
            // target profile inflects for `Number`, no suffix rule writes that
            // number, and every compatible inflection on the target lexeme
            // explicitly marks a conflicting number (e.g. plural -> singular).
            if target.inflects.contains(&FeatureName::NUMBER)
                && matches!(
                    out.words[at].upos,
                    UPos::Noun | UPos::Adj | UPos::Verb | UPos::Aux
                )
                && let Some(req_num) = carried
                    .iter()
                    .find(|f| f.name == FeatureName::NUMBER && f.values.len() == 1)
                && !kept.iter().any(|f| f.name == FeatureName::NUMBER)
                && !says.written_by_a_rule(req_num)
                && let Some(entry) = says.entry()
                && !entry.inflections.is_empty()
            {
                let compatible_inflections: Vec<_> = entry
                    .inflections
                    .iter()
                    .filter(|inf| {
                        kept.iter()
                            .all(|k| inf.features.iter().any(|own| own.covers(k)))
                    })
                    .collect();
                let has_number_neutral = compatible_inflections
                    .iter()
                    .any(|inf| !inf.features.iter().any(|f| f.name == FeatureName::NUMBER));
                let has_matching_num = compatible_inflections.iter().any(|inf| {
                    inf.features
                        .iter()
                        .any(|f| f.name == FeatureName::NUMBER && f.covers(req_num))
                });
                if !compatible_inflections.is_empty() && !has_number_neutral && !has_matching_num {
                    return Err(LanguageError::new(format!(
                        "cannot realize requested {req_num} for {:?} in {to}",
                        entry.headword
                    )));
                }
            }
            out.words[at].features = kept.clone();
            // One loss per feature per hop, counting the words that carried it.
            lost.sort();
            lost.dedup();
            for name in lost {
                match losses.iter_mut().find(|loss| loss.feature == name) {
                    Some(loss) => loss.words += 1,
                    None => losses.push(Loss::new(name, 1, to)),
                }
            }
            // The target's realizer decides whether it can spell what stays:
            // a paradigm with no plural form writes the word without it, and
            // one that has a plural writes it with.
            // A number's value crosses and its spelling does not; its lemma is
            // the value, and a target that writes numbers itself needs none.
            if let Ok(number) = Number::parse(&out.words[at].form, &source_numbers) {
                out.words[at].form = number.write(&target.numbers);
                out.words[at].lemma = None;
            }
            if out.words[at].upos == UPos::Punct {
                let target_is_cjk_punct = matches!(to_base, "ja" | "zh" | "ii");
                let head_is_question = out.words[at]
                    .head
                    .is_some_and(|head| source_interrogative_origins.contains(&head));
                let punct_side = out.words[at]
                    .features
                    .iter()
                    .find(|f| f.name.as_str() == "PunctSide")
                    .and_then(|f| f.values.first())
                    .map(|v| v.as_str());
                let normalized = if target_is_cjk_punct {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("\"", Some("Ini")) | ("“", _) | ("«", _) => Some("「"),
                        ("\"", Some("Fin")) | ("”", _) | ("»", _) => Some("」"),
                        ("." | "。" | "।" | "۔" | "։" | "።" | "။" | "។" | "།", _)
                            if head_is_question =>
                        {
                            Some("？")
                        }
                        ("." | "।" | "۔" | "։" | "።" | "။" | "។" | "།", _) => {
                            Some("。")
                        }
                        ("!", _) => Some("！"),
                        ("?" | "؟", _) => Some("？"),
                        _ => None,
                    }
                } else if to_base == "hy" {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("「" | "『", _) => Some("\""),
                        ("」" | "』", _) => Some("\""),
                        ("。" | "." | "।" | "۔" | "።" | "။" | "។" | "།", _)
                            if !head_is_question =>
                        {
                            Some("։")
                        }
                        ("！", _) => Some("!"),
                        ("？" | "؟", _) => Some("?"),
                        _ => None,
                    }
                } else if to_base == "am" {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("「" | "『", _) => Some("\""),
                        ("」" | "』", _) => Some("\""),
                        ("。" | "." | "।" | "۔" | "։" | "။" | "។" | "།", _)
                            if !head_is_question =>
                        {
                            Some("።")
                        }
                        ("！", _) => Some("!"),
                        ("？" | "؟", _) => Some("?"),
                        _ => None,
                    }
                } else if to_base == "my" {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("「" | "『", _) => Some("\""),
                        ("」" | "』", _) => Some("\""),
                        ("。" | "." | "।" | "۔" | "։" | "።" | "។" | "།", _)
                            if !head_is_question =>
                        {
                            Some("။")
                        }
                        ("！", _) => Some("!"),
                        ("？" | "؟", _) => Some("?"),
                        _ => None,
                    }
                } else if to_base == "km" {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("「" | "『", _) => Some("\""),
                        ("」" | "』", _) => Some("\""),
                        ("。" | "." | "।" | "۔" | "։" | "።" | "။" | "།", _)
                            if !head_is_question =>
                        {
                            Some("។")
                        }
                        ("！", _) => Some("!"),
                        ("？" | "؟", _) => Some("?"),
                        _ => None,
                    }
                } else if matches!(to_base, "bo" | "dz") {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("「" | "『", _) => Some("\""),
                        ("」" | "』", _) => Some("\""),
                        ("。" | "." | "।" | "۔" | "։" | "።" | "။" | "។", _)
                            if !head_is_question =>
                        {
                            Some("།")
                        }
                        ("！", _) => Some("!"),
                        ("？" | "؟", _) => Some("?"),
                        _ => None,
                    }
                } else if matches!(to_base, "ur" | "ps" | "sd" | "ks") {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("「" | "『", _) => Some("\""),
                        ("」" | "』", _) => Some("\""),
                        ("。" | "." | "।" | "۔" | "։" | "።" | "။" | "។" | "།", _)
                            if head_is_question =>
                        {
                            Some("؟")
                        }
                        ("。" | "." | "।" | "։" | "።" | "။" | "។" | "།", _) => {
                            Some("۔")
                        }
                        ("！", _) => Some("!"),
                        ("？" | "?", _) => Some("؟"),
                        _ => None,
                    }
                } else if matches!(to_base, "ar" | "fa") {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("「" | "『", _) => Some("\""),
                        ("」" | "』", _) => Some("\""),
                        ("。" | "." | "।" | "۔" | "։" | "።" | "။" | "។" | "།", _)
                            if head_is_question =>
                        {
                            Some("؟")
                        }
                        ("。" | "।" | "۔" | "։" | "።" | "။" | "។" | "།", _) => {
                            Some(".")
                        }
                        ("！", _) => Some("!"),
                        ("？" | "?", _) => Some("؟"),
                        _ => None,
                    }
                } else if matches!(
                    to_base,
                    "hi" | "bn" | "pa" | "ne" | "or" | "mai" | "bho" | "kok" | "new"
                ) {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("「" | "『", _) => Some("\""),
                        ("」" | "』", _) => Some("\""),
                        ("。" | "." | "।" | "۔" | "։" | "።" | "။" | "។" | "།", _)
                            if head_is_question =>
                        {
                            Some("?")
                        }
                        ("。" | "." | "۔" | "։" | "።" | "။" | "។" | "།", _) => Some("।"),
                        ("！", _) => Some("!"),
                        ("？" | "؟", _) => Some("?"),
                        _ => None,
                    }
                } else {
                    match (out.words[at].form.as_str(), punct_side) {
                        ("「" | "『", _) => Some("\""),
                        ("」" | "』", _) => Some("\""),
                        ("。" | "." | "।" | "۔" | "։" | "።" | "။" | "។" | "།", _)
                            if head_is_question =>
                        {
                            Some("?")
                        }
                        ("。" | "।" | "۔" | "։" | "።" | "။" | "។" | "།", _) => {
                            Some(".")
                        }
                        ("！", _) => Some("!"),
                        ("？" | "؟", _) => Some("?"),
                        _ => None,
                    }
                };
                if let Some(mark) = normalized {
                    out.words[at].form = mark.to_string();
                    out.words[at].lemma = Some(mark.to_string());
                }
            }
        }

        let mut origins: Vec<Option<usize>> = (0..out.words.len()).map(Some).collect();
        if drop_mask.iter().any(|&dropped| dropped) {
            let mut remap: Vec<Option<usize>> = vec![None; out.words.len()];
            let mut kept_words = Vec::with_capacity(out.words.len());
            let mut kept_origins = Vec::with_capacity(out.words.len());
            for (old_idx, word) in out.words.into_iter().enumerate() {
                if drop_mask[old_idx] {
                    continue;
                }
                remap[old_idx] = Some(kept_words.len());
                kept_words.push(word);
                kept_origins.push(Some(old_idx));
            }
            for word in &mut kept_words {
                word.head = word.head.and_then(|old_head| remap[old_head]);
            }
            out.words = kept_words;
            out.multiword_tokens.clear();
            origins = kept_origins;
        }

        // Propagate unambiguous determiner `Number` (e.g. Japanese `いくつかの`
        // `Number=Plur` or `この`/`すべての` `Number=Sing`) onto a numberless
        // target noun when the target inflects `Number`, so both the noun
        // (`houses`, `дома`, `Häuser`) and any inserted copula/verb agree.
        if target.inflects.contains(&FeatureName::NUMBER) {
            let noun_det_numbers: Vec<(usize, Feature)> = (0..out.words.len())
                .filter_map(|idx| {
                    let word = &out.words[idx];
                    if word.upos != UPos::Noun
                        || word.features.iter().any(|f| f.name == FeatureName::NUMBER)
                    {
                        return None;
                    }
                    let det_number = out
                        .words
                        .iter()
                        .filter(|dep| {
                            dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Det
                        })
                        .find_map(|det| {
                            det.features
                                .iter()
                                .find(|f| f.name == FeatureName::NUMBER && f.values.len() == 1)
                                .cloned()
                        })?;
                    Some((idx, det_number))
                })
                .collect();
            for (idx, det_number) in noun_det_numbers {
                out.words[idx].features.push(det_number);
            }
        }

        // Structural insertion 1: when translating a bare nominal/adjectival
        // predicate (such as Russian *Книга большая.* or Japanese i-adjective
        // *家は大きい。* / *家は大きくない。* / *家は大きかった。*, including
        // inside quoted `ccomp` clauses like `「家は大きい」`) into:
        // - a verbal-predicate language (English, Spanish, German, French), OR
        // - a bare-predicate language (Russian) when the clause carries a
        //   non-present tense (`Tense=Past`, e.g. `家は大きかった。` ->
        //   `Дом был большой.`),
        // insert the target's copula if the target lexicon supplies one.
        {
            let bare_predicates: Vec<(usize, Option<usize>, bool, bool)> = out
                .words
                .iter()
                .enumerate()
                .filter_map(|(idx, word)| {
                    let is_clause_head = word.head.is_none()
                        || matches!(
                            word.relation.relation,
                            UniversalRelation::Ccomp
                                | UniversalRelation::Advcl
                                | UniversalRelation::Conj
                        );
                    let is_locative_wh_pred = word.upos == UPos::Adv
                        && word
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:where");
                    if !is_clause_head
                        || (!matches!(word.upos, UPos::Adj | UPos::Noun | UPos::Propn)
                            && !is_locative_wh_pred)
                    {
                        return None;
                    }
                    let root_is_past = origins[idx]
                        .is_some_and(|orig| source_past_origins.contains(&orig))
                        || word.features.contains(&past_feature);
                    let root_is_future = origins[idx]
                        .is_some_and(|orig| source_future_origins.contains(&orig))
                        || word.features.contains(&fut_feature);
                    let root_is_cnd = origins[idx]
                        .is_some_and(|orig| source_cnd_origins.contains(&orig))
                        || has_cnd(&word.features);
                    if !target.predicate.needs_a_verb()
                        && !root_is_past
                        && !root_is_future
                        && !root_is_cnd
                    {
                        return None;
                    }
                    let source_is_bare = !source_profile.predicate.needs_a_verb()
                        || (from_base == "id" && word.upos == UPos::Adj)
                        || (from_base == "ko" && word.upos == UPos::Adj)
                        || (from_base == "ja"
                            && word.upos == UPos::Adj
                            && origins[idx].is_some_and(|orig| {
                                let src = &source.words[orig];
                                let src_lemma = src.lemma.as_deref().unwrap_or(&src.form);
                                is_japanese_i_adjective(src_lemma)
                                    || (src.relation.relation == UniversalRelation::Advcl
                                        && source.words.iter().any(|dep| {
                                            dep.head == Some(orig)
                                                && dep.relation.relation == UniversalRelation::Mark
                                                && dep.lemma.as_deref() == Some("なら")
                                        }))
                            }));
                    let target_is_ja_i_adj = to_base == "ja"
                        && word.upos == UPos::Adj
                        && word.lemma.as_deref().is_some_and(is_japanese_i_adjective);
                    let target_is_ko_adj = to_base == "ko" && word.upos == UPos::Adj;
                    if !source_is_bare || target_is_ja_i_adj || target_is_ko_adj {
                        return None;
                    }
                    let has_cop = out.words.iter().any(|dep| {
                        dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Cop
                    });
                    if has_cop {
                        return None;
                    }
                    let subject_idx = out.words.iter().position(|dep| {
                        dep.head == Some(idx)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Nsubj | UniversalRelation::Csubj
                            )
                    });
                    Some((idx, subject_idx, root_is_past, root_is_future))
                })
                .collect();
            for (root_idx, subject_idx, root_is_past, root_is_future) in bare_predicates {
                let has_future_or_modal_aux = out.words.iter().any(|dep| {
                    dep.head == Some(root_idx)
                        && dep.relation.relation == UniversalRelation::Aux
                        && (dep.concept.as_ref() == Some(&will_aux_concept)
                            || dep.concept.as_ref() == Some(&would_aux_concept)
                            || dep.concept.as_ref() == Some(&cnd_part_concept)
                            || dep.concept.as_ref() == Some(&can_modal_concept)
                            || dep.concept.as_ref().is_some_and(|c| {
                                matches!(
                                    c.as_str(),
                                    "uast:must_modal"
                                        | "uast:may_modal"
                                        | "uast:need_modal"
                                        | "uast:should_modal"
                                        | "uast:prohibit_modal"
                                        | "uast:lack_obligation_modal"
                                        | "uast:may_not_ambiguous"
                                )
                            }))
                });
                let Some(subject_idx) = subject_idx else {
                    let is_interrogative = origins[root_idx]
                        .is_some_and(|orig| source_interrogative_origins.contains(&orig));
                    // Targets whose adjectival predicates carry an analytic
                    // future/modal auxiliary without a copula and permit an
                    // omitted subject (e.g. Chinese `会大。`, Vietnamese `Sẽ lớn.`)
                    // do not need a copula inserted.
                    if has_future_or_modal_aux
                        && matches!(to_base, "zh" | "vi" | "id" | "ms")
                        && out.words[root_idx].upos == UPos::Adj
                        && target.null_subject.allows(&out.words[root_idx].features)
                    {
                        continue;
                    }
                    if root_is_future
                        || (is_interrogative
                            && !target.null_subject.allows(&out.words[root_idx].features))
                    {
                        return Err(LanguageError::new(format!(
                            "target language {to} requires an explicit subject for predicate {:?}, but the source does not identify one",
                            out.words[root_idx].form
                        )));
                    }
                    continue;
                };
                if has_future_or_modal_aux
                    && matches!(to_base, "zh" | "vi" | "id" | "ms")
                    && out.words[root_idx].upos == UPos::Adj
                {
                    continue;
                }
                let needs_inf_cop = has_future_or_modal_aux
                    && (to_base == "en" || target.inflects.contains(&FeatureName::VERB_FORM));
                let cop_features = if needs_inf_cop {
                    vec![Feature::new(FeatureName::VERB_FORM, FeatureValue::INF)]
                } else {
                    let cop_tense = if root_is_future {
                        fut_feature.clone()
                    } else if root_is_past {
                        past_feature.clone()
                    } else {
                        pres_feature.clone()
                    };
                    let (subject_person, subject_number) =
                        subject_agreement(&out.words, subject_idx, to, lexicon);
                    let Some(subject_person) = subject_person else {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot choose copula agreement for subject {:?} whose person is unknown",
                            out.words[subject_idx].form
                        )));
                    };
                    let mut cop_features = vec![cop_tense, subject_person.clone()];
                    if let Some(subject_number) = subject_number {
                        cop_features.push(subject_number);
                    } else if !subject_person.values.iter().any(|v| v.as_str() == "2") {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot choose copula agreement for subject {:?} whose number is unknown",
                            out.words[subject_idx].form
                        )));
                    }
                    cop_features
                };
                let is_locative_pred =
                    to_base == "es" && spanish_requires_estar(&out.words, root_idx);
                let cop_concept = if is_locative_pred {
                    &loc_copula_concept
                } else {
                    &ConceptId::COPULA
                };
                let Some(target_expr) = self.choose_concept(
                    to,
                    cop_concept,
                    UPos::Aux,
                    UniversalRelation::Cop,
                    &cop_features,
                    lexicon,
                ) else {
                    return Err(LanguageError::new(format!(
                        "target language {to} requires a verbal predicate, but has no copula expression"
                    )));
                };
                let mut features = target_expr.features;
                for feature in cop_features {
                    if !features.iter().any(|own| own.name == feature.name) {
                        features.push(feature);
                    }
                }
                let says = Says {
                    lexicon,
                    profile: target,
                    language: to,
                    lemma: &target_expr.lemma,
                    upos: target_expr.upos.or(Some(UPos::Aux)),
                    concept: Some(cop_concept),
                    entry: None,
                };
                let writeable = says.writeable(&features);
                let kept_features = if writeable.is_empty() {
                    Vec::new()
                } else {
                    writeable
                };
                if root_is_past && kept_features.contains(&past_feature) {
                    out.words[root_idx]
                        .features
                        .retain(|f| f.name != FeatureName::TENSE);
                    decrement_loss(&mut losses, &FeatureName::TENSE);
                }
                out.words.push(SyntacticWord {
                    form: target_expr.lemma.clone(),
                    lemma: Some(target_expr.lemma),
                    upos: target_expr.upos.unwrap_or(UPos::Aux),
                    xpos: None,
                    features: kept_features,
                    head: Some(root_idx),
                    relation: DependencyRelation {
                        relation: UniversalRelation::Cop,
                        subtype: None,
                    },
                    span: None,
                    misc: None,
                    concept: Some(cop_concept.clone()),
                    morphemes: Vec::new(),
                });
                origins.push(None);
            }
        }

        // Structural insertion 1b: Hindi/Urdu habitual verbal clauses
        // (`पढ़ता है`/`پڑھتا ہے`, `पढ़ता था`/`پڑھتا تھا`) require the finite
        // copula auxiliary after the imperfective participle when lowering a
        // synthetic present/past verb into Hindi or Urdu.
        if matches!(to_base, "hi" | "ur") {
            let hi_verb_heads: Vec<(usize, bool)> = out
                .words
                .iter()
                .enumerate()
                .filter_map(|(idx, word)| {
                    let is_clause_head = word.head.is_none()
                        || matches!(
                            word.relation.relation,
                            UniversalRelation::Ccomp
                                | UniversalRelation::Advcl
                                | UniversalRelation::Conj
                        );
                    if !is_clause_head || word.upos != UPos::Verb {
                        return None;
                    }
                    let is_imp_or_fut = word.features.iter().any(|f| {
                        (f.name == FeatureName::MOOD
                            && f.values.iter().any(|v| v.as_str() == "Imp"))
                            || (f.name == FeatureName::TENSE
                                && f.values.iter().any(|v| v.as_str() == "Fut"))
                    });
                    if is_imp_or_fut {
                        return None;
                    }
                    let has_aux = out.words.iter().any(|dep| {
                        dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Aux
                    });
                    if has_aux {
                        return None;
                    }
                    let is_past = origins[idx]
                        .is_some_and(|orig| source_past_origins.contains(&orig))
                        || word.features.contains(&past_feature);
                    Some((idx, is_past))
                })
                .collect();
            for (verb_idx, is_past) in hi_verb_heads {
                let aux_tense = if is_past {
                    past_feature.clone()
                } else {
                    pres_feature.clone()
                };
                if let Some(target_expr) = self.choose_concept(
                    to,
                    &ConceptId::COPULA,
                    UPos::Aux,
                    UniversalRelation::Aux,
                    std::slice::from_ref(&aux_tense),
                    lexicon,
                ) {
                    if is_past {
                        out.words[verb_idx]
                            .features
                            .retain(|f| f.name != FeatureName::TENSE);
                        out.words[verb_idx].features.push(pres_feature.clone());
                        decrement_loss(&mut losses, &FeatureName::TENSE);
                    } else if !out.words[verb_idx]
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::TENSE)
                    {
                        out.words[verb_idx].features.push(pres_feature.clone());
                    }
                    let mut aux_features = target_expr.features;
                    if !aux_features.iter().any(|f| f.name == FeatureName::TENSE) {
                        aux_features.push(aux_tense);
                    }
                    out.words.push(SyntacticWord {
                        form: target_expr.lemma.clone(),
                        lemma: Some(target_expr.lemma),
                        upos: target_expr.upos.unwrap_or(UPos::Aux),
                        xpos: None,
                        features: aux_features,
                        head: Some(verb_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Aux,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(ConceptId::COPULA),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }

        // Structural enrichment: when translating from a language without
        // grammatical Person/Number inflection (such as Japanese or Mandarin)
        // into one that inflects finite verbs or copulas for Person/Number
        // (such as English, German, Spanish, French), propagate the clause
        // subject's resolved Person/Number onto finite verbs and existing
        // copulas (e.g. Japanese `家は静かだ` -> `House is quiet.`,
        // `子供は本を読む` -> `Child reads book.`).
        if !source_profile.inflects.contains(&FeatureName::PERSON)
            && target.inflects.contains(&FeatureName::PERSON)
        {
            for idx in 0..out.words.len() {
                let is_cop_or_aux = matches!(
                    out.words[idx].relation.relation,
                    UniversalRelation::Cop | UniversalRelation::Aux
                );
                let is_finite_verb = out.words[idx].upos == UPos::Verb
                    && !out.words[idx].features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM
                            && f.values
                                .iter()
                                .any(|v| matches!(v.as_str(), "Inf" | "Ger" | "Part" | "Conv"))
                    });
                if !is_cop_or_aux && !is_finite_verb {
                    continue;
                }
                let already_has_person = out.words[idx]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::PERSON);
                let already_has_number = out.words[idx]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::NUMBER);
                if already_has_person && already_has_number {
                    continue;
                }
                let clause_head = if is_cop_or_aux {
                    match out.words[idx].head {
                        Some(h) => h,
                        None => continue,
                    }
                } else {
                    idx
                };
                let Some(subject_idx) = out.words.iter().position(|dep| {
                    dep.head == Some(clause_head)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                }) else {
                    continue;
                };
                let (subj_person, subj_number) =
                    subject_agreement(&out.words, subject_idx, to, lexicon);
                let mut candidate = out.words[idx].features.clone();
                if !already_has_person && let Some(p) = subj_person {
                    candidate.push(p);
                }
                if !already_has_number && let Some(n) = subj_number {
                    candidate.push(n);
                }
                let target_lemma = out.words[idx]
                    .lemma
                    .clone()
                    .unwrap_or_else(|| out.words[idx].form.clone());
                let says = Says {
                    lexicon,
                    profile: target,
                    language: to,
                    lemma: &target_lemma,
                    upos: Some(out.words[idx].upos),
                    concept: out.words[idx].concept.as_ref(),
                    entry: None,
                };
                let mut writeable = says.writeable(&candidate);
                // Guard against `Says::best` dropping an explicit 1st/2nd person
                // in favor of bare `Number=Sing` (which would otherwise pick a
                // 3rd-person singular `-s` verb form for `I` or singular `you`).
                let asked_non_third_person = candidate.iter().any(|f| {
                    f.name == FeatureName::PERSON
                        && f.values.iter().any(|v| matches!(v.as_str(), "1" | "2"))
                });
                let kept_person = writeable.iter().any(|f| f.name == FeatureName::PERSON);
                if asked_non_third_person && !kept_person {
                    let without_number: Vec<Feature> = candidate
                        .iter()
                        .filter(|f| f.name != FeatureName::NUMBER)
                        .cloned()
                        .collect();
                    writeable = says.writeable(&without_number);
                }
                // Never let subject-agreement enrichment drop an existing
                // `Tense` (e.g. English past `saw`, which carries only
                // `Tense=Past` without `Person`/`Number`).
                let existing_tense = out.words[idx]
                    .features
                    .iter()
                    .find(|f| f.name == FeatureName::TENSE);
                let kept_tense = existing_tense.is_none_or(|t| writeable.contains(t));
                if !writeable.is_empty() && kept_tense {
                    out.words[idx].features = writeable;
                }
            }
        }

        // Structural insertion 2a: cross-lingual desiderative (`Mood=Des`, e.g.
        // Japanese `読みたい`/`読みたかった`/`読みたくない`) into targets that
        // express desire analytically via `uast:want` (`want`/`хотеть`/`wollen`/
        // `vouloir`/`querer`/`voli`) + infinitive `Xcomp`.
        if !source_desiderative_origins.is_empty() {
            let inf_feature: Feature = "VerbForm=Inf".parse().expect("VerbForm=Inf");
            let des_verbs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && origins[idx]
                            .is_some_and(|orig| source_desiderative_origins.contains(&orig))
                })
                .collect();
            for verb_idx in des_verbs {
                let subject_idx = out.words.iter().position(|dep| {
                    dep.head == Some(verb_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                });
                let verb_is_past = origins[verb_idx]
                    .is_some_and(|orig| source_past_origins.contains(&orig))
                    || out.words[verb_idx].features.contains(&past_feature);
                let tense = if verb_is_past {
                    past_feature.clone()
                } else {
                    pres_feature.clone()
                };
                let verb_is_neg =
                    origins[verb_idx].is_some_and(|orig| source_negated_origins.contains(&orig));
                let mut req_features = vec![tense.clone()];
                if let Some(subj_idx) = subject_idx {
                    let (subj_person, subj_number) =
                        subject_agreement(&out.words, subj_idx, to, lexicon);
                    if let Some(p) = subj_person {
                        req_features.push(p);
                    }
                    if let Some(n) = subj_number {
                        req_features.push(n);
                    }
                }
                let Some(want_expr) = self.choose_concept(
                    to,
                    &want_concept,
                    UPos::Verb,
                    UniversalRelation::Root,
                    &req_features,
                    lexicon,
                ) else {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express desiderative mood (`Mood=Des`) on {:?}",
                        out.words[verb_idx].form
                    )));
                };
                let mut want_features = want_expr.features;
                for f in req_features {
                    if !want_features.iter().any(|own| own.name == f.name) {
                        want_features.push(f);
                    }
                }
                let want_says = Says {
                    lexicon,
                    profile: target,
                    language: to,
                    lemma: &want_expr.lemma,
                    upos: want_expr.upos.or(Some(UPos::Verb)),
                    concept: Some(&want_concept),
                    entry: None,
                };
                let writeable_want = want_says.writeable(&want_features);
                let kept_want_features = if writeable_want.is_empty() {
                    vec![tense]
                } else {
                    writeable_want
                };
                let orig_head = out.words[verb_idx].head;
                let orig_rel = out.words[verb_idx].relation.clone();
                let want_idx = out.words.len();
                out.words.push(SyntacticWord {
                    form: want_expr.lemma.clone(),
                    lemma: Some(want_expr.lemma),
                    upos: want_expr.upos.unwrap_or(UPos::Verb),
                    xpos: None,
                    features: kept_want_features,
                    head: orig_head,
                    relation: orig_rel,
                    span: None,
                    misc: None,
                    concept: Some(want_concept.clone()),
                    morphemes: Vec::new(),
                });
                origins.push(None);
                for (dep_idx, word) in out.words.iter_mut().enumerate().take(want_idx) {
                    if dep_idx != verb_idx
                        && word.head == Some(verb_idx)
                        && matches!(
                            word.relation.relation,
                            UniversalRelation::Nsubj
                                | UniversalRelation::Csubj
                                | UniversalRelation::Punct
                                | UniversalRelation::Advcl
                        )
                    {
                        word.head = Some(want_idx);
                    }
                }
                out.words[verb_idx].head = Some(want_idx);
                out.words[verb_idx].relation = DependencyRelation {
                    relation: UniversalRelation::Xcomp,
                    subtype: None,
                };
                out.words[verb_idx].features = if target.inflects.contains(&FeatureName::VERB_FORM)
                {
                    vec![inf_feature.clone()]
                } else {
                    Vec::new()
                };
                if verb_is_neg {
                    if let Some(orig) = origins[verb_idx] {
                        source_negated_origins.remove(&orig);
                    }
                    if let Some(not_expr) = self.choose_concept(
                        to,
                        &not_concept,
                        UPos::Part,
                        UniversalRelation::Advmod,
                        std::slice::from_ref(&neg_feature),
                        lexicon,
                    ) {
                        let mut not_features = not_expr.features;
                        if !not_features.contains(&neg_feature) {
                            not_features.push(neg_feature.clone());
                        }
                        out.words.push(SyntacticWord {
                            form: not_expr.lemma.clone(),
                            lemma: Some(not_expr.lemma),
                            upos: not_expr.upos.unwrap_or(UPos::Part),
                            xpos: None,
                            features: not_features,
                            head: Some(want_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Advmod,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(not_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                    }
                }
                decrement_loss(&mut losses, &FeatureName::MOOD);
            }
        }

        // Structural insertion 2a-cau: cross-lingual synthetic causative
        // (`Voice=Cau`, e.g. Japanese `走らせる`/`読ませる`/`走らせた`/`走らせない`)
        // into targets that express causation analytically via `uast:cause`
        // (`make`/`заставлять`/`lassen`/`faire`/`hacer`/`igi`) + infinitive `Xcomp`.
        if !source_causative_origins.is_empty() {
            let inf_feature: Feature = "VerbForm=Inf".parse().expect("VerbForm=Inf");
            let cau_verbs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && origins[idx].is_some_and(|orig| source_causative_origins.contains(&orig))
                })
                .collect();
            for verb_idx in cau_verbs {
                let subject_idx = out.words.iter().position(|dep| {
                    dep.head == Some(verb_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                });
                let verb_is_past = origins[verb_idx]
                    .is_some_and(|orig| source_past_origins.contains(&orig))
                    || out.words[verb_idx].features.contains(&past_feature);
                let tense = if verb_is_past {
                    past_feature.clone()
                } else {
                    pres_feature.clone()
                };
                let verb_is_neg =
                    origins[verb_idx].is_some_and(|orig| source_negated_origins.contains(&orig));
                let mut req_features = vec![tense.clone()];
                if let Some(subj_idx) = subject_idx {
                    let (subj_person, subj_number) =
                        subject_agreement(&out.words, subj_idx, to, lexicon);
                    if let Some(p) = subj_person {
                        req_features.push(p);
                    }
                    if let Some(n) = subj_number {
                        req_features.push(n);
                    }
                }
                let Some(cause_expr) = self.choose_concept(
                    to,
                    &cause_concept,
                    UPos::Verb,
                    UniversalRelation::Root,
                    &req_features,
                    lexicon,
                ) else {
                    continue;
                };
                let mut cause_features = cause_expr.features;
                for f in req_features {
                    if !cause_features.iter().any(|own| own.name == f.name) {
                        cause_features.push(f);
                    }
                }
                let cause_says = Says {
                    lexicon,
                    profile: target,
                    language: to,
                    lemma: &cause_expr.lemma,
                    upos: cause_expr.upos.or(Some(UPos::Verb)),
                    concept: Some(&cause_concept),
                    entry: None,
                };
                let writeable_cause = cause_says.writeable(&cause_features);
                let kept_cause_features = if writeable_cause.is_empty() {
                    vec![tense]
                } else {
                    writeable_cause
                };
                let orig_head = out.words[verb_idx].head;
                let orig_rel = out.words[verb_idx].relation.clone();
                let cause_idx = out.words.len();
                out.words.push(SyntacticWord {
                    form: cause_expr.lemma.clone(),
                    lemma: Some(cause_expr.lemma),
                    upos: cause_expr.upos.unwrap_or(UPos::Verb),
                    xpos: None,
                    features: kept_cause_features,
                    head: orig_head,
                    relation: orig_rel,
                    span: None,
                    misc: None,
                    concept: Some(cause_concept.clone()),
                    morphemes: Vec::new(),
                });
                origins.push(None);
                // Identify the causee on `verb_idx`:
                // - If `verb_idx` has an `Iobj` (transitive Japanese causative
                //   `子供に本を読ませる`), that `Iobj` is the causee and the `Obj`
                //   (`本`) stays on `verb_idx` as the theme.
                // - Otherwise an `Obj` (intransitive `犬を走らせる`) is the causee.
                let iobj_causee = (0..cause_idx).find(|&idx| {
                    out.words[idx].head == Some(verb_idx)
                        && out.words[idx].relation.relation == UniversalRelation::Iobj
                });
                let obj_causee = if iobj_causee.is_none() {
                    (0..cause_idx).find(|&idx| {
                        out.words[idx].head == Some(verb_idx)
                            && out.words[idx].relation.relation == UniversalRelation::Obj
                    })
                } else {
                    None
                };
                for (dep_idx, word) in out.words.iter_mut().enumerate().take(cause_idx) {
                    if dep_idx != verb_idx
                        && word.head == Some(verb_idx)
                        && matches!(
                            word.relation.relation,
                            UniversalRelation::Nsubj
                                | UniversalRelation::Csubj
                                | UniversalRelation::Punct
                                | UniversalRelation::Advcl
                        )
                    {
                        word.head = Some(cause_idx);
                    }
                }
                if let Some(c_idx) = iobj_causee {
                    out.words[c_idx].head = Some(cause_idx);
                    out.words[c_idx].relation.relation = if matches!(to_base, "fr" | "es") {
                        UniversalRelation::Iobj
                    } else {
                        UniversalRelation::Obj
                    };
                } else if let Some(c_idx) = obj_causee {
                    out.words[c_idx].head = Some(cause_idx);
                    out.words[c_idx].relation.relation = UniversalRelation::Obj;
                }
                out.words[verb_idx].head = Some(cause_idx);
                out.words[verb_idx].relation = DependencyRelation {
                    relation: UniversalRelation::Xcomp,
                    subtype: None,
                };
                out.words[verb_idx].features = if target.inflects.contains(&FeatureName::VERB_FORM)
                {
                    vec![inf_feature.clone()]
                } else {
                    Vec::new()
                };
                if verb_is_neg {
                    if let Some(orig) = origins[verb_idx] {
                        source_negated_origins.remove(&orig);
                    }
                    if let Some(not_expr) = self.choose_concept(
                        to,
                        &not_concept,
                        UPos::Part,
                        UniversalRelation::Advmod,
                        std::slice::from_ref(&neg_feature),
                        lexicon,
                    ) {
                        let mut not_features = not_expr.features;
                        if !not_features.contains(&neg_feature) {
                            not_features.push(neg_feature.clone());
                        }
                        out.words.push(SyntacticWord {
                            form: not_expr.lemma.clone(),
                            lemma: Some(not_expr.lemma),
                            upos: not_expr.upos.unwrap_or(UPos::Part),
                            xpos: None,
                            features: not_features,
                            head: Some(cause_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Advmod,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(not_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                    }
                }
                decrement_loss(&mut losses, &FeatureName::VOICE);
            }
        }

        // Structural insertion 2: inflectional negation (`Polarity=Neg` on a
        // source verb/adjective/copula, e.g. Japanese *読まない* / *大きくない* /
        // *静かじゃない*) lowers to an analytic negation word (`not` / `no` /
        // `nicht` / `не`) attached to the clause predicate head when the target
        // does not inflect polarity on the word itself.
        let mut neg_targets: Vec<usize> = Vec::new();
        for (idx, origin) in origins.iter().enumerate().take(out.words.len()) {
            if !origin.is_some_and(|orig| source_negated_origins.contains(&orig)) {
                continue;
            }
            let target_head = if matches!(
                out.words[idx].relation.relation,
                UniversalRelation::Cop | UniversalRelation::Aux
            ) {
                out.words[idx].head.unwrap_or(idx)
            } else {
                idx
            };
            let already_negated = out.words.iter().enumerate().any(|(dep_idx, dep)| {
                dep.head == Some(target_head)
                    && (is_neg_concord_pronoun(dep)
                        || is_neg_concord_adv(dep)
                        || has_neg_concord_det(&out.words, dep_idx)
                        || (dep.relation.relation == UniversalRelation::Advmod
                            && (dep.concept.as_ref() == Some(&not_concept)
                                || dep.features.contains(&neg_feature))))
            });
            if !already_negated && !neg_targets.contains(&target_head) {
                neg_targets.push(target_head);
            }
        }
        for head_idx in neg_targets {
            let Some(neg_expr) = self.choose_concept(
                to,
                &not_concept,
                UPos::Part,
                UniversalRelation::Advmod,
                std::slice::from_ref(&neg_feature),
                lexicon,
            ) else {
                return Err(LanguageError::new(format!(
                    "target language {to} does not inflect polarity on {:?} and has no negation particle (`uast:not`)",
                    out.words[head_idx].form
                )));
            };
            let mut features = neg_expr.features;
            if !features.contains(&neg_feature) {
                features.push(neg_feature.clone());
            }
            out.words.push(SyntacticWord {
                form: neg_expr.lemma.clone(),
                lemma: Some(neg_expr.lemma),
                upos: neg_expr.upos.unwrap_or(UPos::Part),
                xpos: None,
                features,
                head: Some(head_idx),
                relation: DependencyRelation {
                    relation: UniversalRelation::Advmod,
                    subtype: None,
                },
                span: None,
                misc: None,
                concept: Some(not_concept.clone()),
                morphemes: Vec::new(),
            });
            origins.push(None);
            decrement_loss(&mut losses, &FeatureName::POLARITY);
        }

        // Imperative agreement & Spanish negative imperative (`Mood=Sub`):
        // languages whose imperative does not carry Person/Number (Japanese
        // `読め`/`読むな`, Esperanto `Legu`/`Ne legu`) supply default 2sg
        // when targeting a language that inflects Person/Number on imperatives;
        // Spanish negative imperatives (`No leas el libro!`, `No comas la
        // manzana!`) lower `Mood=Imp` + negation to 2sg present subjunctive.
        for verb_idx in 0..out.words.len() {
            let is_imp_verb = out.words[verb_idx].upos == UPos::Verb
                && out.words[verb_idx]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::MOOD, &FeatureValue::IMP));
            if !is_imp_verb {
                continue;
            }
            out.words[verb_idx]
                .features
                .retain(|f| f.name != FeatureName::TENSE);
            if target.inflects.contains(&FeatureName::PERSON)
                && !out.words[verb_idx]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::PERSON)
            {
                out.words[verb_idx]
                    .features
                    .push(Feature::new(FeatureName::PERSON, FeatureValue::SECOND));
            }
            if target.inflects.contains(&FeatureName::NUMBER)
                && !out.words[verb_idx]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::NUMBER)
            {
                out.words[verb_idx]
                    .features
                    .push(Feature::new(FeatureName::NUMBER, FeatureValue::SING));
            }
            if to_base == "es" {
                let is_negated = out.words.iter().any(|dep| {
                    dep.head == Some(verb_idx)
                        && dep.relation.relation == UniversalRelation::Advmod
                        && (dep.concept.as_ref() == Some(&not_concept)
                            || dep.features.contains(&neg_feature))
                });
                if is_negated {
                    out.words[verb_idx]
                        .features
                        .retain(|f| f.name != FeatureName::MOOD && f.name != FeatureName::TENSE);
                    out.words[verb_idx]
                        .features
                        .push(Feature::new(FeatureName::MOOD, FeatureValue::SUB));
                    out.words[verb_idx].features.push(pres_feature.clone());
                }
            }
        }

        // Structural insertion 2b: French bipartite negation (`ne ... pas`).
        // Whenever a clause head carries a post-verbal negation `pas`
        // (`uast:not`) without a pre-verbal clitic `ne` (`uast:not_pre`),
        // insert `ne` on the same clause head so `LanguageProfile::french()`
        // linearizes `ne <cop/aux/verb> pas` and elides `n'est` / `n'était`.
        if to_base == "fr" {
            let fr_neg_heads: Vec<usize> = (0..out.words.len())
                .filter(|&head_idx| {
                    let has_pas = out.words.iter().enumerate().any(|(dep_idx, dep)| {
                        dep.head == Some(head_idx)
                            && (is_neg_concord_pronoun(dep)
                                || is_neg_concord_adv(dep)
                                || has_neg_concord_det(&out.words, dep_idx)
                                || (dep.relation.relation == UniversalRelation::Advmod
                                    && (dep.concept.as_ref() == Some(&not_concept)
                                        || (dep.features.contains(&neg_feature)
                                            && !dep.features.contains(&clitic_feature)))))
                    });
                    let has_ne = out.words.iter().any(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && (dep.concept.as_ref() == Some(&not_pre_concept)
                                || (dep.features.contains(&neg_feature)
                                    && dep.features.contains(&clitic_feature)))
                    });
                    has_pas && !has_ne
                })
                .collect();
            for head_idx in fr_neg_heads {
                if let Some(ne_expr) = self.choose_concept(
                    to,
                    &not_pre_concept,
                    UPos::Adv,
                    UniversalRelation::Advmod,
                    &[neg_feature.clone(), clitic_feature.clone()],
                    lexicon,
                ) {
                    let mut features = ne_expr.features;
                    if !features.contains(&neg_feature) {
                        features.push(neg_feature.clone());
                    }
                    if !features.contains(&clitic_feature) {
                        features.push(clitic_feature.clone());
                    }
                    out.words.push(SyntacticWord {
                        form: ne_expr.lemma.clone(),
                        lemma: Some(ne_expr.lemma),
                        upos: ne_expr.upos.unwrap_or(UPos::Adv),
                        xpos: None,
                        features,
                        head: Some(head_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Advmod,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(not_pre_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }

        // Russian `пока ... не` (`uast:until`) expletive `не` insertion +
        // Russian `пока` + negated `while` refusal guard:
        // - Affirmative `uast:until` clauses lowering into Russian insert
        //   expletive `не` (`пока собака не видит дом`), while already-negated
        //   `uast:until` clauses refuse (Russian cannot stack `*пока не не`).
        // - Negated `while`-clauses (`uast:while` or explicit `while -> пока`)
        //   still refuse honestly so they never turn into Russian 'until'.
        if to_base == "ru" {
            // Russian negative concord with `никогда` (`uast:never`):
            // insert concordant `не` (`uast:not`) on any predicate carrying
            // `никогда` that does not already have a `Polarity=Neg` negator
            // (`Ребёнок никогда не читает книгу.`).
            let ru_never_heads: Vec<usize> = (0..out.words.len())
                .filter(|&head_idx| {
                    let has_never = out.words.iter().enumerate().any(|(dep_idx, dep)| {
                        dep.head == Some(head_idx)
                            && (is_neg_concord_pronoun(dep)
                                || is_neg_concord_adv(dep)
                                || has_neg_concord_det(&out.words, dep_idx))
                    });
                    let has_ne = out.words.iter().any(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && (dep.concept.as_ref() == Some(&not_concept)
                                || dep.features.contains(&neg_feature))
                    });
                    has_never && !has_ne
                })
                .collect();
            for head_idx in ru_never_heads {
                if let Some(ne_expr) = self.choose_concept(
                    to,
                    &not_concept,
                    UPos::Part,
                    UniversalRelation::Advmod,
                    std::slice::from_ref(&neg_feature),
                    lexicon,
                ) {
                    let mut features = ne_expr.features;
                    if !features.contains(&neg_feature) {
                        features.push(neg_feature.clone());
                    }
                    out.words.push(SyntacticWord {
                        form: ne_expr.lemma.clone(),
                        lemma: Some(ne_expr.lemma),
                        upos: ne_expr.upos.unwrap_or(UPos::Part),
                        xpos: None,
                        features,
                        head: Some(head_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Advmod,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(not_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
            let has_neg = |w: &SyntacticWord| {
                w.features
                    .iter()
                    .any(|f| f.has(&FeatureName::POLARITY, &FeatureValue::NEG))
            };
            let is_advcl_neg = |words: &[SyntacticWord], idx: usize| {
                has_neg(&words[idx])
                    || words.iter().enumerate().any(|(dep_idx, dep)| {
                        dep.head == Some(idx)
                            && (has_neg(dep)
                                || (matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Cop | UniversalRelation::Aux
                                ) && words
                                    .iter()
                                    .any(|child| child.head == Some(dep_idx) && has_neg(child))))
                    })
            };
            let mut need_ru_until_ne: Vec<usize> = Vec::new();
            let mut preserve_ru_until_marks: Vec<usize> = Vec::new();
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation != UniversalRelation::Advcl {
                    continue;
                }
                let came_from_until = origins
                    .get(idx)
                    .and_then(|o| *o)
                    .is_some_and(|orig| ru_until_advcl_origins.contains(&orig));
                let advcl_is_neg = is_advcl_neg(&out.words, idx);
                let ru_poka_mark_idx = out.words.iter().position(|dep| {
                    dep.head == Some(idx)
                        && dep.relation.relation == UniversalRelation::Mark
                        && dep.lemma.as_deref().unwrap_or(&dep.form).to_lowercase() == "пока"
                });
                if came_from_until {
                    // Only apply the built-in `пока ... не` construction when
                    // the realized marker actually chose `пока` (honoring any
                    // explicit caller override such as `("until", "до того как")`).
                    if let Some(mark_idx) = ru_poka_mark_idx {
                        preserve_ru_until_marks.push(mark_idx);
                        if from_base != "ru" && advcl_is_neg {
                            return Err(LanguageError::new(
                                "cannot realize a negated `until`-clause into Russian (`пока не` cannot stack negation)",
                            ));
                        }
                        if !advcl_is_neg {
                            if word.upos != UPos::Verb {
                                return Err(LanguageError::new(
                                    "Russian `пока ... не` endpoint clauses require a perfective verbal predicate",
                                ));
                            }
                            need_ru_until_ne.push(idx);
                        }
                    }
                    continue;
                }
                let has_ru_poka_mark = out.words.iter().any(|dep| {
                    dep.head == Some(idx)
                        && dep.relation.relation == UniversalRelation::Mark
                        && (dep
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:while")
                            || dep.lemma.as_deref().unwrap_or(&dep.form).to_lowercase() == "пока")
                });
                if has_ru_poka_mark && advcl_is_neg {
                    return Err(LanguageError::new(
                        "cannot realize a negated `while`-clause into Russian (`пока не` means 'until')",
                    ));
                }
            }
            for mark_idx in preserve_ru_until_marks {
                out.words[mark_idx].concept = Some(until_concept.clone());
            }
            let perf_feature = Feature::new(FeatureName::ASPECT, FeatureValue::PERF);
            for head_idx in need_ru_until_ne {
                if !out.words[head_idx]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF))
                {
                    out.words[head_idx].features.push(perf_feature.clone());
                }
                if !out.words[head_idx]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::TENSE, &FeatureValue::PAST))
                {
                    out.words[head_idx]
                        .features
                        .retain(|f| !f.has(&FeatureName::TENSE, &FeatureValue::PRES));
                    if !out.words[head_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::TENSE, &FeatureValue::FUT))
                    {
                        out.words[head_idx].features.push(fut_feature.clone());
                    }
                }
                out.words.push(SyntacticWord {
                    form: "не".to_string(),
                    lemma: Some("не".to_string()),
                    upos: UPos::Part,
                    xpos: None,
                    features: vec![neg_feature.clone()],
                    head: Some(head_idx),
                    relation: DependencyRelation {
                        relation: UniversalRelation::Advmod,
                        subtype: None,
                    },
                    span: None,
                    misc: None,
                    concept: Some(ru_until_neg_expl_concept.clone()),
                    morphemes: Vec::new(),
                });
                origins.push(None);
            }
        }

        // Guard Spanish `hasta que` (`uast:until`) and `después de que`
        // (`uast:after`): indicative is valid for factual/habitual/past events
        // (`El niño lee el libro hasta que / después de que el perro ve la
        // casa.`), whereas prospective matrix clauses (imperatives, future,
        // conditional, or prospective modals/control verbs) require the
        // Spanish subjunctive mood, which is not yet modeled.
        if to_base == "es" {
            for (idx, word) in out.words.iter().enumerate() {
                if word.relation.relation != UniversalRelation::Advcl {
                    continue;
                }
                let es_temporal_mark = out.words.iter().find_map(|dep| {
                    if dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Mark {
                        let lower = dep.lemma.as_deref().unwrap_or(&dep.form).to_lowercase();
                        if dep.concept.as_ref() == Some(&until_concept) || lower == "hasta que" {
                            Some("hasta que")
                        } else if dep.concept.as_ref() == Some(&after_concept)
                            || lower == "después de que"
                        {
                            Some("después de que")
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                });
                let Some(mark_name) = es_temporal_mark else {
                    continue;
                };
                let Some(matrix_idx) = word.head else {
                    continue;
                };
                let has_prospective_feature = |w: &SyntacticWord| {
                    w.features.iter().any(|f| {
                        f.has(&FeatureName::MOOD, &FeatureValue::IMP)
                            || f.has(&FeatureName::MOOD, &FeatureValue::CND)
                            || f.has(&FeatureName::TENSE, &FeatureValue::FUT)
                    })
                };
                let matrix = &out.words[matrix_idx];
                let matrix_is_prospective = has_prospective_feature(matrix)
                    || matrix.concept.as_ref().is_some_and(|c| {
                        matches!(c.as_str(), "uast:want" | "uast:must" | "uast:need")
                    })
                    || out.words.iter().any(|dep| {
                        dep.head == Some(matrix_idx)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Aux | UniversalRelation::Cop
                            )
                            && (has_prospective_feature(dep)
                                || dep.concept.as_ref().is_some_and(|c| {
                                    matches!(
                                        c.as_str(),
                                        "uast:must_modal"
                                            | "uast:prohibit_modal"
                                            | "uast:may_modal"
                                            | "uast:should_modal"
                                            | "uast:want"
                                            | "uast:must"
                                            | "uast:need"
                                    )
                                }))
                    });
                if matrix_is_prospective {
                    return Err(LanguageError::new(format!(
                        "Spanish `{mark_name}` with a prospective matrix clause requires the subjunctive mood"
                    )));
                }
            }
        }

        // Structural insertion 2c: Spanish asymmetric negative concord for
        // post-verbal `nadie`/`nada` (`El niño no ve a nadie.`, `El niño no ve
        // nada.`), while pre-verbal subject `Nadie ve la casa.` / `Nada es
        // grande.` takes no `no`; plus personal `a` before definite human
        // direct objects (`ver al hombre`, `ver a la niña`, `ver a alguien`,
        // `ver a todos`, `ver a nadie`).
        if to_base == "es" {
            let es_postverbal_neg_heads: Vec<usize> = (0..out.words.len())
                .filter(|&head_idx| {
                    let has_postverbal_nword =
                        out.words.iter().enumerate().any(|(dep_idx, dep)| {
                            dep.head == Some(head_idx)
                                && ((matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Obj
                                        | UniversalRelation::Iobj
                                        | UniversalRelation::Obl
                                ) && (is_neg_concord_pronoun(dep)
                                    || has_neg_concord_det(&out.words, dep_idx)))
                                    || is_nowhere_adv(dep))
                        });
                    let has_preverbal_nword = out.words.iter().enumerate().any(|(dep_idx, dep)| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Nsubj
                            && (is_neg_concord_pronoun(dep)
                                || has_neg_concord_det(&out.words, dep_idx))
                    });
                    let has_no = out.words.iter().any(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && (dep.concept.as_ref() == Some(&not_concept)
                                || dep.features.contains(&neg_feature))
                    });
                    has_postverbal_nword && !has_preverbal_nword && !has_no
                })
                .collect();
            for head_idx in es_postverbal_neg_heads {
                if let Some(no_expr) = self.choose_concept(
                    to,
                    &not_concept,
                    UPos::Part,
                    UniversalRelation::Advmod,
                    std::slice::from_ref(&neg_feature),
                    lexicon,
                ) {
                    let mut features = no_expr.features;
                    if !features.contains(&neg_feature) {
                        features.push(neg_feature.clone());
                    }
                    out.words.push(SyntacticWord {
                        form: no_expr.lemma.clone(),
                        lemma: Some(no_expr.lemma),
                        upos: no_expr.upos.unwrap_or(UPos::Part),
                        xpos: None,
                        features,
                        head: Some(head_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Advmod,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(not_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                    // Spanish negative imperatives (`No leas ningún libro!`,
                    // `No veas a nadie!`, `No vayas a ninguna parte!`) take
                    // present subjunctive rather than affirmative imperative.
                    if out.words[head_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::MOOD, &FeatureValue::IMP))
                    {
                        out.words[head_idx].features.retain(|f| {
                            f.name != FeatureName::MOOD && f.name != FeatureName::TENSE
                        });
                        out.words[head_idx]
                            .features
                            .push(Feature::new(FeatureName::MOOD, FeatureValue::SUB));
                        out.words[head_idx].features.push(pres_feature.clone());
                    }
                }
            }
            let personal_a_targets: Vec<usize> = (0..out.words.len())
                .filter(|&obj_idx| {
                    let word = &out.words[obj_idx];
                    if word.relation.relation != UniversalRelation::Obj {
                        return false;
                    }
                    // The stimulus (`Obj`) of Spanish `gustar` (`uast:like`) is
                    // grammatically nominative and never takes personal `a`
                    // (`Me gusta el hombre.`, `Al niño le gusta el hombre.`).
                    if word.head.is_some_and(|h| {
                        out.words[h]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:like")
                            || out.words[h].lemma.as_deref() == Some("gustar")
                    }) {
                        return false;
                    }
                    let has_definite_det = out.words.iter().any(|dep| {
                        dep.head == Some(obj_idx)
                            && dep.relation.relation == UniversalRelation::Det
                            && (dep.concept.as_ref() == Some(&ConceptId::DEFINITE_ARTICLE)
                                || dep
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:no_det"))
                    });
                    let has_case_a = out.words.iter().any(|dep| {
                        dep.head == Some(obj_idx)
                            && dep.relation.relation == UniversalRelation::Case
                            && (dep.concept.as_ref() == Some(&personal_a_concept)
                                || dep
                                    .lemma
                                    .as_deref()
                                    .is_some_and(|l| l.eq_ignore_ascii_case("a")))
                    });
                    if word.concept.as_ref().is_some_and(|c| {
                        matches!(
                            c.as_str(),
                            "uast:who" | "uast:someone" | "uast:everyone" | "uast:nobody"
                        )
                    }) {
                        return !has_case_a;
                    }
                    if !has_definite_det || has_case_a {
                        return false;
                    }
                    let lemma = word.lemma.as_deref().unwrap_or(&word.form);
                    lexicon_entry_for_word(
                        lexicon,
                        to,
                        lemma,
                        Some(word.upos),
                        word.concept.as_ref(),
                    )
                    .is_some_and(|entry| {
                        entry.inflections.iter().any(|infl| {
                            infl.features.iter().any(|f| {
                                f.name.as_str() == "Animacy"
                                    && f.values.iter().any(|v| v.as_str() == "Hum")
                            })
                        })
                    })
                })
                .collect();
            for obj_idx in personal_a_targets {
                if let Some(a_expr) = self.choose_concept(
                    to,
                    &personal_a_concept,
                    UPos::Adp,
                    UniversalRelation::Case,
                    &[],
                    lexicon,
                ) {
                    out.words.push(SyntacticWord {
                        form: a_expr.lemma.clone(),
                        lemma: Some(a_expr.lemma),
                        upos: a_expr.upos.unwrap_or(UPos::Adp),
                        xpos: None,
                        features: a_expr.features,
                        head: Some(obj_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Case,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(personal_a_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }

        // Structural insertion 2d: Hebrew definite direct-object marker `את`
        // (`הכלב רואה את הבית.`, `הילד קורא את הספר.`). Indefinite direct
        // objects (`הילד קורא ספר.`) remain bare.
        if to_base == "he" {
            let et_targets: Vec<usize> = (0..out.words.len())
                .filter(|&obj_idx| {
                    let word = &out.words[obj_idx];
                    if word.relation.relation != UniversalRelation::Obj {
                        return false;
                    }
                    let is_definite = word.upos == UPos::Propn
                        || word.features.iter().any(|f| {
                            f.name == FeatureName::DEFINITE
                                && f.values.iter().any(|v| v.as_str() == "Def")
                        })
                        || out.words.iter().any(|dep| {
                            dep.head == Some(obj_idx)
                                && dep.relation.relation == UniversalRelation::Det
                                && (dep.concept.as_ref() == Some(&ConceptId::DEFINITE_ARTICLE)
                                    || dep.features.iter().any(|f| {
                                        (f.name == FeatureName::DEFINITE
                                            && f.values.iter().any(|v| v.as_str() == "Def"))
                                            || f.name == FeatureName::POSS
                                    }))
                        });
                    let has_et = out.words.iter().any(|dep| {
                        dep.head == Some(obj_idx)
                            && dep.relation.relation == UniversalRelation::Case
                            && (dep.concept.as_ref() == Some(&direct_obj_marker_concept)
                                || dep.lemma.as_deref() == Some("את"))
                    });
                    is_definite && !has_et
                })
                .collect();
            for obj_idx in et_targets {
                if let Some(et_expr) = self.choose_concept(
                    to,
                    &direct_obj_marker_concept,
                    UPos::Adp,
                    UniversalRelation::Case,
                    &[],
                    lexicon,
                ) {
                    out.words.push(SyntacticWord {
                        form: et_expr.lemma.clone(),
                        lemma: Some(et_expr.lemma),
                        upos: et_expr.upos.unwrap_or(UPos::Adp),
                        xpos: None,
                        features: et_expr.features,
                        head: Some(obj_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Case,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(direct_obj_marker_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }

        // Structural normalization 3a-pre: when a source clause already has an
        // analytic modal auxiliary (`uast:can_modal`, e.g. Chinese `能`,
        // Indonesian `bisa`, English `can`), uninflected source languages do
        // not mark `VerbForm=Inf` on the lexical verb or `Tense=Pres` on the
        // modal. Normalize both for targets that inflect for `VerbForm` (or
        // English, which uses bare infinitives after modals).
        {
            let inf_feature: Feature = "VerbForm=Inf".parse().expect("VerbForm=Inf");
            let needs_inf = to_base == "en" || target.inflects.contains(&FeatureName::VERB_FORM);
            let modal_pairs: Vec<(usize, usize)> = (0..out.words.len())
                .filter_map(|aux_idx| {
                    let aux = &out.words[aux_idx];
                    if aux.relation.relation == UniversalRelation::Aux
                        && !aux.features.contains(&voice_pass_feature)
                        && (aux.concept.as_ref() == Some(&can_modal_concept)
                            || aux.concept.as_ref() == Some(&will_aux_concept)
                            || (aux.concept.as_ref() == Some(&ConceptId::COPULA)
                                && aux.features.contains(&fut_feature)))
                        && let Some(verb_idx) = aux.head
                        && out.words.get(verb_idx).is_some_and(|v| {
                            v.upos == UPos::Verb && !v.features.contains(&voice_pass_feature)
                        })
                    {
                        Some((aux_idx, verb_idx))
                    } else {
                        None
                    }
                })
                .collect();
            // Also normalize retained infinitive copulas (`be`/`sein`/`zijn`/`vara`)
            // governed by a future/modal `Aux` (e.g. `The house will be big.`
            // -> `Das Haus wird groß sein.`, `Het huis zal groot zijn.`).
            if needs_inf {
                let cop_under_aux: Vec<usize> = (0..out.words.len())
                    .filter(|&cop_idx| {
                        let w = &out.words[cop_idx];
                        w.relation.relation == UniversalRelation::Cop
                            && w.head.is_some_and(|head_idx| {
                                out.words.iter().any(|dep| {
                                    dep.head == Some(head_idx)
                                        && dep.relation.relation == UniversalRelation::Aux
                                        && (dep.concept.as_ref() == Some(&can_modal_concept)
                                            || dep.concept.as_ref() == Some(&will_aux_concept))
                                })
                            })
                    })
                    .collect();
                for cop_idx in cop_under_aux {
                    out.words[cop_idx].features.retain(|f| {
                        !matches!(
                            f.name.as_str(),
                            "Person" | "Number" | "Tense" | "Gender" | "VerbForm"
                        )
                    });
                    out.words[cop_idx].features.push(inf_feature.clone());
                }
            }
            for (aux_idx, verb_idx) in modal_pairs {
                if !out.words[aux_idx]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::TENSE)
                {
                    let carried_tense = out.words[verb_idx]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::TENSE)
                        .cloned()
                        .unwrap_or_else(|| pres_feature.clone());
                    let aux_says = Says {
                        profile: target,
                        lexicon,
                        language: to,
                        lemma: out.words[aux_idx]
                            .lemma
                            .as_deref()
                            .unwrap_or(&out.words[aux_idx].form),
                        upos: Some(out.words[aux_idx].upos),
                        concept: out.words[aux_idx].concept.as_ref(),
                        entry: None,
                    };
                    if aux_says.states(std::slice::from_ref(&carried_tense)) {
                        out.words[aux_idx].features.push(carried_tense);
                    }
                }
                let clause_is_interrogative = origins[verb_idx]
                    .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                    || out.words[verb_idx].features.contains(&int_feature);
                if clause_is_interrogative
                    && order_uses(target, &int_feature)
                    && !out.words[verb_idx].features.contains(&int_feature)
                {
                    out.words[verb_idx].features.push(int_feature.clone());
                }
                if needs_inf {
                    out.words[verb_idx].features.retain(|f| {
                        !matches!(
                            f.name.as_str(),
                            "Person" | "Number" | "Tense" | "Gender" | "VerbForm"
                        )
                    });
                    out.words[verb_idx].features.push(inf_feature.clone());
                }
            }
        }

        // Structural insertion 3a: cross-lingual modal `uast:can_modal`
        // lowering for source `Mood=Pot` (e.g. Japanese *読める* / *読めない* ->
        // English *can read*, Russian *может читать*, German *kann ... sehen*,
        // Spanish *puede ver*, French *peut voir*) into any target language
        // that expresses potential via `uast:can_modal` (`Aux`) + infinitive.
        {
            let inf_feature: Feature = "VerbForm=Inf".parse().expect("VerbForm=Inf");
            let potential_verbs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && origins[idx].is_some_and(|orig| source_potential_origins.contains(&orig))
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Aux | UniversalRelation::Cop
                                )
                        })
                })
                .collect();
            for verb_idx in potential_verbs {
                let is_progressive = origins[verb_idx]
                    .is_some_and(|orig| source_progressive_origins.contains(&orig));
                if is_progressive {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot yet combine potential mood and progressive aspect on {:?}",
                        out.words[verb_idx].form
                    )));
                }
                let subject_idx = out.words.iter().position(|dep| {
                    dep.head == Some(verb_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                });
                let is_imperative = target.null_subject.allows(&out.words[verb_idx].features)
                    || origins[verb_idx]
                        .is_some_and(|orig| source_imperative_origins.contains(&orig));
                if subject_idx.is_none() && !is_imperative {
                    return Err(LanguageError::new(format!(
                        "target language {to} requires an explicit subject for {:?}, but the source does not identify one",
                        out.words[verb_idx].form
                    )));
                }
                let verb_is_past = origins[verb_idx]
                    .is_some_and(|orig| source_past_origins.contains(&orig))
                    || out.words[verb_idx].features.contains(&past_feature);
                let tense = if verb_is_past {
                    past_feature.clone()
                } else {
                    pres_feature.clone()
                };
                let is_interrogative = origins[verb_idx]
                    .is_some_and(|orig| source_interrogative_origins.contains(&orig));
                let verb_lemma = out.words[verb_idx]
                    .lemma
                    .clone()
                    .unwrap_or_else(|| out.words[verb_idx].form.clone());
                let verb_says = Says {
                    lexicon,
                    profile: target,
                    language: to,
                    lemma: &verb_lemma,
                    upos: Some(out.words[verb_idx].upos),
                    concept: out.words[verb_idx].concept.as_ref(),
                    entry: None,
                };
                if to_base != "en"
                    && target.inflects.contains(&FeatureName::VERB_FORM)
                    && !verb_says.states(std::slice::from_ref(&inf_feature))
                {
                    continue;
                }
                let mut req_features = vec![tense.clone()];
                if let Some(subj_idx) = subject_idx {
                    let (subj_person, subj_number) =
                        subject_agreement(&out.words, subj_idx, to, lexicon);
                    if let Some(p) = subj_person {
                        req_features.push(p);
                    }
                    if let Some(n) = subj_number {
                        req_features.push(n);
                    }
                }
                if let Some(can_expr) = self.choose_concept(
                    to,
                    &can_modal_concept,
                    UPos::Aux,
                    UniversalRelation::Aux,
                    &req_features,
                    lexicon,
                ) {
                    let mut features = can_expr.features;
                    for f in req_features {
                        if !features.iter().any(|own| own.name == f.name) {
                            features.push(f);
                        }
                    }
                    let can_says = Says {
                        lexicon,
                        profile: target,
                        language: to,
                        lemma: &can_expr.lemma,
                        upos: can_expr.upos.or(Some(UPos::Aux)),
                        concept: Some(&can_modal_concept),
                        entry: None,
                    };
                    let writeable = can_says.writeable(&features);
                    let kept_features = if writeable.is_empty() {
                        vec![tense]
                    } else {
                        writeable
                    };
                    let mut verb_features = if target.inflects.contains(&FeatureName::VERB_FORM) {
                        vec![inf_feature.clone()]
                    } else {
                        Vec::new()
                    };
                    if is_interrogative {
                        verb_features.push(int_feature.clone());
                    }
                    out.words[verb_idx].features = verb_features;
                    out.words.push(SyntacticWord {
                        form: can_expr.lemma.clone(),
                        lemma: Some(can_expr.lemma),
                        upos: can_expr.upos.unwrap_or(UPos::Aux),
                        xpos: None,
                        features: kept_features,
                        head: Some(verb_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Aux,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(can_modal_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                    decrement_loss(&mut losses, &FeatureName::MOOD);
                }
            }
        }

        // Structural insertion 3b: analytic future auxiliary lowering for
        // `source_future_origins` (`Tense=Fut`) when the target lexical verb
        // or copula does not inflect synthetically for `Tense=Fut` (e.g.
        // French `verra` / Spanish `verá` / Russian `будет` / Turkish `görecek`
        // -> English `will see` / `will be big`, German `wird ... sehen`,
        // Dutch `zal ... zien`, Russian `будет видеть`, Ukrainian `буде бачити`,
        // Polish `będzie widzieć`, Chinese `会看`, Indonesian `akan melihat`,
        // Vietnamese `sẽ thấy`).
        if !source_future_origins.is_empty() {
            let inf_feature: Feature = "VerbForm=Inf".parse().expect("VerbForm=Inf");
            let needs_inf = to_base == "en" || target.inflects.contains(&FeatureName::VERB_FORM);
            let future_heads: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    origins[idx].is_some_and(|orig| source_future_origins.contains(&orig))
                        && (!out.words.iter().any(|dep| {
                            dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Aux
                        }) || (out.words[idx].upos == UPos::Verb
                            && out.words[idx].features.contains(&voice_pass_feature)
                            && !out.words.iter().any(|dep| {
                                dep.head == Some(idx)
                                    && dep.relation.relation == UniversalRelation::Aux
                                    && dep.concept.as_ref() == Some(&will_aux_concept)
                            })
                            && out.words.iter().any(|dep| {
                                dep.head == Some(idx)
                                    && dep.relation.relation == UniversalRelation::Aux
                                    && dep.concept.as_ref() == Some(&ConceptId::COPULA)
                            })))
                })
                .collect();
            for head_idx in future_heads {
                let head_upos = out.words[head_idx].upos;
                if head_upos == UPos::Verb
                    && out.words[head_idx].features.contains(&voice_pass_feature)
                    && let Some(pass_aux_idx) = out.words.iter().position(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Aux
                            && dep.concept.as_ref() == Some(&ConceptId::COPULA)
                    })
                {
                    let aux_lemma = out.words[pass_aux_idx]
                        .lemma
                        .clone()
                        .unwrap_or_else(|| out.words[pass_aux_idx].form.clone());
                    let aux_has_synth_fut = lexicon_entry_for_word(
                        lexicon,
                        to,
                        &aux_lemma,
                        Some(out.words[pass_aux_idx].upos),
                        out.words[pass_aux_idx].concept.as_ref(),
                    )
                    .is_some_and(|entry| {
                        entry
                            .inflections
                            .iter()
                            .any(|inf| inf.features.contains(&fut_feature))
                    });
                    if !aux_has_synth_fut
                        && let Some(aux_expr) = self.choose_concept(
                            to,
                            &will_aux_concept,
                            UPos::Aux,
                            UniversalRelation::Aux,
                            std::slice::from_ref(&fut_feature),
                            lexicon,
                        )
                    {
                        let mut features = aux_expr.features;
                        if !features.iter().any(|own| own.name == FeatureName::TENSE) {
                            features.push(fut_feature.clone());
                        }
                        out.words[pass_aux_idx].features.retain(|f| {
                            !matches!(
                                f.name.as_str(),
                                "Person" | "Number" | "Tense" | "Gender" | "VerbForm"
                            )
                        });
                        if needs_inf {
                            out.words[pass_aux_idx].features.push(inf_feature.clone());
                        }
                        let is_interrogative = origins[head_idx]
                            .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                            || out.words[head_idx].features.contains(&int_feature);
                        if is_interrogative
                            && order_uses(target, &int_feature)
                            && !out.words[head_idx].features.contains(&int_feature)
                        {
                            out.words[head_idx].features.push(int_feature.clone());
                        }
                        out.words.push(SyntacticWord {
                            form: aux_expr.lemma.clone(),
                            lemma: Some(aux_expr.lemma),
                            upos: aux_expr.upos.unwrap_or(UPos::Aux),
                            xpos: None,
                            features,
                            head: Some(head_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Aux,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(will_aux_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                        decrement_loss(&mut losses, &FeatureName::TENSE);
                    }
                } else if head_upos == UPos::Verb
                    || (head_upos == UPos::Aux
                        && out.words[head_idx]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c == &ConceptId::COPULA || c == &exist_concept))
                {
                    let verb_lemma = out.words[head_idx]
                        .lemma
                        .clone()
                        .unwrap_or_else(|| out.words[head_idx].form.clone());
                    let subject_idx = out.words.iter().position(|dep| {
                        dep.head == Some(head_idx)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Nsubj | UniversalRelation::Csubj
                            )
                    });
                    let (subj_person, subj_number) = subject_idx
                        .map(|s| subject_agreement(&out.words, s, to, lexicon))
                        .unwrap_or((None, None));
                    let verb_has_synth_fut = lexicon_entry_for_word(
                        lexicon,
                        to,
                        &verb_lemma,
                        Some(head_upos),
                        out.words[head_idx].concept.as_ref(),
                    )
                    .is_some_and(|entry| {
                        let head_is_perf = out.words[head_idx]
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF));
                        entry.inflections.iter().any(|inf| {
                            let inf_is_perf = inf
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF));
                            inf.features.contains(&fut_feature)
                                && (!inf_is_perf || head_is_perf)
                                && subj_person.as_ref().is_none_or(|p| {
                                    !target.inflects.contains(&FeatureName::PERSON)
                                        || !inf
                                            .features
                                            .iter()
                                            .any(|f| f.name == FeatureName::PERSON)
                                        || inf.features.iter().any(|f| f.covers(p))
                                })
                                && subj_number.as_ref().is_none_or(|n| {
                                    !target.inflects.contains(&FeatureName::NUMBER)
                                        || !inf
                                            .features
                                            .iter()
                                            .any(|f| f.name == FeatureName::NUMBER)
                                        || inf.features.iter().any(|f| f.covers(n))
                                })
                        })
                    });
                    if verb_has_synth_fut {
                        continue;
                    }
                    let mut req_features = vec![fut_feature.clone()];
                    if let Some(p) = subj_person {
                        req_features.push(p);
                    }
                    if let Some(n) = subj_number {
                        req_features.push(n);
                    }
                    let chosen_aux = self
                        .choose_concept(
                            to,
                            &will_aux_concept,
                            UPos::Aux,
                            UniversalRelation::Aux,
                            &req_features,
                            lexicon,
                        )
                        .map(|expr| (expr, will_aux_concept.clone()))
                        .or_else(|| {
                            // Slavic languages (`ru`, `uk`, `pl`, `cs`, `sk`)
                            // form analytic imperfective future with future `be`
                            // (`будет`/`буде`/`będzie`/`bude`) + infinitive.
                            if matches!(to_base, "ru" | "uk" | "be" | "pl" | "cs" | "sk") {
                                self.choose_concept(
                                    to,
                                    &ConceptId::COPULA,
                                    UPos::Aux,
                                    UniversalRelation::Aux,
                                    &req_features,
                                    lexicon,
                                )
                                .filter(|expr| {
                                    lexicon_entry_for_word(
                                        lexicon,
                                        to,
                                        &expr.lemma,
                                        Some(UPos::Aux),
                                        Some(&ConceptId::COPULA),
                                    )
                                    .is_some_and(|entry| {
                                        entry
                                            .inflections
                                            .iter()
                                            .any(|inf| inf.features.contains(&fut_feature))
                                    })
                                })
                                .map(|expr| (expr, ConceptId::COPULA))
                            } else {
                                None
                            }
                        });
                    if let Some((aux_expr, aux_concept)) = chosen_aux {
                        let mut features = aux_expr.features;
                        for f in req_features {
                            if !features.iter().any(|own| own.name == f.name) {
                                features.push(f);
                            }
                        }
                        let aux_says = Says {
                            lexicon,
                            profile: target,
                            language: to,
                            lemma: &aux_expr.lemma,
                            upos: Some(aux_expr.upos.unwrap_or(UPos::Aux)),
                            concept: Some(&aux_concept),
                            entry: None,
                        };
                        let writeable = aux_says
                            .best(&features)
                            .map_or(features, |candidate| candidate.features);
                        let is_interrogative = origins[head_idx]
                            .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                            || out.words[head_idx].features.contains(&int_feature);
                        if needs_inf {
                            out.words[head_idx].features.retain(|f| {
                                !matches!(
                                    f.name.as_str(),
                                    "Person" | "Number" | "Tense" | "Gender" | "VerbForm"
                                )
                            });
                            out.words[head_idx].features.push(inf_feature.clone());
                        } else {
                            out.words[head_idx]
                                .features
                                .retain(|f| f.name != FeatureName::TENSE);
                        }
                        if is_interrogative
                            && order_uses(target, &int_feature)
                            && !out.words[head_idx].features.contains(&int_feature)
                        {
                            out.words[head_idx].features.push(int_feature.clone());
                        }
                        out.words.push(SyntacticWord {
                            form: aux_expr.lemma.clone(),
                            lemma: Some(aux_expr.lemma),
                            upos: aux_expr.upos.unwrap_or(UPos::Aux),
                            xpos: None,
                            features: writeable,
                            head: Some(head_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Aux,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(aux_concept),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                        decrement_loss(&mut losses, &FeatureName::TENSE);
                    } else {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot express future tense for {:?}",
                            out.words[head_idx].form
                        )));
                    }
                } else if matches!(head_upos, UPos::Adj | UPos::Noun | UPos::Propn)
                    && let Some(cop_idx) = out.words.iter().position(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Cop
                    })
                {
                    let cop_lemma = out.words[cop_idx]
                        .lemma
                        .clone()
                        .unwrap_or_else(|| out.words[cop_idx].form.clone());
                    let cop_has_synth_fut = lexicon_entry_for_word(
                        lexicon,
                        to,
                        &cop_lemma,
                        Some(out.words[cop_idx].upos),
                        out.words[cop_idx].concept.as_ref(),
                    )
                    .is_some_and(|entry| {
                        entry
                            .inflections
                            .iter()
                            .any(|inf| inf.features.contains(&fut_feature))
                    });
                    if !cop_has_synth_fut
                        && let Some(aux_expr) = self.choose_concept(
                            to,
                            &will_aux_concept,
                            UPos::Aux,
                            UniversalRelation::Aux,
                            std::slice::from_ref(&fut_feature),
                            lexicon,
                        )
                    {
                        let mut features = aux_expr.features;
                        if !features.iter().any(|own| own.name == FeatureName::TENSE) {
                            features.push(fut_feature.clone());
                        }
                        out.words[cop_idx].features.retain(|f| {
                            !matches!(
                                f.name.as_str(),
                                "Person" | "Number" | "Tense" | "Gender" | "VerbForm"
                            )
                        });
                        if needs_inf {
                            out.words[cop_idx].features.push(inf_feature.clone());
                        }
                        let is_interrogative = origins[head_idx]
                            .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                            || out.words[head_idx].features.contains(&int_feature);
                        if is_interrogative
                            && order_uses(target, &int_feature)
                            && !out.words[head_idx].features.contains(&int_feature)
                        {
                            out.words[head_idx].features.push(int_feature.clone());
                        }
                        out.words.push(SyntacticWord {
                            form: aux_expr.lemma.clone(),
                            lemma: Some(aux_expr.lemma),
                            upos: aux_expr.upos.unwrap_or(UPos::Aux),
                            xpos: None,
                            features,
                            head: Some(head_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Aux,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(will_aux_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                        decrement_loss(&mut losses, &FeatureName::TENSE);
                    }
                }
            }
        }

        // Structural insertion 3b2: conditional mood (`Mood=Cnd`) lowering
        // into analytic targets (`en` `would` + inf, `de` `würde` + inf) and
        // Russian irrealis particle (`бы` + past verb/copula).
        if !source_cnd_origins.is_empty() {
            let inf_feature: Feature = "VerbForm=Inf".parse().expect("VerbForm=Inf");
            let needs_inf = to_base == "en" || target.inflects.contains(&FeatureName::VERB_FORM);
            let cnd_heads: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    origins[idx].is_some_and(|orig| source_cnd_origins.contains(&orig))
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Aux
                                && (dep.concept.as_ref() == Some(&would_aux_concept)
                                    || dep.concept.as_ref() == Some(&cnd_part_concept))
                        })
                })
                .collect();
            for head_idx in cnd_heads {
                let head_upos = out.words[head_idx].upos;
                let subject_idx = out.words.iter().position(|dep| {
                    dep.head == Some(head_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                });
                let (subj_person, subj_number) = subject_idx
                    .map(|s| subject_agreement(&out.words, s, to, lexicon))
                    .unwrap_or((None, None));
                if target_has_cnd_part {
                    // Russian conditional: past-tense verb/copula + `бы` (`Aux`).
                    if head_upos == UPos::Verb {
                        out.words[head_idx].features.retain(|f| {
                            !matches!(f.name.as_str(), "Tense" | "Mood" | "VerbForm" | "Person")
                        });
                        out.words[head_idx].features.push(past_feature.clone());
                    } else if let Some(cop_idx) = out.words.iter().position(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Cop
                    }) {
                        out.words[cop_idx].features.retain(|f| {
                            !matches!(f.name.as_str(), "Tense" | "Mood" | "VerbForm" | "Person")
                        });
                        out.words[cop_idx].features.push(past_feature.clone());
                    }
                    if let Some(aux_expr) = self.choose_concept(
                        to,
                        &cnd_part_concept,
                        UPos::Aux,
                        UniversalRelation::Aux,
                        std::slice::from_ref(&cnd_feature),
                        lexicon,
                    ) {
                        let mut features = aux_expr.features;
                        if !features.iter().any(|own| own.name == FeatureName::MOOD) {
                            features.push(cnd_feature.clone());
                        }
                        out.words.push(SyntacticWord {
                            form: aux_expr.lemma.clone(),
                            lemma: Some(aux_expr.lemma),
                            upos: aux_expr.upos.unwrap_or(UPos::Aux),
                            xpos: None,
                            features,
                            head: Some(head_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Aux,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(cnd_part_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                        decrement_loss(&mut losses, &FeatureName::MOOD);
                    }
                } else if target_has_would_aux {
                    let would_marks_person = lexicon.iter().any(|lex| {
                        lex.language.is_compatible_with(to)
                            && lex.upos == Some(UPos::Aux)
                            && lex.concepts.contains(&would_aux_concept)
                            && lex.inflections.iter().any(|inf| {
                                inf.features.iter().any(|f| f.name == FeatureName::PERSON)
                            })
                    });
                    let mut req = vec![cnd_feature.clone()];
                    if would_marks_person {
                        if let Some(p) = subj_person.clone() {
                            req.push(p);
                        }
                        if let Some(n) = subj_number.clone() {
                            req.push(n);
                        }
                    }
                    if head_upos == UPos::Verb
                        && out.words[head_idx].features.contains(&voice_pass_feature)
                        && let Some(pass_aux_idx) = out.words.iter().position(|dep| {
                            dep.head == Some(head_idx)
                                && dep.relation.relation == UniversalRelation::Aux
                                && dep.concept.as_ref() == Some(&ConceptId::COPULA)
                        })
                    {
                        // Analytic conditional passive (`Le livre serait lu.` ->
                        // `The book would be read.`): inflect the passive auxiliary
                        // (`be`) as infinitive and keep `VerbForm=Part, Voice=Pass`
                        // on the lexical participle (`read`).
                        let aux_lemma = out.words[pass_aux_idx]
                            .lemma
                            .clone()
                            .unwrap_or_else(|| out.words[pass_aux_idx].form.clone());
                        let aux_has_synth_cnd = lexicon_entry_for_word(
                            lexicon,
                            to,
                            &aux_lemma,
                            Some(out.words[pass_aux_idx].upos),
                            out.words[pass_aux_idx].concept.as_ref(),
                        )
                        .is_some_and(|entry| {
                            entry
                                .inflections
                                .iter()
                                .any(|inf| inf.features.contains(&cnd_feature))
                        });
                        if !aux_has_synth_cnd
                            && let Some(aux_expr) = self.choose_concept(
                                to,
                                &would_aux_concept,
                                UPos::Aux,
                                UniversalRelation::Aux,
                                &req,
                                lexicon,
                            )
                        {
                            let mut features = aux_expr.features;
                            for f in &req {
                                if !features.iter().any(|own| own.name == f.name) {
                                    features.push(f.clone());
                                }
                            }
                            out.words[pass_aux_idx].features.retain(|f| {
                                !matches!(
                                    f.name.as_str(),
                                    "Person" | "Number" | "Tense" | "Gender" | "Mood" | "VerbForm"
                                )
                            });
                            if needs_inf {
                                out.words[pass_aux_idx].features.push(inf_feature.clone());
                            }
                            let is_interrogative = origins[head_idx]
                                .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                                || out.words[head_idx].features.contains(&int_feature);
                            if is_interrogative
                                && order_uses(target, &int_feature)
                                && !out.words[head_idx].features.contains(&int_feature)
                            {
                                out.words[head_idx].features.push(int_feature.clone());
                            }
                            out.words.push(SyntacticWord {
                                form: aux_expr.lemma.clone(),
                                lemma: Some(aux_expr.lemma),
                                upos: aux_expr.upos.unwrap_or(UPos::Aux),
                                xpos: None,
                                features,
                                head: Some(head_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Aux,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some(would_aux_concept.clone()),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                            decrement_loss(&mut losses, &FeatureName::MOOD);
                        }
                    } else if head_upos == UPos::Verb {
                        let verb_lemma = out.words[head_idx]
                            .lemma
                            .clone()
                            .unwrap_or_else(|| out.words[head_idx].form.clone());
                        let verb_has_synth_cnd = lexicon_entry_for_word(
                            lexicon,
                            to,
                            &verb_lemma,
                            Some(UPos::Verb),
                            out.words[head_idx].concept.as_ref(),
                        )
                        .is_some_and(|entry| {
                            entry
                                .inflections
                                .iter()
                                .any(|inf| inf.features.contains(&cnd_feature))
                        });
                        if !verb_has_synth_cnd
                            && let Some(aux_expr) = self.choose_concept(
                                to,
                                &would_aux_concept,
                                UPos::Aux,
                                UniversalRelation::Aux,
                                &req,
                                lexicon,
                            )
                        {
                            let mut features = aux_expr.features;
                            for f in &req {
                                if !features.iter().any(|own| own.name == f.name) {
                                    features.push(f.clone());
                                }
                            }
                            let is_interrogative = origins[head_idx]
                                .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                                || out.words[head_idx].features.contains(&int_feature);
                            out.words[head_idx].features.retain(|f| {
                                !matches!(
                                    f.name.as_str(),
                                    "Person" | "Number" | "Tense" | "Gender" | "Mood" | "VerbForm"
                                )
                            });
                            if needs_inf {
                                out.words[head_idx].features.push(inf_feature.clone());
                            }
                            if is_interrogative
                                && order_uses(target, &int_feature)
                                && !out.words[head_idx].features.contains(&int_feature)
                            {
                                out.words[head_idx].features.push(int_feature.clone());
                            }
                            out.words.push(SyntacticWord {
                                form: aux_expr.lemma.clone(),
                                lemma: Some(aux_expr.lemma),
                                upos: aux_expr.upos.unwrap_or(UPos::Aux),
                                xpos: None,
                                features,
                                head: Some(head_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Aux,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some(would_aux_concept.clone()),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                            decrement_loss(&mut losses, &FeatureName::MOOD);
                        }
                    } else if let Some(cop_idx) = out.words.iter().position(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Cop
                    }) {
                        let cop_lemma = out.words[cop_idx]
                            .lemma
                            .clone()
                            .unwrap_or_else(|| out.words[cop_idx].form.clone());
                        let cop_has_synth_cnd = lexicon_entry_for_word(
                            lexicon,
                            to,
                            &cop_lemma,
                            Some(out.words[cop_idx].upos),
                            out.words[cop_idx].concept.as_ref(),
                        )
                        .is_some_and(|entry| {
                            entry
                                .inflections
                                .iter()
                                .any(|inf| inf.features.contains(&cnd_feature))
                        });
                        if !cop_has_synth_cnd
                            && let Some(aux_expr) = self.choose_concept(
                                to,
                                &would_aux_concept,
                                UPos::Aux,
                                UniversalRelation::Aux,
                                &req,
                                lexicon,
                            )
                        {
                            let mut features = aux_expr.features;
                            for f in &req {
                                if !features.iter().any(|own| own.name == f.name) {
                                    features.push(f.clone());
                                }
                            }
                            let is_interrogative = origins[head_idx]
                                .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                                || out.words[head_idx].features.contains(&int_feature);
                            out.words[cop_idx].features.retain(|f| {
                                !matches!(
                                    f.name.as_str(),
                                    "Person" | "Number" | "Tense" | "Gender" | "Mood" | "VerbForm"
                                )
                            });
                            if needs_inf {
                                out.words[cop_idx].features.push(inf_feature.clone());
                            }
                            if is_interrogative
                                && order_uses(target, &int_feature)
                                && !out.words[head_idx].features.contains(&int_feature)
                            {
                                out.words[head_idx].features.push(int_feature.clone());
                            }
                            out.words.push(SyntacticWord {
                                form: aux_expr.lemma.clone(),
                                lemma: Some(aux_expr.lemma),
                                upos: aux_expr.upos.unwrap_or(UPos::Aux),
                                xpos: None,
                                features,
                                head: Some(head_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Aux,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some(would_aux_concept.clone()),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                            decrement_loss(&mut losses, &FeatureName::MOOD);
                        }
                    }
                }
            }
        }

        // Structural insertion 3c: analytic passive voice (`Voice=Pass`)
        // lowering from synthetic passive (`ru`: `Книга читается ребёнком.`)
        // or bare Russian short-form past passive participle (`Книга написана
        // человеком.`) into analytic passive targets (`en`: `Book is written by
        // man.`, `de`: `Buch wird von Mann geschrieben.`, `fr`: `Livre est écrit
        // par homme.`, `es`: `Libro es escrito por hombre.`, `eo`: `Libro estas
        // skribata de homo.`), and agent preposition insertion for Russian
        // auxiliary passives (`Книга была написана человеком.`).
        if !source_passive_origins.is_empty() {
            let passive_verbs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && origins[idx].is_some_and(|orig| source_passive_origins.contains(&orig))
                })
                .collect();
            for verb_idx in passive_verbs {
                let has_existing_aux = out.words.iter().any(|dep| {
                    dep.head == Some(verb_idx) && dep.relation.relation == UniversalRelation::Aux
                });
                let verb_lemma = out.words[verb_idx]
                    .lemma
                    .clone()
                    .unwrap_or_else(|| out.words[verb_idx].form.clone());
                let is_ru_bare_short_pass_part = from_base == "ru"
                    && !has_existing_aux
                    && !origins[verb_idx]
                        .is_some_and(|orig| carried_from_passive_aux.contains_key(&orig))
                    && (out.words[verb_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::VERB_FORM, &FeatureValue::PART))
                        || origins[verb_idx].is_some_and(|orig| {
                            source.words[orig]
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::VERB_FORM, &FeatureValue::PART))
                        }));
                let clause_tense = if is_ru_bare_short_pass_part {
                    pres_feature.clone()
                } else {
                    out.words[verb_idx]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::TENSE)
                        .cloned()
                        .unwrap_or_else(|| pres_feature.clone())
                };
                if !has_existing_aux {
                    let target_has_synth_pass = lexicon_entry_for_word(
                        lexicon,
                        to,
                        &verb_lemma,
                        Some(UPos::Verb),
                        out.words[verb_idx].concept.as_ref(),
                    )
                    .is_some_and(|entry| {
                        entry.inflections.iter().any(|inf| {
                            inf.features.contains(&voice_pass_feature)
                                && inf.features.contains(&clause_tense)
                                && !inf.features.iter().any(|f| {
                                    f.name == FeatureName::VERB_FORM
                                        && f.values.contains(&FeatureValue::PART)
                                })
                        })
                    });
                    let target_has_ru_short_pass = to_base == "ru"
                        && lexicon_entry_for_word(
                            lexicon,
                            to,
                            &verb_lemma,
                            Some(UPos::Verb),
                            out.words[verb_idx].concept.as_ref(),
                        )
                        .is_some_and(|entry| {
                            entry.inflections.iter().any(|inf| {
                                inf.features.contains(&voice_pass_feature)
                                    && inf.features.iter().any(|f| {
                                        f.has(&FeatureName::VERB_FORM, &FeatureValue::PART)
                                    })
                            })
                        });
                    let target_has_ja_synth_pass = to_base == "ja"
                        && crate::morphologies::japanese_inflect(
                            &verb_lemma,
                            UPos::Verb,
                            &[clause_tense.clone(), voice_pass_feature.clone()],
                        )
                        .is_some();
                    if target_has_ja_synth_pass {
                        out.words[verb_idx].features.retain(|f| {
                            !matches!(
                                f.name.as_str(),
                                "Person" | "Number" | "Gender" | "VerbForm" | "Aspect" | "Tense"
                            )
                        });
                        out.words[verb_idx].features.push(clause_tense.clone());
                        if !out.words[verb_idx].features.contains(&voice_pass_feature) {
                            out.words[verb_idx]
                                .features
                                .push(voice_pass_feature.clone());
                        }
                    } else if target_has_synth_pass
                        || (target_has_ru_short_pass
                            && (clause_tense == pres_feature
                                || origins[verb_idx].is_some_and(|orig| {
                                    source.words.iter().any(|d| {
                                        d.head == Some(orig)
                                            && d.relation.relation == UniversalRelation::Aux
                                    })
                                })))
                    {
                        continue;
                    } else {
                        let aux_concept = if to_base == "de" {
                            will_aux_concept.clone()
                        } else {
                            ConceptId::COPULA
                        };
                        let subject_idx = out.words.iter().position(|dep| {
                            dep.head == Some(verb_idx)
                                && matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Nsubj | UniversalRelation::Csubj
                                )
                        });
                        let (subj_person, subj_number) = subject_idx
                            .map(|s| subject_agreement(&out.words, s, to, lexicon))
                            .unwrap_or((None, None));
                        let mut aux_req = vec![clause_tense.clone()];
                        if to_base == "de" {
                            aux_req.push(voice_pass_feature.clone());
                        }
                        if let Some(p) = subj_person {
                            aux_req.push(p);
                        }
                        if let Some(n) = subj_number {
                            aux_req.push(n);
                        }
                        let Some(aux_expr) = self.choose_concept(
                            to,
                            &aux_concept,
                            UPos::Aux,
                            UniversalRelation::Aux,
                            &aux_req,
                            lexicon,
                        ) else {
                            continue;
                        };
                        let mut aux_features = aux_expr.features;
                        for f in aux_req {
                            if !aux_features.iter().any(|own| own.name == f.name) {
                                aux_features.push(f);
                            }
                        }
                        let aux_says = Says {
                            lexicon,
                            profile: target,
                            language: to,
                            lemma: &aux_expr.lemma,
                            upos: Some(aux_expr.upos.unwrap_or(UPos::Aux)),
                            concept: Some(&aux_concept),
                            entry: None,
                        };
                        let writeable_aux = aux_says
                            .best(&aux_features)
                            .map_or(aux_features, |c| c.features);
                        let source_pass_is_perf = out.words[verb_idx]
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF));
                        out.words[verb_idx].features.retain(|f| {
                            !matches!(
                                f.name.as_str(),
                                "Person" | "Number" | "Tense" | "Gender" | "VerbForm" | "Voice"
                            )
                        });
                        out.words[verb_idx].features.push(part_feature.clone());
                        if to_base != "eo" || source_pass_is_perf {
                            out.words[verb_idx].features.push(past_feature.clone());
                        }
                        let target_lexeme_has_perf_part = lexicon_entry_for_word(
                            lexicon,
                            to,
                            &verb_lemma,
                            Some(UPos::Verb),
                            out.words[verb_idx].concept.as_ref(),
                        )
                        .is_some_and(|entry| {
                            entry.inflections.iter().any(|inf| {
                                inf.features
                                    .iter()
                                    .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF))
                                    && inf.features.iter().any(|f| {
                                        f.has(&FeatureName::VERB_FORM, &FeatureValue::PART)
                                    })
                            })
                        });
                        if source_pass_is_perf
                            && (target.inflects.contains(&FeatureName::ASPECT)
                                || target_lexeme_has_perf_part)
                            && !out.words[verb_idx]
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF))
                        {
                            out.words[verb_idx]
                                .features
                                .push(Feature::new(FeatureName::ASPECT, FeatureValue::PERF));
                        }
                        out.words[verb_idx]
                            .features
                            .push(voice_pass_feature.clone());
                        out.words.push(SyntacticWord {
                            form: aux_expr.lemma.clone(),
                            lemma: Some(aux_expr.lemma),
                            upos: aux_expr.upos.unwrap_or(UPos::Aux),
                            xpos: None,
                            features: writeable_aux,
                            head: Some(verb_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Aux,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(aux_concept),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                    }
                } else if from_base != "ru" || to_base == "ru" {
                    continue;
                }
                // Insert `uast:by_agent` (`by`/`von`/`par`/`por`/`de`/`に`) on any
                // bare agent `Obl` (e.g. Russian instrumental `ребёнком`/`человеком`)
                // when lowering into a non-Russian target. Russian uses bare `Case=Ins`.
                if to_base != "ru" {
                    let bare_agents: Vec<usize> = (0..out.words.len())
                        .filter(|&obl_idx| {
                            out.words[obl_idx].head == Some(verb_idx)
                                && out.words[obl_idx].relation.relation == UniversalRelation::Obl
                                && !out.words.iter().any(|dep| {
                                    dep.head == Some(obl_idx)
                                        && dep.relation.relation == UniversalRelation::Case
                                })
                        })
                        .collect();
                    for obl_idx in bare_agents {
                        out.words[obl_idx]
                            .features
                            .retain(|f| f.name != FeatureName::CASE);
                        if to_base == "ja" {
                            out.words.push(SyntacticWord {
                                form: "に".to_string(),
                                lemma: Some("に".to_string()),
                                upos: UPos::Adp,
                                xpos: None,
                                features: vec!["Case=Dat".parse().expect("Case=Dat")],
                                head: Some(obl_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Case,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some(by_agent_concept.clone()),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                        } else if let Some(by_expr) = self.choose_concept(
                            to,
                            &by_agent_concept,
                            UPos::Adp,
                            UniversalRelation::Case,
                            &[],
                            lexicon,
                        ) {
                            out.words.push(SyntacticWord {
                                form: by_expr.lemma.clone(),
                                lemma: Some(by_expr.lemma),
                                upos: by_expr.upos.unwrap_or(UPos::Adp),
                                xpos: None,
                                features: by_expr.features,
                                head: Some(obl_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Case,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some(by_agent_concept.clone()),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                        }
                    }
                }
            }
        }

        // Structural insertion 3c-2: Russian or German bare-genitive `Nmod`
        // (`собака ребёнка`, `der Hund des Kindes`) into targets that mark
        // nominal possession with a `uast:of` adposition (`of`/`de`/`von`/`の`).
        if matches!(from_base, "ru" | "de") && to_base != "ru" && to_base != from_base {
            let bare_gen_nmods: Vec<usize> = (0..out.words.len())
                .filter(|&nmod_idx| {
                    out.words[nmod_idx].relation.relation == UniversalRelation::Nmod
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(nmod_idx)
                                && dep.relation.relation == UniversalRelation::Case
                        })
                        && origins[nmod_idx].is_some_and(|orig| {
                            source.words[orig].features.iter().any(|f| {
                                f.name == FeatureName::CASE
                                    && f.values.iter().any(|v| v.as_str() == "Gen")
                            })
                        })
                })
                .collect();
            for nmod_idx in bare_gen_nmods {
                out.words[nmod_idx]
                    .features
                    .retain(|f| f.name != FeatureName::CASE);
                for dep in &mut out.words {
                    if dep.head == Some(nmod_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Det | UniversalRelation::Amod
                        )
                    {
                        dep.features.retain(|f| f.name != FeatureName::CASE);
                    }
                }
                if to_base == "ja" {
                    out.words.push(SyntacticWord {
                        form: "の".to_string(),
                        lemma: Some("の".to_string()),
                        upos: UPos::Adp,
                        xpos: None,
                        features: vec!["Case=Gen".parse().expect("Case=Gen")],
                        head: Some(nmod_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Case,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(of_adp_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                } else if let Some(of_expr) = self.choose_concept(
                    to,
                    &of_adp_concept,
                    UPos::Adp,
                    UniversalRelation::Case,
                    &[],
                    lexicon,
                ) {
                    out.words.push(SyntacticWord {
                        form: of_expr.lemma.clone(),
                        lemma: Some(of_expr.lemma),
                        upos: of_expr.upos.unwrap_or(UPos::Adp),
                        xpos: None,
                        features: of_expr.features,
                        head: Some(nmod_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Case,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(of_adp_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }

        // Structural insertion 3c-3: English pre-nominal Saxon genitive (`the
        // child's dog`) occupies the determiner slot of the possessed head noun;
        // when crossing into article-marking targets (`de`, `fr`, `es`, `eo`),
        // insert the target definite article on the possessed head if absent.
        if !en_saxon_gen_heads.is_empty() && target.articles != ArticleSystem::None {
            let saxon_heads: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    origins[idx].is_some_and(|orig| en_saxon_gen_heads.contains(&orig))
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Det
                        })
                })
                .collect();
            for head_idx in saxon_heads {
                if let Some(det_expr) = self.choose_concept(
                    to,
                    &ConceptId::DEFINITE_ARTICLE,
                    UPos::Det,
                    UniversalRelation::Det,
                    &[],
                    lexicon,
                ) {
                    out.words.push(SyntacticWord {
                        form: det_expr.lemma.clone(),
                        lemma: Some(det_expr.lemma),
                        upos: det_expr.upos.unwrap_or(UPos::Det),
                        xpos: None,
                        features: det_expr.features,
                        head: Some(head_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Det,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(ConceptId::DEFINITE_ARTICLE),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }

        // Structural insertion 3c-4: Japanese adnominal non-genitive `Nmod`
        // modifiers (`in`/`from`/`with`/`to`) require the linker `の` after
        // the case postposition (`森での静けさ`, `友達からの手紙`, `犬との子供`).
        if to_base == "ja" {
            let ja_nmod_heads: Vec<usize> = (0..out.words.len())
                .filter_map(|case_idx| {
                    if out.words[case_idx].relation.relation == UniversalRelation::Case
                        && out.words[case_idx].upos == UPos::Adp
                        && matches!(
                            out.words[case_idx].lemma.as_deref(),
                            Some("で" | "から" | "と" | "へ")
                        )
                        && let Some(nmod_idx) = out.words[case_idx].head
                        && out.words[nmod_idx].relation.relation == UniversalRelation::Nmod
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(nmod_idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep.lemma.as_deref() == Some("の")
                        })
                    {
                        Some(nmod_idx)
                    } else {
                        None
                    }
                })
                .collect();
            for nmod_idx in ja_nmod_heads {
                out.words.push(SyntacticWord {
                    form: "の".to_string(),
                    lemma: Some("の".to_string()),
                    upos: UPos::Adp,
                    xpos: None,
                    features: Vec::new(),
                    head: Some(nmod_idx),
                    relation: DependencyRelation {
                        relation: UniversalRelation::Case,
                        subtype: None,
                    },
                    span: None,
                    misc: None,
                    concept: None,
                    morphemes: Vec::new(),
                });
                origins.push(None);
            }
        }

        // Structural insertion 3d: analytic comparative (`uast:more`: French
        // `plus`, Spanish `más`, Esperanto `pli`) and comparative standard
        // marker (`uast:than`: `than`/`als`/`que`/`ol` <-> Russian bare
        // `Case=Gen`).
        if !source_cmp_origins.is_empty() {
            let cmp_adjs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Adj
                        && origins[idx].is_some_and(|orig| source_cmp_origins.contains(&orig))
                })
                .collect();
            for adj_idx in cmp_adjs {
                let adj_lemma = out.words[adj_idx]
                    .lemma
                    .clone()
                    .unwrap_or_else(|| out.words[adj_idx].form.clone());
                let target_has_synth_cmp = lexicon_entry_for_word(
                    lexicon,
                    to,
                    &adj_lemma,
                    Some(UPos::Adj),
                    out.words[adj_idx].concept.as_ref(),
                )
                .is_some_and(|entry| {
                    entry
                        .inflections
                        .iter()
                        .any(|inf| inf.features.contains(&cmp_feature))
                });
                if to_base != "ru" {
                    let bare_standards: Vec<usize> = (0..out.words.len())
                        .filter(|&obl_idx| {
                            out.words[obl_idx].head == Some(adj_idx)
                                && out.words[obl_idx].relation.relation == UniversalRelation::Obl
                                && !out.words.iter().any(|dep| {
                                    dep.head == Some(obl_idx)
                                        && dep.relation.relation == UniversalRelation::Case
                                })
                        })
                        .collect();
                    for obl_idx in bare_standards {
                        out.words[obl_idx]
                            .features
                            .retain(|f| f.name != FeatureName::CASE);
                        if let Some(than_expr) = self.choose_concept(
                            to,
                            &than_concept,
                            UPos::Adp,
                            UniversalRelation::Case,
                            &[],
                            lexicon,
                        ) {
                            out.words.push(SyntacticWord {
                                form: than_expr.lemma.clone(),
                                lemma: Some(than_expr.lemma),
                                upos: than_expr.upos.unwrap_or(UPos::Adp),
                                xpos: None,
                                features: than_expr.features,
                                head: Some(obl_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Case,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some(than_concept.clone()),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                        }
                    }
                }
                let has_than_obl = out.words.iter().enumerate().any(|(obl_idx, obl)| {
                    obl.head == Some(adj_idx)
                        && obl.relation.relation == UniversalRelation::Obl
                        && out.words.iter().any(|dep| {
                            dep.head == Some(obl_idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep.concept.as_ref() == Some(&than_concept)
                        })
                });
                let has_more_dep = out.words.iter().any(|dep| {
                    dep.head == Some(adj_idx)
                        && dep.relation.relation == UniversalRelation::Advmod
                        && (dep.concept.as_ref() == Some(&more_concept)
                            || dep.features.contains(&cmp_feature))
                });
                if to_base == "ja" && has_than_obl {
                    // Japanese comparative clauses with an explicit `より` standard
                    // (`太陽が月より暖かい`) express comparative degree via `より`
                    // rather than inflecting the adjective or requiring `もっと`.
                    out.words[adj_idx]
                        .features
                        .retain(|f| f.name != FeatureName::DEGREE);
                    decrement_loss(&mut losses, &FeatureName::DEGREE);
                } else if !target_has_synth_cmp && !has_more_dep {
                    if let Some(more_expr) = self.choose_concept(
                        to,
                        &more_concept,
                        UPos::Adv,
                        UniversalRelation::Advmod,
                        std::slice::from_ref(&cmp_feature),
                        lexicon,
                    ) {
                        out.words[adj_idx]
                            .features
                            .retain(|f| f.name != FeatureName::DEGREE);
                        let mut more_feats = more_expr.features;
                        if !more_feats.contains(&cmp_feature) {
                            more_feats.push(cmp_feature.clone());
                        }
                        out.words.push(SyntacticWord {
                            form: more_expr.lemma.clone(),
                            lemma: Some(more_expr.lemma),
                            upos: more_expr.upos.unwrap_or(UPos::Adv),
                            xpos: None,
                            features: more_feats,
                            head: Some(adj_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Advmod,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(more_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                        decrement_loss(&mut losses, &FeatureName::DEGREE);
                    } else {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot express comparative degree for {:?}",
                            out.words[adj_idx].form
                        )));
                    }
                }
            }
        }

        // Structural insertion 3e: analytic perfect aspect (`uast:have_aux` +
        // active past participle `Aspect=Perf, Tense=Past, VerbForm=Part`) when
        // lowering from synthetic perfective past (`ru`: `Собака увидела дом.`)
        // into analytic perfect targets (`en`: `Dog has seen house.`,
        // `de`: `Hund hat Haus gesehen.`, `fr`: `Chien a vu maison.`,
        // `es`: `Perro ha visto casa.`). Refuses honestly when the target has
        // neither synthetic `Aspect=Perf` nor `uast:have_aux` + past participle.
        if !source_perf_origins.is_empty() {
            let perf_verbs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && origins[idx].is_some_and(|orig| source_perf_origins.contains(&orig))
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Aux
                                && dep.concept.as_ref() == Some(&have_aux_concept)
                        })
                })
                .collect();
            for verb_idx in perf_verbs {
                let verb_lemma = out.words[verb_idx]
                    .lemma
                    .clone()
                    .unwrap_or_else(|| out.words[verb_idx].form.clone());
                let verb_entry = lexicon_entry_for_word(
                    lexicon,
                    to,
                    &verb_lemma,
                    Some(UPos::Verb),
                    out.words[verb_idx].concept.as_ref(),
                );
                let target_has_synth_perf = verb_entry.is_some_and(|entry| {
                    entry.inflections.iter().any(|inf| {
                        inf.features.contains(&aspect_perf_feature)
                            && inf.features.contains(&past_feature)
                            && !inf.features.contains(&part_feature)
                    })
                });
                if target_has_synth_perf {
                    continue;
                }
                let target_has_perf_part = verb_entry.is_some_and(|entry| {
                    entry.inflections.iter().any(|inf| {
                        inf.features.contains(&part_feature)
                            && (inf.features.contains(&aspect_perf_feature)
                                || inf.features.contains(&past_feature))
                    })
                });
                if target_has_perf_part
                    && let Some(have_expr) = self.choose_concept(
                        to,
                        &have_aux_concept,
                        UPos::Aux,
                        UniversalRelation::Aux,
                        std::slice::from_ref(&pres_feature),
                        lexicon,
                    )
                {
                    let mut have_feats = have_expr.features;
                    if !have_feats.iter().any(|f| f.name == FeatureName::TENSE) {
                        have_feats.push(pres_feature.clone());
                    }
                    let subject_idx = out.words.iter().position(|dep| {
                        dep.head == Some(verb_idx)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Nsubj | UniversalRelation::Csubj
                            )
                    });
                    if let Some(subj) = subject_idx {
                        for feat in &out.words[subj].features {
                            if matches!(feat.name.as_str(), "Person" | "Number")
                                && !have_feats.iter().any(|f| f.name == feat.name)
                            {
                                have_feats.push(feat.clone());
                            }
                        }
                    }
                    out.words[verb_idx].features.retain(|f| {
                        !matches!(
                            f.name.as_str(),
                            "Person" | "Number" | "Gender" | "Tense" | "VerbForm" | "Aspect"
                        )
                    });
                    out.words[verb_idx]
                        .features
                        .push(aspect_perf_feature.clone());
                    out.words[verb_idx].features.push(past_feature.clone());
                    out.words[verb_idx].features.push(part_feature.clone());
                    out.words.push(SyntacticWord {
                        form: have_expr.lemma.clone(),
                        lemma: Some(have_expr.lemma),
                        upos: have_expr.upos.unwrap_or(UPos::Aux),
                        xpos: None,
                        features: have_feats,
                        head: Some(verb_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Aux,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(have_aux_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                    decrement_loss(&mut losses, &FeatureName::ASPECT);
                } else {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express perfect aspect for {:?}",
                        out.words[verb_idx].form
                    )));
                }
            }
        }

        // Structural insertion 3e2: Russian equative emphatic particle `же`
        // (`uast:emp_zhe`, `Discourse` child of `такой` / `uast:equative_as`,
        // producing `такой же большой, как ...` / `такая же большая, как ...`).
        if to_base == "ru" {
            let emp_zhe_concept: ConceptId = "uast:emp_zhe".parse().expect("uast:emp_zhe");
            let eq_indices: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:equative_as")
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Discourse
                                && dep.concept.as_ref() == Some(&emp_zhe_concept)
                        })
                })
                .collect();
            for eq_idx in eq_indices {
                if let Some(zhe_expr) = self.choose_concept(
                    to,
                    &emp_zhe_concept,
                    UPos::Part,
                    UniversalRelation::Discourse,
                    &[],
                    lexicon,
                ) {
                    out.words.push(SyntacticWord {
                        form: zhe_expr.lemma.clone(),
                        lemma: Some(zhe_expr.lemma),
                        upos: zhe_expr.upos.unwrap_or(UPos::Part),
                        xpos: None,
                        features: zhe_expr.features,
                        head: Some(eq_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Discourse,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(emp_zhe_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }

        // Structural insertion 3f: analytic superlative degree (`Degree=Sup` ->
        // `uast:most`: Russian agreeing `самый`, Esperanto `plej`, English
        // `most`; French repeated-article `la plus`; Spanish definite `más`).
        // Refuses honestly when the target has neither synthetic `Degree=Sup`
        // nor an analytic superlative construction.
        if !source_sup_origins.is_empty() {
            let sup_adjs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Adj
                        && origins[idx].is_some_and(|orig| source_sup_origins.contains(&orig))
                })
                .collect();
            for adj_idx in sup_adjs {
                let adj_lemma = out.words[adj_idx]
                    .lemma
                    .clone()
                    .unwrap_or_else(|| out.words[adj_idx].form.clone());
                let raw_synth_sup = lexicon_entry_for_word(
                    lexicon,
                    to,
                    &adj_lemma,
                    Some(UPos::Adj),
                    out.words[adj_idx].concept.as_ref(),
                )
                .is_some_and(|entry| {
                    entry
                        .inflections
                        .iter()
                        .any(|inf| inf.features.contains(&sup_feature))
                });
                // German synthetic superlatives in the seed (`größte`/`größten`/
                // `größtes`/`größter`) are attributive (`Amod`); bare
                // predicative superlatives require `am größten`.
                let target_has_synth_sup = raw_synth_sup
                    && (to_base != "de"
                        || out.words[adj_idx].relation.relation == UniversalRelation::Amod);
                let has_most_dep = out.words.iter().any(|dep| {
                    dep.head == Some(adj_idx)
                        && dep.relation.relation == UniversalRelation::Advmod
                        && (dep.concept.as_ref() == Some(&most_concept)
                            || dep.features.contains(&sup_feature))
                });
                if target_has_synth_sup {
                    continue;
                }
                if has_most_dep {
                    out.words[adj_idx]
                        .features
                        .retain(|f| f.name != FeatureName::DEGREE);
                    continue;
                }
                if let Some(most_expr) = self.choose_concept(
                    to,
                    &most_concept,
                    UPos::Adv,
                    UniversalRelation::Advmod,
                    std::slice::from_ref(&sup_feature),
                    lexicon,
                ) {
                    out.words[adj_idx]
                        .features
                        .retain(|f| f.name != FeatureName::DEGREE);
                    let mut most_feats = most_expr.features;
                    if !most_feats.contains(&sup_feature) {
                        most_feats.push(sup_feature.clone());
                    }
                    out.words.push(SyntacticWord {
                        form: most_expr.lemma.clone(),
                        lemma: Some(most_expr.lemma),
                        upos: most_expr.upos.unwrap_or(UPos::Adv),
                        xpos: None,
                        features: most_feats,
                        head: Some(adj_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Advmod,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(most_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                    decrement_loss(&mut losses, &FeatureName::DEGREE);
                } else if matches!(to_base, "fr" | "es")
                    && out.words[adj_idx].relation.relation == UniversalRelation::Amod
                    && out.words[adj_idx].head.is_some_and(|noun_idx| {
                        out.words.iter().any(|dep| {
                            dep.head == Some(noun_idx)
                                && dep.relation.relation == UniversalRelation::Det
                                && (dep.concept.as_ref() == Some(&ConceptId::DEFINITE_ARTICLE)
                                    || dep.features.iter().any(|f| {
                                        f.name == FeatureName::DEFINITE
                                            && f.values.iter().any(|v| v.as_str() == "Def")
                                    }))
                        })
                    })
                    && let Some(more_expr) = self.choose_concept(
                        to,
                        &more_concept,
                        UPos::Adv,
                        UniversalRelation::Advmod,
                        std::slice::from_ref(&cmp_feature),
                        lexicon,
                    )
                {
                    out.words[adj_idx]
                        .features
                        .retain(|f| f.name != FeatureName::DEGREE);
                    out.words.push(SyntacticWord {
                        form: more_expr.lemma.clone(),
                        lemma: Some(more_expr.lemma),
                        upos: more_expr.upos.unwrap_or(UPos::Adv),
                        xpos: None,
                        features: vec![sup_feature.clone()],
                        head: Some(adj_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Advmod,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(more_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                    if to_base == "fr"
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(adj_idx)
                                && dep.relation.relation == UniversalRelation::Det
                        })
                        && let Some(det_expr) = self.choose_concept(
                            to,
                            &ConceptId::DEFINITE_ARTICLE,
                            UPos::Det,
                            UniversalRelation::Det,
                            &[],
                            lexicon,
                        )
                    {
                        out.words.push(SyntacticWord {
                            form: det_expr.lemma.clone(),
                            lemma: Some(det_expr.lemma),
                            upos: det_expr.upos.unwrap_or(UPos::Det),
                            xpos: None,
                            features: Vec::new(),
                            head: Some(adj_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Det,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(ConceptId::DEFINITE_ARTICLE),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                    }
                    decrement_loss(&mut losses, &FeatureName::DEGREE);
                } else {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot express superlative degree for {:?}",
                        out.words[adj_idx].form
                    )));
                }
            }
        }

        // Structural insertion 3: English progressive `be` + `-ing` participle
        // (for source `Aspect=Prog`, e.g. Japanese *読んでいる* / *読んでいなかった*),
        // English modal `can` (for source `Mood=Pot`, e.g. Japanese *読める* /
        // *読めない* / *言えない*), and English `do`-support (`do`/`does`/`did`)
        // for negated or interrogative finite lexical verbs without an `Aux`.
        let mut lowered_progressive_origins = std::collections::HashSet::new();
        if to_base == "en" {
            let inf_feature: Feature = "VerbForm=Inf".parse().expect("VerbForm=Inf");
            let part_feature: Feature = "VerbForm=Part".parse().expect("VerbForm=Part");
            let verb_indices: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && !out.words[idx].features.contains(&inf_feature)
                })
                .collect();
            for verb_idx in verb_indices {
                let has_aux = out.words.iter().any(|dep| {
                    dep.head == Some(verb_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Aux | UniversalRelation::Cop
                        )
                });
                if has_aux {
                    continue;
                }
                let verb_is_past = origins[verb_idx]
                    .is_some_and(|orig| source_past_origins.contains(&orig))
                    || out.words[verb_idx].features.contains(&past_feature);
                let tense = if verb_is_past {
                    past_feature.clone()
                } else {
                    pres_feature.clone()
                };
                let is_potential =
                    origins[verb_idx].is_some_and(|orig| source_potential_origins.contains(&orig));
                let is_progressive = origins[verb_idx]
                    .is_some_and(|orig| source_progressive_origins.contains(&orig));
                let is_interrogative = origins[verb_idx]
                    .is_some_and(|orig| source_interrogative_origins.contains(&orig));
                let is_negated = out.words.iter().any(|dep| {
                    dep.head == Some(verb_idx)
                        && dep.relation.relation == UniversalRelation::Advmod
                        && (dep.concept.as_ref() == Some(&not_concept)
                            || dep.features.contains(&neg_feature))
                });
                let subject_idx = out.words.iter().position(|dep| {
                    dep.head == Some(verb_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                });
                let is_imperative = target.null_subject.allows(&out.words[verb_idx].features)
                    || origins[verb_idx]
                        .is_some_and(|orig| source_imperative_origins.contains(&orig));
                if (is_potential
                    || is_progressive
                    || is_interrogative
                    || (is_negated && !is_imperative))
                    && subject_idx.is_none()
                {
                    return Err(LanguageError::new(format!(
                        "target language {to} requires an explicit subject for {:?}, but the source does not identify one",
                        out.words[verb_idx].form
                    )));
                }
                if is_potential && is_progressive {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot yet combine potential mood and progressive aspect on {:?}",
                        out.words[verb_idx].form
                    )));
                }
                if is_progressive {
                    let verb_lemma = out.words[verb_idx]
                        .lemma
                        .clone()
                        .unwrap_or_else(|| out.words[verb_idx].form.clone());
                    let part_request = [pres_feature.clone(), part_feature.clone()];
                    let verb_says = Says {
                        lexicon,
                        profile: target,
                        language: to,
                        lemma: &verb_lemma,
                        upos: Some(out.words[verb_idx].upos),
                        concept: out.words[verb_idx].concept.as_ref(),
                        entry: None,
                    };
                    if !verb_says.states(&part_request) {
                        return Err(LanguageError::new(format!(
                            "target language {to} has no verified present participle form for {verb_lemma:?} to express progressive aspect"
                        )));
                    }
                    let subj_idx = subject_idx.expect("progressive subject checked above");
                    let subj = &out.words[subj_idx];
                    let (subject_person, subject_number) =
                        subject_agreement(&out.words, subj_idx, to, lexicon);
                    let Some(subject_person) = subject_person else {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot choose progressive auxiliary agreement for subject {:?} whose person is unknown",
                            subj.form
                        )));
                    };
                    let mut be_features = vec![tense.clone(), subject_person.clone()];
                    if let Some(subject_number) = subject_number {
                        be_features.push(subject_number);
                    } else if !subject_person.values.iter().any(|v| v.as_str() == "2") {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot choose progressive auxiliary agreement for subject {:?} whose number is unknown",
                            subj.form
                        )));
                    }
                    if let Some(be_expr) = self.choose_concept(
                        to,
                        &ConceptId::COPULA,
                        UPos::Aux,
                        UniversalRelation::Aux,
                        &be_features,
                        lexicon,
                    ) {
                        let mut features = be_expr.features;
                        for f in be_features {
                            if !features.iter().any(|own| own.name == f.name) {
                                features.push(f);
                            }
                        }
                        let mut verb_features = vec![pres_feature.clone(), part_feature.clone()];
                        if is_interrogative {
                            verb_features.push(int_feature.clone());
                        }
                        out.words[verb_idx].features = verb_features;
                        out.words.push(SyntacticWord {
                            form: be_expr.lemma.clone(),
                            lemma: Some(be_expr.lemma),
                            upos: be_expr.upos.unwrap_or(UPos::Aux),
                            xpos: None,
                            features,
                            head: Some(verb_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Aux,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(ConceptId::COPULA),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                        if let Some(orig) = origins[verb_idx] {
                            lowered_progressive_origins.insert(orig);
                        }
                        decrement_loss(&mut losses, &FeatureName::ASPECT);
                        continue;
                    }
                }
                if is_potential
                    && let Some(can_expr) = self.choose_concept(
                        to,
                        &can_modal_concept,
                        UPos::Aux,
                        UniversalRelation::Aux,
                        std::slice::from_ref(&tense),
                        lexicon,
                    )
                {
                    let mut features = can_expr.features;
                    if !features.iter().any(|f| f.name == FeatureName::TENSE) {
                        features.push(tense);
                    }
                    let mut verb_features = if target.inflects.contains(&FeatureName::VERB_FORM) {
                        vec![inf_feature.clone()]
                    } else {
                        Vec::new()
                    };
                    if is_interrogative {
                        verb_features.push(int_feature.clone());
                    }
                    out.words[verb_idx].features = verb_features;
                    out.words.push(SyntacticWord {
                        form: can_expr.lemma.clone(),
                        lemma: Some(can_expr.lemma),
                        upos: can_expr.upos.unwrap_or(UPos::Aux),
                        xpos: None,
                        features,
                        head: Some(verb_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Aux,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(can_modal_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                    decrement_loss(&mut losses, &FeatureName::MOOD);
                    continue;
                }
                let subject_is_wh = subject_idx.is_some_and(|s_idx| {
                    out.words[s_idx].features.iter().any(|f| {
                        f.name == FeatureName::PRON_TYPE
                            && f.values.iter().any(|v| v.as_str() == "Int")
                    }) || out.words.iter().any(|dep| {
                        dep.head == Some(s_idx)
                            && dep.relation.relation == UniversalRelation::Det
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::PRON_TYPE
                                    && f.values.iter().any(|v| v.as_str() == "Int")
                            })
                    })
                });
                if is_negated || (is_interrogative && !subject_is_wh) {
                    let do_features = if verb_is_past {
                        vec![past_feature.clone()]
                    } else if is_imperative && subject_idx.is_none() {
                        vec![Feature::new(FeatureName::MOOD, FeatureValue::IMP)]
                    } else {
                        let subj_idx = subject_idx.expect("non-imperative subject checked above");
                        let subj = &out.words[subj_idx];
                        let (subject_person, subject_number) =
                            subject_agreement(&out.words, subj_idx, to, lexicon);
                        let Some(subject_person) = subject_person else {
                            return Err(LanguageError::new(format!(
                                "target language {to} cannot choose do-support agreement for subject {:?} whose person is unknown",
                                subj.form
                            )));
                        };
                        let mut feats = vec![pres_feature.clone(), subject_person.clone()];
                        if let Some(subject_number) = subject_number {
                            feats.push(subject_number);
                        } else if !subject_person.values.iter().any(|v| v.as_str() == "2") {
                            return Err(LanguageError::new(format!(
                                "target language {to} cannot choose do-support agreement for subject {:?} whose number is unknown",
                                subj.form
                            )));
                        }
                        feats
                    };
                    if let Some(do_expr) = self.choose_concept(
                        to,
                        &do_aux_concept,
                        UPos::Aux,
                        UniversalRelation::Aux,
                        &do_features,
                        lexicon,
                    ) {
                        let mut features = do_expr.features;
                        for f in do_features {
                            if !features.iter().any(|own| own.name == f.name) {
                                features.push(f);
                            }
                        }
                        let mut verb_features = vec![inf_feature.clone()];
                        if is_interrogative {
                            verb_features.push(int_feature.clone());
                        }
                        out.words[verb_idx].features = verb_features;
                        out.words.push(SyntacticWord {
                            form: do_expr.lemma.clone(),
                            lemma: Some(do_expr.lemma),
                            upos: do_expr.upos.unwrap_or(UPos::Aux),
                            xpos: None,
                            features,
                            head: Some(verb_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Aux,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(do_aux_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                    } else if is_interrogative {
                        return Err(LanguageError::new(
                            "English interrogative clause requires auxiliary `do` (`uast:do_aux`), which is absent from the target catalog",
                        ));
                    }
                }
            }
        }

        // Structural insertion 3b: Spanish progressive `estar` + gerundio
        // (`VerbForm=Ger`, e.g. `El niño está leyendo el libro.`, `El niño
        // estaba leyendo el libro.`, `El niño no está leyendo el libro.`).
        if to_base == "es" {
            let inf_feature: Feature = "VerbForm=Inf".parse().expect("VerbForm=Inf");
            let ger_feature = Feature::new(FeatureName::VERB_FORM, FeatureValue::GER);
            let verb_indices: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && !out.words[idx].features.contains(&inf_feature)
                        && origins[idx]
                            .is_some_and(|orig| source_progressive_origins.contains(&orig))
                })
                .collect();
            for verb_idx in verb_indices {
                let has_aux = out.words.iter().any(|dep| {
                    dep.head == Some(verb_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Aux | UniversalRelation::Cop
                        )
                });
                if has_aux {
                    continue;
                }
                let verb_lemma = out.words[verb_idx]
                    .lemma
                    .clone()
                    .unwrap_or_else(|| out.words[verb_idx].form.clone());
                let verb_says = Says {
                    lexicon,
                    profile: target,
                    language: to,
                    lemma: &verb_lemma,
                    upos: Some(out.words[verb_idx].upos),
                    concept: out.words[verb_idx].concept.as_ref(),
                    entry: None,
                };
                if !verb_says.states(std::slice::from_ref(&ger_feature)) {
                    return Err(LanguageError::new(format!(
                        "target language {to} has no verified gerund form for {verb_lemma:?} to express progressive aspect"
                    )));
                }
                let verb_is_cond = origins[verb_idx]
                    .is_some_and(|orig| source_cnd_origins.contains(&orig))
                    || out.words[verb_idx].features.contains(&cnd_feature);
                let verb_is_fut = origins[verb_idx]
                    .is_some_and(|orig| source_future_origins.contains(&orig))
                    || out.words[verb_idx].features.contains(&fut_feature);
                let verb_is_past = origins[verb_idx]
                    .is_some_and(|orig| source_past_origins.contains(&orig))
                    || out.words[verb_idx].features.contains(&past_feature);
                let tam_feature = if verb_is_cond {
                    cnd_feature.clone()
                } else if verb_is_fut {
                    fut_feature.clone()
                } else if verb_is_past {
                    past_feature.clone()
                } else {
                    pres_feature.clone()
                };
                let is_interrogative = origins[verb_idx]
                    .is_some_and(|orig| source_interrogative_origins.contains(&orig));
                let subject_idx = out.words.iter().position(|dep| {
                    dep.head == Some(verb_idx)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Nsubj | UniversalRelation::Csubj
                        )
                });
                let (subject_person, subject_number) = if let Some(subj_idx) = subject_idx {
                    subject_agreement(&out.words, subj_idx, to, lexicon)
                } else {
                    (
                        out.words[verb_idx]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::PERSON)
                            .cloned(),
                        out.words[verb_idx]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::NUMBER)
                            .cloned(),
                    )
                };
                let Some(subject_person) = subject_person else {
                    return Err(LanguageError::new(format!(
                        "target language {to} cannot choose progressive auxiliary agreement for {:?} whose subject person is unknown",
                        out.words[verb_idx].form
                    )));
                };
                let mut estar_features = vec![tam_feature.clone(), subject_person];
                if let Some(subject_number) = subject_number {
                    estar_features.push(subject_number);
                }
                if let Some(estar_expr) = self.choose_concept(
                    to,
                    &loc_copula_concept,
                    UPos::Aux,
                    UniversalRelation::Aux,
                    &estar_features,
                    lexicon,
                ) {
                    let estar_says = Says {
                        lexicon,
                        profile: target,
                        language: to,
                        lemma: &estar_expr.lemma,
                        upos: Some(estar_expr.upos.unwrap_or(UPos::Aux)),
                        concept: Some(&loc_copula_concept),
                        entry: None,
                    };
                    if (verb_is_cond || verb_is_fut)
                        && !estar_says.states(std::slice::from_ref(&tam_feature))
                    {
                        return Err(LanguageError::new(format!(
                            "target language {to} has no verified {tam_feature} form for progressive auxiliary {:?}",
                            estar_expr.lemma
                        )));
                    }
                    let mut features = estar_expr.features;
                    for f in estar_features {
                        if !features.iter().any(|own| own.name == f.name) {
                            features.push(f);
                        }
                    }
                    let mut verb_features = vec![ger_feature.clone()];
                    if is_interrogative {
                        verb_features.push(int_feature.clone());
                    }
                    out.words[verb_idx].features = verb_features;
                    out.words.push(SyntacticWord {
                        form: estar_expr.lemma.clone(),
                        lemma: Some(estar_expr.lemma),
                        upos: estar_expr.upos.unwrap_or(UPos::Aux),
                        xpos: None,
                        features,
                        head: Some(verb_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Aux,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(loc_copula_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                    if let Some(orig) = origins[verb_idx] {
                        lowered_progressive_origins.insert(orig);
                    }
                    decrement_loss(&mut losses, &FeatureName::ASPECT);
                }
            }
        }

        // Refuse silent aspect loss when progressive aspect (`Aspect=Prog`) was
        // dropped by the target and not lowered structurally (e.g. English
        // `be` + present participle).
        for (idx, origin) in origins.iter().enumerate().take(out.words.len()) {
            if let Some(orig) = origin
                && source_progressive_origins.contains(orig)
                && !lowered_progressive_origins.contains(orig)
            {
                return Err(LanguageError::new(format!(
                    "target language {to} cannot express progressive aspect (`Aspect=Prog`) on {:?}",
                    out.words[idx].form
                )));
            }
        }

        // Verify every Japanese converb (`〜ずに` / subjectless `〜てから`) verb
        // lowered into English `without`/`after + V-ing` actually has a verified
        // present participle form, and insert `without` if bare `〜ず` lacked `に`.
        let initial_len = out.words.len();
        for idx in 0..initial_len {
            if !origins[idx].is_some_and(|orig| ja_gerund_en_verbs.contains(&orig)) {
                continue;
            }
            let verb_lemma = out.words[idx]
                .lemma
                .clone()
                .unwrap_or_else(|| out.words[idx].form.clone());
            let part_request = [pres_feature.clone(), part_feature.clone()];
            let verb_says = Says {
                lexicon,
                profile: target,
                language: to,
                lemma: &verb_lemma,
                upos: Some(out.words[idx].upos),
                concept: out.words[idx].concept.as_ref(),
                entry: None,
            };
            if !verb_says.states(&part_request) {
                return Err(LanguageError::new(format!(
                    "target language {to} has no verified present participle form for {verb_lemma:?}"
                )));
            }
            let has_mark = out.words.iter().any(|dep| {
                dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Mark
            });
            if !has_mark {
                out.words.push(SyntacticWord {
                    form: "without".to_string(),
                    lemma: Some("without".to_string()),
                    upos: UPos::Sconj,
                    xpos: None,
                    features: Vec::new(),
                    head: Some(idx),
                    relation: DependencyRelation {
                        relation: UniversalRelation::Mark,
                        subtype: None,
                    },
                    span: None,
                    misc: None,
                    concept: Some(without_concept.clone()),
                    morphemes: Vec::new(),
                });
                origins.push(None);
            }
        }

        // In Japanese, a resultative i-adjective `Xcomp` before `なる`
        // (`The house becomes big.` -> `家が大きくなる。`) takes the adverbial
        // `〜く` form (`VerbForm=Inf`), while `na`-adjectives and nominals take
        // the particle `に` below.
        if to_base == "ja" {
            for word in &mut out.words {
                if word.upos == UPos::Adj
                    && word.relation.relation == UniversalRelation::Xcomp
                    && word.lemma.as_deref().is_some_and(is_japanese_i_adjective)
                    && !word.features.contains(&inf_feature)
                {
                    word.features.push(inf_feature.clone());
                }
            }
        }

        // Structural insertion 3g: existential (`uast:exist`) target expletives
        // (`there`, `es`, `il` + `y`) and Japanese `Obj` -> `Nsubj` theme promotion.
        if to_base != from_base {
            let exist_verbs: Vec<usize> = (0..out.words.len())
                .filter(|&idx| out.words[idx].concept.as_ref() == Some(&exist_concept))
                .collect();
            for verb_idx in exist_verbs {
                match to_base {
                    "en" => {
                        let has_there = out.words.iter().any(|dep| {
                            dep.head == Some(verb_idx)
                                && dep.relation.relation == UniversalRelation::Expl
                        });
                        if !has_there {
                            out.words.push(SyntacticWord {
                                form: "there".to_string(),
                                lemma: Some("there".to_string()),
                                upos: UPos::Pron,
                                xpos: None,
                                features: Vec::new(),
                                head: Some(verb_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Expl,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some("uast:there_expl".parse().expect("uast:there_expl")),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                        }
                    }
                    "de" => {
                        let has_es = out.words.iter().any(|dep| {
                            dep.head == Some(verb_idx)
                                && dep.relation.relation == UniversalRelation::Expl
                        });
                        if !has_es {
                            out.words.push(SyntacticWord {
                                form: "es".to_string(),
                                lemma: Some("es".to_string()),
                                upos: UPos::Pron,
                                xpos: None,
                                features: vec![
                                    "Case=Nom".parse().expect("Case=Nom"),
                                    "Gender=Neut".parse().expect("Gender=Neut"),
                                    "Number=Sing".parse().expect("Number=Sing"),
                                    "Person=3".parse().expect("Person=3"),
                                ],
                                head: Some(verb_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Expl,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some("uast:exist_expl".parse().expect("uast:exist_expl")),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                        }
                    }
                    "fr" => {
                        let has_expl = out.words.iter().any(|dep| {
                            dep.head == Some(verb_idx)
                                && dep.relation.relation == UniversalRelation::Expl
                        });
                        if !has_expl {
                            out.words.push(SyntacticWord {
                                form: "il".to_string(),
                                lemma: Some("il".to_string()),
                                upos: UPos::Pron,
                                xpos: None,
                                features: vec![
                                    "Case=Nom".parse().expect("Case=Nom"),
                                    "Gender=Masc".parse().expect("Gender=Masc"),
                                    "Number=Sing".parse().expect("Number=Sing"),
                                    "Person=3".parse().expect("Person=3"),
                                ],
                                head: Some(verb_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Expl,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some("uast:exist_expl".parse().expect("uast:exist_expl")),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                            out.words.push(SyntacticWord {
                                form: "y".to_string(),
                                lemma: Some("y".to_string()),
                                upos: UPos::Pron,
                                xpos: None,
                                features: vec!["Clitic=Yes".parse().expect("Clitic=Yes")],
                                head: Some(verb_idx),
                                relation: DependencyRelation {
                                    relation: UniversalRelation::Expl,
                                    subtype: None,
                                },
                                span: None,
                                misc: None,
                                concept: Some(
                                    "uast:exist_loc_clitic"
                                        .parse()
                                        .expect("uast:exist_loc_clitic"),
                                ),
                                morphemes: Vec::new(),
                            });
                            origins.push(None);
                        }
                    }
                    "ja" => {
                        for dep in &mut out.words {
                            if dep.head == Some(verb_idx)
                                && dep.relation.relation == UniversalRelation::Obj
                            {
                                dep.relation.relation = UniversalRelation::Nsubj;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        // Structural rewrite 3f: non-Japanese locative copular clauses
        // (`The dog is in the house.`, `Собака в доме.`, `The book is in the
        // room.`) into Japanese animate `いる` / inanimate `ある` + `に`.
        // Refuses honestly when the subject's animacy cannot be established.
        if to_base == "ja" && from_base != "ja" {
            let loc_predicates: Vec<usize> = (0..out.words.len())
                .filter(|&loc_idx| {
                    matches!(
                        out.words[loc_idx].upos,
                        UPos::Noun | UPos::Propn | UPos::Pron
                    ) && out.words.iter().any(|dep| {
                        dep.head == Some(loc_idx)
                            && dep.relation.relation == UniversalRelation::Case
                            && dep.lemma.as_deref() == Some("に")
                            && dep
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:in")
                    }) && out.words.iter().any(|dep| {
                        dep.head == Some(loc_idx)
                            && dep.relation.relation == UniversalRelation::Nsubj
                    }) && (out.words.iter().any(|dep| {
                        dep.head == Some(loc_idx) && dep.relation.relation == UniversalRelation::Cop
                    }) || (from_base == "ru"
                        && out.words[loc_idx]
                            .head
                            .is_none_or(|h| out.words[h].upos != UPos::Verb)))
                })
                .collect();
            let mut to_remove = std::collections::HashSet::new();
            for loc_idx in loc_predicates {
                let subj_idx = out
                    .words
                    .iter()
                    .position(|dep| {
                        dep.head == Some(loc_idx)
                            && dep.relation.relation == UniversalRelation::Nsubj
                    })
                    .expect("filtered above");
                let source_subj = origins[subj_idx].and_then(|orig| source.words.get(orig));
                let is_animate =
                    japanese_loc_exist_animacy(&out.words[subj_idx], source_subj).ok_or_else(
                        || {
                            LanguageError::new(format!(
                                "cannot choose Japanese いる vs ある for subject {:?} with unknown animacy",
                                out.words[subj_idx].form
                            ))
                        },
                    )?;
                let cop_idx = out.words.iter().position(|dep| {
                    dep.head == Some(loc_idx) && dep.relation.relation == UniversalRelation::Cop
                });
                let neg_adv_indices: Vec<usize> = (0..out.words.len())
                    .filter(|&i| {
                        (out.words[i].head == Some(loc_idx) || out.words[i].head == cop_idx)
                            && out.words[i].relation.relation == UniversalRelation::Advmod
                            && out.words[i].features.contains(&neg_feature)
                    })
                    .collect();
                let is_neg = !neg_adv_indices.is_empty()
                    || out.words[loc_idx].features.contains(&neg_feature)
                    || cop_idx.is_some_and(|c| out.words[c].features.contains(&neg_feature))
                    || out.words.iter().enumerate().any(|(i, dep)| {
                        dep.head == Some(loc_idx)
                            && (is_neg_concord_pronoun(dep)
                                || is_neg_concord_adv(dep)
                                || has_neg_concord_det(&out.words, i))
                    });
                let tense = cop_idx
                    .and_then(|c| {
                        out.words[c]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::TENSE)
                            .cloned()
                    })
                    .or_else(|| {
                        out.words[loc_idx]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::TENSE)
                            .cloned()
                    })
                    .unwrap_or_else(|| pres_feature.clone());
                let verb_lemma = if is_animate { "いる" } else { "ある" };
                let mut verb_features = vec![tense];
                if is_neg {
                    verb_features.push(neg_feature.clone());
                }
                let orig_head = out.words[loc_idx].head;
                let orig_rel = out.words[loc_idx].relation.clone();
                let new_verb_idx = out.words.len();
                out.words.push(SyntacticWord {
                    form: verb_lemma.to_string(),
                    lemma: Some(verb_lemma.to_string()),
                    upos: UPos::Verb,
                    xpos: None,
                    features: verb_features,
                    head: orig_head,
                    relation: orig_rel,
                    span: None,
                    misc: None,
                    concept: Some(loc_exist_concept.clone()),
                    morphemes: Vec::new(),
                });
                origins.push(cop_idx.and_then(|c| origins[c]));
                out.words[loc_idx]
                    .features
                    .retain(|f| f.name != FeatureName::POLARITY && f.name != FeatureName::TENSE);
                for (i, word) in out.words.iter_mut().enumerate().take(new_verb_idx) {
                    if word.head == Some(loc_idx)
                        && !matches!(
                            word.relation.relation,
                            UniversalRelation::Case
                                | UniversalRelation::Det
                                | UniversalRelation::Amod
                                | UniversalRelation::Nummod
                                | UniversalRelation::Nmod
                                | UniversalRelation::Cop
                        )
                        && !neg_adv_indices.contains(&i)
                    {
                        word.head = Some(new_verb_idx);
                    }
                }
                out.words[loc_idx].head = Some(new_verb_idx);
                out.words[loc_idx].relation = DependencyRelation {
                    relation: UniversalRelation::Obl,
                    subtype: None,
                };
                if let Some(c) = cop_idx {
                    to_remove.insert(c);
                }
                for n in neg_adv_indices {
                    to_remove.insert(n);
                }
            }
            if !to_remove.is_empty() {
                let mut remap = vec![None; out.words.len()];
                let mut kept_words = Vec::with_capacity(out.words.len() - to_remove.len());
                let mut kept_origins = Vec::with_capacity(out.words.len() - to_remove.len());
                for (old_idx, (word, origin)) in out.words.into_iter().zip(origins).enumerate() {
                    if !to_remove.contains(&old_idx) {
                        remap[old_idx] = Some(kept_words.len());
                        kept_words.push(word);
                        kept_origins.push(origin);
                    }
                }
                for word in &mut kept_words {
                    if let Some(old_head) = word.head {
                        word.head = remap[old_head];
                    }
                }
                out.words = kept_words;
                origins = kept_origins;
            }
        }

        // Structural insertion 4: when lowering a non-particle source clause
        // into Japanese (`CaseMarking::Particles`), attach `が` to unmarked
        // `Nsubj`, `を` to unmarked `Obj`, and `に` to unmarked `Xcomp`
        // nominals / `na`-adjectives when the target lexicon lists them
        // (skipping nominals already marked by additive focus `も` / `uast:also`).
        if to_base == "ja" && source_profile.case_marking == CaseMarking::None {
            let also_concept: ConceptId = "uast:also".parse().expect("uast:also");
            // Japanese negative determiner `どの <Noun> も ... ない`: attach
            // circumfixal `も` (`uast:no_det_mo`) to any nominal carrying
            // `uast:no_det`, which automatically suppresses `が`/`を` below.
            let no_det_mo_targets: Vec<usize> = (0..out.words.len())
                .filter(|&np_idx| {
                    has_neg_concord_det(&out.words, np_idx)
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(np_idx)
                                && matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Advmod | UniversalRelation::Discourse
                                )
                                && dep.lemma.as_deref() == Some("も")
                        })
                })
                .collect();
            for np_idx in no_det_mo_targets {
                out.words.push(SyntacticWord {
                    form: "も".to_string(),
                    lemma: Some("も".to_string()),
                    upos: UPos::Adv,
                    xpos: None,
                    features: Vec::new(),
                    head: Some(np_idx),
                    relation: DependencyRelation {
                        relation: UniversalRelation::Discourse,
                        subtype: None,
                    },
                    span: None,
                    misc: None,
                    concept: None,
                    morphemes: Vec::new(),
                });
                origins.push(None);
            }
            let role_targets: Vec<(usize, &str, Feature)> = out
                .words
                .iter()
                .enumerate()
                .filter_map(|(idx, word)| {
                    let eligible_nominal =
                        matches!(word.upos, UPos::Noun | UPos::Propn | UPos::Pron);
                    let eligible_na_adj_xcomp = word.upos == UPos::Adj
                        && word.relation.relation == UniversalRelation::Xcomp
                        && word
                            .lemma
                            .as_deref()
                            .is_some_and(|l| !is_japanese_i_adjective(l));
                    if !eligible_nominal && !eligible_na_adj_xcomp {
                        return None;
                    }
                    let has_marker = out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && (matches!(
                                dep.relation.relation,
                                UniversalRelation::Case | UniversalRelation::Discourse
                            ) || (dep.relation.relation == UniversalRelation::Advmod
                                && (dep.concept.as_ref() == Some(&also_concept)
                                    || dep.lemma.as_deref() == Some("も"))))
                    });
                    if has_marker || is_neg_concord_pronoun(word) {
                        return None;
                    }
                    match word.relation.relation {
                        UniversalRelation::Nsubj => {
                            Some((idx, "が", "Case=Nom".parse().expect("Case=Nom")))
                        }
                        UniversalRelation::Obj => {
                            Some((idx, "を", "Case=Acc".parse().expect("Case=Acc")))
                        }
                        UniversalRelation::Iobj => {
                            Some((idx, "に", "Case=Dat".parse().expect("Case=Dat")))
                        }
                        UniversalRelation::Xcomp => {
                            Some((idx, "に", "Case=Dat".parse().expect("Case=Dat")))
                        }
                        _ => None,
                    }
                })
                .collect();
            for (head_idx, particle, case_feat) in role_targets {
                let listed = lexicon
                    .iter()
                    .any(|lex| lex.language.is_compatible_with(to) && lex.headword == particle);
                if listed {
                    out.words.push(SyntacticWord {
                        form: particle.to_string(),
                        lemma: Some(particle.to_string()),
                        upos: UPos::Adp,
                        xpos: None,
                        features: vec![case_feat],
                        head: Some(head_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Case,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: None,
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
            // Interrogative root and direct-quoted clauses lowered from a
            // non-particle language into Japanese take the question particle
            // `か` when listed in the target catalog and not already present.
            let q_heads: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    let is_clause_head = out.words[idx].head.is_none()
                        || out.words[idx].relation.relation == UniversalRelation::Ccomp;
                    is_clause_head
                        && origins[idx]
                            .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Discourse
                                && (dep.lemma.as_deref() == Some("か")
                                    || dep.concept.as_ref() == Some(&q_particle_concept))
                        })
                })
                .collect();
            if !q_heads.is_empty()
                && lexicon
                    .iter()
                    .any(|lex| lex.language.is_compatible_with(to) && lex.headword == "か")
            {
                for q_head in q_heads {
                    out.words.push(SyntacticWord {
                        form: "か".to_string(),
                        lemma: Some("か".to_string()),
                        upos: UPos::Part,
                        xpos: None,
                        features: vec!["PronType=Int".parse().expect("PronType=Int")],
                        head: Some(q_head),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Discourse,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(q_particle_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
            // Direct quoted `ccomp` clauses lowered from a non-particle
            // language into Japanese take the quotative particle `と` (`mark`)
            // after the closing corner bracket `」`.
            let quoted_ccomps: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].relation.relation == UniversalRelation::Ccomp
                        && out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Punct
                                && dep.features.iter().any(|f| {
                                    f.name.as_str() == "PunctSide"
                                        && f.values.iter().any(|v| v.as_str() == "Ini")
                                })
                        })
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Mark
                        })
                })
                .collect();
            if !quoted_ccomps.is_empty()
                && lexicon
                    .iter()
                    .any(|lex| lex.language.is_compatible_with(to) && lex.headword == "と")
            {
                for ccomp_idx in quoted_ccomps {
                    out.words.push(SyntacticWord {
                        form: "と".to_string(),
                        lemma: Some("と".to_string()),
                        upos: UPos::Sconj,
                        xpos: None,
                        features: Vec::new(),
                        head: Some(ccomp_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Mark,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: None,
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }
        // Structural insertion 4b: when lowering into Korean
        // (`CaseMarking::Particles`), ensure both transferred particles (e.g.
        // Japanese `が`/`を`/`は` -> Korean `이`/`가`, `을`/`를`, `은`/`는`)
        // and newly inserted particles for non-particle sources pick the
        // Hangul batchim allomorph matching the translated Korean head noun.
        if to_base == "ko" {
            let hangul_has_batchim = |stem: &str| {
                stem.chars().last().is_some_and(|ch| {
                    let code = ch as u32;
                    (0xAC00..=0xD7A3).contains(&code) && !(code - 0xAC00).is_multiple_of(28)
                })
            };
            let particle_updates: Vec<(usize, &'static str)> = out
                .words
                .iter()
                .enumerate()
                .filter_map(|(idx, word)| {
                    if !matches!(
                        word.relation.relation,
                        UniversalRelation::Case | UniversalRelation::Discourse
                    ) {
                        return None;
                    }
                    let head_idx = word.head?;
                    let head = out.words.get(head_idx)?;
                    let head_stem = head.lemma.as_deref().unwrap_or(&head.form);
                    let has_batchim = hangul_has_batchim(head_stem);
                    let current = word.lemma.as_deref().unwrap_or(&word.form);
                    let chosen = match current {
                        "이" | "가" => {
                            if has_batchim {
                                "이"
                            } else {
                                "가"
                            }
                        }
                        "을" | "를" => {
                            if has_batchim {
                                "을"
                            } else {
                                "를"
                            }
                        }
                        "은" | "는" => {
                            if has_batchim {
                                "은"
                            } else {
                                "는"
                            }
                        }
                        _ => return None,
                    };
                    (chosen != current).then_some((idx, chosen))
                })
                .collect();
            for (idx, particle) in particle_updates {
                out.words[idx].form = particle.to_string();
                out.words[idx].lemma = Some(particle.to_string());
            }
        }
        if to_base == "ko" && source_profile.case_marking == CaseMarking::None {
            let role_targets: Vec<(usize, &str, Feature)> = out
                .words
                .iter()
                .enumerate()
                .filter_map(|(idx, word)| {
                    if !matches!(word.upos, UPos::Noun | UPos::Propn | UPos::Pron) {
                        return None;
                    }
                    let has_marker = out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Case | UniversalRelation::Discourse
                            )
                    });
                    if has_marker {
                        return None;
                    }
                    let stem = word.lemma.as_deref().unwrap_or(&word.form);
                    let has_batchim = stem.chars().last().is_some_and(|ch| {
                        let code = ch as u32;
                        (0xAC00..=0xD7A3).contains(&code) && !(code - 0xAC00).is_multiple_of(28)
                    });
                    match word.relation.relation {
                        UniversalRelation::Nsubj => Some((
                            idx,
                            if has_batchim { "이" } else { "가" },
                            "Case=Nom".parse().expect("Case=Nom"),
                        )),
                        UniversalRelation::Obj => Some((
                            idx,
                            if has_batchim { "을" } else { "를" },
                            "Case=Acc".parse().expect("Case=Acc"),
                        )),
                        _ => None,
                    }
                })
                .collect();
            for (head_idx, particle, case_feat) in role_targets {
                let listed = lexicon
                    .iter()
                    .any(|lex| lex.language.is_compatible_with(to) && lex.headword == particle);
                if listed {
                    out.words.push(SyntacticWord {
                        form: particle.to_string(),
                        lemma: Some(particle.to_string()),
                        upos: UPos::Adp,
                        xpos: None,
                        features: vec![case_feat],
                        head: Some(head_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Case,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: None,
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }
        if to_base == "zh" {
            // Polar yes/no interrogative root and direct-quoted clauses lowered
            // into Chinese take sentence-final `吗` when listed in the target
            // catalog, not already present, and not a wh-question (which in
            // Chinese does not combine with `吗`).
            let zh_q_heads: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    let is_clause_head = out.words[idx].head.is_none()
                        || out.words[idx].relation.relation == UniversalRelation::Ccomp;
                    let has_wh = out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::PRON_TYPE
                                    && f.values.iter().any(|v| v.as_str() == "Int")
                            })
                    });
                    is_clause_head
                        && !has_wh
                        && origins[idx]
                            .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Discourse
                                && (dep.lemma.as_deref() == Some("吗")
                                    || dep.concept.as_ref() == Some(&q_particle_concept))
                        })
                })
                .collect();
            if !zh_q_heads.is_empty()
                && lexicon
                    .iter()
                    .any(|lex| lex.language.is_compatible_with(to) && lex.headword == "吗")
            {
                for q_head in zh_q_heads {
                    out.words.push(SyntacticWord {
                        form: "吗".to_string(),
                        lemma: Some("吗".to_string()),
                        upos: UPos::Part,
                        xpos: None,
                        features: vec!["PronType=Int".parse().expect("PronType=Int")],
                        head: Some(q_head),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Discourse,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(q_particle_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        } else if to_base == "th" && !source_interrogative_origins.is_empty() {
            // Thai polar questions take sentence-final `ไหม` when not a wh-question.
            let th_q_heads: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    let is_clause_head = out.words[idx].head.is_none()
                        || out.words[idx].relation.relation == UniversalRelation::Ccomp;
                    let has_wh = out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::PRON_TYPE
                                    && f.values.iter().any(|v| v.as_str() == "Int")
                            })
                    });
                    is_clause_head
                        && !has_wh
                        && origins[idx]
                            .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Discourse
                                && (dep.lemma.as_deref() == Some("ไหม")
                                    || dep.concept.as_ref() == Some(&q_particle_concept))
                        })
                })
                .collect();
            if !th_q_heads.is_empty()
                && lexicon
                    .iter()
                    .any(|lex| lex.language.is_compatible_with(to) && lex.headword == "ไหม")
            {
                for q_head in th_q_heads {
                    out.words.push(SyntacticWord {
                        form: "ไหม".to_string(),
                        lemma: Some("ไหม".to_string()),
                        upos: UPos::Part,
                        xpos: None,
                        features: vec!["PronType=Int".parse().expect("PronType=Int")],
                        head: Some(q_head),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Discourse,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(q_particle_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }
        // When a particle-marked unpunctuated polar question (e.g. Chinese
        // `我喜欢猫吗` or `我能读书吗`) is lowered into a target language that
        // has no question particle and no subject-auxiliary inversion (such as
        // Russian or Indonesian), realize interrogative mood via the target's
        // question punctuation so the question force is never lost.
        if !matches!(to_base, "ja" | "zh" | "th") && !source_interrogative_origins.is_empty() {
            let punct_mark = if matches!(to_base, "ar" | "fa") {
                "؟"
            } else {
                "?"
            };
            let unpunctuated_q_heads: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    let is_clause_head = out.words[idx].head.is_none()
                        || out.words[idx].relation.relation == UniversalRelation::Ccomp;
                    let has_punct = out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.upos == UPos::Punct
                            && matches!(dep.form.as_str(), "?" | "？" | "؟")
                    });
                    let has_q_particle = out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.relation.relation == UniversalRelation::Discourse
                            && (matches!(dep.lemma.as_deref(), Some("か" | "吗"))
                                || dep.concept.as_ref() == Some(&q_particle_concept))
                    });
                    let has_wh = out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::PRON_TYPE
                                    && f.values.iter().any(|v| v.as_str() == "Int")
                            })
                    });
                    is_clause_head
                        && !has_punct
                        && !has_q_particle
                        && !has_wh
                        && !order_uses(target, &int_feature)
                        && origins[idx]
                            .is_some_and(|orig| source_interrogative_origins.contains(&orig))
                })
                .collect();
            for q_head in unpunctuated_q_heads {
                if !out.words[q_head].features.contains(&int_feature) {
                    out.words[q_head].features.push(int_feature.clone());
                }
                out.words.push(SyntacticWord {
                    form: punct_mark.to_string(),
                    lemma: Some(punct_mark.to_string()),
                    upos: UPos::Punct,
                    xpos: None,
                    features: Vec::new(),
                    head: Some(q_head),
                    relation: DependencyRelation {
                        relation: UniversalRelation::Punct,
                        subtype: None,
                    },
                    span: None,
                    misc: None,
                    concept: None,
                    morphemes: Vec::new(),
                });
                origins.push(None);
            }
        }
        // Analytic definite article -> morphological definiteness: when an
        // analytic `ConceptId::DEFINITE_ARTICLE` was dropped for a target that
        // inflects nouns for `Definite` (e.g. Swedish `huset`/`hunden`), mark
        // the head noun `Definite=Def`. Conversely, a noun governed by a
        // possessive determiner takes `Definite=Ind` (`mitt hus`).
        if target.inflects.contains(&FeatureName::DEFINITE) {
            let poss_feat: Feature = "Poss=Yes".parse().expect("Poss=Yes");
            for (idx, word) in out.words.iter_mut().enumerate() {
                if word.upos != UPos::Noun
                    || word
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::DEFINITE)
                {
                    continue;
                }
                if origins[idx].is_some_and(|orig| dropped_definite_article_heads.contains(&orig)) {
                    word.features.push(def_feature.clone());
                }
            }
            let poss_or_indef_noun_indices: Vec<usize> = out
                .words
                .iter()
                .enumerate()
                .filter_map(|(idx, word)| {
                    (word.upos == UPos::Noun
                        && !word
                            .features
                            .iter()
                            .any(|f| f.name == FeatureName::DEFINITE)
                        && out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Det
                                && (dep.features.contains(&poss_feat)
                                    || dep.concept.as_ref() == Some(&indef_article_concept))
                        }))
                    .then_some(idx)
                })
                .collect();
            for idx in poss_or_indef_noun_indices {
                out.words[idx].features.push(ind_feature.clone());
            }
        }
        // Marked indefinite bare singular source nouns (e.g. Turkish unmarked
        // indefinite object `kitap` in `Çocuk kitap okuyor.`) lower into an
        // analytic indefinite article (`a`/`ein`/`un`/`en`) when the target
        // catalog lists `uast:indefinite_article` and the noun is singular.
        if target_has_indef_article && !source_bare_indefinite_noun_origins.is_empty() {
            let indef_art = lexicon
                .iter()
                .find(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.upos == Some(UPos::Det)
                        && lex.concepts.contains(&indef_article_concept)
                })
                .map(|lex| {
                    let marks_definite = lex.inflections.iter().any(|infl| {
                        infl.features
                            .iter()
                            .any(|f| f.name == FeatureName::DEFINITE)
                    });
                    (lex.headword.clone(), marks_definite)
                });
            if let Some((art_lemma, marks_definite)) = indef_art {
                let indef_nouns: Vec<usize> = (0..out.words.len())
                    .filter(|&idx| {
                        let is_plur = out.words[idx].features.iter().any(|f| {
                            f.name == FeatureName::NUMBER
                                && f.values.iter().any(|v| v.as_str() == "Plur")
                        });
                        out.words[idx].upos == UPos::Noun
                            && !is_plur
                            && origins[idx].is_some_and(|orig| {
                                source_bare_indefinite_noun_origins.contains(&orig)
                            })
                            && !out.words.iter().any(|dep| {
                                dep.head == Some(idx)
                                    && dep.relation.relation == UniversalRelation::Det
                            })
                    })
                    .collect();
                for noun_idx in indef_nouns {
                    let mut art_features = Vec::new();
                    if marks_definite {
                        art_features.push(ind_feature.clone());
                    }
                    out.words.push(SyntacticWord {
                        form: art_lemma.clone(),
                        lemma: Some(art_lemma.clone()),
                        upos: UPos::Det,
                        xpos: None,
                        features: art_features,
                        head: Some(noun_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Det,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(indef_article_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }
        // Morphological definiteness (`Definite=Def` on a bare source noun, e.g.
        // Arabic `ال-` prefixed nouns, Scandinavian/Romanian/Bulgarian suffixed
        // nouns) lowers into an analytic definite article (`ConceptId::DEFINITE_ARTICLE`)
        // when the target language uses grammatical articles and the target noun
        // does not already carry a `Det` dependent.
        if target.articles.has_articles() && !source_definite_noun_origins.is_empty() {
            let def_art = lexicon
                .iter()
                .find(|lex| {
                    lex.language.is_compatible_with(to)
                        && lex.upos == Some(UPos::Det)
                        && lex.concepts.contains(&ConceptId::DEFINITE_ARTICLE)
                })
                .map(|lex| {
                    let marks_definite = lex.inflections.iter().any(|infl| {
                        infl.features
                            .iter()
                            .any(|f| f.name == FeatureName::DEFINITE)
                    });
                    (lex.headword.clone(), marks_definite)
                });
            if let Some((art_lemma, marks_definite)) = def_art {
                let def_nouns: Vec<usize> = (0..out.words.len())
                    .filter(|&idx| {
                        out.words[idx].upos == UPos::Noun
                            && origins[idx]
                                .is_some_and(|orig| source_definite_noun_origins.contains(&orig))
                            && !out.words.iter().any(|dep| {
                                dep.head == Some(idx)
                                    && dep.relation.relation == UniversalRelation::Det
                            })
                    })
                    .collect();
                for noun_idx in def_nouns {
                    out.words.push(SyntacticWord {
                        form: art_lemma.clone(),
                        lemma: Some(art_lemma.clone()),
                        upos: UPos::Det,
                        xpos: None,
                        features: if marks_definite {
                            vec![def_feature.clone()]
                        } else {
                            Vec::new()
                        },
                        head: Some(noun_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Det,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(ConceptId::DEFINITE_ARTICLE),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }
        // Resolve reflexive pronoun (`uast:self`, `Reflex=Yes`) agreement
        // features against its local clause subject in the target language.
        let self_concept: ConceptId = "uast:self".parse().expect("uast:self");
        let reflex_feature: Feature = "Reflex=Yes".parse().expect("Reflex=Yes");
        let reflex_indices: Vec<usize> = (0..out.words.len())
            .filter(|&idx| {
                out.words[idx].upos == UPos::Pron
                    && (out.words[idx].concept.as_ref() == Some(&self_concept)
                        || out.words[idx]
                            .features
                            .iter()
                            .any(|f| f.name == FeatureName::REFLEX))
            })
            .collect();
        for idx in reflex_indices {
            if !out.words[idx].features.contains(&reflex_feature) {
                out.words[idx].features.push(reflex_feature.clone());
            }
            out.words[idx]
                .features
                .retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Gender" | "Clitic"));
            if to_base == "ru" {
                continue;
            }
            let Some(verb_idx) = out.words[idx].head else {
                continue;
            };
            let Some(subj_idx) = crate::chunker::controlling_subject(&out.words, verb_idx) else {
                continue;
            };
            let (subj_person, subj_number) = subject_agreement(&out.words, subj_idx, to, lexicon);
            let person_val: Option<String> = subj_person
                .as_ref()
                .and_then(|f| f.values.first())
                .map(|v| v.as_str().to_string());
            let number_val: Option<String> = subj_number
                .as_ref()
                .and_then(|f| f.values.first())
                .map(|v| v.as_str().to_string());
            if to_base == "en" {
                let Some(sp) = subj_person else {
                    return Err(LanguageError::new(
                        "cannot determine Person for English reflexive pronoun",
                    ));
                };
                let Some(sn) = subj_number else {
                    return Err(LanguageError::new(
                        "cannot determine Number for English reflexive pronoun",
                    ));
                };
                out.words[idx].features.push(sp);
                out.words[idx].features.push(sn);
                if person_val.as_deref() == Some("3") && number_val.as_deref() == Some("Sing") {
                    let subj_concept = out.words[subj_idx].concept.as_ref().map(|c| c.as_str());
                    let natural_gender = match subj_concept {
                        Some("uast:he" | "uast:man") => Some("Gender=Masc"),
                        Some("uast:she") => Some("Gender=Fem"),
                        Some("uast:dog" | "uast:house" | "uast:book" | "uast:it") => {
                            Some("Gender=Neut")
                        }
                        _ => None,
                    };
                    let Some(g) = natural_gender else {
                        return Err(LanguageError::new(format!(
                            "cannot determine natural gender for English 3rd-person singular reflexive pronoun bound to {:?}",
                            out.words[subj_idx].form
                        )));
                    };
                    out.words[idx]
                        .features
                        .push(g.parse().expect("valid gender feature"));
                }
            } else if matches!(to_base, "de" | "fr" | "es" | "eo") {
                if let Some(sp) = subj_person {
                    out.words[idx].features.push(sp);
                }
                if (person_val.as_deref() == Some("1")
                    || (person_val.as_deref() == Some("2") && to_base != "eo"))
                    && let Some(sn) = subj_number
                {
                    out.words[idx].features.push(sn);
                }
                if matches!(to_base, "fr" | "es") {
                    out.words[idx].features.push(clitic_feature.clone());
                }
            }
        }

        // The target's order is the target profile's; a listed lemma has to be
        // a form the target writes, or the realizer names the word it cannot.
        // Refuse negated infinitival `Xcomp` complements under German V2
        // `wollen` (`Der Hund will das Haus nicht sehen.` conflates complement
        // negation with matrix negation `does not want to see`).
        if to_base == "de" {
            let has_negated_want_xcomp = out.words.iter().enumerate().any(|(xcomp_idx, word)| {
                word.relation.relation == UniversalRelation::Xcomp
                    && word.head.is_some_and(|h| {
                        out.words[h]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:want")
                    })
                    && out.words.iter().any(|dep| {
                        dep.head == Some(xcomp_idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && dep.features.contains(&neg_feature)
                    })
            });
            if has_negated_want_xcomp {
                return Err(LanguageError::new(
                    "cannot unambiguously express a negated infinitival complement under German V2 `wollen`",
                ));
            }
        }

        // Structural insertion: disjunctive Bantu subject concord auxiliaries
        // (`uast:subj_concord`, e.g. Tswana/Southern Sotho `e`/`o`, Venda
        // `i`/`u`) before finite verbs, agreeing in `NounClass` with the subject.
        if target_has_subj_concord {
            let need_concord: Vec<(usize, Option<usize>)> = (0..out.words.len())
                .filter_map(|idx| {
                    if out.words[idx].upos != UPos::Verb {
                        return None;
                    }
                    let already_has_concord = out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.relation.relation == UniversalRelation::Aux
                            && dep.concept.as_ref() == Some(&subj_concord_concept)
                    });
                    if already_has_concord {
                        return None;
                    }
                    let subj = out.words.iter().position(|dep| {
                        dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Nsubj
                    });
                    Some((idx, subj))
                })
                .collect();
            for (verb_idx, subj_opt) in need_concord {
                let mut concord_feats: Vec<Feature> = Vec::new();
                if let Some(subj_idx) = subj_opt {
                    if let Some(nc) = out.words[subj_idx]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::NOUN_CLASS)
                    {
                        concord_feats.push(nc.clone());
                    } else if let Some(subj_lemma) = out.words[subj_idx].lemma.as_deref()
                        && let Some(lex) = lexicon_entry_for_word(
                            lexicon,
                            to,
                            subj_lemma,
                            Some(out.words[subj_idx].upos),
                            out.words[subj_idx].concept.as_ref(),
                        )
                        && let Some(nc) = lex.inflections.iter().find_map(|inf| {
                            inf.features
                                .iter()
                                .find(|f| f.name == FeatureName::NOUN_CLASS)
                        })
                    {
                        concord_feats.push(nc.clone());
                    }
                }
                if let Some(tense) = out.words[verb_idx]
                    .features
                    .iter()
                    .find(|f| f.name == FeatureName::TENSE)
                {
                    concord_feats.push(tense.clone());
                } else {
                    concord_feats.push(pres_feature.clone());
                }
                if let Some(expr) = self.choose_concept(
                    to,
                    &subj_concord_concept,
                    UPos::Aux,
                    UniversalRelation::Aux,
                    &concord_feats,
                    lexicon,
                ) {
                    let mut features = expr.features;
                    for feat in concord_feats {
                        if !features.iter().any(|f| f.name == feat.name) {
                            features.push(feat);
                        }
                    }
                    out.words.push(SyntacticWord {
                        form: expr.lemma.clone(),
                        lemma: Some(expr.lemma),
                        upos: UPos::Aux,
                        xpos: None,
                        features,
                        head: Some(verb_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Aux,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(subj_concord_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }
        // Structural insertion: infinitive markers on `Xcomp` complements and
        // German `um ... zu` purpose `Advcl` clauses:
        // - English `to` (`uast:inf_to`) on `want`/`ready`/`happy`
        // - German `zu` (`uast:inf_to`) on `bereit`/`froh` (`ready`/`happy`) and
        //   on `um` (`uast:in_order_to`) purpose infinitival `Advcl` clauses
        // - French `à` (`uast:to`) on `prêt` (`ready`) and `de` (`uast:of`) on `content` (`happy`)
        // - Spanish `para` (`uast:for`) on `listo` (`ready`) and `de` (`uast:of`) on `contento` (`happy`)
        if matches!(to_base, "en" | "de" | "fr" | "es") {
            let of_concept: ConceptId = "uast:of".parse().expect("uast:of");
            let for_concept: ConceptId = "uast:for".parse().expect("uast:for");
            let in_order_to_concept: ConceptId =
                "uast:in_order_to".parse().expect("uast:in_order_to");
            let need_inf_marks: Vec<(usize, ConceptId, UPos)> = (0..out.words.len())
                .filter_map(|idx| {
                    if to_base == "de"
                        && out.words[idx].relation.relation == UniversalRelation::Advcl
                    {
                        let has_purpose_mark = out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Mark
                                && dep.concept.as_ref() == Some(&in_order_to_concept)
                        });
                        let has_zu = out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Mark
                                && dep.concept.as_ref() == Some(&inf_to_concept)
                        });
                        if has_purpose_mark && !has_zu {
                            return Some((idx, inf_to_concept.clone(), UPos::Part));
                        }
                        return None;
                    }
                    if out.words[idx].relation.relation != UniversalRelation::Xcomp {
                        return None;
                    }
                    let head_idx = out.words[idx].head?;
                    let head_concept = out.words[head_idx].concept.as_ref()?.as_str();
                    let (mark_concept, mark_upos) = match (to_base, head_concept) {
                        (
                            "en",
                            "uast:want" | "uast:ready" | "uast:happy" | "uast:begin" | "uast:try"
                            | "uast:decide",
                        ) => (inf_to_concept.clone(), UPos::Part),
                        (
                            "de",
                            "uast:ready" | "uast:happy" | "uast:begin" | "uast:try" | "uast:decide",
                        ) => (inf_to_concept.clone(), UPos::Part),
                        ("fr", "uast:ready" | "uast:begin") => (to_adp_concept.clone(), UPos::Adp),
                        ("fr", "uast:happy" | "uast:try" | "uast:decide") => {
                            (of_concept.clone(), UPos::Adp)
                        }
                        ("es", "uast:ready") => (for_concept.clone(), UPos::Adp),
                        ("es", "uast:begin") => (to_adp_concept.clone(), UPos::Adp),
                        ("es", "uast:happy") => (of_concept.clone(), UPos::Adp),
                        _ => return None,
                    };
                    let is_inf_target = out.words[idx].upos == UPos::Verb
                        || out.words.iter().any(|dep| {
                            dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Cop
                        });
                    let has_mark = out.words.iter().any(|dep| {
                        dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Mark
                    });
                    (is_inf_target && !has_mark).then_some((idx, mark_concept, mark_upos))
                })
                .collect();
            for (xcomp_idx, mark_concept, mark_upos) in need_inf_marks {
                if let Some(mark_expr) = self.choose_concept(
                    to,
                    &mark_concept,
                    mark_upos,
                    UniversalRelation::Mark,
                    &[],
                    lexicon,
                ) {
                    out.words.push(SyntacticWord {
                        form: mark_expr.lemma.clone(),
                        lemma: Some(mark_expr.lemma.clone()),
                        upos: mark_expr.upos.unwrap_or(mark_upos),
                        xpos: None,
                        features: Vec::new(),
                        head: Some(xcomp_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Mark,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(mark_concept),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }

        // Structural insertion: French `what` expletive heads:
        // - `ce` (`uast:ce_expl`) on `uast:what` inside non-quoted indirect `Ccomp`
        //   clauses (`L'enfant sait ce que le chien voit.`, `L'enfant sait ce qui
        //   est grand.`, `L'enfant sait ce qui voit la maison.`).
        // - `qu'est-ce` (`uast:quest_ce_expl`) on direct (matrix or direct-quoted)
        //   subject (`Nsubj`) `uast:what` (`Qu'est-ce qui voit la maison?`,
        //   `Qu'est-ce qui est grand?`).
        if to_base == "fr" {
            let mut need_fr_ce: Vec<usize> = Vec::new();
            let mut need_fr_quest_ce: Vec<usize> = Vec::new();
            for (idx, word) in out.words.iter().enumerate() {
                if !word
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:what")
                {
                    continue;
                }
                let ccomp_head = word.head.and_then(|h| {
                    if out.words[h].relation.relation == UniversalRelation::Ccomp {
                        Some(h)
                    } else if out.words[h].relation.relation == UniversalRelation::Xcomp {
                        out.words[h].head.filter(|&gh| {
                            out.words[gh].relation.relation == UniversalRelation::Ccomp
                        })
                    } else {
                        None
                    }
                });
                let is_indirect_ccomp = ccomp_head.is_some_and(|ch| {
                    let is_direct_quote = out.words[ch].features.iter().any(|f| {
                        f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Int")
                    }) || out.words.iter().any(|dep| {
                        dep.head == Some(ch)
                            && dep.relation.relation == UniversalRelation::Punct
                            && matches!(
                                dep.form.as_str(),
                                "\"" | "«" | "»" | "„" | "“" | "”" | "「" | "」"
                            )
                    });
                    !is_direct_quote
                });
                let has_expl = out.words.iter().any(|dep| {
                    dep.head == Some(idx)
                        && dep.relation.relation == UniversalRelation::Expl
                        && (dep.concept.as_ref() == Some(&fr_ce_expl_concept)
                            || dep.concept.as_ref() == Some(&fr_quest_ce_expl_concept))
                });
                if !has_expl {
                    if is_indirect_ccomp {
                        need_fr_ce.push(idx);
                    } else if word.relation.relation == UniversalRelation::Nsubj {
                        need_fr_quest_ce.push(idx);
                    }
                }
            }
            for what_idx in need_fr_ce {
                if let Some(ce_expr) = self.choose_concept(
                    to,
                    &fr_ce_expl_concept,
                    UPos::Pron,
                    UniversalRelation::Expl,
                    &[],
                    lexicon,
                ) {
                    out.words.push(SyntacticWord {
                        form: ce_expr.lemma.clone(),
                        lemma: Some(ce_expr.lemma),
                        upos: ce_expr.upos.unwrap_or(UPos::Pron),
                        xpos: None,
                        features: Vec::new(),
                        head: Some(what_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Expl,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(fr_ce_expl_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                } else {
                    return Err(LanguageError::new(
                        "the French catalog has no `ce` for an indirect `what` clause",
                    ));
                }
            }
            for what_idx in need_fr_quest_ce {
                if let Some(qce_expr) = self.choose_concept(
                    to,
                    &fr_quest_ce_expl_concept,
                    UPos::Pron,
                    UniversalRelation::Expl,
                    &[],
                    lexicon,
                ) {
                    out.words.push(SyntacticWord {
                        form: qce_expr.lemma.clone(),
                        lemma: Some(qce_expr.lemma),
                        upos: qce_expr.upos.unwrap_or(UPos::Pron),
                        xpos: None,
                        features: Vec::new(),
                        head: Some(what_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Expl,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(fr_quest_ce_expl_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                } else {
                    return Err(LanguageError::new(
                        "the French catalog has no `qu'est-ce` for a direct subject `what` clause",
                    ));
                }
            }
        }

        // Structural insertion: Spanish dative `a` (`uast:dat_a`) and doubling
        // dative clitic `le`/`les` (`uast:dat_clitic`) for non-clitic
        // experiencers of `gustar` (`Al niño le gusta el libro.`, `A los niños
        // les gustan los libros.`, `A él le gusta el libro.`, `A ellos les
        // gustan los libros.`, `¿A quién le gusta el libro?`). Pronominal
        // clitic experiencers (`yo`/`me`, `tú`/`te`, `nosotros`/`nos`) realize
        // directly as clitics without `a` or `le`/`les`.
        if to_base == "es" {
            let es_dat_case: Feature = "Case=Dat".parse().expect("Case=Dat");
            // Reject controlled infinitive `gustar` complements (`The child
            // wants to like the book.`), which require a finite subjunctive
            // clause (`que le guste`) rather than `*quiere gustar el libro`.
            for (v_idx, v) in out.words.iter().enumerate() {
                let is_es_gustar = v.upos == UPos::Verb
                    && (v
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:like")
                        || v.lemma.as_deref() == Some("gustar"));
                if !is_es_gustar {
                    continue;
                }
                let has_local_subj = out.words.iter().any(|dep| {
                    dep.head == Some(v_idx) && dep.relation.relation == UniversalRelation::Nsubj
                });
                let is_inf_or_xcomp = v.relation.relation == UniversalRelation::Xcomp
                    || v.features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM
                            && f.values.iter().any(|val| val.as_str() == "Inf")
                    });
                if is_inf_or_xcomp && !has_local_subj {
                    return Err(LanguageError::new(
                        "Spanish `gustar` in a controlled infinitive complement requires a finite subjunctive clause (`que le guste`), which is not supported",
                    ));
                }
            }
            let es_like_subjs: Vec<(usize, usize, Vec<usize>)> = (0..out.words.len())
                .filter_map(|subj_idx| {
                    let word = &out.words[subj_idx];
                    if word.relation.relation != UniversalRelation::Nsubj {
                        return None;
                    }
                    let v_idx = word.head?;
                    let v = &out.words[v_idx];
                    if v.upos != UPos::Verb
                        || !(v
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:like")
                            || v.lemma.as_deref() == Some("gustar"))
                    {
                        return None;
                    }
                    // Gather any coordinated conjuncts hanging from `subj_idx`.
                    let mut conjuncts = Vec::new();
                    let mut stack = vec![subj_idx];
                    while let Some(curr) = stack.pop() {
                        for (idx, dep) in out.words.iter().enumerate() {
                            if dep.head == Some(curr)
                                && dep.relation.relation == UniversalRelation::Conj
                                && !conjuncts.contains(&idx)
                            {
                                conjuncts.push(idx);
                                stack.push(idx);
                            }
                        }
                    }
                    let is_lone_clitic_dative_pron = conjuncts.is_empty()
                        && word.upos == UPos::Pron
                        && word
                            .lemma
                            .as_deref()
                            .and_then(|lemma| {
                                lexicon_entry_for_word(
                                    lexicon,
                                    to,
                                    lemma,
                                    Some(word.upos),
                                    word.concept.as_ref(),
                                )
                            })
                            .is_some_and(|lex| {
                                lex.inflections.iter().any(|inf| {
                                    inf.features.iter().any(|f| f.covers(&es_dat_case))
                                        && inf.features.contains(&clitic_feature)
                                })
                            });
                    if is_lone_clitic_dative_pron {
                        return None;
                    }
                    Some((v_idx, subj_idx, conjuncts))
                })
                .collect();
            for (v_idx, subj_idx, conjuncts) in es_like_subjs {
                if !conjuncts.is_empty() {
                    let all_exp: Vec<usize> = std::iter::once(subj_idx)
                        .chain(conjuncts.iter().copied())
                        .collect();
                    let has_non_third_person = all_exp.iter().any(|&idx| {
                        let w = &out.words[idx];
                        w.upos == UPos::Pron
                            && w.features.iter().any(|f| {
                                f.name == FeatureName::PERSON
                                    && f.values.iter().any(|v| matches!(v.as_str(), "1" | "2"))
                            })
                    });
                    if has_non_third_person {
                        return Err(LanguageError::new(
                            "Spanish coordinated dative experiencers with 1st/2nd-person pronouns require stressed oblique forms (`mí`/`ti`) and mixed-person clitic agreement, which are not supported",
                        ));
                    }
                }
                for target_exp in std::iter::once(subj_idx).chain(conjuncts.iter().copied()) {
                    let has_dat_a = out.words.iter().any(|dep| {
                        dep.head == Some(target_exp)
                            && dep.relation.relation == UniversalRelation::Case
                            && (dep.concept.as_ref() == Some(&dat_a_concept)
                                || dep
                                    .lemma
                                    .as_deref()
                                    .is_some_and(|l| l.eq_ignore_ascii_case("a")))
                    });
                    if !has_dat_a
                        && let Some(a_expr) = self.choose_concept(
                            to,
                            &dat_a_concept,
                            UPos::Adp,
                            UniversalRelation::Case,
                            &[],
                            lexicon,
                        )
                    {
                        out.words.push(SyntacticWord {
                            form: a_expr.lemma.clone(),
                            lemma: Some(a_expr.lemma),
                            upos: a_expr.upos.unwrap_or(UPos::Adp),
                            xpos: None,
                            features: a_expr.features,
                            head: Some(target_exp),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Case,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(dat_a_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                    }
                }
                let has_dat_clitic = out.words.iter().any(|dep| {
                    dep.head == Some(v_idx)
                        && dep.relation.relation == UniversalRelation::Expl
                        && dep.concept.as_ref() == Some(&dat_clitic_concept)
                });
                if !has_dat_clitic {
                    let is_plur = out.words[subj_idx].features.iter().any(|f| {
                        f.name == FeatureName::NUMBER
                            && f.values.iter().any(|v| v.as_str() == "Plur")
                    }) || out.words.iter().any(|dep| {
                        dep.head == Some(subj_idx)
                            && dep.relation.relation == UniversalRelation::Conj
                    });
                    let num_feat: Feature = if is_plur {
                        "Number=Plur"
                    } else {
                        "Number=Sing"
                    }
                    .parse()
                    .expect("Number feature");
                    let clitic_feats = vec![
                        es_dat_case.clone(),
                        clitic_feature.clone(),
                        num_feat,
                        "Person=3".parse().expect("Person=3"),
                    ];
                    if let Some(cl_expr) = self.choose_concept(
                        to,
                        &dat_clitic_concept,
                        UPos::Pron,
                        UniversalRelation::Expl,
                        &clitic_feats,
                        lexicon,
                    ) {
                        out.words.push(SyntacticWord {
                            form: cl_expr.lemma.clone(),
                            lemma: Some(cl_expr.lemma),
                            upos: UPos::Pron,
                            xpos: None,
                            features: clitic_feats,
                            head: Some(v_idx),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Expl,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(dat_clitic_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                    }
                }
            }
        }

        // Structural insertion: prepositional recipient (`à` in French, `a` in
        // Spanish, `al` in Esperanto via `uast:to`) on non-clitic `Iobj` (and
        // coordinated conjuncts) of ditransitive `uast:give`.
        if matches!(to_base, "fr" | "es" | "eo") {
            let dat_feat: Feature = "Case=Dat".parse().expect("Case=Dat");
            let give_iobjs: Vec<(usize, Vec<usize>)> = (0..out.words.len())
                .filter_map(|iobj_idx| {
                    let word = &out.words[iobj_idx];
                    if word.relation.relation != UniversalRelation::Iobj {
                        return None;
                    }
                    let v_idx = word.head?;
                    let v = &out.words[v_idx];
                    if v.upos != UPos::Verb
                        || !v.concept.as_ref().is_some_and(|c| {
                            matches!(c.as_str(), "uast:give" | "uast:send" | "uast:cause")
                        })
                    {
                        return None;
                    }
                    let mut conjuncts = Vec::new();
                    let mut stack = vec![iobj_idx];
                    while let Some(curr) = stack.pop() {
                        for (idx, dep) in out.words.iter().enumerate() {
                            if dep.head == Some(curr)
                                && dep.relation.relation == UniversalRelation::Conj
                                && !conjuncts.contains(&idx)
                            {
                                conjuncts.push(idx);
                                stack.push(idx);
                            }
                        }
                    }
                    let is_lone_clitic_dative_pron = matches!(to_base, "fr" | "es")
                        && conjuncts.is_empty()
                        && word.upos == UPos::Pron
                        && word
                            .lemma
                            .as_deref()
                            .and_then(|lemma| {
                                lexicon_entry_for_word(
                                    lexicon,
                                    to,
                                    lemma,
                                    Some(word.upos),
                                    word.concept.as_ref(),
                                )
                            })
                            .is_some_and(|lex| {
                                lex.inflections.iter().any(|inf| {
                                    inf.features.iter().any(|f| f.covers(&dat_feat))
                                        && inf.features.contains(&clitic_feature)
                                })
                            });
                    if is_lone_clitic_dative_pron {
                        return None;
                    }
                    Some((iobj_idx, conjuncts))
                })
                .collect();
            for (iobj_idx, conjuncts) in give_iobjs {
                let all_recips: Vec<usize> = std::iter::once(iobj_idx)
                    .chain(conjuncts.iter().copied())
                    .collect();
                if to_base == "es" {
                    let has_non_clitic_personal_pron = all_recips.iter().any(|&idx| {
                        let w = &out.words[idx];
                        w.upos == UPos::Pron
                            && !w.features.iter().any(|f| {
                                f.name == FeatureName::PRON_TYPE
                                    && f.values.iter().any(|v| v.as_str() == "Int")
                            })
                    });
                    if has_non_clitic_personal_pron {
                        return Err(LanguageError::new(
                            "Spanish non-clitic pronominal recipients of `dar` (`a él`/`a mí`) require dative clitic doubling (`le`/`me`), which is not supported",
                        ));
                    }
                }
                for target_recip in all_recips {
                    let has_to = out.words.iter().any(|dep| {
                        dep.head == Some(target_recip)
                            && dep.relation.relation == UniversalRelation::Case
                            && dep.concept.as_ref() == Some(&to_adp_concept)
                    });
                    if !has_to
                        && let Some(to_expr) = self.choose_concept(
                            to,
                            &to_adp_concept,
                            UPos::Adp,
                            UniversalRelation::Case,
                            &[],
                            lexicon,
                        )
                    {
                        out.words.push(SyntacticWord {
                            form: to_expr.lemma.clone(),
                            lemma: Some(to_expr.lemma),
                            upos: to_expr.upos.unwrap_or(UPos::Adp),
                            xpos: None,
                            features: to_expr.features,
                            head: Some(target_recip),
                            relation: DependencyRelation {
                                relation: UniversalRelation::Case,
                                subtype: None,
                            },
                            span: None,
                            misc: None,
                            concept: Some(to_adp_concept.clone()),
                            morphemes: Vec::new(),
                        });
                        origins.push(None);
                    }
                }
            }
        }

        // Honest refusal: Russian short-form `нужен`/`нужна`/`нужно` (`uast:need`)
        // and short-form predicate adjectives `готов`/`рад` (`uast:ready`/`uast:happy`)
        // inflect for grammatical gender on every singular agreeing argument; refuse
        // genderless singular pronouns (`я`/`ты`) rather than inventing masculine.
        if to_base == "ru" {
            for (v_idx, v) in out.words.iter().enumerate() {
                let is_ru_need = v.upos == UPos::Verb
                    && (v
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:need")
                        || v.lemma.as_deref() == Some("нужен"));
                let is_ru_short_pred_adj = v.upos == UPos::Adj
                    && (v
                        .concept
                        .as_ref()
                        .is_some_and(|c| matches!(c.as_str(), "uast:ready" | "uast:happy"))
                        || matches!(v.lemma.as_deref(), Some("готов" | "рад")));
                let agree_rel = if is_ru_need {
                    UniversalRelation::Obj
                } else if is_ru_short_pred_adj {
                    UniversalRelation::Nsubj
                } else {
                    continue;
                };
                if let Some(arg_idx) = out
                    .words
                    .iter()
                    .position(|dep| dep.head == Some(v_idx) && dep.relation.relation == agree_rel)
                {
                    let is_plur = out.words[arg_idx].features.iter().any(|f| {
                        f.name == FeatureName::NUMBER
                            && f.values.iter().any(|val| val.as_str() == "Plur")
                    }) || out.words.iter().any(|dep| {
                        dep.head == Some(arg_idx)
                            && dep.relation.relation == UniversalRelation::Conj
                    });
                    if !is_plur {
                        let has_gender = out.words[arg_idx]
                            .features
                            .iter()
                            .any(|f| f.name == FeatureName::GENDER)
                            || out.words[arg_idx]
                                .lemma
                                .as_deref()
                                .and_then(|lemma| {
                                    lexicon_entry_for_word(
                                        lexicon,
                                        to,
                                        lemma,
                                        Some(out.words[arg_idx].upos),
                                        out.words[arg_idx].concept.as_ref(),
                                    )
                                })
                                .is_some_and(|lex| {
                                    lex.inflections.iter().any(|inf| {
                                        inf.features.iter().any(|f| f.name == FeatureName::GENDER)
                                    })
                                });
                        if !has_gender {
                            return Err(LanguageError::new(
                                "Russian short-form predicate requires a grammatical gender on a singular agreeing argument; cannot realize a genderless pronoun without inventing gender",
                            ));
                        }
                    }
                }
            }
        }

        // Structural insertion: Russian possessive preposition `у` (`uast:poss_adp`)
        // on the possessor subject (`Nsubj`) of `uast:have` (`У собаки есть дом.`,
        // `У меня есть книга.`).
        if to_base == "ru" {
            let need_poss_adp: Vec<usize> = (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].relation.relation == UniversalRelation::Nsubj
                        && out.words[idx].head.is_some_and(|h| {
                            out.words[h]
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:have")
                                && out.words[h].lemma.as_deref() != Some("иметь")
                                && !out.words[h].features.iter().any(|f| {
                                    f.name == FeatureName::VERB_FORM
                                        && f.values.iter().any(|v| v.as_str() == "Inf")
                                })
                        })
                        && !out.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep.concept.as_ref() == Some(&poss_adp_concept)
                        })
                })
                .collect();
            for subj_idx in need_poss_adp {
                if let Some(u_expr) = self.choose_concept(
                    to,
                    &poss_adp_concept,
                    UPos::Adp,
                    UniversalRelation::Case,
                    &[],
                    lexicon,
                ) {
                    out.words.push(SyntacticWord {
                        form: u_expr.lemma.clone(),
                        lemma: Some(u_expr.lemma.clone()),
                        upos: UPos::Adp,
                        xpos: None,
                        features: Vec::new(),
                        head: Some(subj_idx),
                        relation: DependencyRelation {
                            relation: UniversalRelation::Case,
                            subtype: None,
                        },
                        span: None,
                        misc: None,
                        concept: Some(poss_adp_concept.clone()),
                        morphemes: Vec::new(),
                    });
                    origins.push(None);
                }
            }
        }

        // Assign target structural case (replacing any source structural case
        // such as Polish genitive of negation -> Russian accusative, and
        // handling Polish negated `Obj` -> `Case=Gen` and Turkish differential
        // object marking for unmarked indefinite objects -> `Case=Nom`).
        let gen_case: Feature = "Case=Gen".parse().expect("Case=Gen");
        let par_case: Feature = "Case=Par".parse().expect("Case=Par");
        let nom_case: Feature = "Case=Nom".parse().expect("Case=Nom");
        let erg_case: Feature = "Case=Erg".parse().expect("Case=Erg");
        let abs_case: Feature = "Case=Abs".parse().expect("Case=Abs");
        let negated_heads: std::collections::HashSet<usize> = (0..out.words.len())
            .filter(|&idx| {
                out.words[idx].features.contains(&neg_feature)
                    || out
                        .words
                        .iter()
                        .any(|dep| dep.head == Some(idx) && dep.features.contains(&neg_feature))
            })
            .collect();
        let split_erg_past_verbs: std::collections::HashSet<usize> =
            if matches!(to_base, "ka" | "ne") {
                (0..out.words.len())
                    .filter(|&idx| {
                        out.words[idx].upos == UPos::Verb
                            && out.words[idx].features.contains(&past_feature)
                    })
                    .collect()
            } else {
                std::collections::HashSet::new()
            };
        let ergative_verbs: std::collections::HashSet<usize> = if matches!(to_base, "eu" | "bo") {
            (0..out.words.len())
                .filter(|&idx| out.words[idx].upos == UPos::Verb)
                .collect()
        } else if to_base == "kl" {
            (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && out.words.iter().any(|dep| {
                            dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Obj
                        })
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let dat_case: Feature = "Case=Dat".parse().expect("Case=Dat");
        let ru_dative_modal_heads: std::collections::HashSet<usize> = if to_base == "ru" {
            (0..out.words.len())
                .filter(|&idx| {
                    out.words.iter().any(|dep| {
                        dep.head == Some(idx)
                            && dep.relation.relation == UniversalRelation::Aux
                            && dep.lemma.as_deref().is_some_and(|l| {
                                matches!(l, "можно" | "нельзя" | "нужно" | "следует")
                            })
                    })
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let conj_role_heads: Vec<usize> = (0..out.words.len())
            .map(|idx| {
                let mut curr = idx;
                let mut steps = 0;
                while steps < out.words.len()
                    && out.words[curr].relation.relation == UniversalRelation::Conj
                    && matches!(out.words[curr].upos, UPos::Noun | UPos::Propn | UPos::Pron)
                    && let Some(h) = out.words[curr].head
                    && h < out.words.len()
                    && matches!(out.words[h].upos, UPos::Noun | UPos::Propn | UPos::Pron)
                {
                    curr = h;
                    steps += 1;
                }
                curr
            })
            .collect();
        let effective_roles: Vec<(UniversalRelation, Option<usize>)> = conj_role_heads
            .iter()
            .map(|&h| (out.words[h].relation.relation, out.words[h].head))
            .collect();
        let ru_like_verbs: std::collections::HashSet<usize> = if matches!(to_base, "ru" | "es") {
            (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && (out.words[idx]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:like")
                            || matches!(
                                out.words[idx].lemma.as_deref(),
                                Some("нравиться" | "gustar")
                            )
                            || (to_base == "ru"
                                && (out.words[idx]
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:need")
                                    || out.words[idx].lemma.as_deref() == Some("нужен"))))
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let ru_have_verbs: std::collections::HashSet<usize> = if to_base == "ru" {
            (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && out.words[idx].lemma.as_deref() != Some("иметь")
                        && !out.words[idx].features.iter().any(|f| {
                            f.name == FeatureName::VERB_FORM
                                && f.values.iter().any(|v| v.as_str() == "Inf")
                        })
                        && out.words[idx]
                            .concept
                            .as_ref()
                            .is_some_and(|c| matches!(c.as_str(), "uast:have" | "uast:exist"))
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let eo_exist_verbs: std::collections::HashSet<usize> = if to_base == "eo" {
            (0..out.words.len())
                .filter(|&idx| out.words[idx].concept.as_ref() == Some(&exist_concept))
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let ru_gen_obj_verbs: std::collections::HashSet<usize> = if to_base == "ru" {
            (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && (crate::governs_genitive_object(
                            "ru",
                            out.words[idx].concept.as_ref(),
                            out.words[idx].lemma.as_deref(),
                        ) || (ru_have_verbs.contains(&idx) && negated_heads.contains(&idx)))
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let dat_obj_verbs: std::collections::HashSet<usize> = if matches!(to_base, "ru" | "de") {
            (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && crate::governs_dative_object(
                            to_base,
                            out.words[idx].concept.as_ref(),
                            out.words[idx].lemma.as_deref(),
                        )
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let ins_case: Feature = "Case=Ins".parse().expect("Case=Ins");
        let ru_ins_obj_verbs: std::collections::HashSet<usize> = if to_base == "ru" {
            (0..out.words.len())
                .filter(|&idx| {
                    out.words[idx].upos == UPos::Verb
                        && crate::governs_instrumental_object(
                            "ru",
                            out.words[idx].concept.as_ref(),
                            out.words[idx].lemma.as_deref(),
                        )
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let is_ru_ins_obj_nummod: Vec<bool> = (0..out.words.len())
            .map(|idx| {
                to_base == "ru"
                    && out.words[idx].relation.relation == UniversalRelation::Nummod
                    && out.words[idx].head.is_some_and(|h| {
                        let (h_rel, h_head) = effective_roles[h];
                        h_rel == UniversalRelation::Obj
                            && h_head.is_some_and(|v| ru_ins_obj_verbs.contains(&v))
                    })
            })
            .collect();
        let ce_dat_subj_verbs: std::collections::HashSet<usize> =
            if matches!(to_base, "ce" | "inh" | "av" | "lez") {
                (0..out.words.len())
                    .filter(|&idx| {
                        out.words[idx].upos == UPos::Verb
                            && (out.words[idx]
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:see")
                                || matches!(
                                    out.words[idx].lemma.as_deref(),
                                    Some("га" | "бихьизе" | "акун")
                                ))
                    })
                    .collect()
            } else {
                std::collections::HashSet::new()
            };
        let ce_erg_subj_verbs: std::collections::HashSet<usize> =
            if matches!(to_base, "ce" | "inh" | "av" | "lez") {
                (0..out.words.len())
                    .filter(|&idx| {
                        out.words[idx].upos == UPos::Verb && !ce_dat_subj_verbs.contains(&idx)
                    })
                    .collect()
            } else {
                std::collections::HashSet::new()
            };
        let is_ru_gen_obj_nummod: Vec<bool> = (0..out.words.len())
            .map(|idx| {
                to_base == "ru"
                    && out.words[idx].relation.relation == UniversalRelation::Nummod
                    && out.words[idx].head.is_some_and(|h| {
                        let (h_rel, h_head) = effective_roles[h];
                        (h_rel == UniversalRelation::Obj
                            && h_head.is_some_and(|v| ru_gen_obj_verbs.contains(&v)))
                            || (h_rel == UniversalRelation::Nsubj
                                && h_head.is_some_and(|v| ru_have_verbs.contains(&v)))
                    })
            })
            .collect();
        let is_dat_obj_nummod: Vec<bool> = (0..out.words.len())
            .map(|idx| {
                matches!(to_base, "ru" | "de")
                    && out.words[idx].relation.relation == UniversalRelation::Nummod
                    && out.words[idx].head.is_some_and(|h| {
                        let (h_rel, h_head) = effective_roles[h];
                        (h_rel == UniversalRelation::Obj
                            && h_head.is_some_and(|v| dat_obj_verbs.contains(&v)))
                            || (to_base == "ru"
                                && h_rel == UniversalRelation::Nsubj
                                && h_head.is_some_and(|v| ru_like_verbs.contains(&v)))
                    })
            })
            .collect();
        for (idx, word) in out.words.iter_mut().enumerate() {
            let (eff_rel, eff_head) = effective_roles[idx];
            let assigned_case: Option<Feature> = if (matches!(to_base, "ru" | "es")
                && eff_rel == UniversalRelation::Nsubj
                && eff_head.is_some_and(|head| {
                    (to_base == "ru" && ru_dative_modal_heads.contains(&head))
                        || ru_like_verbs.contains(&head)
                }))
                || is_dat_obj_nummod[idx]
                || (matches!(to_base, "ru" | "de")
                    && eff_rel == UniversalRelation::Obj
                    && eff_head.is_some_and(|head| dat_obj_verbs.contains(&head)))
                || (matches!(to_base, "ce" | "inh" | "av" | "lez")
                    && word.relation.relation == UniversalRelation::Nsubj
                    && word
                        .head
                        .is_some_and(|head| ce_dat_subj_verbs.contains(&head)))
            {
                Some(dat_case.clone())
            } else if is_ru_ins_obj_nummod[idx]
                || (to_base == "ru"
                    && eff_rel == UniversalRelation::Obj
                    && eff_head.is_some_and(|head| ru_ins_obj_verbs.contains(&head)))
            {
                Some(ins_case.clone())
            } else if is_ru_gen_obj_nummod[idx]
                || (to_base == "ru"
                    && eff_rel == UniversalRelation::Nsubj
                    && eff_head.is_some_and(|head| ru_have_verbs.contains(&head)))
                || (to_base == "ru"
                    && eff_rel == UniversalRelation::Obj
                    && eff_head.is_some_and(|head| ru_gen_obj_verbs.contains(&head)))
                || (matches!(to_base, "pl" | "lt")
                    && word.relation.relation == UniversalRelation::Obj
                    && word.head.is_some_and(|head| negated_heads.contains(&head)))
            {
                Some(gen_case.clone())
            } else if matches!(to_base, "ru" | "es")
                && eff_rel == UniversalRelation::Obj
                && eff_head.is_some_and(|head| {
                    (to_base == "ru"
                        && ru_have_verbs.contains(&head)
                        && !negated_heads.contains(&head))
                        || ru_like_verbs.contains(&head)
                })
            {
                Some(nom_case.clone())
            } else if to_base == "fi"
                && word.relation.relation == UniversalRelation::Obj
                && word.head.is_some_and(|head| negated_heads.contains(&head))
            {
                Some(par_case.clone())
            } else if (matches!(to_base, "eu" | "kl" | "bo")
                && word.head.is_some_and(|head| ergative_verbs.contains(&head))
                && word.relation.relation == UniversalRelation::Nsubj)
                || (matches!(to_base, "ce" | "inh" | "av" | "lez")
                    && word
                        .head
                        .is_some_and(|head| ce_erg_subj_verbs.contains(&head))
                    && word.relation.relation == UniversalRelation::Nsubj)
            {
                Some(erg_case.clone())
            } else if matches!(to_base, "inh" | "av" | "lez")
                && matches!(
                    word.relation.relation,
                    UniversalRelation::Nsubj | UniversalRelation::Obj
                )
            {
                Some(nom_case.clone())
            } else if matches!(to_base, "eu" | "kl" | "bo" | "ce")
                && matches!(
                    word.relation.relation,
                    UniversalRelation::Nsubj | UniversalRelation::Obj
                )
            {
                Some(abs_case.clone())
            } else if matches!(to_base, "ka" | "ne")
                && word
                    .head
                    .is_some_and(|head| split_erg_past_verbs.contains(&head))
                && word.relation.relation == UniversalRelation::Nsubj
            {
                Some(erg_case.clone())
            } else if word.relation.relation == UniversalRelation::Obj
                && ((matches!(to_base, "ka" | "ne")
                    && word
                        .head
                        .is_some_and(|head| split_erg_past_verbs.contains(&head)))
                    || (to_base == "eo"
                        && word.head.is_some_and(|head| eo_exist_verbs.contains(&head))))
            {
                Some(nom_case.clone())
            } else if to_base == "tr"
                && word.relation.relation == UniversalRelation::Obj
                && (word.features.contains(&ind_feature)
                    || origins[idx]
                        .is_some_and(|orig| source_indefinite_noun_origins.contains(&orig)))
            {
                word.features
                    .retain(|own| own.name != FeatureName::DEFINITE);
                Some(nom_case.clone())
            } else {
                target
                    .case
                    .iter()
                    .find(|(relation, _)| *relation == word.relation.relation)
                    .map(|(_, feature)| feature.clone())
            };
            if let Some(feature) = assigned_case {
                word.features.retain(|own| own.name != FeatureName::CASE);
                word.features.push(feature);
            }
        }
        // Refuse silent directional-to-stative downgrade when a directional
        // two-way adposition (`case:dir`) lands on a case-marking target whose
        // adposition cannot govern accusative (e.g. Russian `между`).
        if matches!(to_base, "de" | "ru" | "eo") {
            for word in &out.words {
                if word.upos == UPos::Adp
                    && word.relation.relation == UniversalRelation::Case
                    && word
                        .relation
                        .subtype
                        .as_ref()
                        .is_some_and(|s| s.as_str() == "dir")
                {
                    let adp_lemma = word.lemma.as_deref().unwrap_or(&word.form).to_lowercase();
                    let allows_acc = crate::realizer::adposition_allowed_cases(to_base, &adp_lemma)
                        .is_some_and(|f| f.values.iter().any(|v| v.as_str() == "Acc"));
                    if !allows_acc {
                        return Err(LanguageError::new(format!(
                            "target language {to} cannot express directional accusative with adposition {adp_lemma:?}"
                        )));
                    }
                }
            }
        }
        out.check()?;
        // The losses belong to the caller that asked for the hop: `translate`
        // returns the tree alone, and `translate_recorded` hands back the tree
        // and what it could not carry, so a chain can report what it spent.
        Ok(((out, origins, losses), explicit_origins))
    }

    /// `source` translated into `to`, with what the target could not say.
    ///
    /// This is [`translate`](Self::translate) with the loss made explicit: a
    /// chain through a language that has no gender or no number loses them, and
    /// the translation says so rather than letting the next hop believe they
    /// survived.
    pub fn translate_recorded(
        &self,
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
    ) -> Result<Translation, LanguageError> {
        self.translate_recorded_with_overrides(source, from, to)
            .map(|(translation, _)| translation)
    }

    /// Like [`translate_recorded`](Self::translate_recorded), also returning
    /// the source word indices that matched an explicit `say` override.
    pub(crate) fn translate_recorded_with_overrides(
        &self,
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
    ) -> Result<(Translation, std::collections::HashSet<usize>), LanguageError> {
        let ((analysis, origins, losses), explicit_origins) =
            self.hop_with_overrides(source, from, to, &self.lexicon)?;
        let translation = Translation::with_losses(source, from, to, analysis, origins, losses)?;
        Ok((translation, explicit_origins))
    }

    /// `analysis` moved into `to` and then written there.
    pub fn realize(
        &self,
        catalog: &crate::Catalog,
        analysis: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
    ) -> Result<crate::Realized, LanguageError> {
        // The catalog is the lexicon the target can write from, so the hop may
        // use it: a form the target lists crosses even where its profile has no
        // rule to make another.
        let (translated, _, _) = self.hop_with(analysis, from, to, &catalog.lexicon)?;
        let profile = self.profile(to).ok_or_else(|| {
            LanguageError::new(format!(
                "no profile was given for {to}, so it cannot be written"
            ))
        })?;

        Realizer::new(catalog).realize_translated(&translated, to, profile)
    }
}

/// Resolves grammatical `Person` and `Number` for a subject phrase, including
/// coordinated subjects (`the man and the dog`). Additive coordination yields
/// `Number=Plur` and combines conjunct persons (`1 > 2 > 3`); non-additive or
/// ambiguous coordination leaves agreement unresolved rather than reading only
/// the first conjunct.
fn subject_agreement(
    words: &[SyntacticWord],
    subject_idx: usize,
    lang: &LanguageTag,
    lexicon: &[uast_core::Lexeme],
) -> (Option<Feature>, Option<Feature>) {
    // Traverse the full `Conj` subtree so chained coordinations
    // (`the man and the dog and you`) visit every conjunct and its `Cc`.
    let mut conjuncts: Vec<usize> = Vec::new();
    let mut visited = vec![false; words.len()];
    visited[subject_idx] = true;
    let mut stack = vec![subject_idx];
    while let Some(curr) = stack.pop() {
        for (idx, word) in words.iter().enumerate() {
            if !visited[idx]
                && word.head == Some(curr)
                && word.relation.relation == UniversalRelation::Conj
            {
                visited[idx] = true;
                conjuncts.push(idx);
                stack.push(idx);
            }
        }
    }
    if conjuncts.is_empty() {
        let (person, mut number) = subject_person_and_number(&words[subject_idx], lang, lexicon);
        // When a subject noun comes from a numberless source (e.g. Japanese
        // `いくつかの家`), an unambiguous `Number` on its determiner (`Number=Plur`
        // or `Number=Sing`) overrides the stem-only lexicon fallback.
        if !words[subject_idx]
            .features
            .iter()
            .any(|f| f.name == FeatureName::NUMBER)
        {
            let det_number = words
                .iter()
                .filter(|w| {
                    w.head == Some(subject_idx) && w.relation.relation == UniversalRelation::Det
                })
                .find_map(|det| {
                    det.features
                        .iter()
                        .find(|f| f.name == FeatureName::NUMBER && f.values.len() == 1)
                        .cloned()
                });
            if det_number.is_some() {
                number = det_number;
            }
        }
        return (person, number);
    }

    let and_concept: ConceptId = "uast:and".parse().expect("uast:and");
    let or_concept: ConceptId = "uast:or".parse().expect("uast:or");
    let mut saw_additive = false;
    let mut saw_disjunctive = false;
    for &conj_idx in &conjuncts {
        for dep in words
            .iter()
            .filter(|w| w.head == Some(conj_idx) && w.relation.relation == UniversalRelation::Cc)
        {
            let lemma = dep.lemma.as_deref().unwrap_or(&dep.form);
            let is_additive = dep.concept.as_ref() == Some(&and_concept)
                || matches!(
                    lemma.to_lowercase().as_str(),
                    "and" | "und" | "y" | "e" | "et" | "и" | "kaj" | "と" | "和" | "与"
                );
            let is_disjunctive = dep.concept.as_ref() == Some(&or_concept)
                || matches!(
                    lemma.to_lowercase().as_str(),
                    "or" | "oder" | "o" | "ou" | "или" | "aŭ"
                );
            if is_additive {
                saw_additive = true;
            } else if is_disjunctive {
                saw_disjunctive = true;
            } else {
                // Unrecognized coordinator does not establish agreement.
                return (None, None);
            }
        }
    }
    if !saw_additive {
        if saw_disjunctive {
            let mut common_person: Option<Feature> = None;
            let mut common_number: Option<Feature> = None;
            for idx in std::iter::once(subject_idx).chain(conjuncts) {
                let (p, n) = subject_person_and_number(&words[idx], lang, lexicon);
                match (&common_person, p) {
                    (None, Some(pf)) => common_person = Some(pf),
                    (Some(cp), Some(pf)) if cp != &pf => return (None, None),
                    (_, None) => return (None, None),
                    _ => {}
                }
                match (&common_number, n) {
                    (None, Some(nf)) => common_number = Some(nf),
                    (Some(cn), Some(nf)) if cn != &nf => return (None, None),
                    (_, None) => return (None, None),
                    _ => {}
                }
            }
            return (common_person, common_number);
        }
        return (None, None);
    }

    let mut highest_person: Option<u8> = None;
    for idx in std::iter::once(subject_idx).chain(conjuncts) {
        let (person, _) = subject_person_and_number(&words[idx], lang, lexicon);
        let rank = person
            .as_ref()
            .and_then(|f| f.values.first())
            .and_then(|v| match v.as_str() {
                "1" => Some(1u8),
                "2" => Some(2u8),
                "3" => Some(3u8),
                _ => None,
            });
        let Some(rank) = rank else {
            return (
                None,
                Some(Feature::new(FeatureName::NUMBER, FeatureValue::PLUR)),
            );
        };
        highest_person = Some(highest_person.map_or(rank, |prev| prev.min(rank)));
    }
    let person = highest_person.map(|rank| {
        Feature::new(
            FeatureName::PERSON,
            match rank {
                1 => FeatureValue::FIRST,
                2 => FeatureValue::SECOND,
                _ => FeatureValue::THIRD,
            },
        )
    });
    (
        person,
        Some(Feature::new(FeatureName::NUMBER, FeatureValue::PLUR)),
    )
}

/// Resolves a clause subject's grammatical `Person` and `Number` from its own
/// morphological features first, then from unambiguous intrinsic features on
/// its target lexeme in `lexicon` (for example, English `I` -> `Person=1`,
/// `Number=Sing`). Nouns and proper nouns inherently take third person; a
/// pronoun whose person is absent from both the word and its target lexeme
/// returns `None` rather than guessing third person.
fn subject_person_and_number(
    subject: &SyntacticWord,
    target_lang: &LanguageTag,
    lexicon: &[uast_core::Lexeme],
) -> (Option<Feature>, Option<Feature>) {
    let mut person = subject
        .features
        .iter()
        .find(|f| f.name == FeatureName::PERSON)
        .cloned();
    let mut number = subject
        .features
        .iter()
        .find(|f| f.name == FeatureName::NUMBER)
        .cloned();

    if person.is_none() || number.is_none() {
        let lemma = subject.lemma.as_deref().unwrap_or(&subject.form);
        let entry = lexicon_entry_for_word(
            lexicon,
            target_lang,
            lemma,
            Some(subject.upos),
            subject.concept.as_ref(),
        );
        let inflections: Vec<&uast_core::Inflection> = entry
            .into_iter()
            .flat_map(|lex| lex.inflections.iter())
            .filter(|infl| {
                subject.features.iter().all(|req| {
                    infl.features
                        .iter()
                        .find(|have| have.name == req.name)
                        .is_none_or(|have| have.covers(req))
                })
            })
            .collect();
        if !inflections.is_empty() {
            if person.is_none() {
                person = unambiguous_feature(&inflections, &FeatureName::PERSON);
            }
            if number.is_none() {
                number = unambiguous_feature(&inflections, &FeatureName::NUMBER);
            }
        }
    }

    if matches!(subject.upos, UPos::Noun | UPos::Propn) {
        if person.is_none() {
            person = Some(Feature::new(FeatureName::PERSON, FeatureValue::THIRD));
        }
        if number.is_none() {
            number = Some(Feature::new(FeatureName::NUMBER, FeatureValue::SING));
        }
    }

    (person, number)
}

/// Returns the shared feature for `name` when every inflection in `inflections`
/// records the exact same value for it.
fn unambiguous_feature(
    inflections: &[&uast_core::Inflection],
    name: &FeatureName,
) -> Option<Feature> {
    let mut found: Option<&Feature> = None;
    for infl in inflections {
        let feat = infl.features.iter().find(|f| &f.name == name)?;
        match found {
            None => found = Some(feat),
            Some(prev) if prev == feat => {}
            Some(_) => return None,
        }
    }
    found.cloned()
}

/// Whether the target language can say what a source word says, and how much of
/// it.
///
/// A translation substitutes what the target encodes rather than copying what
/// the source wrote: Spanish verbs mark person and number on every finite form
/// and carry no separate `Mood`; Arabic marks aspect where English marks tense;
/// Japanese marks none of these on the verb. So the question is never "does
/// everything cross" but "what is the nearest the target comes".
///
/// Three facts decide the answer, and nothing else does:
///
/// 1. **The grammar must have the category.** Japanese marks no gender on any
///    word, so a Spanish noun loses it on the way in however its lexicon looks.
/// 2. **The word must have a form stating it.** Arabic may mark gender
///    somewhere and still have no feminine form for this particular word.
/// 3. **One form must state what crosses, together.** The writer picks a single
///    form, so the features that survive must be stated by one listed inflection
///    or by one suffix rule whose feature set is exactly the request. English's
///    third person singular states number, person and tense together; its noun
///    plural states number alone.
///
/// # The model
///
/// A word carries a handful of features, so every subset of them is a candidate.
/// Each candidate is asked whether some form states it, and the candidates that
/// pass are ranked by one total order -- defined once, here, so that no later
/// caller can reintroduce an order-dependence:
///
/// 1. **More features kept.** Keeping two beats keeping one.
/// 2. **More features a rule writes rather than a listed form.** A suffix rule
///    applies to the word's whole class; keeping a listed-only `Gender=Fem` for a
///    plural source would select the singular `actress` where the plural rule
///    writes the plural the source needs.
/// 3. **Sorted feature names, ascending.** Never the annotation's order: a word
///    written `Gender=Fem|Number=Plur` and one written `Number=Plur|Gender=Fem`
///    say the same thing and must translate the same way.
///
/// If no candidate is stated, nothing crosses and the word is written as the
/// lexicon lists it.
struct Says<'a> {
    lexicon: &'a [uast_core::Lexeme],
    profile: &'a LanguageProfile,
    language: &'a LanguageTag,
    /// The target lemma for this word, after phrase-table substitution.
    lemma: &'a str,
    /// The word's class, which decides which suffix rules may write it.
    upos: Option<uast_core::UPos>,
    /// The resolved concept, used to disambiguate target homographs.
    concept: Option<&'a ConceptId>,
    /// Direct candidate entry when evaluating a known `Lexeme`.
    entry: Option<&'a uast_core::Lexeme>,
}

/// A candidate set of features, with the rank it was given.
#[derive(Debug)]
struct Candidate {
    features: Vec<uast_core::Feature>,
    /// Semantic features kept (on verbs/auxiliaries), then total features kept,
    /// then features a rule writes, then sorted names.
    rank: (usize, usize, usize, NegatedNames),
}

impl<'a> Says<'a> {
    fn entry(&self) -> Option<&'a uast_core::Lexeme> {
        self.entry.or_else(|| {
            lexicon_entry_for_word(
                self.lexicon,
                self.language,
                self.lemma,
                self.upos,
                self.concept,
            )
        })
    }

    /// The features of `bundle` that cross, as the best candidate the target can
    /// state.
    ///
    /// A category the grammar does not name is still crossable when the word's
    /// own lexicon records a form carrying it -- Swahili marks number by noun
    /// class, lists no inflection at all, and still has treebank plurals -- so
    /// the lexicon is asked before a category is ruled out. A word with no entry
    /// can have nothing ruled out: the writer falls back on the headword.
    fn writeable(&self, bundle: &[uast_core::Feature]) -> Vec<uast_core::Feature> {
        // A word the lexicon does not list has no form to check against, so only
        // the grammar decides: whatever it names is kept, and the writer falls
        // back on the headword for the rest. A language that names nothing --
        // Japanese marks no gender and no number on any word -- keeps nothing.
        let entry = self.entry();
        // One request per category. A word can carry both `Case=Acc,Nom` and
        // `Case=Nom` -- the combined case from an annotation, the explicit one
        // from the subject relation -- and keeping both asks the writer for two
        // different cases at once. The narrower value is what the tree asked
        // for, so it is the one considered.
        let narrowed = narrow(bundle);
        let present: Vec<uast_core::Feature> = narrowed
            .into_iter()
            .filter(|feature| self.grammar_has(feature))
            .collect();
        if present.is_empty() {
            return Vec::new();
        }
        if entry.is_none() {
            return present;
        }
        self.best(&present)
            .map_or_else(Vec::new, |candidate| candidate.features)
    }

    /// Whether the grammar has this category, or the word's own paradigm states
    /// it even though the grammar does not name it.
    fn grammar_has(&self, feature: &uast_core::Feature) -> bool {
        let declared = self.profile.agreement.marked.contains(&feature.name)
            || self
                .profile
                .case
                .iter()
                .any(|(_, f)| f.name == feature.name)
            || self.profile.inflects.contains(&feature.name);
        declared || self.forms_stating(feature) > 0
    }

    /// The best candidate set among the non-empty subsets of `features`, or
    /// `None` when nothing can be stated.
    fn best(&self, features: &[uast_core::Feature]) -> Option<Candidate> {
        let count = 1usize << features.len();
        let mut best: Option<Candidate> = None;
        for mask in 1..count {
            let candidate: Vec<uast_core::Feature> = features
                .iter()
                .enumerate()
                .filter(|(index, _)| mask & (1 << index) != 0)
                .map(|(_, feature)| feature.clone())
                .collect();
            if !self.states(&candidate) {
                continue;
            }
            // On verbs and auxiliaries, core semantic categories (`Tense`,
            // `Polarity`, `Aspect`, `Mood`, `VerbForm`) must outrank pure
            // agreement features (`Number`, `Person`, `Gender`, `Case`) so
            // e.g. Russian `[Number=Sing, Tense=Past]` -> English `see` keeps
            // `Tense=Past` (`saw`) instead of dropping tense to match present
            // `sees` (`[Number=Sing, Person=3]`).
            let is_verbal = matches!(self.upos, Some(UPos::Verb | UPos::Aux));
            let semantic_count = if is_verbal {
                candidate
                    .iter()
                    .filter(|f| {
                        matches!(
                            f.name.as_str(),
                            "Tense" | "Polarity" | "Aspect" | "Mood" | "VerbForm"
                        )
                    })
                    .count()
            } else {
                0
            };
            let rank = (
                semantic_count,
                candidate.len(),
                candidate
                    .iter()
                    .filter(|feature| self.written_by_a_rule(feature))
                    .count(),
                // Negated so that maximising the tuple prefers the *earlier*
                // names: `max` on the vector itself would prefer the later ones,
                // which is the reverse of the order this ranking states.
                NegatedNames(sorted_names(&candidate)),
            );
            if best.as_ref().is_none_or(|seen| rank > seen.rank) {
                best = Some(Candidate {
                    features: candidate,
                    rank,
                });
            }
        }
        best
    }

    /// Whether one listed inflection, or one suffix rule whose feature set is
    /// exactly this, states the whole of `features`.
    ///
    /// A listed form states what it lists. A rule states exactly the features it
    /// names, so a rule answers only when the sets agree -- which is what stops
    /// a partial rule from crediting a category it never writes: `actors` comes
    /// from the noun plural rule, which says nothing of the gender recorded on
    /// `actress`.
    fn states(&self, features: &[uast_core::Feature]) -> bool {
        let listed = self.entry().is_some_and(|entry| {
            entry.inflections.iter().any(|inflection| {
                features
                    .iter()
                    .all(|wanted| inflection.features.iter().any(|own| own.covers(wanted)))
            })
        });
        listed || self.written_by_a_rule_all(features)
    }

    /// Whether a suffix rule (or language-specific productive morphology)
    /// applicable to this word writes `features`.
    fn written_by_a_rule_all(&self, features: &[uast_core::Feature]) -> bool {
        if self
            .profile
            .suffixes
            .iter()
            .any(|rule| rule.inflects(self.upos) && rule.applies(self.lemma, features))
        {
            return true;
        }
        let lang_base = self.language.as_str().split('-').next();
        (lang_base == Some("ja")
            && self.upos.is_some_and(|upos| {
                crate::morphologies::japanese_inflect(self.lemma, upos, features).is_some()
            }))
            || (lang_base == Some("ko")
                && self.upos.is_some_and(|upos| {
                    crate::morphologies::korean_inflect(self.lemma, upos, features).is_some()
                }))
    }

    /// Whether `feature` on its own is written by a suffix rule rather than
    /// stated only by a listed form.
    fn written_by_a_rule(&self, feature: &uast_core::Feature) -> bool {
        self.written_by_a_rule_all(std::slice::from_ref(feature))
    }

    /// How many of this word's listed forms state `feature`.
    fn forms_stating(&self, feature: &uast_core::Feature) -> usize {
        let Some(entry) = self.entry() else {
            return 0;
        };
        entry
            .inflections
            .iter()
            .filter(|inflection| inflection.features.iter().any(|own| own.covers(feature)))
            .count()
    }
}

/// Whether `candidate_upos` can realize a source word of `source_upos` for
/// `concept` and `relation`.
///
/// Most words keep their part of speech across languages; copulas cross between
/// `Aux` (`be`, `ser`, `sein`) and `Verb` (`だ`, `是`, `이다`, `adalah`, `ni`,
/// `كان`), and an untyped expression (`None`) defers to the source class.
fn upos_compatible(
    source_upos: UPos,
    relation: UniversalRelation,
    concept: &ConceptId,
    candidate_upos: Option<UPos>,
) -> bool {
    let Some(candidate_upos) = candidate_upos else {
        return true;
    };
    if candidate_upos == source_upos {
        return true;
    }
    (relation == UniversalRelation::Cop || *concept == ConceptId::COPULA)
        && matches!(source_upos, UPos::Aux | UPos::Verb)
        && matches!(candidate_upos, UPos::Aux | UPos::Verb)
}

/// At most one request per category, keeping the narrower value: `Case=Nom`
/// over `Case=Acc,Nom`.
fn narrow(bundle: &[uast_core::Feature]) -> Vec<uast_core::Feature> {
    let mut narrowed: Vec<uast_core::Feature> = Vec::new();
    for feature in bundle {
        match narrowed.iter_mut().find(|seen| seen.name == feature.name) {
            Some(seen) if feature.values.len() < seen.values.len() => *seen = feature.clone(),
            Some(_) => {}
            None => narrowed.push(feature.clone()),
        }
    }
    narrowed
}

/// Whether one of `profile`'s order rules is conditioned on this very
/// `feature`, name and value. Such a feature decides where the word stands,
/// so a hop keeps it whether or not any inflection writes it: `PronType=Rel`
/// is how English puts `which` before the verb it heads, and no English
/// paradigm inflects for it. `PronType=Dem` on a determiner matches no rule
/// and is not kept by this.
fn order_uses(profile: &LanguageProfile, feature: &uast_core::Feature) -> bool {
    profile.order.rules.iter().any(|rule| {
        rule.when.iter().any(|wanted| feature.covers(wanted))
            || rule.when_head.iter().any(|wanted| feature.covers(wanted))
            || rule
                .when_dependent
                .as_ref()
                .is_some_and(|(_, features)| features.iter().any(|wanted| feature.covers(wanted)))
    })
}

/// The first entry `language`'s lexicon has for `lemma`, if any.
///
/// The first, because that is the entry the realizer selects from: an entry
/// later in the lexicon is shadowed and takes no part in what the word can be
/// written as.
pub(crate) fn lexicon_entry<'a>(
    lexicon: &'a [uast_core::Lexeme],
    language: &LanguageTag,
    lemma: &str,
) -> Option<&'a uast_core::Lexeme> {
    lexicon
        .iter()
        .find(|entry| &entry.language == language && entry.headword == lemma)
}

pub(crate) fn lexicon_entry_for_upos<'a>(
    lexicon: &'a [uast_core::Lexeme],
    language: &LanguageTag,
    lemma: &str,
    upos: Option<uast_core::UPos>,
) -> Option<&'a uast_core::Lexeme> {
    let matching =
        |entry: &&uast_core::Lexeme| &entry.language == language && entry.headword == lemma;
    upos.and_then(|upos| {
        lexicon
            .iter()
            .filter(matching)
            .find(|entry| entry.upos == Some(upos))
    })
    .or_else(|| {
        lexicon
            .iter()
            .filter(matching)
            .find(|entry| entry.upos.is_none())
    })
    .or_else(|| lexicon.iter().find(matching))
}

/// Concept-aware target lexicon lookup.
///
/// When `concept` is present, prefers an entry expressing `concept` (matching
/// `upos` first) so target homographs with identical lemma and part of speech
/// (for example Spanish masculine `capital` vs. feminine `capital`) realize
/// with the resolved sense's inflections and agreement. Falls back only to
/// legacy entries with no concept annotation, never to an entry explicitly
/// tagged with a different concept.
pub(crate) fn modal_lookup_concept<'a>(
    lang_base: Option<&str>,
    concept: &'a ConceptId,
) -> std::borrow::Cow<'a, ConceptId> {
    match (lang_base, concept.as_str()) {
        (Some("de"), "uast:prohibit_modal") | (Some("en"), "uast:may_not_ambiguous") => {
            std::borrow::Cow::Owned("uast:may_modal".parse().expect("uast:may_modal"))
        }
        (Some("ru"), "uast:need_modal") | (Some("ru"), "uast:lack_obligation_modal") => {
            std::borrow::Cow::Owned("uast:need_modal".parse().expect("uast:need_modal"))
        }
        (_, "uast:prohibit_modal")
        | (_, "uast:need_modal")
        | (Some("de"), "uast:lack_obligation_modal") => {
            std::borrow::Cow::Owned("uast:must_modal".parse().expect("uast:must_modal"))
        }
        _ => std::borrow::Cow::Borrowed(concept),
    }
}

pub(crate) fn lexicon_entry_for_word<'a>(
    lexicon: &'a [uast_core::Lexeme],
    language: &LanguageTag,
    lemma: &str,
    upos: Option<uast_core::UPos>,
    concept: Option<&ConceptId>,
) -> Option<&'a uast_core::Lexeme> {
    let Some(concept) = concept else {
        return lexicon_entry_for_upos(lexicon, language, lemma, upos);
    };
    let find_matching = |predicate: &dyn Fn(&uast_core::Lexeme) -> bool| {
        let base = |entry: &&uast_core::Lexeme| {
            &entry.language == language && entry.headword == lemma && predicate(entry)
        };
        upos.and_then(|upos| {
            lexicon
                .iter()
                .filter(base)
                .find(|entry| entry.upos == Some(upos))
        })
        .or_else(|| {
            lexicon
                .iter()
                .filter(base)
                .find(|entry| entry.upos.is_none())
        })
        .or_else(|| lexicon.iter().find(base))
    };
    let effective_concept = modal_lookup_concept(language.as_str().split('-').next(), concept);
    find_matching(&|entry| entry.expresses(concept))
        .or_else(|| find_matching(&|entry| entry.expresses(&effective_concept)))
        .or_else(|| find_matching(&|entry| entry.concepts.is_empty()))
}

/// Whether a Japanese adjective lemma is a plain i-adjective (`形容詞`, ending
/// in `い` except for the na-adjectives `きれい`/`きらい`) that forms a
/// complete predicate without the copula `だ`.
/// Whether a word is a negative indefinite pronoun (`uast:nobody`,
/// `uast:nothing`) that participates in language-specific negative concord
/// (`никто ... не`, `personne ne`, post-verbal Spanish `no ... nadie/nada`,
/// Japanese `誰も/何も ... ない`).
fn is_neg_concord_pronoun(word: &SyntacticWord) -> bool {
    word.concept
        .as_ref()
        .is_some_and(|c| matches!(c.as_str(), "uast:nobody" | "uast:nothing"))
}

/// Whether a nominal carries the negative determiner `uast:no_det` (`no`,
/// `никакой`, `kein`, `aucun`, `ningún`, `neniu`, Japanese `どの ... も`).
fn has_neg_concord_det(words: &[SyntacticWord], np_idx: usize) -> bool {
    words.iter().any(|dep| {
        dep.head == Some(np_idx)
            && dep.relation.relation == UniversalRelation::Det
            && dep
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:no_det")
    })
}

/// Whether a word is a negative-concord adverb (`uast:never` or `uast:nowhere`)
/// requiring concordant negation in Russian (`никогда`/`нигде ... не`), French
/// (`ne ... jamais`/`nulle part`), and Japanese (`決して`/`どこにも ... ない`).
fn is_neg_concord_adv(word: &SyntacticWord) -> bool {
    word.relation.relation == UniversalRelation::Advmod
        && word
            .concept
            .as_ref()
            .is_some_and(|c| matches!(c.as_str(), "uast:never" | "uast:nowhere"))
}

/// Whether a word is the post-verbal negative locative adverb `uast:nowhere`
/// (Spanish `no ... en ninguna parte`).
fn is_nowhere_adv(word: &SyntacticWord) -> bool {
    word.relation.relation == UniversalRelation::Advmod
        && word
            .concept
            .as_ref()
            .is_some_and(|c| c.as_str() == "uast:nowhere")
}

/// Whether a predicate head in Spanish requires the locative/state copula
/// `estar` (`uast:loc_copula`) rather than `ser` (`ConceptId::COPULA`).
fn spanish_requires_estar(words: &[SyntacticWord], head: usize) -> bool {
    words[head].concept.as_ref().is_some_and(|c| {
        matches!(
            c.as_str(),
            "uast:where"
                | "uast:ready"
                | "uast:happy"
                | "uast:full"
                | "uast:empty"
                | "uast:tired"
                | "uast:sick"
                | "uast:clean"
                | "uast:dirty"
                | "uast:busy"
        )
    }) || words.iter().any(|dep| {
        dep.head == Some(head)
            && dep.relation.relation == UniversalRelation::Case
            && dep.upos == UPos::Adp
            && dep.concept.as_ref().is_some_and(|c| {
                matches!(
                    c.as_str(),
                    "uast:in"
                        | "uast:on"
                        | "uast:with"
                        | "uast:under"
                        | "uast:behind"
                        | "uast:between"
                )
            })
    })
}

pub(crate) fn is_japanese_i_adjective(lemma: &str) -> bool {
    lemma.ends_with('い') && !matches!(lemma, "きれい" | "きらい" | "綺麗" | "嫌い" | "いっぱい")
}

/// Determines whether the subject of a locative existence clause takes Japanese
/// animate `いる` (`Some(true)`) or inanimate `ある` (`Some(false)`). Returns
/// `None` when animacy is unknown so callers refuse honestly rather than guess.
fn japanese_loc_exist_animacy(
    target_subj: &SyntacticWord,
    source_subj: Option<&SyntacticWord>,
) -> Option<bool> {
    for word in std::iter::once(target_subj).chain(source_subj) {
        if word.features.iter().any(|f| {
            f.name == FeatureName::ANIMACY && f.values.iter().any(|v| v.as_str() == "Anim")
        }) {
            return Some(true);
        }
        if word.features.iter().any(|f| {
            f.name == FeatureName::ANIMACY && f.values.iter().any(|v| v.as_str() == "Inan")
        }) {
            return Some(false);
        }
    }
    let concept = target_subj
        .concept
        .as_ref()
        .or_else(|| source_subj.and_then(|s| s.concept.as_ref()))?
        .as_str();
    match concept {
        "uast:dog" | "uast:cat" | "uast:child" | "uast:man" | "uast:woman" | "uast:friend"
        | "uast:bird" | "uast:fish" | "uast:mother" | "uast:father" | "uast:teacher"
        | "uast:queen" | "uast:horse" | "uast:wolf" | "uast:fox" | "uast:bear" | "uast:deer"
        | "uast:duck" | "uast:frog" | "uast:bee" | "uast:ant" | "uast:spider" | "uast:baker"
        | "uast:farmer" | "uast:painter" | "uast:singer" | "uast:driver" | "uast:guard"
        | "uast:sailor" | "uast:hunter" | "uast:person" | "uast:i" | "uast:you"
        | "uast:you_formal" | "uast:he" | "uast:she" | "uast:we" | "uast:they" | "uast:who"
        | "uast:someone" | "uast:everyone" | "uast:nobody" => Some(true),
        "uast:house" | "uast:book" | "uast:letter" | "uast:table" | "uast:key" | "uast:door"
        | "uast:window" | "uast:room" | "uast:garden" | "uast:bridge" | "uast:city"
        | "uast:village" | "uast:school" | "uast:castle" | "uast:tower" | "uast:tree"
        | "uast:river" | "uast:mountain" | "uast:sea" | "uast:forest" | "uast:water"
        | "uast:bread" | "uast:apple" | "uast:milk" | "uast:meat" | "uast:egg" | "uast:cheese"
        | "uast:butter" | "uast:market" | "uast:shop" | "uast:boat" | "uast:rain" | "uast:ice"
        | "uast:glass" | "uast:knife" | "uast:plate" | "uast:ring" | "uast:coat" | "uast:shoe"
        | "uast:lake" | "uast:hill" | "uast:field" | "uast:seed" | "uast:root" | "uast:branch"
        | "uast:wing" | "uast:feather" | "uast:floor" | "uast:roof" | "uast:lamp"
        | "uast:pillow" | "uast:mirror" | "uast:box" | "uast:bag" | "uast:bell" | "uast:drum"
        | "uast:flute" | "uast:hammer" | "uast:needle" | "uast:thread" | "uast:basket"
        | "uast:candle" | "uast:soap" | "uast:sugar" | "uast:tea" | "uast:coffee"
        | "uast:honey" | "uast:spoon" | "uast:fork" | "uast:shirt" | "uast:scarf"
        | "uast:spring" | "uast:summer" | "uast:autumn" | "uast:winter" | "uast:storm"
        | "uast:fog" | "uast:thunder" | "uast:lightning" | "uast:hope" | "uast:truth"
        | "uast:courage" | "uast:joy" | "uast:silence" | "uast:strength" | "uast:memory"
        | "uast:freedom" | "uast:cup" | "uast:chair" | "uast:wall" | "uast:grass" | "uast:leaf"
        | "uast:cloud" | "uast:song" | "uast:story" | "uast:road" | "uast:name" | "uast:fire"
        | "uast:snow" | "uast:wind" | "uast:sky" | "uast:earth" | "uast:sun" | "uast:moon"
        | "uast:star" | "uast:hand" | "uast:eye" | "uast:heart" | "uast:head" | "uast:face"
        | "uast:year" | "uast:week" | "uast:evening" | "uast:dream" | "uast:ship"
        | "uast:island" | "uast:country" | "uast:gold" | "uast:silver" | "uast:iron"
        | "uast:paper" | "uast:day" | "uast:night" | "uast:time" | "uast:word" | "uast:voice"
        | "uast:question" | "uast:line" => Some(false),
        _ => None,
    }
}

/// Resolves a unique [`ConceptId`] across all viable lexicon entries matching
/// `forms` in `language` (and compatible with `upos` when provided).
///
/// Returns `Some(concept)` only when at least one entry matches and every
/// matching entry unambiguously agrees on that exact single concept. Separate
/// entries with different concepts or unannotated competing senses return
/// `None` so dictionary order never picks a sense silently.
pub(crate) fn unique_concept_for_forms(
    lexicon: &[uast_core::Lexeme],
    language: Option<&LanguageTag>,
    forms: &[&str],
    upos: Option<uast_core::UPos>,
) -> Option<ConceptId> {
    unique_concept_for_lemma_and_forms(lexicon, language, None, forms, upos)
}

/// Like [`unique_concept_for_forms`], optionally restricting candidates to
/// entries with `entry.headword == required_lemma` (used by morphological
/// analysis so another lexeme sharing a surface spelling cannot override the
/// lemma selected by morphology).
pub(crate) fn unique_concept_for_lemma_and_forms(
    lexicon: &[uast_core::Lexeme],
    language: Option<&LanguageTag>,
    required_lemma: Option<&str>,
    forms: &[&str],
    upos: Option<uast_core::UPos>,
) -> Option<ConceptId> {
    let mut resolved: Option<&ConceptId> = None;
    let mut matched_any = false;
    for entry in lexicon {
        if let Some(language) = language
            && entry.language != *language
        {
            continue;
        }
        if let Some(required_lemma) = required_lemma
            && entry.headword != required_lemma
        {
            continue;
        }
        if let Some(upos) = upos
            && entry.upos.is_some()
            && entry.upos != Some(upos)
        {
            continue;
        }
        if !forms.iter().any(|form| entry.match_word(form).is_some()) {
            continue;
        }
        matched_any = true;
        let only = entry.unique_concept()?;
        match resolved {
            None => resolved = Some(only),
            Some(prev) if prev == only => {}
            Some(_) => return None,
        }
    }
    matched_any.then_some(resolved).flatten().cloned()
}

/// How often `language`'s lexicon has seen `lemma`: the count its entry carries,
/// or `0` when the lexicon lists no such word.
///
/// It reads the *first* entry for the headword, for the same reason
/// [`lexicon_entry`] does: that is the entry the realizer writes from, and a
/// later one is shadowed. The `0` of an unlisted word is *no evidence*, not
/// *impossible*: a word nobody counted is still one a translator may choose, and
/// every uncounted candidate ties with every other.
pub(crate) fn frequent(lexicon: &[uast_core::Lexeme], language: &LanguageTag, lemma: &str) -> u64 {
    lexicon_entry(lexicon, language, lemma).map_or(0, |entry| entry.frequency)
}

/// A name list ordered so that a greater value means an *earlier* name.
///
/// The candidate ranking maximises its tuple, and comparing plain vectors would
/// make the alphabetically later names win -- the reverse of the documented
/// order. Wrapping the vector and reversing the comparison keeps `max` meaning
/// "prefer the earlier names" without a second comparison at every call site.
#[derive(Debug, PartialEq, Eq)]
struct NegatedNames(Vec<uast_core::FeatureName>);

impl Ord for NegatedNames {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.0.cmp(&self.0)
    }
}

impl PartialOrd for NegatedNames {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The names of `features`, sorted, so a comparison never depends on the order
/// the annotation happened to list them in.
fn sorted_names(features: &[uast_core::Feature]) -> Vec<uast_core::FeatureName> {
    let mut names: Vec<uast_core::FeatureName> = features
        .iter()
        .map(|feature| feature.name.clone())
        .collect();
    names.sort();
    names
}

fn decrement_loss(losses: &mut Vec<Loss>, feature: &FeatureName) {
    if let Some(pos) = losses.iter().position(|loss| &loss.feature == feature) {
        if losses[pos].words > 1 {
            losses[pos].words -= 1;
        } else {
            losses.remove(pos);
        }
    }
}

#[cfg(test)]
mod choose_tests {
    use super::Translator;
    use uast_core::{DependencyAnalysis, Lexeme, UPos};

    use crate::Catalog;

    fn tag(code: &str) -> uast_core::LanguageTag {
        code.parse().expect("a language tag")
    }

    /// An English entry seen `frequency` times, with nothing said about it but
    /// its headword.
    fn counted(headword: &str, frequency: u64) -> Lexeme {
        Lexeme {
            headword: headword.to_string(),
            language: tag("en"),
            upos: Some(UPos::Noun),
            frequency,
            ..Lexeme::default()
        }
    }

    /// The target lemma `es` word `casa` becomes when the table says it in
    /// `targets`, in that order, and the English lexicon is `lexicon`.
    fn casa_in(targets: &[&str], lexicon: &[Lexeme]) -> Option<String> {
        let catalog = Catalog {
            languages: Vec::new(),
            lexicon: lexicon.to_vec(),
        };
        let mut translator = Translator::new()
            .with_lexicon(&catalog)
            .in_profile(&tag("es"), crate::LanguageProfile::spanish())
            .in_profile(&tag("en"), crate::LanguageProfile::english());

        for target in targets {
            translator = translator.say(&tag("es"), &tag("en"), "casa", target);
        }
        let source = DependencyAnalysis::from_conllu("1\tcasa\tcasa\tNOUN\t_\t_\t0\troot\t_\t_\n")
            .expect("an analysis");
        let analysis = translator
            .translate(&source, &tag("es"), &tag("en"))
            .expect("Spanish into English");
        analysis.words.first().and_then(|word| word.lemma.clone())
    }

    #[test]
    fn the_common_word_is_chosen_over_one_that_merely_fits() {
        // Both entries say what `casa` is; the lexicon says which one English
        // writes. Reading the table in order would take `premises`, which is
        // declared first and is the obscure reading the design exists to
        // avoid.
        let chosen = casa_in(
            &["premises", "house"],
            &[counted("premises", 2), counted("house", 400)],
        );
        assert_eq!(chosen.as_deref(), Some("house"));
    }

    #[test]
    fn equal_counts_break_by_the_tables_own_order() {
        // Neither count separates the candidates, so the table does: the
        // earlier entry wins, and it wins on every run.
        let lexicon = [counted("premises", 7), counted("house", 7)];
        for _ in 0..5 {
            assert_eq!(
                casa_in(&["premises", "house"], &lexicon).as_deref(),
                Some("premises")
            );
        }
        // And the same when neither word was ever counted: `0` is no evidence.
        let uncounted = [counted("premises", 0), counted("house", 0)];
        assert_eq!(
            casa_in(&["premises", "house"], &uncounted).as_deref(),
            Some("premises")
        );
    }

    #[test]
    fn a_single_candidate_is_unchanged() {
        // A word nobody counted is still a word: an unseen target is no reason
        // to leave the source lemma standing.
        assert_eq!(
            casa_in(&["house"], &[]).as_deref(),
            Some("house"),
            "an unlisted target is still chosen"
        );
        assert_eq!(
            casa_in(&["house"], &[counted("house", 1)]).as_deref(),
            Some("house")
        );
        // With no entry at all the word keeps its own lemma: a word the table
        // does not know is not a word to invent a meaning for, and a count
        // elsewhere in the lexicon does not make one up.
        assert_eq!(
            casa_in(&[], &[counted("house", 99)]).as_deref(),
            Some("casa")
        );
    }

    #[test]
    fn a_regional_request_scores_the_generic_entry_under_its_own_tag() {
        // `casa` has a generic `en` entry and a British one. Asked for `en-GB`
        // the generic entry is still a candidate -- a generic phrase serves any
        // English -- but it must be scored by how often British English writes
        // it, or the regional count never enters and the rarer word wins on
        // declaration order.
        let lexicon = [
            Lexeme {
                headword: "premises".to_string(),
                language: tag("en"),
                frequency: 2,
                ..Lexeme::default()
            },
            Lexeme {
                headword: "house".to_string(),
                language: tag("en-GB"),
                frequency: 400,
                ..Lexeme::default()
            },
        ];
        let catalog = Catalog {
            languages: Vec::new(),
            lexicon: lexicon.to_vec(),
        };
        let translator = Translator::new()
            .with_lexicon(&catalog)
            .in_profile(&tag("es"), crate::LanguageProfile::spanish())
            .in_profile(&tag("en-GB"), crate::LanguageProfile::english())
            .say(&tag("es"), &tag("en"), "casa", "premises")
            .say(&tag("es"), &tag("en"), "casa", "house");
        let source = DependencyAnalysis::from_conllu("1\tcasa\tcasa\tNOUN\t_\t_\t0\troot\t_\t_\n")
            .expect("an analysis");
        let analysis = translator
            .translate(&source, &tag("es"), &tag("en-GB"))
            .expect("a translation");
        assert_eq!(analysis.words[0].lemma.as_deref(), Some("house"));
    }
}
