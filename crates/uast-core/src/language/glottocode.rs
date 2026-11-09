//! Glottolog language and family identifiers.

use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// A Glottolog glottocode: four lowercase letters or digits followed by four
/// digits, such as `indo1319` (Indo-European) or `west2793` (West Germanic).
///
/// Glottolog assigns one to every language, dialect and family, so a chain of
/// them is the classification tree that a closed list of family names can only
/// approximate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Glottocode([u8; 8]);

impl Glottocode {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("ASCII letters and digits")
    }
}

impl FromStr for Glottocode {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let bytes = value.as_bytes();
        let well_formed = bytes.len() == 8
            && bytes[..4]
                .iter()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            && bytes[4..].iter().all(u8::is_ascii_digit);
        if !well_formed {
            return Err(LanguageError(format!("{value:?} is not a glottocode")));
        }
        let mut code = [0u8; 8];
        code.copy_from_slice(bytes);
        Ok(Self(code))
    }
}

impl TryFrom<String> for Glottocode {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Glottocode> for String {
    fn from(value: Glottocode) -> Self {
        value.as_str().to_string()
    }
}

impl fmt::Display for Glottocode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::Glottocode;

    #[test]
    fn glottocodes_are_checked_for_shape() {
        assert_eq!(
            "indo1319".parse::<Glottocode>().unwrap().as_str(),
            "indo1319"
        );
        assert!("b10b1234".parse::<Glottocode>().is_ok());
        for bad in ["Indo1319", "indo131", "indo13190", "indoabcd", ""] {
            assert!(bad.parse::<Glottocode>().is_err(), "{bad}");
        }
    }
}
