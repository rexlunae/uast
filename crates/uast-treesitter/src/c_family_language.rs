use serde::{Deserialize, Serialize};
use uast_core::SourceLanguage;

/// C and C++ syntax identities. Shared syntax does not establish a unique language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CFamilyLanguage {
    C,
    Cpp,
}
impl CFamilyLanguage {
    pub fn source_language(self) -> SourceLanguage {
        // Both names are permanently listed in uast-core's grammar registry.
        match self {
            Self::C => "code:c",
            Self::Cpp => "code:c++",
        }
        .parse()
        .expect("registered grammar")
    }
    pub fn grammar(self) -> tree_sitter::Language {
        match self {
            Self::C => tree_sitter_c::LANGUAGE.into(),
            Self::Cpp => tree_sitter_cpp::LANGUAGE.into(),
        }
    }
}
