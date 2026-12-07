//! Python's own types that the library knows by name.

use crate::library::kind::Kind;
use uast_eval::Native;

/// One of Python's own types, held here as a native under the name the
/// program knows it by (`int`, `zip`, `property`), or one of those that
/// have no class of their own ([`Kind`]). A native is told to be one by
/// its name, which [`of`](Self::of) reads once; past that the library
/// works with the variant, and the name is only shown or looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BuiltinType {
    Str,
    Bytes,
    Bytearray,
    Int,
    Float,
    Bool,
    Tuple,
    Frozenset,
    List,
    Dict,
    Set,
    Type,
    Object,
    Enumerate,
    Zip,
    Map,
    Filter,
    Slice,
    Property,
    StaticMethod,
    ClassMethod,
    /// A type of values that have no class of their own here.
    Kind(Kind),
}

impl BuiltinType {
    /// Those a class of the program can derive from, which the class then
    /// keeps a value of (see `builtins::type_class`).
    pub(crate) const DERIVABLE: [BuiltinType; 9] = [
        BuiltinType::Str,
        BuiltinType::Bytes,
        BuiltinType::Int,
        BuiltinType::Float,
        BuiltinType::Tuple,
        BuiltinType::Frozenset,
        BuiltinType::List,
        BuiltinType::Dict,
        BuiltinType::Set,
    ];

    /// The type's own name, as the program knows it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            BuiltinType::Str => "str",
            BuiltinType::Bytes => "bytes",
            BuiltinType::Bytearray => "bytearray",
            BuiltinType::Int => "int",
            BuiltinType::Float => "float",
            BuiltinType::Bool => "bool",
            BuiltinType::Tuple => "tuple",
            BuiltinType::Frozenset => "frozenset",
            BuiltinType::List => "list",
            BuiltinType::Dict => "dict",
            BuiltinType::Set => "set",
            BuiltinType::Type => "type",
            BuiltinType::Object => "object",
            BuiltinType::Enumerate => "enumerate",
            BuiltinType::Zip => "zip",
            BuiltinType::Map => "map",
            BuiltinType::Filter => "filter",
            BuiltinType::Slice => "slice",
            BuiltinType::Property => "property",
            BuiltinType::StaticMethod => "staticmethod",
            BuiltinType::ClassMethod => "classmethod",
            BuiltinType::Kind(kind) => kind.name(),
        }
    }

    /// The type whose own name is `name`.
    pub(crate) fn from_name(name: &str) -> Option<BuiltinType> {
        Some(match name {
            "str" => BuiltinType::Str,
            "bytes" => BuiltinType::Bytes,
            "bytearray" => BuiltinType::Bytearray,
            "int" => BuiltinType::Int,
            "float" => BuiltinType::Float,
            "bool" => BuiltinType::Bool,
            "tuple" => BuiltinType::Tuple,
            "frozenset" => BuiltinType::Frozenset,
            "list" => BuiltinType::List,
            "dict" => BuiltinType::Dict,
            "set" => BuiltinType::Set,
            "type" => BuiltinType::Type,
            "object" => BuiltinType::Object,
            "enumerate" => BuiltinType::Enumerate,
            "zip" => BuiltinType::Zip,
            "map" => BuiltinType::Map,
            "filter" => BuiltinType::Filter,
            "slice" => BuiltinType::Slice,
            "property" => BuiltinType::Property,
            "staticmethod" => BuiltinType::StaticMethod,
            "classmethod" => BuiltinType::ClassMethod,
            other => BuiltinType::Kind(Kind::from_name(other)?),
        })
    }

    /// The type the native `native` is by its name, if any.
    pub(crate) fn of(native: &Native) -> Option<BuiltinType> {
        BuiltinType::from_name(&native.name)
    }

    /// Whether the native `native` is this type by its name: what
    /// [`of`](Self::of) would say, asked of this type alone.
    pub(crate) fn is(self, native: &Native) -> bool {
        *native.name == *self.name()
    }

    /// Whether a class of the program can derive from it.
    pub(crate) fn derivable(self) -> bool {
        BuiltinType::DERIVABLE.contains(&self)
    }

    /// Whether its objects make each element when it is asked for.
    pub(crate) fn lazy(self) -> bool {
        matches!(
            self,
            BuiltinType::Enumerate | BuiltinType::Zip | BuiltinType::Map | BuiltinType::Filter
        )
    }

    /// Whether a native of its name is a type by that name alone, rather
    /// than by being marked as one: those a class can derive from, `bool`,
    /// `object`, `type`, and the lazy iterators.
    pub(crate) fn known_by_name(self) -> bool {
        self.derivable()
            || self.lazy()
            || matches!(
                self,
                BuiltinType::Bool | BuiltinType::Object | BuiltinType::Type
            )
    }

    /// Whether its values change, so that `__init__`, not `__new__`, gives
    /// them.
    pub(crate) fn mutable(self) -> bool {
        matches!(
            self,
            BuiltinType::List | BuiltinType::Dict | BuiltinType::Set
        )
    }
}

impl std::fmt::Display for BuiltinType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::BuiltinType;
    use crate::library::kind::Kind;

    #[test]
    fn names_parse_back() {
        let own = [
            BuiltinType::Str,
            BuiltinType::Bytes,
            BuiltinType::Bytearray,
            BuiltinType::Int,
            BuiltinType::Float,
            BuiltinType::Bool,
            BuiltinType::Tuple,
            BuiltinType::Frozenset,
            BuiltinType::List,
            BuiltinType::Dict,
            BuiltinType::Set,
            BuiltinType::Type,
            BuiltinType::Object,
            BuiltinType::Enumerate,
            BuiltinType::Zip,
            BuiltinType::Map,
            BuiltinType::Filter,
            BuiltinType::Slice,
            BuiltinType::Property,
            BuiltinType::StaticMethod,
            BuiltinType::ClassMethod,
        ];
        for t in own.into_iter().chain(Kind::ALL.map(BuiltinType::Kind)) {
            assert_eq!(BuiltinType::from_name(t.name()), Some(t), "{t}");
        }
        assert_eq!(BuiltinType::from_name("ArgumentParser"), None);
    }
}
