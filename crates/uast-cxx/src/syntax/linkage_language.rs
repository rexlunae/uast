/// The language a linkage specification names: `extern "C"` or
/// `extern "C++"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkageLanguage {
    C,
    Cxx,
}

impl LinkageLanguage {
    /// The language a string literal names, as written with its quotes
    /// (`"C"`, `"C++"`); none for a language C++ does not know.
    pub fn from_literal(literal: &str) -> Option<LinkageLanguage> {
        match literal {
            "\"C\"" => Some(LinkageLanguage::C),
            "\"C++\"" => Some(LinkageLanguage::Cxx),
            _ => None,
        }
    }
}
