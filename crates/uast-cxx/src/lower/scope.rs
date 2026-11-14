use super::{Cleanup, Local};
use crate::sema::EntityId;

/// A block's scope: the locals it declares, the objects to destroy when
/// it ends, in the order they were made, and the scope names were looked
/// up in when it began, which its end goes back to (aliases it declares
/// end with it).
#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    pub(crate) locals: Vec<Local>,
    pub(crate) cleanups: Vec<Cleanup>,
    pub(crate) names: Option<EntityId>,
}
