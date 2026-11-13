use uast_eval::Value;

/// What a format specification is read for. A string, an integer and a
/// float each have a presentation and an alignment of their own, and each
/// refuses other parts of a specification.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Formatted {
    Text,
    Integer,
    Float,
}

impl Formatted {
    /// The kind `value` is formatted as, when it is one that takes a
    /// specification at all.
    pub(crate) fn of(value: &Value) -> Option<Formatted> {
        match value {
            Value::Str(_) => Some(Formatted::Text),
            Value::Int(_) | Value::Bool(_) => Some(Formatted::Integer),
            Value::Float(_) => Some(Formatted::Float),
            _ => None,
        }
    }

    /// The presentation a specification that names none asks for. A float
    /// has one no letter stands for.
    pub(crate) fn presentation(self) -> Option<char> {
        match self {
            Formatted::Text => Some('s'),
            Formatted::Integer => Some('d'),
            Formatted::Float => None,
        }
    }
}
