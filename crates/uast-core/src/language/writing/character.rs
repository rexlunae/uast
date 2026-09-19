use crate::language::writing::{CharacterCategory, Component};
use serde::{Deserialize, Serialize};

/// A character of a writing system, with its name, category, and the
/// sub-character components it is composed of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    pub text: String,
    pub name: Option<String>,
    pub category: CharacterCategory,
    pub components: Vec<Component>,
}
