use serde::{Deserialize, Serialize};

/// A speaker: the identity behind spoken content, such as a transcript
/// participant. The optional `id` identifies the same speaker across nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speaker {
    pub name: String,
    pub id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::Speaker;

    #[test]
    fn speakers_carry_a_name_and_optional_id() {
        let named = Speaker {
            name: "Alice".to_string(),
            id: Some("alice-1".to_string()),
        };

        assert_eq!(named.name, "Alice");
        assert_eq!(named.id, Some("alice-1".to_string()));

        let unlabeled = Speaker {
            name: "NARRATOR".to_string(),
            id: None,
        };
        assert_eq!(unlabeled.id, None);
    }
}
