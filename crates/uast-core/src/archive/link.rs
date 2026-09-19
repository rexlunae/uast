use crate::archive::{EntryMetadata, LinkKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub metadata: EntryMetadata,
    pub kind: LinkKind,
    pub target: String,
}
