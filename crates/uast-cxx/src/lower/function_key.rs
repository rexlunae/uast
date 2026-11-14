use crate::sema::EntityId;

/// What a lowered function is lowered from: the declaration with its body,
/// and the spelling of the template arguments it was made for (empty for a
/// function that is not a template or a member of one).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FunctionKey {
    pub(crate) definition: EntityId,
    pub(crate) arguments: String,
}
