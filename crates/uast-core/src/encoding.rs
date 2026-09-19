use crate::{DecodeError, DecodeFailure};
use serde::{Deserialize, Serialize};

/// A character encoding that raw bytes can be decoded under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoding {
    /// UTF-8.
    Utf8,
    /// UTF-16 in little-endian byte order.
    Utf16LittleEndian,
    /// UTF-16 in big-endian byte order.
    Utf16BigEndian,
    /// UTF-32 in little-endian byte order.
    Utf32LittleEndian,
    /// UTF-32 in big-endian byte order.
    Utf32BigEndian,
    /// ISO 8859-1, mapping every byte directly to its code point.
    Latin1,
    /// Windows-1252, the Microsoft extension of Latin-1.
    Windows1252,
    /// 7-bit ASCII, rejecting any byte above `0x7F`.
    Ascii,
}

impl Encoding {
    /// Detects the encoding from a byte order mark, falling back to
    /// [`Encoding::Utf8`](Encoding::Utf8) when no mark is present.
    pub fn detect(bytes: &[u8]) -> Self {
        if bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF]) {
            Self::Utf32BigEndian
        } else if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) {
            Self::Utf32LittleEndian
        } else if bytes.starts_with(&[0xFE, 0xFF]) {
            Self::Utf16BigEndian
        } else if bytes.starts_with(&[0xFF, 0xFE]) {
            Self::Utf16LittleEndian
        } else {
            Self::Utf8
        }
    }

    /// Decodes bytes into text, stripping a matching byte order mark and
    /// reporting the byte offset of any invalid sequence. Offsets index into
    /// the original byte sequence, mark included.
    pub fn decode(self, bytes: &[u8]) -> Result<String, DecodeError> {
        let (mark_len, bytes) = self.strip_byte_order_mark(bytes);

        match self {
            Self::Utf8 => match std::str::from_utf8(bytes) {
                Ok(text) => Ok(text.to_string()),
                Err(error) => {
                    Err(self.error(mark_len + error.valid_up_to(), DecodeFailure::InvalidUtf8))
                }
            },
            Self::Utf16LittleEndian => decode_utf16(bytes, true, self, mark_len),
            Self::Utf16BigEndian => decode_utf16(bytes, false, self, mark_len),
            Self::Utf32LittleEndian => decode_utf32(bytes, true, self, mark_len),
            Self::Utf32BigEndian => decode_utf32(bytes, false, self, mark_len),
            Self::Latin1 => Ok(bytes.iter().map(|&byte| byte as char).collect()),
            Self::Windows1252 => Ok(bytes.iter().map(|&byte| windows_1252_char(byte)).collect()),
            Self::Ascii => match bytes.iter().position(|&byte| byte >= 0x80) {
                Some(offset) => Err(self.error(mark_len + offset, DecodeFailure::NotAscii)),
                None => Ok(bytes.iter().map(|&byte| byte as char).collect()),
            },
        }
    }

    /// Returns the length of the stripped mark together with the remaining
    /// bytes, so error offsets can be reported against the original input.
    fn strip_byte_order_mark<'a>(self, bytes: &'a [u8]) -> (usize, &'a [u8]) {
        let mark: &[u8] = match self {
            Self::Utf8 => &[0xEF, 0xBB, 0xBF],
            Self::Utf16LittleEndian => &[0xFF, 0xFE],
            Self::Utf16BigEndian => &[0xFE, 0xFF],
            Self::Utf32LittleEndian => &[0xFF, 0xFE, 0x00, 0x00],
            Self::Utf32BigEndian => &[0x00, 0x00, 0xFE, 0xFF],
            Self::Latin1 | Self::Windows1252 | Self::Ascii => return (0, bytes),
        };

        match bytes.strip_prefix(mark) {
            Some(rest) => (mark.len(), rest),
            None => (0, bytes),
        }
    }

    fn error(self, offset: usize, failure: DecodeFailure) -> DecodeError {
        DecodeError {
            encoding: self,
            offset,
            failure,
        }
    }
}

