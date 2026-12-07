use super::{FeatureName, FeatureValue};
use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// One UD morphological feature with its values: `Case=Nom`, or
/// `PronType=Int,Rel` where a form carries several values of one feature.
///
/// A word carries many at once, so Latin *amābāmus* is `Mood=Ind`,
/// `Number=Plur`, `Person=1`, `Tense=Imp`, `VerbForm=Fin` and `Voice=Act`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Feature {
    pub name: FeatureName,
    /// At least one value, sorted, without repeats.
    pub values: Vec<FeatureValue>,
}

impl Feature {
    /// A feature with one value: `Feature::new(FeatureName::CASE, nominative)`.
    pub fn new(name: FeatureName, value: FeatureValue) -> Self {
        Self {
            name,
            values: vec![value],
        }
    }

    /// Whether this is feature `name` and `value` is among its values:
    /// `PronType=Int,Rel` is `PronType` `Rel`.
    pub fn has(&self, name: &FeatureName, value: &FeatureValue) -> bool {
        self.name == *name && self.values.contains(value)
    }

    /// Narrows two readings to their shared values in the same category.
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        if self.name != other.name {
            return None;
        }
        let values: Vec<_> = self
            .values
            .iter()
            .filter(|value| other.values.contains(value))
            .cloned()
            .collect();
        (!values.is_empty()).then(|| Self {
            name: self.name.clone(),
            values,
        })
    }

    /// Whether this feature supports every requested value, not just one.
    pub fn covers(&self, requested: &Self) -> bool {
        self.name == requested.name
            && !requested.values.is_empty()
            && requested
                .values
                .iter()
                .all(|value| self.values.contains(value))
    }
}

impl FromStr for Feature {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (name, values) = value
            .split_once('=')
            .ok_or_else(|| LanguageError(format!("{value:?} is not Name=Value")))?;
        let mut values = values
            .split(',')
            .map(str::parse)
            .collect::<Result<Vec<FeatureValue>, _>>()?;
        values.sort();
        values.dedup();
        Ok(Self {
            name: name.parse()?,
            values,
        })
    }
}

impl fmt::Display for Feature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}=", self.name)?;
        for (index, value) in self.values.iter().enumerate() {
            if index > 0 {
                f.write_str(",")?;
            }
            write!(f, "{value}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Feature, FeatureName, FeatureValue};

    #[test]
    fn a_typed_feature_reads_and_prints_as_its_spelling() {
        let third = Feature::new(FeatureName::PERSON, FeatureValue::THIRD);
        assert_eq!(third, "Person=3".parse().unwrap());
        assert_eq!(third.to_string(), "Person=3");
        let relative: Feature = "PronType=Int,Rel".parse().unwrap();
        assert!(relative.has(&FeatureName::PRON_TYPE, &FeatureValue::REL));
        assert!(!relative.has(&FeatureName::NUM_TYPE, &FeatureValue::REL));
    }

    #[test]
    fn contextual_intersection_differs_from_form_coverage() {
        let combined: Feature = "Case=Acc,Nom".parse().unwrap();
        let nominative: Feature = "Case=Nom".parse().unwrap();
        assert_eq!(combined.intersection(&nominative), Some(nominative.clone()));
        assert!(combined.covers(&nominative));
        assert!(!nominative.covers(&combined));
        assert!(
            combined
                .intersection(&"Case=Dat".parse().unwrap())
                .is_none()
        );
        assert!(
            combined
                .intersection(&"Number=Sing".parse().unwrap())
                .is_none()
        );
    }
}
