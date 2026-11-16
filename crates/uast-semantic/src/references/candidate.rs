use super::{CandidateKind, PointerUse};
use crate::{FallbackReason, ValueType};

/// A pointer that is a reference to one value unless a use of it says
/// otherwise.
#[derive(Debug, Clone)]
pub(crate) struct Candidate {
    /// The index of its function in the program.
    pub(crate) function: usize,
    /// Its name there.
    pub(crate) name: String,
    pub(crate) kind: CandidateKind,
    /// The type of the value it reaches, when that is known.
    pub(crate) target: Option<ValueType>,
    pub(crate) uses: Vec<PointerUse>,
    /// Why it is not a reference, once that is found.
    pub(crate) dead: Option<FallbackReason>,
    /// Whether the address may outlive the call it was passed to, or be
    /// used in ways that were not followed: it is stored, returned,
    /// compared, computed with, or passed on to where that may happen.
    pub(crate) leaks: bool,
    /// For the address of a variable or of a part of one: how many bytes
    /// into the variable that is.
    pub(crate) base: u64,
    /// Whether the value is written through it.
    pub(crate) mutable: bool,
    /// Whether it may be null.
    pub(crate) nullable: bool,
    /// For a parameter: whether its function ends the life of what it is
    /// passed, itself or by passing it on to one that does, so that a call
    /// moves an owner into it.
    pub(crate) takes: bool,
}

impl Candidate {
    pub(crate) fn kill(&mut self, reason: FallbackReason) -> bool {
        if self.dead.is_some() {
            return false;
        }
        self.dead = Some(reason);
        true
    }

    /// Whether it is, if it stands, the one holder of what it reaches: an
    /// owner, or a parameter an owner is moved into.
    pub(crate) fn owns(&self) -> bool {
        self.kind.is_owner() || self.takes
    }

    pub(crate) fn live(&self) -> bool {
        self.dead.is_none()
    }

    /// The variable a local candidate is the address of.
    pub(crate) fn root(&self) -> Option<&str> {
        match &self.kind {
            CandidateKind::Local { place } => Some(&place.root),
            CandidateKind::Parameter { .. } | CandidateKind::Owner { .. } => None,
        }
    }
}
