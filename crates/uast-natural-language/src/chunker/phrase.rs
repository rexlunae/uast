use uast_core::UniversalRelation;

use crate::CaseMarker;

/// One phrase of a verb-final clause: its head noun, and the particle that
/// follows it, if one does.
pub(super) struct Phrase {
    pub(super) noun: usize,
    /// The particle that follows it, if one does: where it is, and what it
    /// says.
    pub(super) marker: Option<(usize, CaseMarker)>,
    /// Whether the phrase carries an additive focus particle (`も`) that
    /// suppresses core nominative/accusative case particles (`が`/`を`).
    pub(super) focus_also: bool,
}

/// What a particle says a phrase is, when the particle names a relation: が is
/// the subject, を the object, に the dative, の the possessor, と what is
/// coordinated with it.
pub(super) fn phrase_role(marker: &CaseMarker) -> Option<UniversalRelation> {
    marker
        .relation
        .filter(|relation| !matches!(relation, UniversalRelation::Conj | UniversalRelation::Nmod))
}
