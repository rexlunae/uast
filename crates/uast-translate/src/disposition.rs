use std::fmt;

/// What the translation did with one source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Disposition {
    /// Lowered into the semantic program and emitted as Rust.
    Translated,
    /// Copied verbatim into the emitted crate.
    Copied,
    /// Not part of the translation.
    Ignored,
    /// No registered frontend handles the file's language.
    Unsupported,
}

impl Disposition {
    /// Every disposition, in declaration order.
    pub const ALL: [Self; 4] = [
        Self::Translated,
        Self::Copied,
        Self::Ignored,
        Self::Unsupported,
    ];

    /// The disposition's name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Translated => "translated",
            Self::Copied => "copied",
            Self::Ignored => "ignored",
            Self::Unsupported => "unsupported",
        }
    }

    /// The disposition named `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.name() == name)
    }

    /// Whether the file is covered by the emitted crate.
    pub const fn is_covered(self) -> bool {
        matches!(self, Self::Translated | Self::Copied)
    }
}

impl fmt::Display for Disposition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::Disposition;

    #[test]
    fn dispositions_round_trip_and_classify_coverage() {
        for disposition in Disposition::ALL {
            assert_eq!(
                Disposition::from_name(disposition.name()),
                Some(disposition)
            );
            assert_eq!(disposition.to_string(), disposition.name());
        }
        assert!(Disposition::Translated.is_covered());
        assert!(Disposition::Copied.is_covered());
        assert!(!Disposition::Ignored.is_covered());
        assert!(!Disposition::Unsupported.is_covered());
        assert_eq!(Disposition::from_name("unknown"), None);
    }
}
