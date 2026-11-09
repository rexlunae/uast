use super::AbnfIssue;
use serde::{Deserialize, Serialize};
use uast_core::Tree;

/// An ABNF rule list, read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbnfDocument {
    pub tree: Tree,
    /// What the rule list gets wrong without failing to parse, in document
    /// order.
    pub issues: Vec<AbnfIssue>,
}
