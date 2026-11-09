use crate::{ResolvedName, Symbol};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Analysis {
    pub symbols: Vec<Symbol>,
    pub references: Vec<ResolvedName>,
}
