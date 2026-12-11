use serde::{Deserialize, Serialize};

/// What a clause needs to be a clause.
///
/// English, Spanish and German want a verb or a copula: "The house is big"
/// has one, and "The house big" is not a sentence. Russian and Ukrainian
/// write a present-tense nominal predicate with no verb at all --
/// «Книга большая», *the book is big* -- so the predicate is the adjective
/// and what a reader looks for is not a verb but whatever closes the clause.
///
/// Making that a property of the profile is what lets one reader read both: a
/// language that needs a verb says so, and one that does not takes the last
/// phrase it finds as the predicate rather than failing on a missing verb.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Predicate {
    /// A verb or a copula, always stated: English, Spanish, German.
    #[default]
    Verbal,
    /// A nominal predicate with no verb in the present tense: the adjective or
    /// noun that says what the subject is, as Russian's «Книга большая».
    Bare,
}

impl Predicate {
    /// Whether a clause needs a verb or a copula to be one.
    ///
    /// ```
    /// use uast_natural_language::Predicate;
    ///
    /// assert!(Predicate::Verbal.needs_a_verb());
    /// assert!(!Predicate::Bare.needs_a_verb());
    /// ```
    pub fn needs_a_verb(self) -> bool {
        self == Predicate::Verbal
    }
}
