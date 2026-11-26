use uast_core::{Agreement, Feature, Linearization, Rule, Side, SuffixRule, UniversalRelation};

use crate::{Fusion, NullSubject};

/// What realizing a language needs beyond its lexicon: where its words stand
/// beside their heads, what agrees with what, how an unlisted word is written,
/// what fuses, how a relative clause opens, which relations decide case, and
/// whether a clause can go without a subject.
///
/// Everything a language shares with another lives in a type here; what is left
/// is data. German and Spanish differ by one order rule (where the adjective
/// stands), one agreement feature (gender), and whether the finite verb must be
/// second -- not by a different mechanism.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageProfile {
    pub order: Linearization,
    pub agreement: Agreement,
    /// Productive inflections for words the lexicon does not list.
    pub suffixes: Vec<SuffixRule>,
    /// Runs of words the language writes as one token.
    pub fusions: Vec<Fusion>,
    /// The lemmas a language relativizes with: *that*, *which*, *que*.
    pub relatives: Vec<String>,
    /// Relations that decide a word's case, for words whose paradigm has one.
    pub case: Vec<(UniversalRelation, Feature)>,
    /// When a clause may stand without its subject.
    pub null_subject: NullSubject,
}

/// The rules every profile here agrees on: the thirty-odd relations that place
/// a word the same way in English, Spanish and German. A profile puts its own
/// exceptions first -- the table is read top to bottom -- and then these.
fn shared() -> Vec<Rule> {
    vec![
        Rule::before(UniversalRelation::Case, 0),
        Rule::before(UniversalRelation::Det, 1),
        Rule::before(UniversalRelation::Clf, 1),
        Rule::before(UniversalRelation::Nummod, 2),
        Rule::before(UniversalRelation::Nsubj, 4),
        Rule::before(UniversalRelation::Cop, 5),
        Rule::before(UniversalRelation::Aux, 6),
        Rule::before(UniversalRelation::Mark, 0),
        Rule::before(UniversalRelation::Cc, 0),
        Rule::before(UniversalRelation::Fixed, 1),
        Rule::before(UniversalRelation::Flat, 1),
        Rule::before(UniversalRelation::List, 1),
        Rule::before(UniversalRelation::Vocative, 1),
        Rule::before(UniversalRelation::Discourse, 1),
        Rule::after(UniversalRelation::Iobj, 0),
        Rule::after(UniversalRelation::Obj, 1),
        Rule::after(UniversalRelation::Obl, 2),
        Rule::after(UniversalRelation::Advmod, 3),
        Rule::after(UniversalRelation::Acl, 4),
        Rule::after(UniversalRelation::Ccomp, 4),
        Rule::after(UniversalRelation::Conj, 4),
        Rule::after(UniversalRelation::Expl, 4),
        Rule::after(UniversalRelation::Xcomp, 4),
        Rule::after(UniversalRelation::Advcl, 5),
        Rule::after(UniversalRelation::Appos, 5),
        Rule::after(UniversalRelation::Compound, 5),
        Rule::after(UniversalRelation::Csubj, 5),
        Rule::after(UniversalRelation::Dep, 5),
        Rule::after(UniversalRelation::Dislocated, 5),
        Rule::after(UniversalRelation::Goeswith, 5),
        Rule::after(UniversalRelation::Nmod, 5),
        Rule::after(UniversalRelation::Orphan, 5),
        Rule::after(UniversalRelation::Parataxis, 5),
        Rule::after(UniversalRelation::Reparandum, 5),
        Rule::after(UniversalRelation::Punct, 9),
    ]
}

/// A UD feature written out, for the tables below.
fn feature(text: &str) -> Feature {
    text.parse().expect("a UD feature")
}

