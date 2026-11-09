use serde::{Deserialize, Serialize};

/// A rule list that parses but breaks one of RFC 5234's rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AbnfIssue {
    /// A rule refers to `name`, which no rule defines and which is not
    /// one of the core rules of RFC 5234's Appendix B.
    Undefined { name: String, offset: usize },
    /// `name` is defined with `=` a second time; only `=/` may add to a
    /// rule.
    Redefined { name: String, offset: usize },
    /// `name` is added to with `=/` before any `=` defines it.
    IncrementalBeforeDefinition { name: String, offset: usize },
}

impl AbnfIssue {
    /// Where in the rule list the issue stands.
    pub fn offset(&self) -> usize {
        match self {
            Self::Undefined { offset, .. }
            | Self::Redefined { offset, .. }
            | Self::IncrementalBeforeDefinition { offset, .. } => *offset,
        }
    }
}
