use std::fmt;

/// What a frontend makes of one file of a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FileRole {
    /// A translation unit that compiles into the program.
    CompiledUnit,
    /// A header included by compiled units.
    IncludedHeader,
    /// Rust source kept verbatim in the emitted crate.
    PassthroughRust,
    /// Non-source data copied beside the emitted crate.
    Asset,
    /// Not part of the translation.
    Ignored,
}

impl FileRole {
    /// Every role, in declaration order.
    pub const ALL: [Self; 5] = [
        Self::CompiledUnit,
        Self::IncludedHeader,
        Self::PassthroughRust,
        Self::Asset,
        Self::Ignored,
    ];

    /// The role's name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::CompiledUnit => "compiled-unit",
            Self::IncludedHeader => "included-header",
            Self::PassthroughRust => "passthrough-rust",
            Self::Asset => "asset",
            Self::Ignored => "ignored",
        }
    }

    /// The role named `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.name() == name)
    }

    /// Whether the frontend lowers this file into the semantic program.
    pub const fn is_lowered(self) -> bool {
        matches!(self, Self::CompiledUnit | Self::IncludedHeader)
    }

    /// Whether the file is copied verbatim into the emitted crate.
    pub const fn is_copied(self) -> bool {
        matches!(self, Self::PassthroughRust | Self::Asset)
    }
}

impl fmt::Display for FileRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::FileRole;

    #[test]
    fn roles_round_trip_and_classify() {
        for role in FileRole::ALL {
            assert_eq!(FileRole::from_name(role.name()), Some(role));
            assert_eq!(role.to_string(), role.name());
        }
        assert!(FileRole::CompiledUnit.is_lowered());
        assert!(FileRole::IncludedHeader.is_lowered());
        assert!(FileRole::PassthroughRust.is_copied());
        assert!(FileRole::Asset.is_copied());
        assert!(!FileRole::Ignored.is_lowered());
        assert!(!FileRole::Ignored.is_copied());
        assert_eq!(FileRole::from_name("unknown"), None);
    }
}
