use serde::{Deserialize, Serialize};

/// A BCP 47-style language tag, such as `en`, `en-GB`, or `zh-Hans`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageTag(pub String);

impl std::fmt::Display for LanguageTag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageTag;

    #[test]
    fn tags_display_their_code() {
        assert_eq!(LanguageTag("en-GB".to_string()).to_string(), "en-GB");
    }
}
