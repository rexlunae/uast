//! The type codes an `array.array` is made with.

use std::fmt;

/// What each item of an array is, as its type code names it: one of the C
/// types the module stores. The character codes `u` and `w` are not among
/// them; the module refuses them as not implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ArrayCode {
    /// `b`
    SignedChar,
    /// `B`
    UnsignedChar,
    /// `h`
    Short,
    /// `H`
    UnsignedShort,
    /// `i`
    Int,
    /// `I`
    UnsignedInt,
    /// `l`
    Long,
    /// `L`
    UnsignedLong,
    /// `q`
    LongLong,
    /// `Q`
    UnsignedLongLong,
    /// `f`
    Float,
    /// `d`
    Double,
}

impl ArrayCode {
    /// The type code `letter` names; `None` for any other text.
    pub(crate) fn from_letter(letter: &str) -> Option<Self> {
        Some(match letter {
            "b" => Self::SignedChar,
            "B" => Self::UnsignedChar,
            "h" => Self::Short,
            "H" => Self::UnsignedShort,
            "i" => Self::Int,
            "I" => Self::UnsignedInt,
            "l" => Self::Long,
            "L" => Self::UnsignedLong,
            "q" => Self::LongLong,
            "Q" => Self::UnsignedLongLong,
            "f" => Self::Float,
            "d" => Self::Double,
            _ => return None,
        })
    }

    /// The letter that names it.
    pub(crate) fn letter(self) -> &'static str {
        match self {
            Self::SignedChar => "b",
            Self::UnsignedChar => "B",
            Self::Short => "h",
            Self::UnsignedShort => "H",
            Self::Int => "i",
            Self::UnsignedInt => "I",
            Self::Long => "l",
            Self::UnsignedLong => "L",
            Self::LongLong => "q",
            Self::UnsignedLongLong => "Q",
            Self::Float => "f",
            Self::Double => "d",
        }
    }
}

impl fmt::Display for ArrayCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.letter())
    }
}

#[cfg(test)]
mod tests {
    use super::ArrayCode;

    #[test]
    fn each_letter_names_one_code() {
        for letter in "bBhHiIlLqQfd".chars().map(String::from) {
            let code = ArrayCode::from_letter(&letter).expect("a type code");
            assert_eq!(code.letter(), letter);
        }
        for other in ["u", "w", "", "bb", "x"] {
            assert_eq!(ArrayCode::from_letter(other), None);
        }
    }
}
