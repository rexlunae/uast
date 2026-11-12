/// A fundamental type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    Void,
    Bool,
    /// `char`, which is signed on x86-64.
    Char,
    SignedChar,
    UnsignedChar,
    WChar,
    Char8,
    Char16,
    Char32,
    Short,
    UnsignedShort,
    Int,
    UnsignedInt,
    Long,
    UnsignedLong,
    LongLong,
    UnsignedLongLong,
    Int128,
    UnsignedInt128,
    Half,
    Float16,
    BFloat16,
    Float,
    Double,
    LongDouble,
    Float128,
    NullPtr,
}

impl Builtin {
    /// How C++ spells it.
    pub fn spelling(self) -> &'static str {
        use Builtin::*;
        match self {
            Void => "void",
            Bool => "bool",
            Char => "char",
            SignedChar => "signed char",
            UnsignedChar => "unsigned char",
            WChar => "wchar_t",
            Char8 => "char8_t",
            Char16 => "char16_t",
            Char32 => "char32_t",
            Short => "short",
            UnsignedShort => "unsigned short",
            Int => "int",
            UnsignedInt => "unsigned int",
            Long => "long",
            UnsignedLong => "unsigned long",
            LongLong => "long long",
            UnsignedLongLong => "unsigned long long",
            Int128 => "__int128",
            UnsignedInt128 => "unsigned __int128",
            Half => "__fp16",
            Float16 => "_Float16",
            BFloat16 => "__bf16",
            Float => "float",
            Double => "double",
            LongDouble => "long double",
            Float128 => "__float128",
            NullPtr => "std::nullptr_t",
        }
    }

    /// Its size and alignment in bytes on x86-64 Linux.
    pub fn size_align(self) -> (u64, u64) {
        use Builtin::*;
        match self {
            Void => (1, 1),
            Bool | Char | SignedChar | UnsignedChar | Char8 => (1, 1),
            Short | UnsignedShort | Char16 | Half | Float16 | BFloat16 => (2, 2),
            Int | UnsignedInt | WChar | Char32 | Float => (4, 4),
            Long | UnsignedLong | LongLong | UnsignedLongLong | Double | NullPtr => (8, 8),
            Int128 | UnsignedInt128 | LongDouble | Float128 => (16, 16),
        }
    }

    pub fn is_integer(self) -> bool {
        use Builtin::*;
        !matches!(
            self,
            Void | Half | Float16 | BFloat16 | Float | Double | LongDouble | Float128 | NullPtr
        )
    }

    pub fn is_signed(self) -> bool {
        use Builtin::*;
        matches!(
            self,
            Char | SignedChar | WChar | Short | Int | Long | LongLong | Int128
        )
    }

    /// The builtin a sequence of type keywords names, as written.
    pub fn from_keywords(words: &[impl AsRef<str>]) -> Option<Builtin> {
        use Builtin::*;
        let mut signed = false;
        let mut unsigned = false;
        let mut short = 0;
        let mut long = 0;
        let mut base: Option<&str> = None;
        for w in words {
            match w.as_ref() {
                "signed" | "__signed" | "__signed__" => signed = true,
                "unsigned" => unsigned = true,
                "short" => short += 1,
                "long" => long += 1,
                "const" | "volatile" | "__restrict" | "__restrict__" => {}
                other => base = Some(other),
            }
        }
        Some(match base {
            Some("void") => Void,
            Some("bool") | Some("_Bool") => Bool,
            Some("char") if unsigned => UnsignedChar,
            Some("char") if signed => SignedChar,
            Some("char") => Char,
            Some("wchar_t") => WChar,
            Some("char8_t") => Char8,
            Some("char16_t") => Char16,
            Some("char32_t") => Char32,
            Some("float") => Float,
            Some("double") if long > 0 => LongDouble,
            Some("double") => Double,
            Some("__int128") | Some("__int128_t") if unsigned => UnsignedInt128,
            Some("__int128") | Some("__int128_t") => Int128,
            Some("__uint128_t") => UnsignedInt128,
            Some("__fp16") => Half,
            Some("_Float16") => Float16,
            Some("__bf16") => BFloat16,
            Some("__float128") | Some("_Float128") => Float128,
            Some("int") | None => match (short, long, unsigned) {
                (0, 0, false) if base.is_none() && !signed => return None,
                (1, _, false) => Short,
                (1, _, true) => UnsignedShort,
                (0, 0, false) => Int,
                (0, 0, true) => UnsignedInt,
                (0, 1, false) => Long,
                (0, 1, true) => UnsignedLong,
                (0, _, false) => LongLong,
                (0, _, true) => UnsignedLongLong,
                _ => return None,
            },
            _ => return None,
        })
    }
}
