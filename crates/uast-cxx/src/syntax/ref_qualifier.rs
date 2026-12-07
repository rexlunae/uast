/// The reference qualifier after a member function's parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefQualifier {
    /// `&`.
    Lvalue,
    /// `&&`.
    Rvalue,
}

impl RefQualifier {
    /// The qualifier a token spells.
    pub fn from_token(token: &str) -> Option<RefQualifier> {
        match token {
            "&" => Some(RefQualifier::Lvalue),
            "&&" => Some(RefQualifier::Rvalue),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            RefQualifier::Lvalue => "&",
            RefQualifier::Rvalue => "&&",
        }
    }
}
