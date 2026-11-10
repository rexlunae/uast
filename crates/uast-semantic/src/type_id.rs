use serde::{Deserialize, Serialize};

/// A type a program defines: an index into [`Program::types`](crate::Program::types).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TypeId(pub u32);
