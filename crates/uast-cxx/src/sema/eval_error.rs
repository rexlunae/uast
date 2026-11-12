/// Why a constant expression has no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EvalError {
    /// It depends on template parameters not known here.
    Dependent,
    /// It uses something not worked out: a call, a name not found.
    Unknown,
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EvalError::Dependent => write!(f, "depends on template parameters"),
            EvalError::Unknown => write!(f, "not a constant this reads"),
        }
    }
}
