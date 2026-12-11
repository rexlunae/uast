use serde::{Deserialize, Serialize};

use crate::LanguageProfile;

/// The shape a clause has, which decides how a reader finds its roles.
///
/// A reader that walked a sentence as subject, then verb, then object was
/// reading English's shape into every language. Japanese puts its verb last
/// and marks each phrase's role with a particle, so the sentence stops at its
/// second word under that reader -- the clause's *shape* is a fact about the
/// language, beside its order table, not a property of the reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ClauseOrder {
    /// The subject first, then the verb or copula, then what it asks for:
    /// English, Spanish and German. Roles come from place, with the markers
    /// where a language writes any.
    SubjectFirst,
    /// Every phrase before the verb, which is last; roles come from the
    /// particles that follow each phrase: Japanese.
    VerbLast,
    /// The verb first, then what it asks for, with no phrase before it: a
    /// verbal sentence in Arabic and in the other Semitic languages that put
    /// the verb at the head of the clause. The phrase that follows the verb
    /// is its subject, the next its object.
    VerbInitial,
}

impl ClauseOrder {
    /// The shape a language's clauses have. A language's order table says
    /// where its words stand; this says how its clauses are read, and the two
    /// are one fact: a verb-final language names its dependents *before* and
    /// its own predicate's parts *after* precisely because its phrases all
    /// come first.
    ///
    /// Every language but Japanese reads as it always did. Japanese is the
    /// one whose phrases are marked by particles and whose predicate is last,
    /// and it is named here rather than inferred: a hand-written table and a
    /// learned one both put a verb last, but a learned table says nothing
    /// about how a reader should find the verb, so the shape is stated where
    /// the language is stated.
    pub fn of(profile: &LanguageProfile) -> Self {
        profile.clause_order
    }
}
