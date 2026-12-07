use std::fmt;

/// The trait a `{}` of a format string shows its argument through: what
/// follows the `:` and the flags, width and precision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FormatKind {
    /// `{}`
    #[default]
    Display,
    /// `{:?}`
    Debug,
    /// `{:x}`
    LowerHex,
    /// `{:X}`
    UpperHex,
    /// `{:o}`
    Octal,
    /// `{:b}`
    Binary,
    /// `{:e}`
    LowerExp,
    /// `{:E}`
    UpperExp,
    /// `{:x?}`: `Debug` with its integers in lower-case hexadecimal.
    DebugLowerHex,
    /// `{:X?}`: `Debug` with its integers in upper-case hexadecimal.
    DebugUpperHex,
}

impl FormatKind {
    /// The kind a format string writes as `text`, if it is one.
    pub fn from_name(text: &str) -> Option<Self> {
        Some(match text {
            "" => Self::Display,
            "?" | "#?" => Self::Debug,
            "x" => Self::LowerHex,
            "X" => Self::UpperHex,
            "o" => Self::Octal,
            "b" => Self::Binary,
            "e" => Self::LowerExp,
            "E" => Self::UpperExp,
            "x?" => Self::DebugLowerHex,
            "X?" => Self::DebugUpperHex,
            _ => return None,
        })
    }

    /// The kind as a format string writes it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Display => "",
            Self::Debug => "?",
            Self::LowerHex => "x",
            Self::UpperHex => "X",
            Self::Octal => "o",
            Self::Binary => "b",
            Self::LowerExp => "e",
            Self::UpperExp => "E",
            Self::DebugLowerHex => "x?",
            Self::DebugUpperHex => "X?",
        }
    }
}

impl fmt::Display for FormatKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::format::parse_spec;

    #[test]
    fn every_kind_reads_back_as_written() {
        for text in ["", "?", "x", "X", "o", "b", "e", "E", "x?", "X?"] {
            let kind = FormatKind::from_name(text).expect("a kind");
            assert_eq!(kind.as_str(), text);
        }
    }

    #[test]
    fn an_unknown_kind_is_rejected_at_parse() {
        let message = parse_spec(">5")
            .and_then(|_| parse_spec("q"))
            .expect_err("not a kind");
        assert!(message.contains("`q`"), "{message}");
        assert_eq!(parse_spec(">5x").expect("hex").kind, FormatKind::LowerHex);
    }

    #[test]
    fn parse_spec_follows_the_format_grammar() {
        let case = |text: &str| parse_spec(text).expect(text);
        let s = case(".2e");
        assert_eq!(
            (s.precision, s.width, s.kind),
            (Some(2), None, FormatKind::LowerExp)
        );
        let s = case(".3E");
        assert_eq!((s.precision, s.kind), (Some(3), FormatKind::UpperExp));
        let s = case("5x");
        assert_eq!(
            (s.width, s.precision, s.kind),
            (Some(5), None, FormatKind::LowerHex)
        );
        let s = case("08.3");
        assert!(s.zero);
        assert_eq!(
            (s.width, s.precision, s.kind),
            (Some(8), Some(3), FormatKind::Display)
        );
        let s = case(">10.2e");
        assert_eq!(s.align, Some('>'));
        assert_eq!(
            (s.width, s.precision, s.kind),
            (Some(10), Some(2), FormatKind::LowerExp)
        );
        let s = case("#x?");
        assert!(s.alternate);
        assert_eq!(
            (s.width, s.precision, s.kind),
            (None, None, FormatKind::DebugLowerHex)
        );
        assert_eq!(case("?").kind, FormatKind::Debug);
        assert_eq!(case("x").kind, FormatKind::LowerHex);
        let s = case("");
        assert_eq!(
            (s.width, s.precision, s.kind),
            (None, None, FormatKind::Display)
        );
    }
}
