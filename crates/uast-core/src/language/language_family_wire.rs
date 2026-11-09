use super::Glottocode;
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