impl std::fmt::Display for Encoding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16LittleEndian => "UTF-16 little-endian",
            Self::Utf16BigEndian => "UTF-16 big-endian",
            Self::Utf32LittleEndian => "UTF-32 little-endian",
            Self::Utf32BigEndian => "UTF-32 big-endian",
            Self::Latin1 => "ISO 8859-1",
            Self::Windows1252 => "Windows-1252",
            Self::Ascii => "ASCII",
        };
        f.write_str(name)
    }
}

fn decode_utf16(
    bytes: &[u8],
    little_endian: bool,
    encoding: Encoding,
    mark_len: usize,
) -> Result<String, DecodeError> {
    let mut text = String::with_capacity(bytes.len() / 2);
    let mut units = bytes.chunks_exact(2);
    let mut pending_high: Option<(usize, u16)> = None;
    let mut index = 0usize;

    while let Some(unit_bytes) = units.next() {
        let unit = read_u16(unit_bytes, little_endian);
        let offset = index * 2;
        index += 1;

        if let Some((high_offset, high)) = pending_high.take() {
            if (0xDC00..=0xDFFF).contains(&unit) {
                let scalar =
                    0x1_0000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(unit) - 0xDC00);
                match char::from_u32(scalar) {
                    Some(decoded) => text.push(decoded),
                    None => {
                        return Err(
                            encoding.error(high_offset + mark_len, DecodeFailure::InvalidScalar)
                        );
                    }
                }
            } else {
                return Err(
                    encoding.error(high_offset + mark_len, DecodeFailure::UnpairedSurrogate)
                );
            }
            continue;
        }

        match unit {
            0xD800..=0xDBFF => pending_high = Some((offset, unit)),
            0xDC00..=0xDFFF => {
                return Err(encoding.error(offset + mark_len, DecodeFailure::UnpairedSurrogate));
            }
            _ => match char::from_u32(u32::from(unit)) {
                Some(decoded) => text.push(decoded),
                None => {
                    return Err(encoding.error(offset + mark_len, DecodeFailure::UnpairedSurrogate));
                }
            },
        }
    }

    if let Some((high_offset, _)) = pending_high {
        return Err(encoding.error(high_offset + mark_len, DecodeFailure::UnpairedSurrogate));
    }

    let remainder = units.remainder();
    if !remainder.is_empty() {
        return Err(encoding.error(
            bytes.len() - remainder.len() + mark_len,
            DecodeFailure::TruncatedUnit,
        ));
    }

    Ok(text)
}

fn decode_utf32(
    bytes: &[u8],
    little_endian: bool,
    encoding: Encoding,
    mark_len: usize,
) -> Result<String, DecodeError> {
    let mut text = String::with_capacity(bytes.len() / 4);
    let mut units = bytes.chunks_exact(4);
    let mut index = 0usize;

    while let Some(unit_bytes) = units.next() {
        let value = if little_endian {
            u32::from_le_bytes([unit_bytes[0], unit_bytes[1], unit_bytes[2], unit_bytes[3]])
        } else {
            u32::from_be_bytes([unit_bytes[0], unit_bytes[1], unit_bytes[2], unit_bytes[3]])
        };

        match char::from_u32(value) {
            Some(decoded) => text.push(decoded),
            None => return Err(encoding.error(index * 4 + mark_len, DecodeFailure::InvalidScalar)),
        }
        index += 1;
    }

    let remainder = units.remainder();
    if !remainder.is_empty() {
        return Err(encoding.error(
            bytes.len() - remainder.len() + mark_len,
            DecodeFailure::TruncatedUnit,
        ));
    }

    Ok(text)
}

fn read_u16(bytes: &[u8], little_endian: bool) -> u16 {
    if little_endian {
        u16::from_le_bytes([bytes[0], bytes[1]])
    } else {
        u16::from_be_bytes([bytes[0], bytes[1]])
    }
}

