//! The character encoding of a dBASE table's text.

use serde::{Deserialize, Serialize};

/// The encoding a `.dbf`'s character fields are written in, as a shapefile's
/// `.cpg` names it or the table's language driver byte implies it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DbfEncoding {
    Utf8,
    /// Windows code page 1252, the "ANSI" most shapefiles without a `.cpg` use.
    Windows1252,
    /// ISO 8859-1.
    Latin1,
    /// Another encoding, by the name it was given. Its text is decoded only when
    /// it is plain ASCII.
    Other(String),
}

/// Windows-1252's characters for 0x80 to 0x9F; the five it leaves undefined
/// map to the control of the same number, as the WHATWG Encoding Standard does.
const WINDOWS_1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}', '\u{178}',
];

impl DbfEncoding {
    /// The encoding a `.cpg` file names. Its text is a code page number or an
    /// encoding name, in whatever case the writer chose.
    pub fn of_cpg(text: &str) -> Self {
        let name = text.trim();
        let folded: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_uppercase();
        match folded.as_str() {
            "UTF8" | "65001" => Self::Utf8,
            "1252" | "CP1252" | "WINDOWS1252" | "ANSI1252" | "ANSI" => Self::Windows1252,
            "88591" | "ISO88591" | "LATIN1" | "28591" => Self::Latin1,
            _ => Self::Other(name.to_string()),
        }
    }

    /// The encoding a language driver id implies, for the ids that name one this
    /// reader decodes. 0 says nothing.
    pub fn of_language_driver(id: u8) -> Option<Self> {
        match id {
            0x03 | 0x57 => Some(Self::Windows1252),
            _ => None,
        }
    }

    /// Text in this encoding, or `None` when these bytes cannot be read in it.
    pub fn decode(&self, bytes: &[u8]) -> Option<String> {
        match self {
            Self::Utf8 => std::str::from_utf8(bytes).ok().map(str::to_string),
            Self::Latin1 => Some(bytes.iter().map(|&b| char::from(b)).collect()),
            Self::Windows1252 => Some(
                bytes
                    .iter()
                    .map(|&b| match b {
                        0x80..=0x9F => WINDOWS_1252_HIGH[usize::from(b - 0x80)],
                        _ => char::from(b),
                    })
                    .collect(),
            ),
            Self::Other(_) => bytes
                .is_ascii()
                .then(|| String::from_utf8_lossy(bytes).into_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DbfEncoding;

    #[test]
    fn cpg_spellings_name_one_encoding() {
        assert_eq!(DbfEncoding::of_cpg("UTF-8\r\n"), DbfEncoding::Utf8);
        assert_eq!(DbfEncoding::of_cpg("1252"), DbfEncoding::Windows1252);
        assert_eq!(DbfEncoding::of_cpg("ISO-8859-1"), DbfEncoding::Latin1);
        assert_eq!(
            DbfEncoding::of_cpg("Big5"),
            DbfEncoding::Other("Big5".to_string())
        );
    }

    #[test]
    fn each_encoding_decodes_its_own_bytes() {
        assert_eq!(
            DbfEncoding::Windows1252.decode(b"\x80 caf\xe9"),
            Some("€ café".to_string())
        );
        assert_eq!(
            DbfEncoding::Latin1.decode(b"caf\xe9"),
            Some("café".to_string())
        );
        assert_eq!(DbfEncoding::Utf8.decode(b"caf\xe9"), None);
        assert_eq!(
            DbfEncoding::Other("Big5".to_string()).decode(b"\xa4\xa4"),
            None
        );
    }
}
