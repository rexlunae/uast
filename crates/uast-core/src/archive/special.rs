use crate::archive::{EntryMetadata, SpecialKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Special {
    pub name: String,
    pub metadata: EntryMetadata,
    pub kind: SpecialKind,
}
