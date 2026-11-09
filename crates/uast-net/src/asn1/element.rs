use super::{Tag, TagClass};
use crate::NetError;
use std::ops::Range;

/// How deep elements may nest before a reader stops: deeper than any real
/// message, shallow enough that a crafted one cannot exhaust the stack.
pub(crate) const MAX_DEPTH: usize = 64;

/// One element's identifier and length octets (X.690 §8.1), read so far as
/// to know where its contents are.
#[derive(Debug, Clone)]
pub(crate) struct Element {
    pub tag: Tag,
    pub constructed: bool,
    /// The identifier's first byte.
    pub start: usize,
    pub contents: Range<usize>,
    /// Past the contents, and past the end-of-contents octets when the
    /// length is indefinite.
    pub end: usize,
}

impl Element {
    /// The element at `at`, which must end by `limit`. Under DER (`der`) a
    /// length must be definite and in its shortest form.
    pub(crate) fn parse(
        bytes: &[u8],
        at: usize,
        limit: usize,
        der: bool,
        depth: usize,
    ) -> Result<Self, NetError> {
        if depth > MAX_DEPTH {
            return Err(NetError::Malformed(format!(
                "ASN.1 elements nest deeper than {MAX_DEPTH}"
            )));
        }
        let byte = |offset: usize| -> Result<u8, NetError> {
            if offset < limit {
                bytes.get(offset).copied().ok_or(NetError::Truncated {
                    offset,
                    needed: 1,
                    available: 0,
                })
            } else {
                Err(NetError::Truncated {
                    offset,
                    needed: 1,
                    available: 0,
                })
            }
        };
        let first = byte(at)?;
        let class = TagClass::from_bits(first >> 6);
        let constructed = first & 0x20 != 0;
        let mut cursor = at + 1;
        let mut number = u32::from(first & 0x1f);
        if number == 0x1f {
            // High tag number form: base-128 digits, the last without its
            // top bit.
            number = 0;
            if der && byte(cursor)? == 0x80 {
                return Err(NetError::Malformed(format!(
                    "DER tag number at {at} has a leading zero digit"
                )));
            }
            loop {
                let digit = byte(cursor)?;
                cursor += 1;
                if number > u32::MAX >> 7 {
                    return Err(NetError::Malformed(format!(
                        "ASN.1 tag number at {at} is too large"
                    )));
                }
                number = number << 7 | u32::from(digit & 0x7f);
                if digit & 0x80 == 0 {
                    break;
                }
            }
        }
        if der && first & 0x1f == 0x1f && number < 0x1f {
            return Err(NetError::Malformed(format!(
                "DER tag number {number} at {at} needs no high tag form"
            )));
        }
        let tag = Tag { class, number };
        let first_length = byte(cursor)?;
        cursor += 1;
        let length = match first_length {
            0x80 => None,
            0xff => {
                return Err(NetError::Malformed(format!(
                    "ASN.1 length at {} uses the reserved form",
                    cursor - 1
                )));
            }
            short if short < 0x80 => Some(usize::from(short)),
            long => {
                let count = usize::from(long & 0x7f);
                if count > std::mem::size_of::<usize>() {
                    return Err(NetError::Malformed(format!(
                        "ASN.1 length at {} has {count} octets",
                        cursor - 1
                    )));
                }
                let mut length = 0usize;
                for index in 0..count {
                    length = length << 8 | usize::from(byte(cursor + index)?);
                }
                if der && (length < 0x80 || byte(cursor)? == 0) {
                    return Err(NetError::Malformed(format!(
                        "DER length at {} is longer than it needs to be",
                        cursor - 1
                    )));
                }
                cursor += count;
                Some(length)
            }
        };
        match length {
            Some(length) => {
                let end = cursor.checked_add(length).ok_or_else(|| {
                    NetError::Malformed(format!("ASN.1 length at {at} overflows"))
                })?;
                if end > limit {
                    return Err(NetError::Truncated {
                        offset: cursor,
                        needed: length,
                        available: limit.saturating_sub(cursor),
                    });
                }
                Ok(Self {
                    tag,
                    constructed,
                    start: at,
                    contents: cursor..end,
                    end,
                })
            }
            None if der => Err(NetError::Malformed(format!(
                "DER forbids the indefinite length at {at}"
            ))),
            None if !constructed => Err(NetError::Malformed(format!(
                "primitive ASN.1 element at {at} has an indefinite length"
            ))),
            None => {
                // The contents run to two zero octets, after any number of
                // whole elements.
                let start = cursor;
                loop {
                    if byte(cursor)? == 0 && byte(cursor + 1)? == 0 {
                        return Ok(Self {
                            tag,
                            constructed,
                            start: at,
                            contents: start..cursor,
                            end: cursor + 2,
                        });
                    }
                    cursor = Self::parse(bytes, cursor, limit, der, depth + 1)?.end;
                }
            }
        }
    }
}
