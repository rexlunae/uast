use super::{DependencyAnalysis, Loss, SyntacticWord, UniversalRelation};
use crate::LanguageError;
use crate::language::LanguageTag;

/// What a translation from one language to another keeps, and what it could not.
///
/// The model's part is the words -- what a lemma is in another language. The
/// pipeline's part is this: the source is a tree, the result is a tree, and the
/// two say the same thing about the same words. Stating that once, here, is
/// what lets every language be checked the same way instead of each frontend
/// inventing its own notion of "translated": the semantic layer is for all
/// languages.
///
/// A translation through a language that does not grammaticalise a category
/// loses it -- Spanish's gender and number have no word in Japanese -- and
/// [`Loss`] records that rather than pretending otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    pub from: LanguageTag,
    pub to: LanguageTag,
    pub analysis: DependencyAnalysis,
    /// Where each word of `analysis` came from, by index into the source.
    /// `None` for a word the translation introduced -- punctuation redrawn in
    /// the target's script, an article a language requires and the source had
    /// none of.
    pub origins: Vec<Option<usize>>,
    /// What the target could not say, by feature. Empty when the target
    /// grammaticalises everything the source did.
    pub losses: Vec<Loss>,
}

impl Translation {
    /// A translation of `source` into `to`, with `analysis` as its result.
    ///
    /// The correspondence is checked as it is built: every entry is either
    /// `None` or a word of `source`, and every word of `source` is claimed by
    /// at least one entry, so a translation that dropped a word cannot be
    /// constructed.
    pub fn new(
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
        analysis: DependencyAnalysis,
        origins: Vec<Option<usize>>,
    ) -> Result<Self, LanguageError> {
        Self::with_losses(source, from, to, analysis, origins, Vec::new())
    }

    /// The same, recording the features the target could not say.
    ///
    /// A translation through a language with no gender loses the source's
    /// gender, and the loss is part of what the translation *is*: a caller that
    /// wants to report it, or a later hop that must not believe the feature
    /// survived, reads it here.
    pub fn with_losses(
        source: &DependencyAnalysis,
        from: &LanguageTag,
        to: &LanguageTag,
        analysis: DependencyAnalysis,
        origins: Vec<Option<usize>>,
        losses: Vec<Loss>,
    ) -> Result<Self, LanguageError> {
        let translation = Self {
            from: from.clone(),
            to: to.clone(),
            analysis,
            origins,
            losses,
        };
        translation.keeps(source)?;
        Ok(translation)
    }

    /// The features this translation could not carry, by name.
    pub fn lost(&self) -> impl Iterator<Item = &Loss> {
        self.losses.iter()
    }

    /// Checks the translation against `source`: the result is a tree, no origin
    /// names a word the source does not have, every word of the source's that
    /// carries content is claimed, and nothing but punctuation or an article
    /// was introduced.
    ///
    /// Punctuation is the one thing a translation may redraw -- a full stop is
    /// `.` in one script and `。` in another -- and an article is a determined
    /// function word a language may require. Neither is content, so neither is
    /// counted as one.
    pub fn keeps(&self, source: &DependencyAnalysis) -> Result<(), LanguageError> {
        self.analysis.check()?;
        if self.origins.len() != self.analysis.words.len() {
            return Err(LanguageError::new(format!(
                "{} words with {} origins: every word of a translation says where it came from",
                self.analysis.words.len(),
                self.origins.len()
            )));
        }
        for (at, origin) in self.origins.iter().enumerate() {
            if let Some(origin) = origin
                && *origin >= source.words.len()
            {
                return Err(LanguageError::new(format!(
                    "word {} of the translation says it came from word {}, which the source does not have",
                    at + 1,
                    origin + 1
                )));
            }
        }
        let claimed: Vec<usize> = self.origins.iter().flatten().copied().collect();
        // Punctuation and articles are the function words a language may redraw
        // or drop: Japanese has no article and no full stop shaped like a
        // Latin period. Neither is content, so neither has to be carried.
        let lost: Vec<usize> = (0..source.words.len())
            .filter(|at| !is_function(&source.words[*at]))
            .filter(|at| !claimed.contains(at))
            .collect();
        if !lost.is_empty() {
            let forms: Vec<&str> = lost
                .iter()
                .map(|at| source.words[*at].form.as_str())
                .collect();
            return Err(LanguageError::new(format!(
                "the translation lost {forms:?}: every word of the source is carried by the result"
            )));
        }
        for (at, origin) in self.origins.iter().enumerate() {
            if origin.is_some() {
                continue;
            }
            let word = &self.analysis.words[at];
            if !is_function(word) {
                return Err(LanguageError::new(format!(
                    "{:?} came from nowhere, and only grammatical function words may",
                    word.form
                )));
            }
        }
        Ok(())
    }
}

