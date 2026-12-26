use std::path::Path;

/// The language a source the build compiles is written in, by its
/// extension, as the compiler decides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnitLanguage {
    /// `.c`.
    C,
    /// `.cc`, `.cpp`, `.cxx`, `.c++`, `.C` and anything else compiled as C++.
    Cpp,
    /// `.S` and `.sx`: assembly the C preprocessor reads first.
    Assembly,
}

impl UnitLanguage {
    /// The language of the source `path`.
    pub fn of(path: &str) -> Self {
        match Path::new(path).extension().and_then(|e| e.to_str()) {
            Some("c") => Self::C,
            Some("S" | "sx") => Self::Assembly,
            _ => Self::Cpp,
        }
    }

    /// What the compiler's `-x` calls it.
    pub fn compiler_name(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Cpp => "c++",
            Self::Assembly => "assembler-with-cpp",
        }
    }
}
