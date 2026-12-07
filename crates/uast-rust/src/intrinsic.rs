//! The functions of the runtime that the lowering calls where Rust's
//! syntax means something the semantic layer has no construct of its own
//! for.
//!
//! The IR names one as a free name, `$add`, which the interpreter resolves
//! through the host's globals; the prelude, written in Rust, calls the same
//! function as `__rt_add`. Those spellings are made by [`Intrinsic`]'s
//! `Display` and read back by [`Intrinsic::from_global`], and nowhere else.

use std::fmt;

macro_rules! intrinsics {
    ($($variant:ident => $name:literal,)*) => {
        /// A function of the runtime the lowering or the prelude calls.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum Intrinsic {
            $($variant,)*
        }

        impl Intrinsic {
            /// The name without its prefix: `add`.
            pub(crate) const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }

            /// The intrinsic named `name` without its prefix, if there is one.
            pub(crate) fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

intrinsics! {
    StructType => "struct_type",
    EnumType => "enum_type",
    Impl => "impl",
    Trait => "trait",
    Struct => "struct",
    Is => "is",
    IsTuple => "is_tuple",
    PatternEqual => "pattern_equal",
    FieldFromEnd => "field_from_end",
    FromEnd => "from_end",
    Middle => "middle",
    Length => "length",
    Index => "index",
    SliceMethod => "slice_method",
    StdItem => "std_item",
    MembersOrNone => "members_or_none",
    SetIndex => "set_index",
    Repeat => "repeat",
    Range => "range",
    Array => "array",
    Held => "held",
    SetField => "set_field",
    Ref => "ref",
    Previous => "previous",
    ModuleItems => "module_items",
    RefField => "ref_field",
    RefIndex => "ref_index",
    Deref => "deref",
    DerefSet => "deref_set",
    Char => "char",
    Cstr => "cstr",
    Cast => "cast",
    Compare => "compare",
    Add => "add",
    AddAssign => "add_assign",
    Div => "div",
    BitAnd => "bitand",
    BitOr => "bitor",
    BitXor => "bitxor",
    Not => "not",
    IntoIter => "into_iter",
    IsNone => "is_none",
    IsBreak => "is_break",
    Residual => "residual",
    Output => "output",
    Default => "default",
    OptionIter => "option_iter",
    OptionMethod => "option_method",
    ContextError => "context_error",
    Panic => "panic",
    Print => "print",
    Format => "format",
    AsStr => "as_str",
    AssertEqual => "assert_equal",
    Cfg => "cfg",
    CompileEnv => "compile_env",
    Concat => "concat",
    Include => "include",
    Dbg => "dbg",
}

impl Intrinsic {
    /// The intrinsic a global name stands for: `$add` as the IR names it,
    /// or `__rt_add` as the prelude does.
    pub(crate) fn from_global(name: &str) -> Option<Self> {
        name.strip_prefix('$')
            .or_else(|| name.strip_prefix("__rt_"))
            .and_then(Self::from_name)
    }
}

/// The name the IR calls it by: `$add`.
impl fmt::Display for Intrinsic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "${}", self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::Intrinsic;

    #[test]
    fn names_read_back() {
        for name in ["$add", "__rt_add"] {
            assert_eq!(Intrinsic::from_global(name), Some(Intrinsic::Add));
        }
        assert_eq!(Intrinsic::Add.to_string(), "$add");
        assert_eq!(
            Intrinsic::from_global(&Intrinsic::StructType.to_string()),
            Some(Intrinsic::StructType)
        );
        assert_eq!(Intrinsic::from_global("$nothing"), None);
        assert_eq!(Intrinsic::from_global("add"), None);
    }
}
