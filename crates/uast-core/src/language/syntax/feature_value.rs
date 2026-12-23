use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, fmt, str::FromStr};

/// One value of a UD morphological feature: `Nom`, `Plur`, `3`. UD requires an
/// uppercase letter or digit first, then letters and digits.
///
/// Values our code decides on are associated constants
/// ([`FeatureValue::SING`], [`FeatureValue::INF`], ...), so a comparison names
/// the value rather than its spelling. UD lets languages add values, so any
/// well-formed value still parses.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FeatureValue(Cow<'static, str>);

impl FeatureValue {
    /// `Yes`, the value of a boolean feature such as `Poss` or `Reflex`.
    pub const YES: Self = Self::known("Yes");
    /// `Polarity=Neg`: negative polarity.
    pub const NEG: Self = Self::known("Neg");
    /// `PronType=Int` / `Mood=Int`: interrogative.
    pub const INT: Self = Self::known("Int");
    /// `PronType=Rel`: a relative pronoun or determiner.
    pub const REL: Self = Self::known("Rel");
    /// `Voice=Pass`: passive voice.
    pub const PASS: Self = Self::known("Pass");
    /// `Number=Sing`: singular.
    pub const SING: Self = Self::known("Sing");
    /// `Number=Plur`: plural.
    pub const PLUR: Self = Self::known("Plur");
    /// `Number=Dual`: dual.
    pub const DUAL: Self = Self::known("Dual");
    /// `Case=Nom`: nominative.
    pub const NOM: Self = Self::known("Nom");
    /// `Case=Acc`: accusative.
    pub const ACC: Self = Self::known("Acc");
    /// `Case=Ins`: instrumental.
    pub const INS: Self = Self::known("Ins");
    /// `Person=1`: first person.
    pub const FIRST: Self = Self::known("1");
    /// `Person=2`: second person.
    pub const SECOND: Self = Self::known("2");
    /// `Person=3`: third person.
    pub const THIRD: Self = Self::known("3");
    /// `NumType=Card`: a cardinal numeral.
    pub const CARD: Self = Self::known("Card");
    /// `NumType=Ord`: an ordinal numeral.
    pub const ORD: Self = Self::known("Ord");
    /// `Degree=Cmp`: comparative degree.
    pub const CMP: Self = Self::known("Cmp");
    /// `Degree=Equ`: equative degree (`as ... as`).
    pub const EQU: Self = Self::known("Equ");
    /// `Mood=Imp`: imperative mood.
    pub const IMP: Self = Self::known("Imp");
    /// `Mood=Cnd`: conditional mood.
    pub const CND: Self = Self::known("Cnd");
    /// `Mood=Sub`: subjunctive mood.
    pub const SUB: Self = Self::known("Sub");
    /// `Tense=Pres`: present tense.
    pub const PRES: Self = Self::known("Pres");
    /// `Tense=Past`: past tense.
    pub const PAST: Self = Self::known("Past");
    /// `Tense=Fut`: future tense.
    pub const FUT: Self = Self::known("Fut");
    /// `Aspect=Perf`: perfective aspect.
    pub const PERF: Self = Self::known("Perf");
    /// `VerbForm=Fin`: a finite verb.
    pub const FIN: Self = Self::known("Fin");
    /// `VerbForm=Inf`: an infinitive.
    pub const INF: Self = Self::known("Inf");
    /// `VerbForm=Part`: a participle.
    pub const PART: Self = Self::known("Part");
    /// `VerbForm=Ger`: a gerund.
    pub const GER: Self = Self::known("Ger");
    /// `VerbForm=Conv`: a converb.
    pub const CONV: Self = Self::known("Conv");
    /// `VerbForm=Sup`: a supine.
    pub const SUP: Self = Self::known("Sup");
    /// `VerbForm=Vnoun`: a verbal noun.
    pub const VNOUN: Self = Self::known("Vnoun");

    /// The constants above, for tests and lookups.
    pub const KNOWN: &'static [Self] = &[
        Self::YES,
        Self::NEG,
        Self::INT,
        Self::REL,
        Self::PASS,
        Self::SING,
        Self::PLUR,
        Self::DUAL,
        Self::NOM,
        Self::ACC,
        Self::INS,
        Self::FIRST,
        Self::SECOND,
        Self::THIRD,
        Self::CARD,
        Self::ORD,
        Self::CMP,
        Self::EQU,
        Self::IMP,
        Self::CND,
        Self::SUB,
        Self::PRES,
        Self::PAST,
        Self::FUT,
        Self::PERF,
        Self::FIN,
        Self::INF,
        Self::PART,
        Self::GER,
        Self::CONV,
        Self::SUP,
        Self::VNOUN,
    ];

    /// A value spelled in this file; only well-formed values are passed.
    const fn known(value: &'static str) -> Self {
        Self(Cow::Borrowed(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for FeatureValue {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let well_formed = value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            && value.bytes().all(|byte| byte.is_ascii_alphanumeric());
        if !well_formed {
            return Err(LanguageError(format!(
                "{value:?} is not a UD feature value"
            )));
        }
        Ok(Self(Cow::Owned(value.to_string())))
    }
}

impl TryFrom<String> for FeatureValue {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<FeatureValue> for String {
    fn from(value: FeatureValue) -> Self {
        value.0.into_owned()
    }
}

impl fmt::Display for FeatureValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::FeatureValue;

    #[test]
    fn constants_are_well_formed_and_equal_their_parsed_spelling() {
        for value in FeatureValue::KNOWN {
            let parsed: FeatureValue = value.as_str().parse().expect("a UD feature value");
            assert_eq!(&parsed, value);
        }
        assert_eq!("3".parse::<FeatureValue>().unwrap(), FeatureValue::THIRD);
        assert_eq!(
            serde_json::to_string(&FeatureValue::ORD).unwrap(),
            "\"Ord\""
        );
    }
}
