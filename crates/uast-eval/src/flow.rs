use crate::Value;

/// How a statement finished, when it did not raise.
pub(crate) enum Flow {
    Normal,
    Return(Value),
    Break(Option<String>),
    Continue(Option<String>),
}
