use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, fmt, str::FromStr};

/// The name of a UD morphological feature: `Case`, `Number`, `VerbForm`, or a
/// layered name such as `Number[psor]`.
///
/// UD lists universal features but lets each language add its own, so the set
/// is open; the name is checked for the shape UD requires (an uppercase letter,
/// then letters and digits, then an optional `[layer]` of lowercase letters and
/// digits).
///
/// The universal features UD defines are associated constants
/// ([`FeatureName::CASE`], [`FeatureName::VERB_FORM`], ...), so code that
/// dispatches on a feature compares with a constant rather than its spelling;
/// any other well-formed name still parses.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FeatureName(Cow<'static, str>);

impl FeatureName {
    /// `PronType`: Pronominal type: `Prs`, `Int`, `Rel`, ...
    pub const PRON_TYPE: Self = Self::universal("PronType");
    /// `NumType`: Numeral type: `Card`, `Ord`, ...
    pub const NUM_TYPE: Self = Self::universal("NumType");
    /// `Poss`: Possessive.
    pub const POSS: Self = Self::universal("Poss");
    /// `Reflex`: Reflexive.
    pub const REFLEX: Self = Self::universal("Reflex");
    /// `Foreign`: A foreign word.
    pub const FOREIGN: Self = Self::universal("Foreign");
    /// `Abbr`: An abbreviation.
    pub const ABBR: Self = Self::universal("Abbr");
    /// `Typo`: A misspelled word.
    pub const TYPO: Self = Self::universal("Typo");
    /// `ExtPos`: The external part of speech of a fixed expression.
    pub const EXT_POS: Self = Self::universal("ExtPos");
    /// `Gender`: Gender: `Masc`, `Fem`, `Neut`, `Com`.
    pub const GENDER: Self = Self::universal("Gender");
    /// `Animacy`: Animacy.
    pub const ANIMACY: Self = Self::universal("Animacy");
    /// `NounClass`: Noun class.
    pub const NOUN_CLASS: Self = Self::universal("NounClass");
    /// `Number`: Number: `Sing`, `Plur`, `Dual`, ...
    pub const NUMBER: Self = Self::universal("Number");
    /// `Case`: Case: `Nom`, `Acc`, `Dat`, ...
    pub const CASE: Self = Self::universal("Case");
    /// `Definite`: Definiteness.
    pub const DEFINITE: Self = Self::universal("Definite");
    /// `Deixis`: Relative location encoded in demonstratives.
    pub const DEIXIS: Self = Self::universal("Deixis");
    /// `DeixisRef`: The person to which deixis is relative.
    pub const DEIXIS_REF: Self = Self::universal("DeixisRef");
    /// `Degree`: Degree of comparison.
    pub const DEGREE: Self = Self::universal("Degree");
    /// `VerbForm`: Form of a verb: `Fin`, `Inf`, `Part`, `Ger`, ...
    pub const VERB_FORM: Self = Self::universal("VerbForm");
    /// `Mood`: Mood: `Ind`, `Imp`, `Sub`, ...
    pub const MOOD: Self = Self::universal("Mood");
    /// `Tense`: Tense: `Past`, `Pres`, `Fut`, ...
    pub const TENSE: Self = Self::universal("Tense");
    /// `Aspect`: Aspect.
    pub const ASPECT: Self = Self::universal("Aspect");
    /// `Voice`: Voice.
    pub const VOICE: Self = Self::universal("Voice");
    /// `Evident`: Evidentiality.
    pub const EVIDENT: Self = Self::universal("Evident");
    /// `Polarity`: Polarity.
    pub const POLARITY: Self = Self::universal("Polarity");
    /// `Person`: Person: `1`, `2`, `3`, ...
    pub const PERSON: Self = Self::universal("Person");
    /// `Polite`: Politeness.
    pub const POLITE: Self = Self::universal("Polite");
    /// `Clusivity`: Clusivity of a first person plural.
    pub const CLUSIVITY: Self = Self::universal("Clusivity");
    /// `Clitic`: not universal, but used by several treebanks (Romance among
    /// them) for a pronoun that attaches to its verb.
    pub const CLITIC: Self = Self::universal("Clitic");

    /// The universal features, in the order UD lists them.
    pub const UNIVERSAL: &'static [Self] = &[
        Self::PRON_TYPE,
        Self::NUM_TYPE,
        Self::POSS,
        Self::REFLEX,
        Self::FOREIGN,
        Self::ABBR,
        Self::TYPO,
        Self::EXT_POS,
        Self::GENDER,
        Self::ANIMACY,
        Self::NOUN_CLASS,
        Self::NUMBER,
        Self::CASE,
        Self::DEFINITE,
        Self::DEIXIS,
        Self::DEIXIS_REF,
        Self::DEGREE,
        Self::VERB_FORM,
        Self::MOOD,
        Self::TENSE,
        Self::ASPECT,
        Self::VOICE,
        Self::EVIDENT,
        Self::POLARITY,
        Self::PERSON,
        Self::POLITE,
        Self::CLUSIVITY,
    ];

    /// A name spelled in this file; only well-formed names are passed.
    const fn universal(name: &'static str) -> Self {
        Self(Cow::Borrowed(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether UD lists this feature among its universal features.
    pub fn is_universal(&self) -> bool {
        Self::UNIVERSAL.contains(self)
    }
}

impl FromStr for FeatureName {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (base, layer) = match value.split_once('[') {
            Some((base, rest)) => (base, rest.strip_suffix(']').filter(|l| !l.is_empty())),
            None => (value, Some("")),
        };
        let well_formed = base
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_uppercase())
            && base.bytes().all(|byte| byte.is_ascii_alphanumeric())
            && layer.is_some_and(|layer| {
                layer
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            });
        if !well_formed {
            return Err(LanguageError(format!("{value:?} is not a UD feature name")));
        }
        Ok(Self(Cow::Owned(value.to_string())))
    }
}

impl TryFrom<String> for FeatureName {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<FeatureName> for String {
    fn from(value: FeatureName) -> Self {
        value.0.into_owned()
    }
}

impl fmt::Display for FeatureName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::FeatureName;

    #[test]
    fn constants_are_well_formed_and_equal_their_parsed_spelling() {
        for name in FeatureName::UNIVERSAL.iter().chain([&FeatureName::CLITIC]) {
            let parsed: FeatureName = name.as_str().parse().expect("a UD feature name");
            assert_eq!(&parsed, name);
        }
        assert_eq!("Case".parse::<FeatureName>().unwrap(), FeatureName::CASE);
        assert!(FeatureName::CASE.is_universal());
        assert!(
            !"Number[psor]"
                .parse::<FeatureName>()
                .unwrap()
                .is_universal()
        );
    }

    #[test]
    fn serializes_as_its_spelling() {
        let json = serde_json::to_string(&FeatureName::VERB_FORM).unwrap();
        assert_eq!(json, "\"VerbForm\"");
        let back: FeatureName = serde_json::from_str(&json).unwrap();
        assert_eq!(back, FeatureName::VERB_FORM);
    }
}
