//! Reading members of a zip archive, for modules imported from one.

use miniz_oxide::inflate::decompress_to_vec;
use std::collections::HashMap;

/// A zip archive's members by name.
pub(crate) struct ZipArchive {
    bytes: Vec<u8>,
    /// Each member's compression method, compressed size and where its
    /// local header starts.
    members: HashMap<String, (u16, usize, usize)>,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

impl ZipArchive {
    /// The archive `bytes` are, or `None` when they are not one.
    pub(crate) fn read(bytes: Vec<u8>) -> Option<ZipArchive> {
        // The end of central directory record, searched for from the end
        // (a comment may follow it).
        let end = (0..=bytes.len().checked_sub(22)?)
            .rev()
            .find(|&at| u32_at(&bytes, at) == Some(0x0605_4b50))?;
        let count = usize::from(u16_at(&bytes, end + 10)?);
        let mut at = u32_at(&bytes, end + 16)? as usize;
        let mut members = HashMap::with_capacity(count);
        for _ in 0..count {
            if u32_at(&bytes, at)? != 0x0201_4b50 {
                return None;
            }
            let method = u16_at(&bytes, at + 10)?;
            let compressed = u32_at(&bytes, at + 20)? as usize;
            let name_length = usize::from(u16_at(&bytes, at + 28)?);
            let extra_length = usize::from(u16_at(&bytes, at + 30)?);
            let comment_length = usize::from(u16_at(&bytes, at + 32)?);
            let local = u32_at(&bytes, at + 42)? as usize;
            let name = bytes.get(at + 46..at + 46 + name_length)?;
            members.insert(
                String::from_utf8_lossy(name).into_owned(),
                (method, compressed, local),
            );
            at += 46 + name_length + extra_length + comment_length;
        }
        Some(ZipArchive { bytes, members })
    }

    /// Whether it has a member `name`.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.members.contains_key(name)
    }

    /// The contents of the member `name`, when it has one it can read.
    pub(crate) fn contents(&self, name: &str) -> Option<Vec<u8>> {
        let &(method, compressed, local) = self.members.get(name)?;
        let b = &self.bytes;
        if u32_at(b, local)? != 0x0403_4b50 {
            return None;
        }
        let start =
            local + 30 + usize::from(u16_at(b, local + 26)?) + usize::from(u16_at(b, local + 28)?);
        let data = b.get(start..start + compressed)?;
        match method {
            0 => Some(data.to_vec()),
            8 => decompress_to_vec(data).ok(),
            _ => None,
        }
    }
}
