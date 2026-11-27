use uast_core::{DependencyAnalysis, Feature, LanguageError, LanguageTag, Loss, Translation, UPos};

mod phrase;

use crate::{LanguageProfile, Number, Realizer};
use phrase::Phrase;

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
    profiles: Vec<(LanguageTag, LanguageProfile)>,
    /// The lexicon the target can draw on, when a caller gave one. It says
    /// which forms exist, as the profile says which forms can be made: a
    /// language with no productive rule for a plural may still list one.
    lexicon: Vec<uast_core::Lexeme>,
}

impl Translator {
    /// No words and no profiles yet.
    pub fn new() -> Self {
        Self {
            phrases: Vec::new(),
            profiles: Vec::new(),
            lexicon: Vec::new(),
        }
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
        self.hop(source, from, to).map(|(analysis, _)| analysis)
    }

    /// The hop itself: the tree, and what the target could not say.
    fn hop(
        &self,
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
    ) -> Result<(DependencyAnalysis, Vec<uast_core::Loss>), LanguageError> {
        // A hop between compatible tags -- `es` into `es-ES` -- changes
        // nothing, so it needs neither profile. It is still a hop, so what it
        // returns must still be a tree.
        if from.is_compatible_with(to) {
            source.check()?;
            return Ok((source.clone(), Vec::new()));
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

        let mut out = source.clone();
        // The features a language assigns by agreement -- the ones a dependent
        // copies from its head -- as opposed to the ones a word carries in its
        // own right.
        let target_influenced = target.agreement.marked.clone();
        // What a chain through this language cannot carry out of it. A caller
        // asks for it when it wants the loss, and a later hop would otherwise
        // believe the feature survived.
        let mut losses: Vec<uast_core::Loss> = Vec::new();
        for word in out.words.iter_mut() {
            let lemma = word.lemma.clone().unwrap_or_else(|| word.form.clone());
            let entry = self.phrases.iter().find(|(s, t, phrase)| {
                s.is_compatible_with(from) && t.is_compatible_with(to) && phrase.from == lemma
            });
            if let Some((_, _, phrase)) = entry {
                if let Some(upos) = phrase.upos {
                    word.upos = upos;
                }
                for feature in &phrase.features {
                    if !word.features.contains(feature) {
                        word.features.push(feature.clone());
                    }
                }
                word.lemma = Some(phrase.to.clone());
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
            let keeps = |name: &uast_core::FeatureName| {
                target_influenced.contains(name)
                    || target.case.iter().any(|(_, feature)| &feature.name == name)
                    || target.inflects.contains(name)
                    || word
                        .lemma
                        .as_ref()
                        .is_some_and(|lemma| lexicon_records(&self.lexicon, to, lemma, name))
            };
            let mut lost: Vec<uast_core::FeatureName> = word
                .features
                .iter()
                .map(|feature| feature.name.clone())
                .filter(|name| !keeps(name))
                .collect();
            word.features.retain(|feature| keeps(&feature.name));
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
            if let Ok(number) = Number::parse(&word.form, &source_numbers) {
                word.form = number.write(&target.numbers);
                word.lemma = None;
            }
        }

        // The target's order is the target profile's; a listed lemma has to be
        // a form the target writes, or the realizer names the word it cannot.
        let written: Vec<Feature> = target
            .case
            .iter()
            .map(|(_, feature)| feature.clone())
            .collect();
        for word in &mut out.words {
            for feature in &written {
                if !word.features.contains(feature)
                    && target.case.iter().any(|(relation, wanted)| {
                        *relation == word.relation.relation && wanted == feature
                    })
                {
                    word.features.push(feature.clone());
                }
            }
        }
        out.check()?;
        // The losses belong to the caller that asked for the hop: `translate`
        // returns the tree alone, and `translate_recorded` hands back the tree
        // and what it could not carry, so a chain can report what it spent.
        Ok((out, losses))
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
        let (analysis, losses) = self.hop(source, from, to)?;
        let origins: Vec<Option<usize>> = (0..analysis.words.len())
            .map(|at| (at < source.words.len()).then_some(at))
            .collect();
        Translation::with_losses(source, from, to, analysis, origins, losses)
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
        let translated = self
            .clone()
            .with_lexicon(catalog)
            .translate(analysis, from, to)?;
        let profile = self.profile(to).ok_or_else(|| {
            LanguageError::new(format!(
                "no profile was given for {to}, so it cannot be written"
            ))
        })?;

        Realizer::new(catalog).realize(&translated, to, profile)
    }
}

/// Whether `language`'s lexicon records a form of `word` that carries `name`.
///
/// A profile says which forms a language can *make*; a lexicon says which forms
/// it *has*. Swahili has no productive noun-class rule and can still list a
/// plural, and Spanish's `el` has no `PronType` in any form it records. Asking
/// the entry is how a hop tells the two apart without asking the profile to
/// describe a rule it does not have.
fn lexicon_records(
    lexicon: &[uast_core::Lexeme],
    language: &LanguageTag,
    lemma: &str,
    name: &uast_core::FeatureName,
) -> bool {
    lexicon
        .iter()
        .filter(|entry| &entry.language == language && entry.headword == lemma)
        .any(|entry| {
            entry
                .inflections
                .iter()
                .flat_map(|inflection| inflection.features.iter())
                .any(|feature| &feature.name == name)
        })
}
