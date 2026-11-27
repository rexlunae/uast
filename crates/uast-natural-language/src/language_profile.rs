use uast_core::{Agreement, Feature, Linearization, Rule, Side, SuffixRule, UniversalRelation};

use crate::{CaseMarking, Fusion, NullSubject, NumberFormat, Orthography, Spacing};

/// What realizing a language needs beyond its lexicon: where its words stand
/// beside their heads, what agrees with what, how an unlisted word is written,
/// what fuses, how a relative clause opens, which relations decide case,
/// whether a clause can go without a subject, and how the text it writes is
/// shaped -- spaced or not, capitalized or not, a number written one way or
/// another.
///
/// Everything a language shares with another lives in a type here; what is left
/// is data. German and Spanish differ by one order rule (where the adjective
/// stands), one agreement feature (gender), and whether the finite verb must be
/// second -- not by a different mechanism. Japanese differs in more: dependents
/// precede their head rather than following it, roles are marked by particles
/// rather than by position, and its orthography has no spaces and no case.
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
    /// What the clause's words stand on: particles after their phrase, or
    /// nothing at all.
    pub case_marking: CaseMarking,
    /// How separate words are written and cased.
    pub orthography: Orthography,
    /// How a number is written.
    pub numbers: NumberFormat,
    /// The features this language inflects a word for. A feature here that a
    /// word's paradigm cannot write is a missing form, and the realizer names
    /// it; a feature absent from here is one the language does not write at
    /// all -- Japanese has no `Number` on any word -- and a word asked for it
    /// is written as its headword.
    pub inflects: Vec<uast_core::FeatureName>,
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

