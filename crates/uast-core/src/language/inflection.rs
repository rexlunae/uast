use crate::language::{Feature, GrammaticalCategory, LanguageTag, LegacyCategory};
use serde::{Deserialize, Deserializer, Serialize};

/// An inflected form of a word, with the Universal Dependencies features it
/// carries, optionally tied to the dialect that uses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inflection {
    pub form: String,
    /// Sorted by feature name; a form may carry many at once.
    pub features: Vec<Feature>,
    pub dialect: Option<LanguageTag>,
}

impl Inflection {
    /// An inflection carrying the features `category` stands for.
    pub fn of(form: &str, category: GrammaticalCategory, dialect: Option<LanguageTag>) -> Self {
        Self {
            form: form.to_string(),
            features: category.features(),
            dialect,
        }
    }
}

/// Reads `features`, or the single `category` that lexicons wrote before
/// inflections carried features. Like the rest of the spine's legacy
/// readers, this relies on a self-describing format such as JSON.
impl<'de> Deserialize<'de> for Inflection {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Wire {
            form: String,
            #[serde(default)]
            features: Option<Vec<Feature>>,
            #[serde(default)]
            category: Option<LegacyCategory>,
            dialect: Option<LanguageTag>,
        }
        let wire = Wire::deserialize(deserializer)?;
        let features = match (wire.features, wire.category) {
            (Some(features), None) => features,
            (None, Some(category)) => category.features().map_err(serde::de::Error::custom)?,
            (None, None) => Vec::new(),
            (Some(_), Some(_)) => {
                return Err(serde::de::Error::custom(
                    "an inflection has features or a category, not both",
                ));
            }
        };
        Ok(Self {
            form: wire.form,
            features,
            dialect: wire.dialect,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Inflection;
    use crate::language::GrammaticalCategory;

    #[test]
    fn inflections_read_features_and_the_old_category() {
        let new = Inflection::of("learnt", GrammaticalCategory::PastTense, None);
        let json = serde_json::to_string(&new).unwrap();
        assert_eq!(serde_json::from_str::<Inflection>(&json).unwrap(), new);

        let old: Inflection =
            serde_json::from_str(r#"{"form":"learnt","category":"PastTense","dialect":null}"#)
                .unwrap();
        assert_eq!(old, new);

        let custom: Inflection = serde_json::from_str(
            r#"{"form":"walks","category":{"Other":"Habitual"},"dialect":null}"#,
        )
        .unwrap();
        assert_eq!(custom.features[0].to_string(), "Category=Habitual");

        let latin: Inflection = serde_json::from_str(
            r#"{"form":"amābāmus","features":[
                {"name":"Mood","values":["Ind"]},{"name":"Number","values":["Plur"]},
                {"name":"Person","values":["1"]},{"name":"Tense","values":["Imp"]},
                {"name":"Voice","values":["Act"]}],"dialect":null}"#,
        )
        .unwrap();
        assert_eq!(latin.features.len(), 5, "one form, five features");
    }
}
