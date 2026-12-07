//! The name CPython gives a type it writes in C that the library here
//! writes as a class: `types.SimpleNamespace`, where the class is called
//! `SimpleNamespace`.

use crate::library::hidden_member::HiddenMember;
use uast_eval::{Class, Value};

/// The name CPython's messages give `class`: the C type's, for a class
/// standing for one, else its own.
pub(crate) fn of_class(class: &Class) -> String {
    match class.members.borrow().get_str(HiddenMember::TypeName.key()) {
        Some(Value::Str(name)) => name.to_string(),
        _ => class.name.to_string(),
    }
}

/// Whether `class` stands for a C type of CPython's, named apart.
pub(crate) fn is_named(class: &Class) -> bool {
    matches!(
        class.members.borrow().get_str(HiddenMember::TypeName.key()),
        Some(Value::Str(_))
    )
}
