use super::{CandidateKind, PointerUse};
use crate::{FallbackReason, Place, ValueType};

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
    /// Whether it reaches several values one after another, a run, and
    /// not one: it is indexed, or passed on to where it is.
    pub(crate) several: bool,
    /// For the address of an array, or of the first element of one: the
    /// array, and the type of its elements. The elements are a run the
    /// address is the start of.
    pub(crate) spans: Option<(Place, ValueType)>,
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

    /// Whether a reference to a run of `element`s may be given what this
    /// reaches, as it stands: the run starts where this points, and is the
    /// whole of what this points into. That is so of a run with the same
    /// elements, of the address of an array of them or of its first
    /// element, of the address of one of them that is no element of an
    /// array (a run of one), and of the owner of one or of a run of them. It is not so of the
    /// address of an element further into an array, which has elements
    /// before it that such a run would not have.
    pub(crate) fn starts_run(&self, element: ValueType) -> bool {
        match &self.kind {
            CandidateKind::Parameter { .. } => self.several && self.target == Some(element),
            CandidateKind::Owner { .. } => self.target == Some(element),
            CandidateKind::Lent { .. } => false,
            CandidateKind::Local { place } => match &self.spans {
                Some((_, of)) => *of == element,
                None => {
                    self.target == Some(element)
                        && !matches!(place.path.last(), Some(crate::Projection::Index(_)))
                }
            },
        }
    }

    /// The variable a local candidate is the address of.
    pub(crate) fn root(&self) -> Option<&str> {
        match &self.kind {
            CandidateKind::Local { place } => Some(&place.root),
            CandidateKind::Parameter { .. }
            | CandidateKind::Owner { .. }
            | CandidateKind::Lent { .. } => None,
        }
    }
}
