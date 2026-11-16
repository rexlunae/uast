/// The language a linkage specification names: `extern "C"` or
/// `extern "C++"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkageLanguage {
    C,
    Cxx,
}

impl LinkageLanguage {
    /// The language a string literal names, from what the literal holds
    /// (`"C"`, `R"(C++)"`, `"\x43"`); none for a language C++ does not
    /// know.
    ///
    /// Any spelling whose contents are `C` or `C++` is taken: g++ accepts
    /// numeric escapes here and clang++ an encoding prefix, each where
    /// the other refuses (P2361's unevaluated strings), and refusing what
    /// one compiler builds costs more than accepting what one rejects.
    pub fn from_literal(literal: &str) -> Option<LinkageLanguage> {
        match crate::string_literal::string_bytes(literal).as_slice() {
            b"C" => Some(LinkageLanguage::C),
            b"C++" => Some(LinkageLanguage::Cxx),
            _ => None,
        }
    }
}
