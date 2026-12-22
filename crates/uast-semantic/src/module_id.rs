use serde::{Deserialize, Serialize};

/// Identifies a [`Module`](crate::Module) in [`Program::modules`](crate::Program::modules).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ModuleId(pub u32);
