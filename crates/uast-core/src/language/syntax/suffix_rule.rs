use super::{Feature, UPos};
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
/// A rule also says *which words* it inflects. English's plural in `s` writes
/// *houses* for a noun and nothing for a verb; its third person in `s` writes
/// *walks* for a verb and nothing for a noun. Without that field the rules are
/// language-wide, and any rule whose features matched answered any word: a
/// copula asked for a past plural was written *bes* by the noun plural rule,
/// a word English does not have. A rule names the parts of speech it inflects
/// in [`Self::classes`], and a word of no other class is written by it.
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
    /// The parts of speech this rule inflects; empty applies to any class.
    ///
    /// A class list rather than one tag because a rule may genuinely be two:
    /// Spanish's plural in `s` writes a noun (*casa* → *casas*) and the
    /// adjective agreeing with it (*verde* → *verdes*) alike. A word whose
    /// part of speech is in no rule's list is written by none of them, and a
    /// missing form is reported instead of invented.
    #[serde(default)]
    pub classes: Vec<UPos>,
}

impl SuffixRule {
    /// A rule writing `features` for a word of any part of speech ending in one
    /// of `endings` (none for any lemma), by appending `add`.
    ///
    /// A rule with no class answers any word, which is what `SuffixRule` did
    /// before it had classes. Prefer [`Self::of`] in a profile: a rule that
    /// names its class cannot write a form the word does not have.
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
            classes: Vec::new(),
        }
    }

    /// A rule writing `features` for a word of any of `classes` ending in one of
    /// `endings`, by appending `add`.
    ///
    /// ```
    /// use uast_core::{SuffixRule, UPos};
    ///
    /// let plural = SuffixRule::of(&[UPos::Noun], &["Number=Plur"], &[], "s");
    /// assert_eq!(plural.form("house"), "houses");
    /// ```
    pub fn of(classes: &[UPos], features: &[&str], endings: &[&str], add: &str) -> Self {
        Self {
            classes: classes.to_vec(),
            ..Self::new(features, endings, add)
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

    /// A replacing rule for a word of any of `classes`, as [`Self::of`] is to
    /// [`Self::new`].
    ///
    /// ```
    /// use uast_core::{SuffixRule, UPos};
    ///
    /// let plural = SuffixRule::replacing_within(&[UPos::Noun], &["Number=Plur"], &["y"], "ies");
    /// assert_eq!(plural.form("city"), "cities");
    /// ```
    pub fn replacing_within(
        classes: &[UPos],
        features: &[&str],
        endings: &[&str],
        add: &str,
    ) -> Self {
        Self {
            replace: true,
            ..Self::of(classes, features, endings, add)
        }
    }

    /// Whether this rule inflects words of `upos`: the class is one it names,
    /// or it names none and so inflects every class.
    ///
    /// A word of no stated part of speech is left to the rules as they were,
    /// since nothing says it is of a class the rule excludes.
    pub fn inflects(&self, upos: Option<UPos>) -> bool {
        self.classes.is_empty() || upos.is_none_or(|upos| self.classes.contains(&upos))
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
/// ```rust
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
    let at = |rule: &SuffixRule| rule.inflects(None) && rule.applies(lemma, features);
    write_with(lemma, rules.iter().find(|rule| at(rule)))
}

/// The same as [`inflect`], for a word known to be of `upos`: a rule writes the
/// word only when it inflects that part of speech.
///
/// ```rust
/// use uast_core::{Feature, SuffixRule, UPos, inflect_as};
///
/// let rules = [SuffixRule::of(&[UPos::Noun], &["Number=Plur"], &[], "s")];
/// let plural: Vec<Feature> = ["Number=Plur".parse().expect("a UD feature")].into();
/// assert_eq!(inflect_as("house", &plural, Some(UPos::Noun), &rules).expect("a rule").0, "houses");
/// // English's noun plural is not a verb's: `be` has no `bes`.
/// assert!(inflect_as("be", &plural, Some(UPos::Aux), &rules).is_none());
/// ```
pub fn inflect_as<'a>(
    lemma: &str,
    features: &[Feature],
    upos: Option<UPos>,
    rules: &'a [SuffixRule],
) -> Option<(String, &'a SuffixRule)> {
    let at = |rule: &SuffixRule| rule.inflects(upos) && rule.applies(lemma, features);
    write_with(lemma, rules.iter().find(|rule| at(rule)))
}

/// The form of the first of `rules` that answers the request, if one does.
fn write_with<'a>(lemma: &str, rule: Option<&'a SuffixRule>) -> Option<(String, &'a SuffixRule)> {
    rule.map(|rule| (rule.form(lemma), rule))
}

#[cfg(test)]
mod tests {
    use super::{SuffixRule, inflect, inflect_as};
    use crate::{Feature, UPos};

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

    /// English as its profile states it: the plural is a noun's, the third
    /// person singular a verb's.
    fn english() -> Vec<SuffixRule> {
        vec![
            SuffixRule::of(&[UPos::Noun], &["Number=Plur"], &[], "s"),
            SuffixRule::of(
                &[UPos::Verb],
                &["Number=Sing", "Person=3", "Tense=Pres"],
                &[],
                "s",
            ),
        ]
    }

    #[test]
    fn a_noun_plural_rule_does_not_invent_a_form_for_a_verb() {
        // The rule that writes *houses* answers `Number=Plur` and nothing
        // else, so before rules had classes it answered any word asked for a
        // plural. A copula inheriting its subject's number was written *bes*,
        // which is not a word: a rule writes only a class it names.
        let rules = english();
        assert!(
            inflect_as("be", &features(&["Number=Plur"]), Some(UPos::Aux), &rules).is_none(),
            "the noun plural rule has no business writing a copula"
        );
        assert!(
            inflect_as("be", &features(&["Number=Plur"]), Some(UPos::Verb), &rules).is_none(),
            "and no business writing a verb that is not a noun"
        );
        assert_eq!(
            inflect_as(
                "house",
                &features(&["Number=Plur"]),
                Some(UPos::Noun),
                &rules
            )
            .expect("a rule")
            .0,
            "houses"
        );
    }

    #[test]
    fn a_rule_naming_two_classes_inflects_a_word_of_either() {
        // Spanish's plural is the noun's and the adjective's: *casa* is
        // *casas*, and the *verde* agreeing with it is *verdes*.
        let rules = [SuffixRule::of(
            &[UPos::Noun, UPos::Adj],
            &["Number=Plur"],
            &[],
            "s",
        )];
        let plural = features(&["Number=Plur"]);
        for upos in [UPos::Noun, UPos::Adj] {
            assert_eq!(
                inflect_as("verde", &plural, Some(upos), &rules)
                    .expect("a rule writes the plural")
                    .0,
                "verdes",
                "{upos:?} is a class the rule names"
            );
        }
        assert!(inflect_as("verde", &plural, Some(UPos::Verb), &rules).is_none());
    }

    #[test]
    fn a_rule_naming_no_class_still_answers_a_word_of_any() {
        // The older constructor is what a rule with no class opinion looks
        // like, and it keeps its meaning: `new` is not scoped by class.
        let rules = [SuffixRule::new(&["Number=Plur"], &[], "s")];
        let plural = features(&["Number=Plur"]);
        for upos in [Some(UPos::Noun), Some(UPos::Verb), Some(UPos::Adj), None] {
            assert_eq!(
                inflect_as("casa", &plural, upos, &rules).expect("a rule").0,
                "casas"
            );
        }
    }
}
