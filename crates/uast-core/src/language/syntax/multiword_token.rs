use crate::Span;
use serde::{Deserialize, Serialize};

/// A token that is several syntactic words, such as German *zum* (*zu dem*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultiwordToken {
    pub form: String,
    /// The indices of the first and last word the token holds.
    pub first: usize,
    pub last: usize,
    /// The token's text in the source, once aligned.
    pub span: Option<Span>,
    /// The token row's MISC column, such as `SpaceAfter=No`.
    #[serde(default)]
    pub misc: Option<String>,
}
