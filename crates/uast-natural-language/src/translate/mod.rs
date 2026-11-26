use uast_core::{DependencyAnalysis, Feature, LanguageError, LanguageTag, UPos};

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
}

impl Translator {
    /// No words and no profiles yet.
    pub fn new() -> Self {
        Self {
            phrases: Vec::new(),
            profiles: Vec::new(),
        }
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
    /// again in English. Every word stays in the tree, so nothing is lost
    /// between hops, and what was dropped would have to be dropped by a stated
    /// rule -- there is none.
    ///
    /// Fails when the source is not a tree, and when no profile was given for
    /// `to`: a word has to stand somewhere, and where the target puts it is its
    /// profile's answer.
    pub fn translate(
        &self,
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let target = self.profile(to).ok_or_else(|| {
            LanguageError::new(format!(
                "no profile was given for {to}, so its words have nowhere to stand"
            ))
        })?;
        if from.is_compatible_with(to) {
            return Ok(source.clone());
        }
        // Where the source spelled its numbers: its own format. Reading a
        // source with no profile means guessing at its fraction, and a guess
        // is not a translation -- Spanish `12,50` read as English is `1250` --
        // so the hop refuses rather than changing a value.
        let source_numbers = self
            .profile(from)
            .ok_or_else(|| {
                LanguageError::new(format!(
                    "no profile was given for {from}, so its numbers and words cannot be read"
                ))
            })?
            .numbers;

        let mut out = source.clone();
        let source_agreement = self
            .profile(from)
            .map(|profile| profile.agreement.marked.clone())
            .unwrap_or_default();
        for word in &mut out.words {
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
            // A feature belongs to a language's morphology: the gender `casa`
            // carries is Spanish's, and English has no gender to write it
            // with, so it crosses neither the word nor the hop. Only what the
            // target marks survives.
            word.features.retain(|feature| {
                !source_agreement.contains(&feature.name)
                    || target.agreement.marked.contains(&feature.name)
            });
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
        Ok(out)
    }

    /// `analysis` moved into `to` and then written there.
    pub fn realize(
        &self,
        catalog: &crate::Catalog,
        analysis: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
    ) -> Result<crate::Realized, LanguageError> {
        let translated = self.translate(analysis, from, to)?;
        let profile = self.profile(to).ok_or_else(|| {
            LanguageError::new(format!(
                "no profile was given for {to}, so it cannot be written"
            ))
        })?;
        Realizer::new(catalog).realize(&translated, to, profile)
    }
}
