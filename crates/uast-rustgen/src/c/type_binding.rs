#[allow(unused_imports)]
use super::*;

/// How one type of a `static` prototype binds when an included header
/// expands inside a namespace: the record stays where it was written (`::`
/// or a typedef fixed outside the included header), or its tag name is
/// looked up from the namespace its written name binds in — the prototype's
/// own namespace, or the declaration namespace of a movable header typedef.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TypeBinding {
    /// Keep the record bound where the type was written.
    Pinned,
    /// Rebind the record's tag from `namespace`, mapped into the include.
    Rebind { namespace: Vec<String> },
}
