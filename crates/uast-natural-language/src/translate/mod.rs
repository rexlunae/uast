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
/// The features a word carries in its own right, which no hop may drop even
/// when the target's agreement does not assign them.
///
/// A feature name alone cannot say whether it is the word's or its language's
/// agreement: Spanish marks `Gender` and `Number` alike, yet the gender is what
/// `casa`'s determiner and adjective copy from it -- Spanish's, and unwritable
/// in English -- while the number is what the word itself says. So the two are
/// told apart here: a number crosses every hop, a gender crosses only to a
/// language that assigns one.
const INHERENT: &[&str] = &["Number"];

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
    /// between hops; the only thing a hop removes is a feature the source's
    /// agreement put on a word and the target's agreement does not know, and
    /// that rule is stated here and in the code that applies it.
    ///
    /// Fails when the source is not a tree, and when no profile was given for
    /// `from` or for `to`. The target's profile says where a word stands and
    /// how it is written; the source's says how its numbers were spelled and
    /// which of a word's features were its own, so without it the hop could
    /// read Spanish `12,50` as `1250` or drop a plural a later hop needs. Both
    /// languages must be named, even when the text holds no number, because a
    /// hop that guesses is not a hop that keeps the value. A hop between
    /// compatible tags -- `es` into `es-ES` -- returns the source unchanged and
    /// needs no profile at all.
    pub fn translate(
        &self,
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        // A hop between compatible tags -- `es` into `es-ES` -- changes
        // nothing, so it needs neither profile. It is still a hop, so what it
        // returns must still be a tree.
        if from.is_compatible_with(to) {
            source.check()?;
            return Ok(source.clone());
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
        let influenced = |profile: &LanguageProfile| -> Vec<uast_core::FeatureName> {
            profile.agreement.marked.clone()
        };
        let source_influenced = influenced(source_profile);
        let target_influenced = influenced(target);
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
            // A feature that is agreement's rather than the word's -- the
            // gender a Spanish noun carries, which a determiner and an
            // adjective copy from it -- crosses only to a target that assigns
            // that feature itself and so gives the word its own value. A
            // feature the target's agreement never supplies stays with the
            // word, and so does one the source's agreement never touched:
            // Spanish's plurals must still be plural after passing through
            // Japanese, whose agreement is empty.
            // What a hop may leave behind: a feature the source's *agreement*
            // introduced and the target's agreement does not know. Gender is
            // such a feature -- Spanish's noun is feminine because its
            // determiner says so, and English has no such category to write --
            // while a number, or a demonstrative's `PronType`, is what the word
            // itself says and crosses every hop. The test is the source's
            // agreement, not a list of names: a feature agreement never touched
            // is the word's, whatever it is called.
            word.features.retain(|feature| {
                let source_only = source_influenced.contains(&feature.name)
                    && !target_influenced.contains(&feature.name);
                !source_only || INHERENT.contains(&feature.name.as_str())
            });
            // A feature the target cannot express at all does not cross: a
            // language that marks no `PronType`, assigns no `Case` and inflects
            // nothing for it has no form that differs by it, and handing it on
            // would only make a word its lexicon cannot write. What the target
            // does cover is kept, and its own value may be supplied by its
            // paradigm, which is the realizer's business.
            let covered = |name: &uast_core::FeatureName| {
                INHERENT.contains(&name.as_str())
                    || target_influenced.contains(name)
                    || target.case.iter().any(|(_, feature)| &feature.name == name)
                    || target.inflects.contains(name)
            };
            word.features.retain(|feature| covered(&feature.name));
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
