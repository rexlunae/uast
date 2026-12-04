use std::io;

use crate::{CfbFile, CfbParser, WordPiece};

/// A Word 97–2003 document's text and its retained compound file.
///
/// `text` includes Word's control characters and all subdocuments in CP order;
/// it is not normalized, and does not claim to reconstruct formatting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordDocument {
    pub container: CfbFile,
    pub text: String,
    pub pieces: Vec<WordPiece>,
    /// Length of the main body in UTF-16 code units.
    pub main_text_units: u32,
}

impl WordDocument {
    pub fn read(bytes: &[u8]) -> io::Result<Self> {
        Self::from_container(CfbParser::read(bytes)?)
    }

    pub fn from_container(container: CfbFile) -> io::Result<Self> {
        let word = container
            .stream("/WordDocument")
            .ok_or_else(|| invalid("missing WordDocument stream"))?;
        if u16_at(word, 0)? != 0xa5ec {
            return Err(invalid("invalid Word FIB signature"));
        }
        let version = u16_at(word, 2)?;
        if !(0x00c1..=0x0112).contains(&version) {
            return Err(invalid("unsupported Word version"));
        }
        let flags = u16_at(word, 10)?;
        if flags & 0x8100 != 0 {
            return Err(invalid("encrypted or obfuscated Word document"));
        }
        let csw = usize::from(u16_at(word, 32)?);
        let cslw_at = 34usize
            .checked_add(csw * 2)
            .ok_or_else(|| invalid("FIB overflow"))?;
        let cslw = usize::from(u16_at(word, cslw_at)?);
        if cslw < 4 {
            return Err(invalid("missing Word text length"));
        }
        let main_text_units = u32_at(word, cslw_at + 2 + 3 * 4)?;
        let pairs_at = cslw_at
            .checked_add(2 + cslw * 4)
            .ok_or_else(|| invalid("FIB overflow"))?;
        let pairs_count = usize::from(u16_at(word, pairs_at)?);
        if pairs_count <= 33 {
            return Err(invalid("missing Word piece-table location"));
        }
        let pair = pairs_at + 2 + 33 * 8;
        let clx_start = u32_at(word, pair)? as usize;
        let clx_len = u32_at(word, pair + 4)? as usize;
        let table_name = if flags & 0x0200 != 0 {
            "/1Table"
        } else {
            "/0Table"
        };
        let table = container
            .stream(table_name)
            .ok_or_else(|| invalid("missing selected Word table stream"))?;
        let clx_end = clx_start
            .checked_add(clx_len)
            .ok_or_else(|| invalid("CLX overflow"))?;
        let clx = table
            .get(clx_start..clx_end)
            .ok_or_else(|| invalid("CLX outside table stream"))?;
        let plc = piece_table(clx)?;
        if plc.len() < 4 || !(plc.len() - 4).is_multiple_of(12) {
            return Err(invalid("invalid piece table length"));
        }
        let count = (plc.len() - 4) / 12;
        let descriptors = (count + 1) * 4;
        if u32_at(plc, 0)? != 0 {
            return Err(invalid("piece table does not begin at CP zero"));
        }
        let mut pieces = Vec::new();
        let mut units = Vec::new();
        for i in 0..count {
            let cp_start = u32_at(plc, i * 4)?;
            let cp_end = u32_at(plc, (i + 1) * 4)?;
            let length = cp_end
                .checked_sub(cp_start)
                .ok_or_else(|| invalid("nonmonotonic piece positions"))?
                as usize;
            let descriptor = descriptors + i * 8;
            let packed = u32_at(plc, descriptor + 2)?;
            let compressed = packed & 0x4000_0000 != 0;
            let raw_offset = (packed & 0x3fff_ffff) as usize;
            if compressed && !raw_offset.is_multiple_of(2) {
                return Err(invalid("odd compressed piece offset"));
            }
            let offset = if compressed {
                raw_offset / 2
            } else {
                raw_offset
            };
            let byte_len = length
                .checked_mul(if compressed { 1 } else { 2 })
                .ok_or_else(|| invalid("piece length overflow"))?;
            let end = offset
                .checked_add(byte_len)
                .ok_or_else(|| invalid("piece end overflow"))?;
            let data = word
                .get(offset..end)
                .ok_or_else(|| invalid("piece outside WordDocument stream"))?;
            if compressed {
                units.extend(data.iter().copied().map(compressed_unit));
            } else {
                units.extend(
                    data.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| u16::from_le_bytes([pair[0], pair[1]])),
                );
            }
            pieces.push(WordPiece {
                cp_start,
                cp_end,
                offset,
                compressed,
                modifier: u16_at(plc, descriptor + 6)?,
            });
        }
        if main_text_units as usize > units.len() {
            return Err(invalid("main text exceeds piece table"));
        }
        let text = String::from_utf16(&units).map_err(|_| invalid("invalid UTF-16 Word text"))?;
        Ok(Self {
            container,
            text,
            pieces,
            main_text_units,
        })
    }
}

fn piece_table(clx: &[u8]) -> io::Result<&[u8]> {
    let mut at = 0usize;
    loop {
        match clx.get(at) {
            Some(1) => {
                let len = usize::from(u16_at(clx, at + 1)?);
                at = at
                    .checked_add(3 + len)
                    .ok_or_else(|| invalid("CLX overflow"))?;
                if at > clx.len() {
                    return Err(invalid("truncated CLX properties"));
                }
            }
            Some(2) => {
                let len = u32_at(clx, at + 1)? as usize;
                let start = at + 5;
                let end = start
                    .checked_add(len)
                    .ok_or_else(|| invalid("piece table overflow"))?;
                if end != clx.len() {
                    return Err(invalid("invalid CLX length"));
                }
                return clx
                    .get(start..end)
                    .ok_or_else(|| invalid("truncated piece table"));
            }
            _ => return Err(invalid("missing piece table")),
        }
    }
}

// MS-DOC FcCompressed maps these bytes specially; all others are Unicode values.
fn compressed_unit(byte: u8) -> u16 {
    match byte {
        0x82 => 0x201a,
        0x83 => 0x0192,
        0x84 => 0x201e,
        0x85 => 0x2026,
        0x86 => 0x2020,
        0x87 => 0x2021,
        0x88 => 0x02c6,
        0x89 => 0x2030,
        0x8a => 0x0160,
        0x8b => 0x2039,
        0x8c => 0x0152,
        0x91 => 0x2018,
        0x92 => 0x2019,
        0x93 => 0x201c,
        0x94 => 0x201d,
        0x95 => 0x2022,
        0x96 => 0x2013,
        0x97 => 0x2014,
        0x98 => 0x02dc,
        0x99 => 0x2122,
        0x9a => 0x0161,
        0x9b => 0x203a,
        0x9c => 0x0153,
        0x9f => 0x0178,
        _ => u16::from(byte),
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn u16_at(data: &[u8], at: usize) -> io::Result<u16> {
    let bytes = data
        .get(at..at + 2)
        .ok_or_else(|| invalid("truncated Word data"))?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}
fn u32_at(data: &[u8], at: usize) -> io::Result<u32> {
    let bytes = data
        .get(at..at + 4)
        .ok_or_else(|| invalid("truncated Word data"))?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}
