//! The name CPython gives a type it writes in C that the library here
//! writes as a class: `types.SimpleNamespace`, where the class is called
//! `SimpleNamespace`.

use uast_eval::{Class, Value};

/// The member under which such a class keeps the name CPython gives the
/// type it stands for, which messages and the class's repr use in place
/// of its own name. It is kept beside the class's members, never among
/// them (`vars(cls)` leaves it out), and only the class's own: a class
/// deriving from it is named as itself, as CPython names it.
pub(crate) const TYPE_NAME: &str = "$type_name";

/// The name CPython's messages give `class`: the C type's, for a class
/// standing for one, else its own.
pub(crate) fn of_class(class: &Class) -> String {
    match class.members.borrow().get_str(TYPE_NAME) {
        Some(Value::Str(name)) => name.to_string(),
        _ => class.name.to_string(),
    }
}

/// Whether `class` stands for a C type of CPython's, named apart.
pub(crate) fn is_named(class: &Class) -> bool {
    matches!(
        class.members.borrow().get_str(TYPE_NAME),
        Some(Value::Str(_))
    )
}
