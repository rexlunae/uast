use std::rc::Rc;

use super::PendingKind;
use crate::sema::{EntityId, Env};

/// A function named for a call, whose body is still to be lowered.
#[derive(Debug, Clone)]
pub(crate) struct Pending {
    /// The name the call uses.
    pub(crate) name: String,
    /// The translation unit whose declarations it is lowered from.
    pub(crate) unit: usize,
    /// The declaration with its body; for a default constructor made for
    /// a class, the class's definition.
    pub(crate) definition: EntityId,
    pub(crate) kind: PendingKind,
    /// The template parameters' values it is made for.
    pub(crate) env: Option<Rc<Env>>,
}
