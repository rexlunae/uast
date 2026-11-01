use crate::Uast;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// `Uast` is much larger than a byte vector, but boxing it would put an
// allocation on every text entry and change the public shape of the type.
#[allow(clippy::large_enum_variant)]
pub enum FileContent {
    Text(Uast),
    Binary(Vec<u8>),
}
