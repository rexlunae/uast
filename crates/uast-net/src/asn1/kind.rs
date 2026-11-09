use super::{Tag, oid};
use crate::FieldValue;
use crate::address::{hex, ipv4};

/// How a primitive element's contents are read, when the schema knows more
/// than the tag says: an implicitly tagged INTEGER, an OCTET STRING that is
/// a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// By the universal type the tag names; other tags stay bytes.
    Universal,
    /// A two's complement integer (INTEGER, ENUMERATED).
    Integer,
    /// An integer that is never negative: SNMP's counters, gauges and ticks.
    Unsigned,
    /// BOOLEAN: any non-zero octet is true.
    Boolean,
    /// NULL: no contents.
    Null,
    /// An OBJECT IDENTIFIER, in dotted form.
    ObjectIdentifier,
    /// Octets that are text: an LDAP name, a Kerberos realm.
    Text,
    /// Octets that are not text: a key, a cipher, an engine id.
    Octets,
    /// A BIT STRING: a count of unused bits, then the bits.
    Bits,
    /// Four octets that are an IPv4 address: SNMP's IpAddress.
    Address,
}

impl Kind {
    /// The facts `contents` give under this kind, read as `tag`: the value
    /// under `value` when it decodes, the octets under `bytes` when not.
    pub(crate) fn facts(self, tag: Tag, contents: &[u8]) -> Vec<(&'static str, FieldValue)> {
        let kind = match self {
            Self::Universal => match Self::of(tag) {
                Some(kind) => kind,
                None => return vec![("bytes", hex(contents).into())],
            },
            kind => kind,
        };
        let bytes = || vec![("bytes", FieldValue::Text(hex(contents)))];
        match kind {
            Self::Universal => bytes(),
            Self::Integer => match signed(contents) {
                Some(value) => vec![("value", FieldValue::Signed(value))],
                None => bytes(),
            },
            Self::Unsigned => match unsigned(contents) {
                Some(value) => vec![("value", FieldValue::Unsigned(value))],
                None => bytes(),
            },
            Self::Boolean => match contents {
                [octet] => vec![("value", FieldValue::Flag(*octet != 0))],
                _ => bytes(),
            },
            Self::Null if contents.is_empty() => Vec::new(),
            Self::Null => bytes(),
            Self::ObjectIdentifier => match oid::dotted(contents) {
                Some(dotted) => {
                    let mut facts = Vec::new();
                    if let Some(name) = oid::name(&dotted) {
                        facts.push(("oid_name", FieldValue::Text(name.to_string())));
                    }
                    facts.insert(0, ("value", FieldValue::Text(dotted)));
                    facts
                }
                None => bytes(),
            },
            Self::Text => match text(tag, contents) {
                Some(text) => vec![("value", FieldValue::Text(text))],
                None => bytes(),
            },
            Self::Octets => bytes(),
            Self::Bits => match contents.split_first() {
                Some((&unused, rest)) if unused < 8 && (unused == 0 || !rest.is_empty()) => vec![
                    ("unused_bits", FieldValue::Unsigned(unused.into())),
                    ("bytes", FieldValue::Text(hex(rest))),
                ],
                _ => bytes(),
            },
            Self::Address => match ipv4(contents) {
                Some(address) => vec![("value", FieldValue::Text(address))],
                None => bytes(),
            },
        }
    }

    /// How a universal type's contents read, for the types that have one
    /// reading. An OCTET STRING is text when it is printable and bytes when
    /// not, which the key it is written under says.
    fn of(tag: Tag) -> Option<Self> {
        tag.universal_name()?;
        Some(match tag.number {
            1 => Self::Boolean,
            2 | 10 => Self::Integer,
            3 => Self::Bits,
            5 => Self::Null,
            6 => Self::ObjectIdentifier,
            4 | 7 | 12 | 18..=30 => Self::Text,
            _ => return None,
        })
    }
}

/// Big-endian two's complement in at most eight octets.
fn signed(contents: &[u8]) -> Option<i64> {
    if contents.is_empty() || contents.len() > 8 {
        return None;
    }
    let negative = contents[0] & 0x80 != 0;
    let start = if negative { -1i64 } else { 0 };
    Some(
        contents
            .iter()
            .fold(start, |value, &octet| value << 8 | i64::from(octet)),
    )
}

/// A non-negative integer, which may need a leading zero octet: nine octets
/// for the largest 64-bit counter.
fn unsigned(contents: &[u8]) -> Option<u64> {
    let digits = match contents {
        [] => return None,
        [0, rest @ ..] if contents.len() == 9 => rest,
        _ if contents.len() > 8 => return None,
        _ => contents,
    };
    Some(
        digits
            .iter()
            .fold(0u64, |value, &octet| value << 8 | u64::from(octet)),
    )
}

/// Octets as text, by the character set the tag names: UTF-16 for
/// BMPString, UTF-32 for UniversalString, and otherwise UTF-8, which the
/// ASCII-only types are a subset of. Octets with control characters other
/// than tab and line breaks are not text.
fn text(tag: Tag, contents: &[u8]) -> Option<String> {
    let text = match (tag.universal_name(), tag.number) {
        (Some(_), 30) => {
            if !contents.len().is_multiple_of(2) {
                return None;
            }
            let units: Vec<u16> = contents
                .chunks(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16(&units).ok()?
        }
        (Some(_), 28) => {
            if !contents.len().is_multiple_of(4) {
                return None;
            }
            contents
                .chunks(4)
                .map(|quad| {
                    char::from_u32(u32::from_be_bytes([quad[0], quad[1], quad[2], quad[3]]))
                })
                .collect::<Option<String>>()?
        }
        _ => String::from_utf8(contents.to_vec()).ok()?,
    };
    text.chars()
        .all(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .then_some(text)
}