/// The feature names a language's words inflect for, written out.
fn inflects(names: &[&str]) -> Vec<uast_core::FeatureName> {
    names
        .iter()
        .map(|name| name.parse().expect("a UD feature name"))
        .collect()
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
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: inflects(&[
                "Number", "Case", "Gender", "Tense", "Mood", "Person", "VerbForm",
            ]),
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
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: inflects(&["Number", "Case", "Gender", "Tense", "Mood", "Person"]),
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
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: inflects(&["Number", "Case", "Gender", "Tense", "Mood", "Person"]),
        }
    }

    /// Japanese: every dependent before its head, so the verb lands last; no
    /// agreement and no articles; a clause's roles marked by particles after
    /// the phrase rather than by the phrase's place; a subject may always be
    /// left out because the topic is the subject; written without spaces, in
    /// a script that has no case.
    ///
    /// Two things a relation table cannot say are recorded where they belong.
    /// Topic and focus are not a place a word stands: は marks a topic that a
    /// sentence may carry without its being the subject, and is read and
    /// written as the particle it is. And constituent order is *licensed* by
    /// the particles rather than ranked: 富士山が日本にある and 日本に富士山がある
    /// are the same predication, so the order given here is the unmarked one a
    /// realizer writes and the one a reader takes a marker-less phrase to have,
    /// not a constraint on what a Japanese sentence may say.
    ///
    /// ```no_run
    /// use uast_natural_language::LanguageProfile;
    ///
    /// let japanese = LanguageProfile::japanese();
    /// assert!(japanese.relatives.is_empty());
    /// ```
    pub fn japanese() -> Self {
        // Dependents before their head, root last, and the verb the predicate
        // itself. A language whose default is "before" puts a dependent the
        // table does not name before its head too -- which is why the root's
        // own parts, a copula (だ) and punctuation, are named here as *after*
        // it: they are what follows a Japanese predicate. The particles are
        // not named: a phrase and its は, の, と or に are written together by
        // the realizer, which is the one place that can say "right after this
        // very word".
        let rules = vec![
            Rule::after(UniversalRelation::Punct, 1),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Nummod, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Iobj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Nmod, 5).only(&["Case=Dat"]),
            Rule::before(UniversalRelation::Nmod, 6),
            Rule::before(UniversalRelation::Advmod, 7),
            Rule::before(UniversalRelation::Obl, 7),
            Rule::before(UniversalRelation::Advcl, 8),
            // What a predicate carries on -- である's で -- and what a copula
            // says of the subject -- 活火山 -- come last of all the root's
            // parts, with the auxiliary that closes them after: 活火山 + で +
            // ある.
            Rule::before(UniversalRelation::Aux, 9),
            Rule::before(UniversalRelation::Compound, 8),
            Rule::before(UniversalRelation::Cop, 8),
            // The linkers a phrase is marked with stand after it, and a
            // relation the table does not name stands before its head -- which
            // is why these three are named here and nowhere else.
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Conj, 0),
            // The coordinating と is written before the noun it introduces --
            // 山梨県 + と + 静岡県 -- where every other particle follows the
            // word it marks: 日本 + に.
            Rule::before(UniversalRelation::Cc, 0),
        ];
        Self {
            // A word the table does not name stands after its head, as the
            // particle that marks it does. The predicate is last because the
            // table says so: every phrase's relation stands before it.
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            case_marking: CaseMarking::particles(),
            orthography: Orthography {
                spacing: Spacing::None,
                cased: false,
            },
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageProfile;
    use uast_core::{Side, SyntacticWord, UPos, UniversalRelation};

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

    #[test]
    fn a_verb_final_language_puts_every_dependent_first_and_marks_them() {
        let japanese = LanguageProfile::japanese();
        // A named relation the table puts before its head, and the predicate
        // last because every phrase is.
        assert_eq!(
            japanese.order.key(&word("nsubj", &[]), None).0,
            Side::Before
        );
        assert_eq!(japanese.order.key(&word("obj", &[]), None).0, Side::Before);
        assert_eq!(japanese.order.key(&word("cop", &[]), None).0, Side::Before);
        assert_eq!(japanese.order.key(&word("punct", &[]), None).0, Side::After);
        // The particles follow the word they mark.
        assert_eq!(japanese.order.key(&word("case", &[]), None).0, Side::After);
        assert_eq!(japanese.order.key(&word("cc", &[]), None).0, Side::Before);
        // No agreement, no articles, no relative pronoun, no subject needed.
        assert!(japanese.case.is_empty());
        assert_eq!(japanese.null_subject, crate::NullSubject::Always);
        assert!(japanese.agreement.marked.is_empty());
        assert!(japanese.relatives.is_empty());
        // Roles come from the particles, and the text has no spaces or case.
        let topic = japanese
            .case_marking
            .marker("は")
            .expect("the topic particle");
        assert_eq!(topic.relation, None);
        assert_eq!(topic.feature.to_string(), "Prominence=Top");
        let subject = japanese.case_marking.marker("が").expect("が");
        assert_eq!(subject.relation, Some(UniversalRelation::Nsubj));
        assert!(!japanese.orthography.separates());
        assert!(!japanese.orthography.cased);
        // English and Spanish gained nothing: their text is unchanged.
        assert!(LanguageProfile::english().orthography.separates());
        assert!(LanguageProfile::english().orthography.cased);
        assert!(
            LanguageProfile::english()
                .case_marking
                .marker("は")
                .is_none()
        );
    }

    #[test]
    fn the_fitted_japanese_order_agrees_with_the_hand_written_one() {
        // The table is fitted from a treebank's own annotation: where each
        // relation stood. A hand-written table and a learned one that disagree
        // would mean one of them is wrong about Japanese.
        let sentence = uast_core::DependencyAnalysis::from_conllu(
            "1\t富士山\t富士山\tPROPN\t_\t_\t5\tnsubj\t_\t_\n\
             2\tは\tは\tADP\t_\t_\t1\tcase\t_\t_\n\
             3\t日本\t日本\tPROPN\t_\t_\t5\tnmod\t_\t_\n\
             4\tの\tの\tADP\t_\t_\t3\tcase\t_\t_\n\
             5\t活火山\t活火山\tNOUN\t_\t_\t6\tnsubj\t_\t_\n\
             6\tだ\tだ\tAUX\t_\t_\t0\troot\t_\t_\n\
             7\t。\t。\tPUNCT\t_\t_\t6\tpunct\t_\t_\n",
        )
        .expect("a well-formed analysis");
        let learned = uast_core::Linearization::learned(&[sentence]);
        // Where the table places each relation it saw, a Japanese treebank
        // agrees with the hand-written profile: dependents first.
        assert_eq!(learned.key(&word("nsubj", &[]), None).0, Side::Before);
        assert_eq!(learned.key(&word("nmod", &[]), None).0, Side::Before);
        assert_eq!(learned.key(&word("punct", &[]), None).0, Side::After);
        let japanese = LanguageProfile::japanese();
        assert_eq!(
            japanese.order.key(&word("nsubj", &[]), None).0,
            Side::Before
        );
        assert_eq!(japanese.order.key(&word("punct", &[]), None).0, Side::After);
        // A relation neither table saw in this sentence takes the default the
        // table was written with -- after its head, which is where a particle
        // stands.
        assert_eq!(japanese.order.otherwise, Side::After);
    }
}
