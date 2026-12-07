//! What shape a struct or variant has, which decides how it is built,
//! matched and shown.

use std::fmt;
use std::rc::Rc;
use uast_eval::{Class, Map, Value};

/// The shape of one of the program's structs, enums or variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ClassKind {
    /// No fields: `struct Marker;`, `None`. Its one value is made with it.
    Unit,
    /// Fields by position: `struct Meters(f64);`.
    Tuple,
    /// Fields by name: `struct Point { x: i32 }`.
    Named,
    /// An enum, whose members are its variants.
    Enum,
}

impl ClassKind {
    /// The kind as the lowering passes it to `$struct_type` and
    /// `$enum_type`.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Unit => "unit",
            Self::Tuple => "tuple",
            Self::Named => "named",
            Self::Enum => "enum",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "unit" => Self::Unit,
            "tuple" => Self::Tuple,
            "named" => Self::Named,
            "enum" => Self::Enum,
            _ => return None,
        })
    }
}

impl fmt::Display for ClassKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The class member a struct's or variant's class holds its kind in.
const MEMBER: &str = "$kind";

impl ClassKind {
    /// The kind of a class made by `$struct_type` or `$enum_type`; none
    /// for any other class.
    pub(crate) fn of(class: &Class) -> Option<Self> {
        class
            .member(MEMBER)
            .and_then(|v| v.opaque::<Self>().copied())
    }

    /// Records this as `class`'s kind.
    pub(crate) fn mark(self, members: &mut Map) {
        members.insert_str(MEMBER, Value::Opaque(Rc::new(self)));
    }
}
