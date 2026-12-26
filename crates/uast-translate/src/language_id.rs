use std::fmt;

/// A source language a frontend translates.
///
/// The built-in variants name languages the workspace ships frontends for;
/// [`LanguageId::Other`] lets a caller register a frontend for a language
/// this crate has no variant for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LanguageId {
    C,
    Cpp,
    Python,
    JavaScript,
    TypeScript,
    Assembly,
    Rust,
    Go,
    Java,
    CSharp,
    Other(String),
}

impl LanguageId {
    /// The built-in languages, in declaration order.
    pub const BUILTIN: [Self; 10] = [
        Self::C,
        Self::Cpp,
        Self::Python,
        Self::JavaScript,
        Self::TypeScript,
        Self::Assembly,
        Self::Rust,
        Self::Go,
        Self::Java,
        Self::CSharp,
    ];

    /// The language's name.
    pub fn name(&self) -> &str {
        match self {
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Python => "python",
            Self::JavaScript => "javascript",
            Self::TypeScript => "typescript",
            Self::Assembly => "assembly",
            Self::Rust => "rust",
            Self::Go => "go",
            Self::Java => "java",
            Self::CSharp => "csharp",
            Self::Other(name) => name,
        }
    }

    /// The language named `name`, or [`LanguageId::Other`] when it is not
    /// one of the built-in languages.
    pub fn from_name(name: &str) -> Self {
        Self::BUILTIN
            .into_iter()
            .find(|language| language.name() == name)
            .unwrap_or_else(|| Self::Other(name.to_string()))
    }

    /// Whether this is one of the built-in languages.
    pub fn is_builtin(&self) -> bool {
        !matches!(self, Self::Other(_))
    }
}

impl fmt::Display for LanguageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageId;

    #[test]
    fn names_round_trip_and_other_keeps_its_name() {
        for language in LanguageId::BUILTIN {
            assert_eq!(LanguageId::from_name(language.name()), language);
            assert_eq!(language.to_string(), language.name());
            assert!(language.is_builtin());
        }
        let synthetic = LanguageId::Other("synthetic".into());
        assert_eq!(synthetic.name(), "synthetic");
        assert_eq!(synthetic.to_string(), "synthetic");
        assert_eq!(LanguageId::from_name("synthetic"), synthetic);
        assert!(!synthetic.is_builtin());
    }
}
