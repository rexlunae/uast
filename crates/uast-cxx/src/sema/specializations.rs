use std::collections::HashMap;
use std::rc::Rc;

use super::{Arg, EntityId};

/// What a class template is specialized as.
#[derive(Debug, Clone, Default)]
pub struct Specializations {
    pub partial: Vec<EntityId>,
    pub explicit: Vec<EntityId>,
    /// Specializations by their arguments: explicit ones once their
    /// arguments are known, and those made from the template.
    pub by_arguments: HashMap<Rc<[Arg]>, EntityId>,
    /// Whether the explicit specializations' arguments have been read.
    pub explicit_known: bool,
}
