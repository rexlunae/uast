//! ISO 15924 script codes.

use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// An ISO 15924 script code: four ASCII letters in title case, such as `Latn`,
/// `Hans`, `Adlm` or `Piqd`.
///
/// This is the registry BCP 47 already uses for its script subtag (`ja-Hira`,
/// `und-Zmth`), so a script named here and a script named in a language tag
/// are the same fact spelled the same way. Codes are checked for shape at the
/// boundary and canonicalized to title case; the registry also reserves
/// `Qaaa`–`Qabx` for private use, which this type accepts like any other code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ScriptCode([u8; 4]);

impl ScriptCode {
    /// Constructs a script code from four title-case ASCII letters at compile
    /// time (for static registry tables).
    pub(crate) const fn from_bytes(bytes: [u8; 4]) -> Self {
        assert!(bytes[0].is_ascii_uppercase());
        assert!(bytes[1].is_ascii_lowercase());
        assert!(bytes[2].is_ascii_lowercase());
        assert!(bytes[3].is_ascii_lowercase());
        Self(bytes)
    }

    /// The code as written, in title case.
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("four ASCII letters")
    }

    /// Whether the code is one of ISO 15924's private-use codes, `Qaaa`–`Qabx`.
    pub fn is_private_use(&self) -> bool {
        let code = self.as_str();
        ("Qaaa"..="Qabx").contains(&code)
    }
}

impl FromStr for ScriptCode {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let bytes = value.as_bytes();
        if bytes.len() != 4 || !bytes.iter().all(u8::is_ascii_alphabetic) {
            return Err(LanguageError(format!(
                "{value:?} is not an ISO 15924 script code"
            )));
        }
        let mut code = [0u8; 4];
        code[0] = bytes[0].to_ascii_uppercase();
        for index in 1..4 {
            code[index] = bytes[index].to_ascii_lowercase();
        }
        Ok(Self(code))
    }
}

impl TryFrom<String> for ScriptCode {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<ScriptCode> for String {
    fn from(value: ScriptCode) -> Self {
        value.as_str().to_string()
    }
}

impl fmt::Display for ScriptCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::ScriptCode;

    #[test]
    fn codes_are_checked_and_canonicalized() {
        assert_eq!("latn".parse::<ScriptCode>().unwrap().as_str(), "Latn");
        assert_eq!("ADLM".parse::<ScriptCode>().unwrap().as_str(), "Adlm");
        for bad in ["", "Lat", "Latin", "La1n", "Låtn"] {
            assert!(bad.parse::<ScriptCode>().is_err(), "{bad}");
        }
        assert!("Qaab".parse::<ScriptCode>().unwrap().is_private_use());
        assert!(!"Piqd".parse::<ScriptCode>().unwrap().is_private_use());
        let code: ScriptCode = serde_json::from_str("\"hira\"").unwrap();
        assert_eq!(serde_json::to_string(&code).unwrap(), "\"Hira\"");
    }
}
