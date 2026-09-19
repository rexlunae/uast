use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AclSubject {
    Owner,
    OwningGroup,
    Others,
    Everyone,
    NamedUser(String),
    NamedGroup(String),
}
