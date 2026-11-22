use crate::{MemberRole, TypeId};
use serde::{Deserialize, Serialize};

/// A function of the program that belongs to a record: it is still a
/// function, called by its own name, and is written out with its type
/// under the name it has there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// The record it belongs to.
    pub of: TypeId,
    /// The function, by its name in [`Program::functions`](crate::Program::functions).
    pub function: String,
    /// What it is called in its type; the members of one type have
    /// names that differ.
    pub name: String,
    pub role: MemberRole,
}
