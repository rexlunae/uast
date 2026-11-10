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

/// Whether contents read as `kind` under `tag` are in DER's one canonical
/// form (X.690 §10, §11): an INTEGER or ENUMERATED with no redundant leading
/// octet, a BOOLEAN that is 00 or FF.
pub(crate) fn canonical(kind: Kind, tag: Tag, contents: &[u8]) -> bool {
    let kind = match kind {
        Kind::Universal => match Kind::of(tag) {
            Some(kind) => kind,
            None => return true,
        },
        kind => kind,
    };
    match (kind, contents) {
        (Kind::Integer | Kind::Unsigned, [0x00, next, ..]) => next & 0x80 != 0,
        (Kind::Integer, [0xff, next, ..]) => next & 0x80 == 0,
        (Kind::Integer | Kind::Unsigned, []) => false,
        (Kind::Boolean, [octet]) => matches!(octet, 0x00 | 0xff),
        _ => true,
    }
}

/// Big-endian two's complement in at most eight octets.
pub(crate) fn signed(contents: &[u8]) -> Option<i64> {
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
/// BMPString, UTF-32 for UniversalString, Latin-1 for a TeletexString that
/// is not UTF-8, and otherwise UTF-8, which the ASCII-only types are a
/// subset of. Octets with control characters other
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
        // TeletexString's T.61 repertoire is, in the certificates that use
        // it, almost always Latin-1 in practice; it is read as UTF-8 when it
        // is that, and as Latin-1 when not.
        (Some(_), 20) => String::from_utf8(contents.to_vec())
            .unwrap_or_else(|_| contents.iter().map(|&byte| char::from(byte)).collect()),
        _ => String::from_utf8(contents.to_vec()).ok()?,
    };
    text.chars()
        .all(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .then_some(text)
}
