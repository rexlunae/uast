/// The base an integer is shown in by `{:x}`, `{:X}`, `{:o}` and `{:b}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Radix {
    LowerHex,
    UpperHex,
    Octal,
    Binary,
}

impl Radix {
    pub(crate) fn digits(self, n: i128) -> String {
        match self {
            Self::LowerHex => format!("{n:x}"),
            Self::UpperHex => format!("{n:X}"),
            Self::Octal => format!("{n:o}"),
            Self::Binary => format!("{n:b}"),
        }
    }

    /// What `{:#x}` writes before the digits.
    pub(crate) const fn prefix(self) -> &'static str {
        match self {
            Self::LowerHex | Self::UpperHex => "0x",
            Self::Octal => "0o",
            Self::Binary => "0b",
        }
    }
}

impl super::FormatKind {
    /// The base this kind shows an integer in, if it is one.
    pub(crate) const fn radix(self) -> Option<Radix> {
        Some(match self {
            Self::LowerHex | Self::DebugLowerHex => Radix::LowerHex,
            Self::UpperHex | Self::DebugUpperHex => Radix::UpperHex,
            Self::Octal => Radix::Octal,
            Self::Binary => Radix::Binary,
            _ => return None,
        })
    }
}