impl LanguageProfile {
    /// English: adjectives before their noun, both objects after the verb, an
    /// imperative may stand without a subject, and pronouns show case.
    pub fn english() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &["Number"],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            ),
            suffixes: vec![
                SuffixRule::replacing(&["Number=Plur"], &["fe"], "ves"),
                SuffixRule::replacing(&["Number=Plur"], &["y"], "ies"),
                SuffixRule::new(&["Number=Plur"], &["s", "x", "z", "ch", "sh"], "es"),
                SuffixRule::new(&["Number=Plur"], &[], "s"),
                SuffixRule::new(&["Number=Sing", "Person=3", "Tense=Pres"], &[], "s"),
            ],
            fusions: Vec::new(),
            relatives: vec![
                "that".to_string(),
                "which".to_string(),
                "who".to_string(),
                "whom".to_string(),
            ],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
        }
    }

    /// Spanish: adjectives after their noun, clitics before a finite verb and
    /// fused after an imperative, gender and number agreeing both ways, a
    /// subject that may be dropped, and two contractions.
    pub fn spanish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Nsubj, 0).only(&["Prominence=Foc"]),
            Rule::after(UniversalRelation::Iobj, 0).when_head(&["Mood=Imp"]),
            Rule::after(UniversalRelation::Obj, 1).when_head(&["Mood=Imp"]),
            Rule::after(UniversalRelation::Iobj, 0).when_head(&["VerbForm=Inf"]),
            Rule::after(UniversalRelation::Obj, 1).when_head(&["VerbForm=Inf"]),
            Rule::after(UniversalRelation::Iobj, 0).when_head(&["VerbForm=Ger"]),
            Rule::after(UniversalRelation::Obj, 1).when_head(&["VerbForm=Ger"]),
            // A clitic whose verb is finite stays a word, before it.
            Rule::before(UniversalRelation::Iobj, 0).only(&["Clitic=Yes"]),
            Rule::before(UniversalRelation::Obj, 1).only(&["Clitic=Yes"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &["Gender", "Number"],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, uast_core::UPos::Adj)]),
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
                SuffixRule::replacing(&["Gender=Fem", "Number=Plur"], &["z"], "ces"),
                SuffixRule::replacing(&["Number=Plur"], &["z"], "ces"),
            ],
            fusions: vec![
                Fusion::new(&["de", "el"], "del"),
                Fusion::new(&["a", "el"], "al"),
                Fusion::new(&["da", "me", "lo"], "dámelo"),
            ],
            relatives: vec![
                "que".to_string(),
                "quien".to_string(),
                "quienes".to_string(),
                "cual".to_string(),
            ],
            case: vec![
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
        }
    }

    /// German: adjectives before their noun, the finite verb second in a main
    /// clause, a separable particle at the end of it, three genders and four
    /// cases.
    pub fn german() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 0),
            Rule::after(UniversalRelation::Compound, 9),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After).verb_second(),
            agreement: Agreement::new(
                &["Gender", "Number", "Case"],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            ),
            suffixes: vec![
                SuffixRule::new(&["Number=Plur"], &[], "e"),
                SuffixRule::replacing(&["Number=Plur"], &["er"], "er"),
            ],
            fusions: Vec::new(),
            relatives: vec![],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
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
            LanguageProfile::english()
                .order
                .key(&word("amod", &[]), None),
            (Side::Before, 3)
        );
        assert_eq!(
            LanguageProfile::spanish()
                .order
                .key(&word("amod", &[]), None),
            (Side::After, 1)
        );
        assert_eq!(LanguageProfile::english().agreement.marked.len(), 1);
        assert_eq!(LanguageProfile::spanish().agreement.marked.len(), 2);
    }

    #[test]
    fn a_focused_subject_stands_after_the_verb() {
        let spanish = LanguageProfile::spanish();
        assert_eq!(
            spanish.order.key(&word("nsubj", &[]), None),
            (Side::Before, 4)
        );
        assert_eq!(
            spanish.order.key(&word("nsubj", &["Prominence=Foc"]), None),
            (Side::After, 0)
        );
    }

    #[test]
    fn a_relation_neither_names_takes_the_default_side() {
        assert_eq!(
            LanguageProfile::spanish()
                .order
                .key(&word("parataxis", &[]), None)
                .0,
            Side::After
        );
    }
}
