use crate::language::{Feature, LanguageTag, LegacyCategory};
use serde::{Deserialize, Deserializer, Serialize};

/// A lexicon match for a word occurrence: the headword the word belongs to,
/// the language it came from, and the dialect and features of the matched
/// form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LexemeMatch {
    pub headword: String,
    pub language: LanguageTag,
    pub dialect: Option<LanguageTag>,
    /// The matched inflection's features; empty for a headword or spelling.
    pub features: Vec<Feature>,
}

/// Reads `features`, or the optional `category` that analyses recorded
/// before matches carried features (`null` for a headword).
impl<'de> Deserialize<'de> for LexemeMatch {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Wire {
            headword: String,
            language: LanguageTag,
            dialect: Option<LanguageTag>,
            #[serde(default)]
            features: Option<Vec<Feature>>,
            #[serde(default)]
            category: Option<LegacyCategory>,
        }
        let wire = Wire::deserialize(deserializer)?;
        let features = match (wire.features, wire.category) {
            (Some(features), None) => features,
            (None, Some(category)) => category.features().map_err(serde::de::Error::custom)?,
            (None, None) => Vec::new(),
            (Some(_), Some(_)) => {
                return Err(serde::de::Error::custom(
                    "a lexeme match has features or a category, not both",
                ));
            }
        };
        Ok(Self {
            headword: wire.headword,
            language: wire.language,
            dialect: wire.dialect,
            features,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::LexemeMatch;
    use crate::language::GrammaticalCategory;

    #[test]
    fn matches_read_features_and_the_old_category() {
        let headword: LexemeMatch = serde_json::from_str(
            r#"{"headword":"color","language":"en","dialect":null,"category":null}"#,
        )
        .unwrap();
        assert!(headword.features.is_empty());

        let plural: LexemeMatch = serde_json::from_str(
            r#"{"headword":"color","language":"en","dialect":null,"category":"Plural"}"#,
        )
        .unwrap();
        assert_eq!(plural.features, GrammaticalCategory::Plural.features());
        let json = serde_json::to_string(&plural).unwrap();
        assert_eq!(serde_json::from_str::<LexemeMatch>(&json).unwrap(), plural);
    }
}
