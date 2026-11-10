use crate::Projection;
use serde::{Deserialize, Serialize};

/// A variable or global, or a part of one reached by `path`: what
/// [`Set`](crate::Statement::Set) writes and
/// [`Address`](crate::ExpressionKind::Address) takes the address of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub root: String,
    #[serde(default)]
    pub path: Vec<Projection>,
}
