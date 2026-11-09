//! A STEP parameter, as far as the header needs it.

/// What a parameter holds, kept for reading the header: strings and lists
/// of them. Everything else is only known to be there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Parameter {
    /// A string, decoded; `None` when an escape could not be.
    Text(Option<String>),
    /// A parenthesised list.
    List(Vec<Parameter>),
    /// `$`.
    Omitted,
    /// Any other value.
    Other,
}

impl Parameter {
    /// The string, if this is one that decoded.
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => text.as_deref(),
            _ => None,
        }
    }

    /// The strings of a list of strings.
    pub(crate) fn texts(&self) -> Option<Vec<String>> {
        match self {
            Self::List(items) => items
                .iter()
                .map(|item| item.text().map(str::to_string))
                .collect(),
            _ => None,
        }
    }
}
