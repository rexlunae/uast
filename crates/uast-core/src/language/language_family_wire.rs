use super::{Glottocode, LanguageFamily};
use crate::LanguageError;
use serde::Deserialize;

/// The serialized form, which also reads `Other(name)` from catalogs written
/// before `Other` was replaced.
#[derive(Deserialize)]
pub(super) enum LanguageFamilyWire {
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
