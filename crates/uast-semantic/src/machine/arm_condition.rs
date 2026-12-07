use super::{Flag, Value, flags};

/// An Arm or AArch64 condition code (`eq`, `hs`, `gt` …): the test a conditional
/// instruction makes of the flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ArmCondition {
    /// `eq`: zero set.
    Equal,
    /// `ne`: zero clear.
    NotEqual,
    /// `cs`, also spelled `hs`: carry set.
    CarrySet,
    /// `cc`, also spelled `lo`: carry clear.
    CarryClear,
    /// `mi`: negative.
    Minus,
    /// `pl`: positive or zero.
    Plus,
    /// `vs`: overflow set.
    OverflowSet,
    /// `vc`: overflow clear.
    OverflowClear,
    /// `hi`: unsigned higher.
    Higher,
    /// `ls`: unsigned lower or same.
    LowerOrSame,
    /// `ge`: signed greater or equal.
    GreaterOrEqual,
    /// `lt`: signed less.
    Less,
    /// `gt`: signed greater.
    Greater,
    /// `le`: signed less or equal.
    LessOrEqual,
    /// `al`: always.
    Always,
}

impl ArmCondition {
    /// The condition spelled `code` (lower case, without a leading `.`), or `None`.
    pub(crate) fn from_name(code: &str) -> Option<Self> {
        Some(match code {
            "eq" => Self::Equal,
            "ne" => Self::NotEqual,
            "cs" | "hs" => Self::CarrySet,
            "cc" | "lo" => Self::CarryClear,
            "mi" => Self::Minus,
            "pl" => Self::Plus,
            "vs" => Self::OverflowSet,
            "vc" => Self::OverflowClear,
            "hi" => Self::Higher,
            "ls" => Self::LowerOrSame,
            "ge" => Self::GreaterOrEqual,
            "lt" => Self::Less,
            "gt" => Self::Greater,
            "le" => Self::LessOrEqual,
            "al" => Self::Always,
            _ => return None,
        })
    }

    /// What the condition tests, as one bit; `Always` is an always-true bit.
    pub(crate) fn test(self) -> Value {
        let flag = Value::flag;
        match self {
            Self::Equal => flag(Flag::Zero),
            Self::NotEqual => flags::not(flag(Flag::Zero)),
            Self::CarrySet => flag(Flag::Carry),
            Self::CarryClear => flags::not(flag(Flag::Carry)),
            Self::Minus => flag(Flag::Sign),
            Self::Plus => flags::not(flag(Flag::Sign)),
            Self::OverflowSet => flag(Flag::Overflow),
            Self::OverflowClear => flags::not(flag(Flag::Overflow)),
            Self::Higher => Value::and(flag(Flag::Carry), flags::not(flag(Flag::Zero))),
            Self::LowerOrSame => Value::or(flags::not(flag(Flag::Carry)), flag(Flag::Zero)),
            Self::GreaterOrEqual => flags::not(flags::less()),
            Self::Less => flags::less(),
            Self::Greater => Value::and(flags::not(flag(Flag::Zero)), flags::not(flags::less())),
            Self::LessOrEqual => Value::or(flag(Flag::Zero), flags::less()),
            Self::Always => Value::bit(true),
        }
    }
}
