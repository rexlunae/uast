/// A control form that holds equations or statements: `if`, `when`, `for` or
/// `while`. Its name is the `form` attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ModelicaNestedForm {
    If,
    When,
    For,
    While,
}

impl ModelicaNestedForm {
    /// The keyword that opens the form, and the text of the `form` attribute.
    pub(crate) const fn keyword(self) -> &'static str {
        match self {
            Self::If => "if",
            Self::When => "when",
            Self::For => "for",
            Self::While => "while",
        }
    }

    /// The keyword that ends the form's header.
    pub(crate) const fn opener(self) -> &'static str {
        match self {
            Self::If | Self::When => "then",
            Self::For | Self::While => "loop",
        }
    }
}
