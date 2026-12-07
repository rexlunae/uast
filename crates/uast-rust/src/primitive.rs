//! Rust's primitive types, which the runtime meets as the text of a type
//! the program wrote (`u8`, `f64`, `bool`) and tells apart by their bits.
//!
//! The text is read once, by [`Primitive::from_name`], and the spelling is
//! made by [`Primitive::as_str`], and nowhere else.

use std::fmt;

macro_rules! primitives {
    ($($variant:ident => $name:literal,)*) => {
        /// A primitive type of Rust.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum Primitive {
            $($variant,)*
        }

        impl Primitive {
            /// The type as Rust writes it: `u8`.
            pub(crate) const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }

            /// The primitive type named `name`, if there is one.
            pub(crate) fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

primitives! {
    U8 => "u8",
    U16 => "u16",
    U32 => "u32",
    U64 => "u64",
    U128 => "u128",
    Usize => "usize",
    I8 => "i8",
    I16 => "i16",
    I32 => "i32",
    I64 => "i64",
    I128 => "i128",
    Isize => "isize",
    F32 => "f32",
    F64 => "f64",
    Bool => "bool",
    Char => "char",
    Str => "str",
}

impl Primitive {
    /// The integer types, unsigned then signed.
    pub(crate) const INTEGERS: &'static [Primitive] = &[
        Self::U8,
        Self::U16,
        Self::U32,
        Self::U64,
        Self::U128,
        Self::Usize,
        Self::I8,
        Self::I16,
        Self::I32,
        Self::I64,
        Self::I128,
        Self::Isize,
    ];

    /// The bits and signedness of an integer type; `usize` and `isize`
    /// are 64 bits wide.
    pub(crate) const fn integer(self) -> Option<(u32, bool)> {
        Some(match self {
            Self::U8 => (8, false),
            Self::U16 => (16, false),
            Self::U32 => (32, false),
            Self::U64 | Self::Usize => (64, false),
            Self::U128 => (128, false),
            Self::I8 => (8, true),
            Self::I16 => (16, true),
            Self::I32 => (32, true),
            Self::I64 | Self::Isize => (64, true),
            Self::I128 => (128, true),
            _ => return None,
        })
    }
}

impl fmt::Display for Primitive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
