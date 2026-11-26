use super::Feature;
use serde::{Deserialize, Serialize};

/// A productive inflection: how a word the lexicon does not list is written.
///
/// A lexicon cannot list every form of every word a text may use, and a
/// generator that refused them all would write nothing new. A suffix rule is
/// the other half: which features it writes, the endings it applies to, and
/// what it appends. Rules are ordered and the first match wins, so a profile
/// puts the narrow rule first -- Spanish adds `s` to a vowel-final word and
/// `es` to anything else.
///
/// Nothing is invented. A word whose ending no rule names has no form, and
/// [`inflect`] returns the rule that wrote a form beside it, so a derived form
/// can be checked rather than merely believed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuffixRule {
    /// The features this rule writes, exactly: a request for anything else is
    /// answered by another rule or by nothing.
    pub features: Vec<Feature>,
    /// The endings the lemma must have for this rule; empty applies to any.
    pub endings: Vec<String>,
    /// What is appended to the lemma, or written in place of the ending.
    pub add: String,
    /// Whether the ending is replaced rather than added to: *city* is
    /// *cities* and *luz* is *luces*, where the last letter changes rather
    /// than a suffix following it.
    #[serde(default)]
    pub replace: bool,
}

impl SuffixRule {
    /// A rule writing `features` for a lemma ending in any of `endings` (none
    /// for any lemma), by appending `add`.
    ///
    /// ```
    /// use uast_core::SuffixRule;
    ///
    /// let plural = SuffixRule::new(&["Number=Plur"], &["a", "e", "i", "o", "u"], "s");
    /// assert_eq!(plural.form("casa"), "casas");
    /// ```
    pub fn new(features: &[&str], endings: &[&str], add: &str) -> Self {
        Self {
            features: features
                .iter()
                .map(|feature| feature.parse().expect("a UD feature"))
                .collect(),
            endings: endings.iter().map(|ending| ending.to_string()).collect(),
            add: add.to_string(),
            replace: false,
        }
    }

    /// A rule whose `add` replaces the matched ending: *city* with `y` to `ies`
    /// is *cities*, and Spanish *luz* with `z` to `ces` is *luces*.
    ///
    /// ```
    /// use uast_core::SuffixRule;
    ///
    /// let plural = SuffixRule::replacing(&["Number=Plur"], &["y"], "ies");
    /// assert_eq!(plural.form("city"), "cities");
    /// ```
    pub fn replacing(features: &[&str], endings: &[&str], add: &str) -> Self {
        Self {
            replace: true,
            ..Self::new(features, endings, add)
        }
    }

    /// Whether this rule answers a request for `features` on `lemma`.
    ///
    /// The request must name exactly the features the rule writes: a rule for
    /// the plural does not answer a request for the plural *and* a case it
    /// cannot express, and a rule for the third person singular does not
    /// answer a request for the singular alone. A profile that wants a bundle
    /// writes a rule for it.
    pub fn applies(&self, lemma: &str, features: &[Feature]) -> bool {
        features.len() == self.features.len()
            && features.iter().all(|wanted| self.features.contains(wanted))
            && (self.endings.is_empty()
                || self
                    .endings
                    .iter()
                    .any(|ending| lemma.ends_with(ending.as_str())))
    }

    /// The form this rule writes for `lemma`: the lemma with `add` after it,
    /// or, when the rule replaces, with the matched ending written as `add`.
    pub fn form(&self, lemma: &str) -> String {
        if self.replace
            && let Some(ending) = self
                .endings
                .iter()
                .find(|ending| lemma.ends_with(ending.as_str()))
        {
            return format!("{}{}", &lemma[..lemma.len() - ending.len()], self.add);
        }
        format!("{lemma}{}", self.add)
    }
}