/// Whether `word` is a grammatical function word a language may add or leave
/// out without changing what the sentence says: punctuation, an article, a
/// copula (omitted in bare-predicate languages in the present tense), an
/// auxiliary (e.g. English `do`-support or modal `can` for synthetic mood), a
/// grammatical case or topic/discourse particle (omitted when lowering from a
/// particle-marking language such as Japanese or Korean into a word-order
/// target), or a grammatical polarity particle (`not`/`no`/`nicht`/`не` when
/// crossing between analytic and inflectional negation).
fn is_function(word: &SyntacticWord) -> bool {
    matches!(
        word.relation.relation,
        UniversalRelation::Punct
            | UniversalRelation::Det
            | UniversalRelation::Cop
            | UniversalRelation::Case
            | UniversalRelation::Aux
            | UniversalRelation::Expl
            | UniversalRelation::Discourse
            | UniversalRelation::Mark
    ) || (word.relation.relation == UniversalRelation::Advmod
        && word.features.iter().any(|feature| {
            (feature.name == crate::FeatureName::POLARITY
                && feature.values.iter().any(|value| value.as_str() == "Neg"))
                || (feature.name == crate::FeatureName::DEGREE
                    && feature
                        .values
                        .iter()
                        .any(|value| matches!(value.as_str(), "Cmp" | "Sup")))
        }))
        || word.concept.as_ref().is_some_and(|concept| {
            matches!(
                concept.as_str(),
                "uast:loc_exist" | "uast:exist" | "uast:want" | "uast:cause"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::Translation;
    use crate::DependencyAnalysis;
    use crate::language::LanguageTag;

    fn tag(code: &str) -> LanguageTag {
        code.parse().expect("a language tag")
    }

    /// "The cat sat." with the article, a noun, a verb and a full stop.
    fn source() -> DependencyAnalysis {
        DependencyAnalysis::from_conllu(
            "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
             2\tcat\tcat\tNOUN\t_\t_\t3\tnsubj\t_\t_\n\
             3\tsat\tsit\tVERB\t_\t_\t0\troot\t_\t_\n\
             4\t.\t.\tPUNCT\t_\t_\t3\tpunct\t_\t_\n",
        )
        .expect("a well-formed analysis")
    }

    /// "Le chat s'assit." -- the same tree, French words.
    fn french() -> DependencyAnalysis {
        DependencyAnalysis::from_conllu(
            "1\tLe\tle\tDET\t_\t_\t2\tdet\t_\t_\n\
             2\tchat\tchat\tNOUN\t_\t_\t3\tnsubj\t_\t_\n\
             3\tsassit\tasseoir\tVERB\t_\t_\t0\troot\t_\t_\n\
             4\t.\t.\tPUNCT\t_\t_\t3\tpunct\t_\t_\n",
        )
        .expect("a well-formed analysis")
    }

    #[test]
    fn a_hop_that_carries_every_word_is_a_translation() {
        let source = source();
        let translation = Translation::new(
            &source,
            &tag("en"),
            &tag("fr"),
            french(),
            vec![Some(0), Some(1), Some(2), Some(3)],
        )
        .expect("every word is carried");
        assert_eq!(translation.analysis.words.len(), source.words.len());
    }

    #[test]
    fn a_hop_that_drops_a_word_is_not_a_translation() {
        // The verb is claimed by nothing: the cat sat, with nothing sitting.
        let error = Translation::new(
            &source(),
            &tag("en"),
            &tag("fr"),
            french(),
            vec![Some(0), Some(1), None, Some(3)],
        )
        .expect_err("the verb went missing");
        assert!(error.to_string().contains("sat"), "{error}");
    }

    #[test]
    fn a_hop_that_invents_content_is_not_a_translation() {
        // A noun that came from nowhere is the mirror of one that went missing:
        // the source's noun is unclaimed and the target's is unattributed, and
        // the first of those is what the check reports.
        let error = Translation::new(
            &source(),
            &tag("en"),
            &tag("fr"),
            french(),
            vec![Some(0), None, Some(2), Some(3)],
        )
        .expect_err("the noun came from nowhere");
        assert!(error.to_string().contains("cat"), "{error}");
    }

    #[test]
    fn a_word_that_is_not_function_may_not_come_from_nowhere() {
        // The source's noun is carried by the target's article, and the
        // target's noun is credited to nothing: content with no origin.
        let error = Translation::new(
            &source(),
            &tag("en"),
            &tag("fr"),
            french(),
            vec![Some(1), None, Some(2), Some(3)],
        )
        .expect_err("the noun has no origin");
        assert!(error.to_string().contains("nowhere"), "{error}");
    }

    #[test]
    fn a_dropped_article_is_allowed() {
        // Japanese has no articles: "The cat sat." there is a noun and a verb.
        let japanese = DependencyAnalysis::from_conllu(
            "1\t猫\t猫\tNOUN\t_\t_\t2\tnsubj\t_\t_\n\
             2\t座った\t座る\tVERB\t_\t_\t0\troot\t_\t_\n",
        )
        .expect("a well-formed analysis");
        Translation::new(
            &source(),
            &tag("en"),
            &tag("ja"),
            japanese,
            vec![Some(1), Some(2)],
        )
        .expect("an article a language does not have is not a lost word");
    }

    #[test]
    fn a_translation_of_what_is_not_a_tree_is_refused() {
        let error = Translation::new(
            &source(),
            &tag("en"),
            &tag("fr"),
            DependencyAnalysis::default(),
            Vec::new(),
        )
        .expect_err("an empty analysis is not a tree");
        assert!(error.to_string().contains("root"), "{error}");
    }

    #[test]
    fn an_origin_outside_the_source_is_refused() {
        let error = Translation::new(
            &source(),
            &tag("en"),
            &tag("fr"),
            french(),
            vec![Some(0), Some(1), Some(2), Some(99)],
        )
        .expect_err("word 100 does not exist");
        assert!(error.to_string().contains("does not have"), "{error}");
    }
}
