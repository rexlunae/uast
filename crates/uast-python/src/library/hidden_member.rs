//! The members the host keeps in classes and natives beside those Python
//! gives them.

/// A member the host keeps beside a class's or a native's own, under a name
/// no Python program can spell (it starts with `$`). The name is the key in
/// the member map, which holds text; [`key`](Self::key) is the one place it
/// is spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum HiddenMember {
    /// The built-in a class deriving from one of Python's types stands for.
    Builtin,
    /// What marks a built-in exception class with its family.
    Exception,
    /// The name CPython gives the C type a class stands for.
    TypeName,
    /// A class's metaclass, when it has one other than `type`.
    Metaclass,
    /// The class a named tuple type was made from.
    Base,
    /// What marks a native as a named tuple type.
    NamedTuple,
    /// The properties a named tuple's fields are.
    Fields,
    /// The `__new__` a named tuple type was given.
    New,
    /// Which of `staticmethod` and `classmethod` made a native.
    Descriptor,
    /// What marks a native as a type of Python's, rather than a function.
    Kind,
    /// The value of the Python type an object's class derives from.
    Value,
    /// The object a bound built-in method belongs to.
    Owner,
}

impl HiddenMember {
    /// The key this member is kept under.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            HiddenMember::Builtin => "$builtin",
            HiddenMember::Exception => "$exception",
            HiddenMember::TypeName => "$type_name",
            HiddenMember::Metaclass => "$metaclass",
            HiddenMember::Base => "$base",
            HiddenMember::NamedTuple => "$namedtuple",
            HiddenMember::Fields => "$fields",
            HiddenMember::New => "$new",
            HiddenMember::Descriptor => "$descriptor",
            HiddenMember::Kind => "$kind",
            HiddenMember::Value => "$value",
            HiddenMember::Owner => "$owner",
        }
    }
}
