use serde::{Deserialize, Serialize};
/// A grammar's syntactic evidence, not semantic validity or compiler acceptance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyntaxSupport {
    Accepted,
    Rejected { diagnostic: String },
}
impl SyntaxSupport {
    pub fn is_accepted(&self) -> bool {
        matches!(self, Self::Accepted)
    }
}
