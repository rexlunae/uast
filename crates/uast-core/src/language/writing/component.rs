use crate::language::writing::ComponentRole;
use serde::{Deserialize, Serialize};

/// A sub-character component: the radicals, strokes, diacritics, or other
/// pieces a character is composed of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub text: String,
    pub role: ComponentRole,
}
