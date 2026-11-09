//! Reads the entries of a zip archive, as a 3MF package is.

use crate::ThreeMfError;
use crate::zip_entry::ZipEntry;

/// The most a 3MF part may inflate to.
const MAX_PART: usize = 1 << 30;

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The entries the central directory lists.
pub(crate) fn entries(bytes: &[u8]) -> Result<Vec<ZipEntry>, ThreeMfError> {
    // The end of central directory record is the last 22 bytes, unless a
    // comment of up to 65535 bytes follows it.
    let lowest = bytes.len().saturating_sub(22 + 65535);
    let end = (lowest..=bytes.len().saturating_sub(22))
        .rev()
        .find(|&at| u32_at(bytes, at) == Some(0x0605_4b50))
        .ok_or(ThreeMfError::NotZip)?;
    let corrupt = ThreeMfError::Corrupt { offset: end };
    let count = u16_at(bytes, end + 10).ok_or(corrupt.clone())?;
    let start = u32_at(bytes, end + 16).ok_or(corrupt.clone())?;
    if start == u32::MAX || count == u16::MAX {
        return Err(ThreeMfError::Unsupported { what: "zip64" });
    }
    let mut at = start as usize;
    let mut found = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let corrupt = ThreeMfError::Corrupt { offset: at };
        if u32_at(bytes, at) != Some(0x0201_4b50) {
            return Err(corrupt);
        }
        let field = |offset: usize| u32_at(bytes, at + offset).ok_or(corrupt.clone());
        let short = |offset: usize| u16_at(bytes, at + offset).ok_or(corrupt.clone());
        let method = short(10)?;
        let compressed_size = field(20)?;
        let size = field(24)?;
        let (name_length, extra, comment) = (short(28)?, short(30)?, short(32)?);
        let header = field(42)?;
        let name_start = at + 46;
        let name = bytes
            .get(name_start..name_start + name_length as usize)
            .ok_or(corrupt.clone())?;
        found.push(ZipEntry {
            name: String::from_utf8_lossy(name).into_owned(),
            method,
            compressed_size: compressed_size.into(),
            size: size.into(),
            header: header.into(),
        });
        at = name_start + name_length as usize + extra as usize + comment as usize;
    }
    Ok(found)
}

/// The bytes an entry holds, inflated.
pub(crate) fn extract(bytes: &[u8], entry: &ZipEntry) -> Result<Vec<u8>, ThreeMfError> {
    let at = entry.header as usize;
    let corrupt = ThreeMfError::Corrupt { offset: at };
    if u32_at(bytes, at) != Some(0x0403_4b50) {
        return Err(corrupt);
    }
    let name_length = u16_at(bytes, at + 26).ok_or(corrupt.clone())? as usize;
    let extra = u16_at(bytes, at + 28).ok_or(corrupt.clone())? as usize;
    let data = at + 30 + name_length + extra;
    let stored = bytes
        .get(data..data + entry.compressed_size as usize)
        .ok_or(corrupt.clone())?;
    let content = match entry.method {
        0 => stored.to_vec(),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(stored, MAX_PART)
            .map_err(|_| corrupt.clone())?,
        _ => {
            return Err(ThreeMfError::Unsupported {
                what: "compression method",
            });
        }
    };
    if content.len() as u64 != entry.size {
        return Err(corrupt);
    }
    Ok(content)
}