/// The first rule that answers `features` for `lemma`, with the form it
/// writes.
///
/// Returns the rule too, so a caller can say which one wrote the word.
///
/// ```
/// use uast_core::{Feature, SuffixRule, inflect};
///
/// let rules = [SuffixRule::new(&["Number=Plur"], &[], "s")];
/// let plural: Vec<Feature> = ["Number=Plur".parse().expect("a UD feature")].into();
/// let (form, rule) = inflect("casa", &plural, &rules).expect("a rule writes it");
/// assert_eq!(form, "casas");
/// assert_eq!(rule.add, "s");
/// ```
pub fn inflect<'a>(
    lemma: &str,
    features: &[Feature],
    rules: &'a [SuffixRule],
) -> Option<(String, &'a SuffixRule)> {
    if features.is_empty() {
        return None;
    }
    rules
        .iter()
        .find(|rule| rule.applies(lemma, features))
        .map(|rule| (rule.form(lemma), rule))
}

#[cfg(test)]
mod tests {
    use super::{SuffixRule, inflect};
    use crate::Feature;

    fn features(list: &[&str]) -> Vec<Feature> {
        list.iter()
            .map(|feature| feature.parse().expect("a UD feature"))
            .collect()
    }

    /// Spanish: `s` after a vowel, `es` after anything else.
    fn spanish() -> Vec<SuffixRule> {
        vec![
            SuffixRule::new(&["Number=Plur"], &["a", "e", "i", "o", "u"], "s"),
            SuffixRule::new(&["Number=Plur"], &[], "es"),
        ]
    }

    #[test]
    fn the_first_rule_whose_ending_matches_writes_the_word() {
        let rules = spanish();
        let plural = features(&["Number=Plur"]);
        assert_eq!(inflect("casa", &plural, &rules).expect("a rule").0, "casas");
        assert_eq!(
            inflect("árbol", &plural, &rules).expect("a rule").0,
            "árboles"
        );
    }

    #[test]
    fn the_narrow_rule_wins_only_for_the_endings_it_names() {
        let rules = spanish();
        let plural = features(&["Number=Plur"]);
        let (_, rule) = inflect("casa", &plural, &rules).expect("a rule");
        assert_eq!(rule.add, "s");
        let (_, rule) = inflect("árbol", &plural, &rules).expect("a rule");
        assert_eq!(rule.add, "es");
    }

    #[test]
    fn a_feature_no_rule_writes_has_no_form() {
        let rules = spanish();
        assert!(inflect("casa", &features(&["Case=Gen"]), &rules).is_none());
        assert!(inflect("casa", &[], &rules).is_none(), "nothing asked for");
    }

    #[test]
    fn a_replacing_rule_changes_the_ending_it_matched() {
        let rules = [
            SuffixRule::replacing(&["Number=Plur"], &["y"], "ies"),
            SuffixRule::new(&["Number=Plur"], &[], "s"),
        ];
        let plural = features(&["Number=Plur"]);
        assert_eq!(
            inflect("city", &plural, &rules).expect("a rule").0,
            "cities"
        );
        assert_eq!(
            inflect("house", &plural, &rules).expect("a rule").0,
            "houses"
        );
        // Spanish writes *luz* as *luces* the same way.
        let spanish = [SuffixRule::replacing(&["Number=Plur"], &["z"], "ces")];
        assert_eq!(
            inflect("luz", &plural, &spanish).expect("a rule").0,
            "luces"
        );
    }

    #[test]
    fn english_plural_and_third_person_share_a_shape() {
        let rules = [
            SuffixRule::new(&["Number=Plur"], &["s", "x", "z", "ch", "sh"], "es"),
            SuffixRule::new(&["Number=Plur"], &[], "s"),
            SuffixRule::new(&["Number=Sing", "Person=3", "Tense=Pres"], &[], "s"),
        ];
        assert_eq!(
            inflect("watch", &features(&["Number=Plur"]), &rules)
                .expect("a rule")
                .0,
            "watches"
        );
        assert_eq!(
            inflect("house", &features(&["Number=Plur"]), &rules)
                .expect("a rule")
                .0,
            "houses"
        );
        assert_eq!(
            inflect(
                "walk",
                &features(&["Number=Sing", "Person=3", "Tense=Pres"]),
                &rules
            )
            .expect("a rule")
            .0,
            "walks"
        );
    }
}
