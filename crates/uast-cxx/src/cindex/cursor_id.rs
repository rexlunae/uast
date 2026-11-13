use serde::{Deserialize, Serialize};

/// A cursor of a [`super::TranslationUnit`], by the order it was first
/// asked for. Equal cursors have equal ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CursorId(pub u32);