fn windows_1252_char(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];

    if (0x80..=0x9F).contains(&byte) {
        HIGH[(byte - 0x80) as usize]
    } else {
        byte as char
    }
}

#[cfg(test)]
mod tests {
    use super::Encoding;
    use crate::{DecodeError, DecodeFailure};

    #[test]
    fn detect_recognizes_byte_order_marks() {
        assert_eq!(Encoding::detect(&[0xEF, 0xBB, 0xBF, b'a']), Encoding::Utf8);
        assert_eq!(
            Encoding::detect(&[0xFF, 0xFE, 0x41, 0x00]),
            Encoding::Utf16LittleEndian
        );
        assert_eq!(
            Encoding::detect(&[0xFE, 0xFF, 0x00, 0x41]),
            Encoding::Utf16BigEndian
        );
        assert_eq!(
            Encoding::detect(&[0xFF, 0xFE, 0x00, 0x00]),
            Encoding::Utf32LittleEndian
        );
        assert_eq!(
            Encoding::detect(&[0x00, 0x00, 0xFE, 0xFF]),
            Encoding::Utf32BigEndian
        );
        assert_eq!(Encoding::detect(b"plain"), Encoding::Utf8);
        assert_eq!(Encoding::detect(&[]), Encoding::Utf8);
    }

    #[test]
    fn utf8_decode_strips_the_byte_order_mark_and_reports_invalid_sequences() {
        assert_eq!(
            Encoding::Utf8.decode(b"\xEF\xBB\xBFhello").unwrap(),
            "hello"
        );
        assert_eq!(
            Encoding::Utf8.decode("h\u{e9}llo".as_bytes()).unwrap(),
            "h\u{e9}llo"
        );

        let error = Encoding::Utf8.decode(b"ab\xFF").unwrap_err();
        assert_eq!(
            error,
            DecodeError {
                encoding: Encoding::Utf8,
                offset: 2,
                failure: DecodeFailure::InvalidUtf8,
            }
        );
    }

    #[test]
    fn utf16_decodes_both_byte_orders_with_surrogate_pairs() {
        let little = Encoding::Utf16LittleEndian
            .decode(&[0xFF, 0xFE, 0x41, 0x00, 0x3D, 0xD8, 0x02, 0xDE])
            .unwrap();
        assert_eq!(little, "A\u{1F602}");

        let big = Encoding::Utf16BigEndian
            .decode(&[0xFE, 0xFF, 0x00, 0x41, 0xD8, 0x3D, 0xDE, 0x02])
            .unwrap();
        assert_eq!(big, "A\u{1F602}");
    }

    #[test]
    fn utf16_rejects_unpaired_surrogates_and_truncated_units() {
        let lone_low = Encoding::Utf16BigEndian.decode(&[0xDC, 0x00]).unwrap_err();
        assert_eq!(lone_low.failure, DecodeFailure::UnpairedSurrogate);
        assert_eq!(lone_low.offset, 0);

        let lone_high = Encoding::Utf16BigEndian
            .decode(&[0xD8, 0x00, 0x00, 0x41])
            .unwrap_err();
        assert_eq!(lone_high.failure, DecodeFailure::UnpairedSurrogate);
        assert_eq!(lone_high.offset, 0);

        let truncated = Encoding::Utf16LittleEndian
            .decode(&[0x41, 0x00, 0x42])
            .unwrap_err();
        assert_eq!(truncated.failure, DecodeFailure::TruncatedUnit);
        assert_eq!(truncated.offset, 2);
    }

    #[test]
    fn utf32_decodes_both_byte_orders_and_strips_the_mark() {
        let little = Encoding::Utf32LittleEndian
            .decode(&[
                0xFF, 0xFE, 0x00, 0x00, 0x41, 0x00, 0x00, 0x00, 0x02, 0xF6, 0x01, 0x00,
            ])
            .unwrap();
        assert_eq!(little, "A\u{1F602}");

        let big = Encoding::Utf32BigEndian
            .decode(&[0x00, 0x00, 0x00, 0x41, 0x00, 0x01, 0xF6, 0x02])
            .unwrap();
        assert_eq!(big, "A\u{1F602}");
    }

