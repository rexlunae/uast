use std::path::Path;

/// A language a compiler command compiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CompiledLanguage {
    C,
    Cpp,
    Assembly,
}

impl CompiledLanguage {
    /// Every language, in declaration order.
    pub const ALL: [Self; 3] = [Self::C, Self::Cpp, Self::Assembly];

    /// The language of a source file extension, without the dot.
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension {
            "c" => Some(Self::C),
            "cc" | "cp" | "cpp" | "cxx" | "c++" | "C" => Some(Self::Cpp),
            "s" | "S" | "asm" => Some(Self::Assembly),
            _ => None,
        }
    }

    /// The language of a source path, from its extension.
    pub fn of_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        Self::from_extension(extension)
    }

    /// The language a compiler names after `-x`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "c" | "c-header" | "objective-c" => Some(Self::C),
            "c++" | "c++-header" | "cxx" | "cc" | "objective-c++" => Some(Self::Cpp),
            "assembler" | "assembler-with-cpp" | "asm" => Some(Self::Assembly),
            _ => None,
        }
    }

    /// The language's compiler name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Cpp => "c++",
            Self::Assembly => "assembler",
        }
    }

    /// Whether `path` is a header in this language.
    pub fn is_header(path: &Path) -> bool {
        matches!(
            path.extension().and_then(|extension| extension.to_str()),
            Some("h" | "hh" | "hpp" | "hxx" | "h++" | "inc" | "ipp" | "inl" | "tcc")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::CompiledLanguage;
    use std::path::Path;

    #[test]
    fn extensions_and_names_map_to_typed_languages() {
        assert_eq!(
            CompiledLanguage::from_extension("c"),
            Some(CompiledLanguage::C)
        );
        assert_eq!(
            CompiledLanguage::from_extension("cpp"),
            Some(CompiledLanguage::Cpp)
        );
        assert_eq!(
            CompiledLanguage::from_extension("S"),
            Some(CompiledLanguage::Assembly)
        );
        assert_eq!(CompiledLanguage::from_extension("o"), None);
        assert_eq!(
            CompiledLanguage::of_path(Path::new("src/main.cc")),
            Some(CompiledLanguage::Cpp)
        );
        assert_eq!(
            CompiledLanguage::from_name("c++"),
            Some(CompiledLanguage::Cpp)
        );
        assert_eq!(CompiledLanguage::C.name(), "c");
        assert!(CompiledLanguage::is_header(Path::new("a.h")));
        assert!(!CompiledLanguage::is_header(Path::new("a.cpp")));
    }
}
