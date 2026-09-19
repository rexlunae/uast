use serde::{Deserialize, Serialize};

/// The default speaker identity: a name plus an optional id. Identities are
/// generic on spoken nodes, so any type can stand in for a speaker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speaker {
    pub name: String,
    pub id: Option<String>,
}

impl Speaker {
    /// Builds a speaker identified by name alone.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Speaker;

    #[test]
    fn speakers_carry_a_name_and_optional_id() {
        let named = Speaker::named("Alice");

        assert_eq!(named.name, "Alice");
        assert_eq!(named.id, None);

        let identified = Speaker {
            name: "Bob".to_string(),
            id: Some("bob-1".to_string()),
        };
        assert_eq!(identified.id, Some("bob-1".to_string()));
    }
}
