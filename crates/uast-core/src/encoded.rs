use crate::{DecodeError, Encoding, Uast};
use serde::{Deserialize, Serialize};

/// Raw bytes together with the encoding that gives them meaning.
///
/// This is the outermost text layer: bytes become decoded text here, before
/// any parsing happens. [`Encoded::detect`](Encoded::detect) infers an
/// encoding from a byte order mark (falling back to UTF-8); [`Encoded::new`](Encoded::new)
/// declares one explicitly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub encoding: Encoding,
}

impl Encoded {
    pub fn new(bytes: impl Into<Vec<u8>>, encoding: Encoding) -> Self {
        Self {
            bytes: bytes.into(),
            encoding,
        }
    }

    /// Infers the encoding from a byte order mark, falling back to UTF-8.
    pub fn detect(bytes: impl Into<Vec<u8>>) -> Self {
        let bytes = bytes.into();
        Self {
            encoding: Encoding::detect(&bytes),
            bytes,
        }
    }

    /// Decodes the bytes into text.
    pub fn decode(&self) -> Result<String, DecodeError> {
        self.encoding.decode(&self.bytes)
    }

    /// Decodes the bytes and parses them into a Uast.
    pub fn parse(&self) -> Result<Uast, DecodeError> {
        self.decode().map(Uast::from_text)
    }
}

#[cfg(test)]
mod tests {
    use super::Encoded;
    use crate::{DecodeFailure, Encoding, Uast};

    #[test]
    fn detect_and_parse_decode_marked_bytes() {
        let encoded = Encoded::detect([0xFF, 0xFE, 0x68, 0x00, 0x69, 0x00]);

        assert_eq!(encoded.encoding, Encoding::Utf16LittleEndian);

        let ast = encoded.parse().expect("expected valid UTF-16");
        assert_eq!(ast, Uast::from_text("hi".to_string()));
    }

    #[test]
    fn parse_is_strict_about_the_declared_encoding() {
        let encoded = Encoded::new([0x41, 0xFF], Encoding::Utf8);

        assert!(matches!(
            encoded.parse(),
            Err(error) if error.failure == DecodeFailure::InvalidUtf8,
        ));
    }

    #[test]
    fn declared_encodings_survive_serde() {
        let encoded = Encoded::new(b"h\xE9llo".to_vec(), Encoding::Windows1252);

        let json = serde_json::to_string(&encoded).expect("expected serialization");
        let decoded: Encoded = serde_json::from_str(&json).expect("expected deserialization");

        assert_eq!(decoded, encoded);
        assert_eq!(decoded.decode().expect("expected decoding"), "h\u{e9}llo");
    }
}
