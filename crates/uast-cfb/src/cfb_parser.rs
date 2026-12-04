use std::collections::HashSet;
use std::io::{self, Cursor, Read};

use crate::{CfbEntry, CfbFile};

/// Reads CFB structures and stream contents, rejecting invalid input.
#[derive(Debug, Default, Clone, Copy)]
pub struct CfbParser;

impl CfbParser {
    /// Reads a CFB file from bytes.
    pub fn read(bytes: &[u8]) -> io::Result<CfbFile> {
        let mut cfb = cfb::OpenOptions::new().open_with(Cursor::new(bytes))?;
        let entries: Vec<_> = cfb.walk().collect();
        let mut parsed = Vec::with_capacity(entries.len());
        for entry in entries {
            let contents = if entry.is_stream() {
                let mut bytes = Vec::new();
                cfb.open_stream(entry.path())?.read_to_end(&mut bytes)?;
                if bytes.len() as u64 != entry.len() {
                    return Err(invalid("stream length does not match directory"));
                }
                Some(bytes)
            } else {
                None
            };
            parsed.push(CfbEntry {
                path: entry.path().to_path_buf(),
                clsid: entry.clsid().to_string(),
                state_bits: entry.state_bits(),
                contents,
            });
        }
        let sector_size = match le16(bytes, 30)? {
            9 => 512,
            12 => 4096,
            _ => return Err(invalid("unsupported sector size")),
        };
        let count = le32(bytes, 44)? as usize;
        let mut fat_sectors = Vec::new();
        for pos in (76..512).step_by(4) {
            let id = le32(bytes, pos)?;
            if id != FREE {
                fat_sectors.push(id);
            }
        }
        let mut next = le32(bytes, 68)?;
        let difat_count = le32(bytes, 72)? as usize;
        let mut seen = HashSet::new();
        for _ in 0..difat_count {
            if !seen.insert(next) {
                return Err(invalid("cyclic DIFAT"));
            }
            let data = sector(bytes, sector_size, next)?;
            for pos in (0..sector_size - 4).step_by(4) {
                let id = le32(data, pos)?;
                if id != FREE {
                    fat_sectors.push(id);
                }
            }
            next = le32(data, sector_size - 4)?;
        }
        if fat_sectors.len() != count || (difat_count > 0 && next != END) {
            return Err(invalid("inconsistent DIFAT length"));
        }
        let mut unique_fat = HashSet::new();
        if fat_sectors.iter().any(|id| !unique_fat.insert(*id)) {
            return Err(invalid("duplicate FAT sector"));
        }
        let mut fat = Vec::new();
        for id in &fat_sectors {
            let data = sector(bytes, sector_size, *id)?;
            for pos in (0..sector_size).step_by(4) {
                fat.push(le32(data, pos)?);
            }
        }
        let mut mini_fat = Vec::new();
        let mut next = le32(bytes, 60)?;
        let mini_count = le32(bytes, 64)? as usize;
        seen.clear();
        for _ in 0..mini_count {
            if !seen.insert(next) {
                return Err(invalid("cyclic mini-FAT"));
            }
            let data = sector(bytes, sector_size, next)?;
            for pos in (0..sector_size).step_by(4) {
                mini_fat.push(le32(data, pos)?);
            }
            next = *fat
                .get(next as usize)
                .ok_or_else(|| invalid("mini-FAT sector outside FAT"))?;
        }
        if mini_count > 0 && next != END {
            return Err(invalid("inconsistent mini-FAT length"));
        }
        Ok(CfbFile {
            bytes: bytes.to_vec(),
            sector_size,
            fat_sectors,
            fat,
            mini_fat,
            entries: parsed,
        })
    }
}

const FREE: u32 = 0xffff_ffff;
const END: u32 = 0xffff_fffe;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn sector(bytes: &[u8], size: usize, id: u32) -> io::Result<&[u8]> {
    let start = (id as usize)
        .checked_add(1)
        .and_then(|id| id.checked_mul(size))
        .ok_or_else(|| invalid("sector offset overflow"))?;
    let end = start
        .checked_add(size)
        .ok_or_else(|| invalid("sector length overflow"))?;
    bytes
        .get(start..end)
        .ok_or_else(|| invalid("sector outside file"))
}

fn le16(bytes: &[u8], offset: usize) -> io::Result<u16> {
    let data = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| invalid("truncated CFB header"))?;
    Ok(u16::from_le_bytes([data[0], data[1]]))
}

fn le32(bytes: &[u8], offset: usize) -> io::Result<u32> {
    let data = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| invalid("truncated CFB data"))?;
    Ok(u32::from_le_bytes([data[0], data[1], data[2], data[3]]))
}