    #[test]
    fn marked_invalid_input_reports_offsets_in_the_original_bytes() {
        let utf8 = Encoding::Utf8
            .decode(&[0xEF, 0xBB, 0xBF, b'a', 0xFF])
            .unwrap_err();
        assert_eq!(utf8.offset, 4);

        let utf16_lone_low = Encoding::Utf16BigEndian
            .decode(&[0xFE, 0xFF, 0xDC, 0x00])
            .unwrap_err();
        assert_eq!(utf16_lone_low.offset, 2);

        let utf16_truncated = Encoding::Utf16LittleEndian
            .decode(&[0xFF, 0xFE, 0x41, 0x00, 0x42])
            .unwrap_err();
        assert_eq!(utf16_truncated.offset, 4);

        let utf32_surrogate = Encoding::Utf32LittleEndian
            .decode(&[0xFF, 0xFE, 0x00, 0x00, 0x00, 0xD8, 0x00, 0x00])
            .unwrap_err();
        assert_eq!(utf32_surrogate.offset, 4);

        let utf32_truncated = Encoding::Utf32BigEndian
            .decode(&[0x00, 0x00, 0xFE, 0xFF, 0x00, 0x00, 0x00])
            .unwrap_err();
        assert_eq!(utf32_truncated.offset, 4);
    }

    #[test]
    fn utf32_rejects_invalid_scalars_and_truncated_units() {
        let surrogate = Encoding::Utf32LittleEndian
            .decode(&[0x00, 0xD8, 0x00, 0x00])
            .unwrap_err();
        assert_eq!(surrogate.failure, DecodeFailure::InvalidScalar);
        assert_eq!(surrogate.offset, 0);

        let beyond = Encoding::Utf32LittleEndian
            .decode(&[0x00, 0x00, 0x11, 0x00])
            .unwrap_err();
        assert_eq!(beyond.failure, DecodeFailure::InvalidScalar);

        let truncated = Encoding::Utf32BigEndian
            .decode(&[0x00, 0x00, 0x00])
            .unwrap_err();
        assert_eq!(truncated.failure, DecodeFailure::TruncatedUnit);
        assert_eq!(truncated.offset, 0);
    }

    #[test]
    fn single_byte_encodings_decode_without_byte_order_marks() {
        assert_eq!(
            Encoding::Latin1.decode(&[0x41, 0xE9, 0xFF]).unwrap(),
            "A\u{e9}\u{ff}"
        );
        assert_eq!(
            Encoding::Latin1.decode(&[0xEF, 0xBB, 0xBF]).unwrap(),
            "\u{ef}\u{bb}\u{bf}"
        );
        assert_eq!(
            Encoding::Windows1252.decode(&[0x80, 0x93, 0xE9]).unwrap(),
            "\u{20AC}\u{201C}\u{e9}"
        );
        assert_eq!(Encoding::Windows1252.decode(&[0x81]).unwrap(), "\u{81}");
        assert_eq!(Encoding::Ascii.decode(b"plain").unwrap(), "plain");

        let error = Encoding::Ascii.decode(&[0x41, 0x80]).unwrap_err();
        assert_eq!(error.failure, DecodeFailure::NotAscii);
        assert_eq!(error.offset, 1);
    }

    #[test]
    fn encodings_roundtrip_through_serde() {
        let json =
            serde_json::to_string(&Encoding::Utf16BigEndian).expect("expected serialization");

        assert_eq!(json, r#""Utf16BigEndian""#);
        assert_eq!(
            serde_json::from_str::<Encoding>(&json).expect("expected deserialization"),
            Encoding::Utf16BigEndian
        );
    }
}
