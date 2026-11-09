use super::Glottocode;
use crate::LanguageError;
use serde::{Deserialize, Serialize};

/// Where a language sits in the genealogical classification, at its outermost
/// layer.
///
/// The named variants are large families. Any other family is named by its
/// Glottolog [`Glottocode`]. A language with no demonstrated relatives is an
/// `Isolate` (Basque), and languages that are not descended from a single
/// parent fall outside the family tree altogether: creoles, pidgins, mixed
/// languages, sign languages (which form their own families, but are rarely
/// related to the spoken languages around them), and constructed languages
/// (Esperanto, Toki Pona, Klingon). `Unclassified` records that nobody has
/// placed the language yet, rather than leaving the field to a guess.
///
/// The deeper tree, such as Indo-European › Germanic › West Germanic, is
/// [`Language::lineage`](crate::Language::lineage).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "LanguageFamilyWire")]
pub enum LanguageFamily {
    AfroAsiatic,
    Austronesian,
    Dravidian,
    IndoEuropean,
    Japonic,
    Koreanic,
    NigerCongo,
    SinoTibetan,
    Turkic,
    Uralic,
    /// Any other genealogical family, by its Glottolog glottocode.
    Family(Glottocode),
    Isolate,
    Creole,
    Pidgin,
    Mixed,
    Sign,
    Constructed,
    Unclassified,
}

impl LanguageFamily {
    /// The family's Glottolog glottocode, for the genealogical families.
    pub fn glottocode(&self) -> Option<Glottocode> {
        let code = match self {
            Self::AfroAsiatic => "afro1255",
            Self::Austronesian => "aust1307",
            Self::Dravidian => "drav1251",
            Self::IndoEuropean => "indo1319",
            Self::Japonic => "japo1237",
            Self::Koreanic => "kore1284",
            // Glottolog does not accept Niger-Congo as demonstrated; its
            // largest established core is Atlantic-Congo.
            Self::NigerCongo => "atla1278",
            Self::SinoTibetan => "sino1245",
            Self::Turkic => "turk1311",
            Self::Uralic => "ural1272",
            Self::Family(code) => return Some(*code),
            Self::Isolate
            | Self::Creole
            | Self::Pidgin
            | Self::Mixed
            | Self::Sign
            | Self::Constructed
            | Self::Unclassified => return None,
        };
        Some(code.parse().expect("a well-formed glottocode"))
    }
}

/// The serialized form, which also reads `Other(name)` from catalogs written
/// before `Other` was replaced.
#[derive(Deserialize)]
enum LanguageFamilyWire {
    AfroAsiatic,
    Austronesian,
    Dravidian,
    IndoEuropean,
    Japonic,
    Koreanic,
    NigerCongo,
    SinoTibetan,
    Turkic,
    Uralic,
    Family(Glottocode),
    Isolate,
    Creole,
    Pidgin,
    Mixed,
    Sign,
    Constructed,
    Unclassified,
    Other(String),
}

impl TryFrom<LanguageFamilyWire> for LanguageFamily {
    type Error = LanguageError;
    fn try_from(wire: LanguageFamilyWire) -> Result<Self, Self::Error> {
        use LanguageFamilyWire as W;
        Ok(match wire {
            W::AfroAsiatic => Self::AfroAsiatic,
            W::Austronesian => Self::Austronesian,
            W::Dravidian => Self::Dravidian,
            W::IndoEuropean => Self::IndoEuropean,
            W::Japonic => Self::Japonic,
            W::Koreanic => Self::Koreanic,
            W::NigerCongo => Self::NigerCongo,
            W::SinoTibetan => Self::SinoTibetan,
            W::Turkic => Self::Turkic,
            W::Uralic => Self::Uralic,
            W::Family(code) => Self::Family(code),
            W::Isolate => Self::Isolate,
            W::Creole => Self::Creole,
            W::Pidgin => Self::Pidgin,
            W::Mixed => Self::Mixed,
            W::Sign => Self::Sign,
            W::Constructed => Self::Constructed,
            W::Unclassified => Self::Unclassified,
            W::Other(name) => match name.as_str() {
                "Koreanic" => Self::Koreanic,
                other => match other.parse::<Glottocode>() {
                    Ok(code) => Self::Family(code),
                    Err(_) => {
                        return Err(LanguageError(format!(
                            "family {other:?} is not a known family or a glottocode"
                        )));
                    }
                },
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageFamily;

    #[test]
    fn families_round_trip_and_read_the_old_other_form() {
        for family in [
            LanguageFamily::IndoEuropean,
            LanguageFamily::Family("bant1294".parse().unwrap()),
            LanguageFamily::Constructed,
        ] {
            let json = serde_json::to_string(&family).unwrap();
            assert_eq!(
                serde_json::from_str::<LanguageFamily>(&json).unwrap(),
                family
            );
        }
        let legacy: LanguageFamily = serde_json::from_str(r#"{"Other":"Koreanic"}"#).unwrap();
        assert_eq!(legacy, LanguageFamily::Koreanic);
        assert!(serde_json::from_str::<LanguageFamily>(r#"{"Other":"Altaic"}"#).is_err());
    }

    #[test]
    fn only_genealogical_families_have_a_glottocode() {
        assert_eq!(
            LanguageFamily::IndoEuropean.glottocode().unwrap().as_str(),
            "indo1319"
        );
        assert_eq!(LanguageFamily::Isolate.glottocode(), None);
        assert_eq!(LanguageFamily::Constructed.glottocode(), None);
    }
}
