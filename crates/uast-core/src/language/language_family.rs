use serde::{Deserialize, Serialize};

/// A major language family, the outermost layer of the language hierarchy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguageFamily {
    AfroAsiatic,
    Austronesian,
    Dravidian,
    IndoEuropean,
    Japonic,
    NigerCongo,
    SinoTibetan,
    Turkic,
    Uralic,
    Other(String),
}
