//! Which descriptor a native made by `staticmethod` or `classmethod` is.

use crate::library::builtin_type::BuiltinType;

/// What a native made by `staticmethod(f)` or `classmethod(f)` is, kept in
/// it as [`HiddenMember::Descriptor`](HiddenMember::Descriptor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum DescriptorKind {
    /// `staticmethod(f)`.
    Static,
    /// `classmethod(f)`.
    Class,
}

impl DescriptorKind {
    /// The type of Python's that makes this kind of descriptor.
    pub(crate) fn builtin_type(self) -> BuiltinType {
        match self {
            DescriptorKind::Static => BuiltinType::StaticMethod,
            DescriptorKind::Class => BuiltinType::ClassMethod,
        }
    }
}
