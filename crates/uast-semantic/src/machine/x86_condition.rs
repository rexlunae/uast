use super::{Flag, Value, flags};

/// An x86 condition code (`e`, `l`, `nbe` …): the test a `jcc`, `cmovcc` or `setcc`
/// makes of the flags. Each has several spellings, which [`from_name`](Self::from_name)
/// folds together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum X86Condition {
    /// `o`: overflow set.
    Overflow,
    /// `no`: overflow clear.
    NotOverflow,
    /// `b`, `c`, `nae`: unsigned below (carry set).
    Below,
    /// `ae`, `nb`, `nc`: unsigned above or equal (carry clear).
    AboveOrEqual,
    /// `e`, `z`: equal (zero set).
    Equal,
    /// `ne`, `nz`: not equal (zero clear).
    NotEqual,
    /// `be`, `na`: unsigned below or equal.
    BelowOrEqual,
    /// `a`, `nbe`: unsigned above.
    Above,
    /// `s`: sign set.
    Sign,
    /// `ns`: sign clear.
    NotSign,
    /// `l`, `nge`: signed less.
    Less,
    /// `ge`, `nl`: signed greater or equal.
    GreaterOrEqual,
    /// `le`, `ng`: signed less or equal.
    LessOrEqual,
    /// `g`, `nle`: signed greater.
    Greater,
}

impl X86Condition {
    /// The condition spelled `code` (lower case, the mnemonic's suffix), or `None`.
    pub(crate) fn from_name(code: &str) -> Option<Self> {
        Some(match code {
            "o" => Self::Overflow,
            "no" => Self::NotOverflow,
            "b" | "c" | "nae" => Self::Below,
            "ae" | "nb" | "nc" => Self::AboveOrEqual,
            "e" | "z" => Self::Equal,
            "ne" | "nz" => Self::NotEqual,
            "be" | "na" => Self::BelowOrEqual,
            "a" | "nbe" => Self::Above,
            "s" => Self::Sign,
            "ns" => Self::NotSign,
            "l" | "nge" => Self::Less,
            "ge" | "nl" => Self::GreaterOrEqual,
            "le" | "ng" => Self::LessOrEqual,
            "g" | "nle" => Self::Greater,
            _ => return None,
        })
    }

    /// What the condition tests, as one bit.
    pub(crate) fn test(self) -> Value {
        let flag = Value::flag;
        match self {
            Self::Overflow => flag(Flag::Overflow),
            Self::NotOverflow => flags::not(flag(Flag::Overflow)),
            Self::Below => flag(Flag::Carry),
            Self::AboveOrEqual => flags::not(flag(Flag::Carry)),
            Self::Equal => flag(Flag::Zero),
            Self::NotEqual => flags::not(flag(Flag::Zero)),
            Self::BelowOrEqual => Value::or(flag(Flag::Carry), flag(Flag::Zero)),
            Self::Above => flags::not(Value::or(flag(Flag::Carry), flag(Flag::Zero))),
            Self::Sign => flag(Flag::Sign),
            Self::NotSign => flags::not(flag(Flag::Sign)),
            Self::Less => flags::less(),
            Self::GreaterOrEqual => flags::not(flags::less()),
            Self::LessOrEqual => Value::or(flag(Flag::Zero), flags::less()),
            Self::Greater => flags::not(Value::or(flag(Flag::Zero), flags::less())),
        }
    }
}
