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
