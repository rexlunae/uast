//! The integer and string codes the multiplexed protocols share: HPACK's
//! and QPACK's prefixed integers and Huffman-coded strings (RFC 7541 §5),
//! and QUIC's variable-length integers (RFC 9000 §16).

use super::tables::HUFFMAN;
use crate::{NetError, UnitWriter};
use std::sync::OnceLock;

/// A prefixed integer whose first byte, at `at`, keeps its low
/// `prefix` bits for it; returns the value and where it ends.
pub(super) fn prefixed(
    unit: &UnitWriter<'_>,
    at: usize,
    prefix: u32,
    limit: usize,
) -> Result<(u64, usize), NetError> {
    let mask = (1u64 << prefix) - 1;
    let first = u64::from(byte(unit, at, limit)?) & mask;
    if first < mask {
        return Ok((first, at + 1));
    }
    let mut value = mask;
    let mut shift = 0;
    let mut cursor = at + 1;
    loop {
        let next = byte(unit, cursor, limit)?;
        cursor += 1;
        if shift > 56 {
            return Err(NetError::Malformed(format!(
                "a prefixed integer at {at} overflows 64 bits"
            )));
        }
        value = value
            .checked_add(u64::from(next & 0x7F) << shift)
            .ok_or_else(|| NetError::Malformed(format!("a prefixed integer at {at} overflows")))?;
        shift += 7;
        if next & 0x80 == 0 {
            return Ok((value, cursor));
        }
    }
}

fn byte(unit: &UnitWriter<'_>, at: usize, limit: usize) -> Result<u8, NetError> {
    if at >= limit {
        return Err(NetError::Truncated {
            offset: at,
            needed: 1,
            available: 0,
        });
    }
    unit.u8(at)
}

/// A QUIC variable-length integer at `at`: its first two bits say whether
/// it takes one, two, four or eight bytes. Returns the value and its end.
pub(super) fn varint(
    unit: &UnitWriter<'_>,
    at: usize,
    limit: usize,
) -> Result<(u64, usize), NetError> {
    let first = byte(unit, at, limit)?;
    let width = 1usize << (first >> 6);
    if at + width > limit {
        return Err(NetError::Truncated {
            offset: at,
            needed: width,
            available: limit.saturating_sub(at),
        });
    }
    let bytes = unit.slice(at..at + width)?;
    let value = bytes[1..]
        .iter()
        .fold(u64::from(first & 0x3F), |value, &byte| {
            (value << 8) | u64::from(byte)
        });
    Ok((value, at + width))
}

/// The Huffman code's symbols sorted by length and then code, for lookup.
fn codes() -> &'static [(u8, u32, u16)] {
    static CODES: OnceLock<Vec<(u8, u32, u16)>> = OnceLock::new();
    CODES.get_or_init(|| {
        let mut codes: Vec<(u8, u32, u16)> = HUFFMAN
            .iter()
            .enumerate()
            .map(|(symbol, &(code, length))| (length, code, symbol as u16))
            .collect();
        codes.sort_unstable();
        codes
    })
}

/// Huffman-coded bytes as the text they code (RFC 7541 §5.2). The padding
/// after the last symbol must be fewer than eight bits, all ones.
pub(super) fn huffman(bytes: &[u8]) -> Result<String, NetError> {
    let codes = codes();
    let mut out = Vec::with_capacity(bytes.len() * 8 / 5);
    let mut code = 0u32;
    let mut length = 0u8;
    for &byte in bytes {
        for shift in (0..8).rev() {
            code = (code << 1) | u32::from((byte >> shift) & 1);
            length += 1;
            if length < 5 {
                continue;
            }
            if let Ok(found) = codes.binary_search_by(|&(l, c, _)| (l, c).cmp(&(length, code))) {
                let symbol = codes[found].2;
                if symbol == 256 {
                    return Err(NetError::Malformed("a Huffman string codes its end".into()));
                }
                out.push(symbol as u8);
                code = 0;
                length = 0;
            } else if length >= 30 {
                return Err(NetError::Malformed("no Huffman code matches".into()));
            }
        }
    }
    if length >= 8 || code != (1 << length) - 1 {
        return Err(NetError::Malformed(
            "a Huffman string's padding is not all ones".into(),
        ));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}
