use uast_core::{Agreement, Linearization, Rule, Side, SuffixRule, UniversalRelation};

use crate::Fusion;

/// What realizing a language needs beyond its lexicon: where its words stand
/// beside their heads, and what agrees with what.
///
/// The two are separate because they vary separately. English and Spanish put
/// the subject before the predicate and the object after it, so their order
/// tables differ in one line -- `amod` -- and nowhere else; they differ in
/// agreement by a whole feature, since Spanish marks gender and English does
/// not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageProfile {
    pub order: Linearization,
    pub agreement: Agreement,
    /// Productive inflections for words the lexicon does not list: a plural
    /// the dictionary never wrote, written the way the language writes it.
    pub suffixes: Vec<SuffixRule>,
    /// Runs of words the language writes as one token.
    pub fusions: Vec<Fusion>,
}

impl LanguageProfile {
    /// English: adpositions, determiners and adjectives before their noun,
    /// subject and copula before the predicate, objects after it. Number agrees
    /// on determiners and adjectives; English marks no gender anywhere.
    pub fn english() -> Self {
        Self {
            order: Linearization::new(
                vec![
                    Rule::before(UniversalRelation::Case, 0),
                    Rule::before(UniversalRelation::Det, 1),
                    Rule::before(UniversalRelation::Nummod, 2),
                    Rule::before(UniversalRelation::Amod, 3),
                    Rule::before(UniversalRelation::Nsubj, 4),
                    Rule::before(UniversalRelation::Cop, 5),
                    Rule::before(UniversalRelation::Aux, 6),
                    Rule::after(UniversalRelation::Iobj, 0),
                    Rule::after(UniversalRelation::Obj, 1),
                    Rule::after(UniversalRelation::Obl, 2),
                    Rule::after(UniversalRelation::Advmod, 3),
                    Rule::after(UniversalRelation::Punct, 9),
                ],
                Side::After,
            ),
            agreement: Agreement::new(
                &["Number"],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            ),
            suffixes: vec![
                SuffixRule::new(&["Number=Plur"], &["s", "x", "z", "ch", "sh"], "es"),
                SuffixRule::new(&["Number=Plur"], &[], "s"),
                SuffixRule::new(&["Number=Sing", "Person=3", "Tense=Pres"], &[], "s"),
            ],
            fusions: Vec::new(),
        }
    }

    /// Spanish: adpositions and determiners before their noun and adjectives
    /// after it, subject and copula before the predicate, objects after it.
    /// Gender and number both agree on determiners and adjectives, and a
    /// predicate adjective agrees with its subject.
    ///
    /// The subject stands before the verb unless it is focused, which is one
    /// exception in the table rather than a second mechanism: a language with
    /// free order is a language with more rules, not with less structure.
    pub fn spanish() -> Self {
        Self {
            order: Linearization::new(
                vec![
                    Rule::before(UniversalRelation::Case, 0),
                    Rule::before(UniversalRelation::Det, 1),
                    Rule::before(UniversalRelation::Nummod, 2),
                    Rule::after(UniversalRelation::Nsubj, 0).only(&["Prominence=Foc"]),
                    Rule::before(UniversalRelation::Nsubj, 4),
                    Rule::before(UniversalRelation::Cop, 5),
                    Rule::before(UniversalRelation::Aux, 6),
                    Rule::after(UniversalRelation::Amod, 1),
                    Rule::after(UniversalRelation::Iobj, 0),
                    Rule::after(UniversalRelation::Obj, 1),
                    Rule::after(UniversalRelation::Obl, 2),
                    Rule::after(UniversalRelation::Advmod, 3),
                    Rule::after(UniversalRelation::Punct, 9),
                ],
                Side::After,
            ),
            agreement: Agreement::new(
                &["Gender", "Number"],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            // A predicate adjective agrees with its subject, which is a
            // *dependent* of it: "La niña está cansada."
            .taking_from(&[(UniversalRelation::Nsubj, uast_core::UPos::Adj)]),
            // A plural carries the noun's gender as well as its number, so the
            // bundles are written out: a rule answers the features it names and
            // no others, which is what keeps it from writing *thes* for *the*.
            suffixes: vec![
                SuffixRule::new(
                    &["Gender=Fem", "Number=Plur"],
                    &["a", "e", "i", "o", "u"],
                    "s",
                ),
                SuffixRule::new(&["Gender=Fem", "Number=Plur"], &[], "es"),
                SuffixRule::new(
                    &["Gender=Masc", "Number=Plur"],
                    &["a", "e", "i", "o", "u"],
                    "s",
                ),
                SuffixRule::new(&["Gender=Masc", "Number=Plur"], &[], "es"),
                SuffixRule::new(&["Number=Plur"], &["a", "e", "i", "o", "u"], "s"),
                SuffixRule::new(&["Number=Plur"], &[], "es"),
            ],
            fusions: vec![
                Fusion::new(&["de", "el"], "del"),
                Fusion::new(&["a", "el"], "al"),
                // A verb and its clitics are one token: three words, one.
                Fusion::new(&["da", "me", "lo"], "dámelo"),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageProfile;
    use uast_core::{Side, SyntacticWord, UPos};

    fn word(relation: &str, features: &[&str]) -> SyntacticWord {
        SyntacticWord {
            form: String::new(),
            lemma: None,
            upos: UPos::X,
            xpos: None,
            features: features
                .iter()
                .map(|feature| feature.parse().expect("a UD feature"))
                .collect(),
            head: None,
            relation: relation.parse().expect("a relation"),
            span: None,
            misc: None,
            morphemes: Vec::new(),
        }
    }

    #[test]
    fn the_two_profiles_differ_in_adjective_place_and_in_gender() {
        assert_eq!(
            LanguageProfile::english().order.key(&word("amod", &[])),
            (Side::Before, 3)
        );
        assert_eq!(
            LanguageProfile::spanish().order.key(&word("amod", &[])),
            (Side::After, 1)
        );
        assert_eq!(LanguageProfile::english().agreement.marked.len(), 1);
        assert_eq!(LanguageProfile::spanish().agreement.marked.len(), 2);
    }

    #[test]
    fn a_focused_subject_stands_after_the_verb() {
        let spanish = LanguageProfile::spanish();
        assert_eq!(spanish.order.key(&word("nsubj", &[])), (Side::Before, 4));
        assert_eq!(
            spanish.order.key(&word("nsubj", &["Prominence=Foc"])),
            (Side::After, 0)
        );
    }

    #[test]
    fn a_relation_neither_names_takes_the_default_side() {
        assert_eq!(
            LanguageProfile::spanish()
                .order
                .key(&word("parataxis", &[]))
                .0,
            Side::After
        );
    }
}
