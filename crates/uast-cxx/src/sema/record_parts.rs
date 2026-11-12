use std::rc::Rc;

use crate::syntax::{Attribute, Base, Declaration, Name, RecordKind};

/// The parts of a record declaration.
pub(crate) struct RecordParts {
    pub(crate) kind: RecordKind,
    pub(crate) name: Option<Name>,
    pub(crate) bases: Vec<Base>,
    pub(crate) members: Option<Vec<Declaration>>,
    /// Whether it is declared `final` (or `sealed`).
    pub(crate) final_: bool,
    pub(crate) at: usize,
    pub(crate) attributes: Rc<[Attribute]>,
}
