use super::literal::{line, number, string};
use super::tables::HPACK_STATIC;
use crate::{NetError, UnitWriter};
use std::collections::VecDeque;
use std::ops::Range;
use uast_core::NodeId;

/// A header block's field lines, and the headers they carry.
type Decoded = (Vec<NodeId>, Vec<(String, String)>);

/// One direction's HPACK decoding context (RFC 7541): the dynamic table
/// the sender's encoder fills, which header blocks refer to by index after
/// the static table's 61 entries.
///
/// A block that cannot be read — split across CONTINUATION frames, or
/// broken — leaves the table unknown, and later references into it are
/// kept as indices without the header they name.
#[derive(Debug, Clone)]
pub(super) struct Hpack {
    table: VecDeque<(String, String)>,
    size: usize,
    max: usize,
    lost: bool,
}

impl Default for Hpack {
    fn default() -> Self {
        Self {
            table: VecDeque::new(),
            size: 0,
            // SETTINGS_HEADER_TABLE_SIZE's initial value.
            max: 4096,
            lost: false,
        }
    }
}

impl Hpack {
    /// The dynamic table is no longer known.
    pub(super) fn lose(&mut self) {
        self.lost = true;
        self.table.clear();
        self.size = 0;
    }

    /// The header fields of the block in `range`: each a field line
    /// stating its name and value. Returns the lines and the headers.
    pub(super) fn block(
        &mut self,
        unit: &mut UnitWriter<'_>,
        range: Range<usize>,
    ) -> Result<Decoded, NetError> {
        let saved = self.clone();
        let read = self.lines(unit, range);
        if read.is_err() {
            *self = saved;
            self.lose();
        }
        read
    }

    fn lines(
        &mut self,
        unit: &mut UnitWriter<'_>,
        range: Range<usize>,
    ) -> Result<Decoded, NetError> {
        let mut nodes = Vec::new();
        let mut headers = Vec::new();
        let mut at = range.start;
        while at < range.end {
            let first = unit.u8(at)?;
            if first & 0x80 != 0 {
                let (index_field, index, end) = number(unit, "index", at, 7, range.end)?;
                if index == 0 {
                    return Err(NetError::Malformed(format!("HPACK index 0 at {at}")));
                }
                let header = self.entry(index)?;
                nodes.push(line(
                    unit,
                    "indexed",
                    at..end,
                    header.as_ref(),
                    &[index_field],
                )?);
                headers.extend(header);
                at = end;
            } else if first & 0xE0 == 0x20 {
                let (size_field, size, end) = number(unit, "max_size", at, 5, range.end)?;
                self.max = size as usize;
                self.evict();
                nodes.push(line(
                    unit,
                    "table_size_update",
                    at..end,
                    None,
                    &[size_field],
                )?);
                at = end;
            } else {
                let (kind, prefix, indexing) = match first & 0xF0 {
                    0x00 => ("literal_without_indexing", 4, false),
                    0x10 => ("literal_never_indexed", 4, false),
                    _ => ("literal_with_indexing", 6, true),
                };
                let (index_field, index, mut end) = number(unit, "index", at, prefix, range.end)?;
                let mut children = vec![index_field];
                let name = if index == 0 {
                    let (node, text, next) = string(unit, "name", end, 7, range.end)?;
                    children.push(node);
                    end = next;
                    Some(text)
                } else {
                    self.entry(index)?.map(|(name, _)| name)
                };
                let (node, value, next) = string(unit, "value", end, 7, range.end)?;
                children.push(node);
                end = next;
                let header = name.map(|name| (name, value));
                if indexing {
                    match &header {
                        Some(header) => self.insert(header.clone()),
                        // An entry whose name is unknown leaves the table unknown.
                        None => self.lose(),
                    }
                }
                nodes.push(line(unit, kind, at..end, header.as_ref(), &children)?);
                headers.extend(header);
                at = end;
            }
        }
        Ok((nodes, headers))
    }

    /// The header at `index`: static, dynamic, or unknown when the dynamic
    /// table is.
    fn entry(&self, index: u64) -> Result<Option<(String, String)>, NetError> {
        let index = index as usize;
        if let Some(&(name, value)) = HPACK_STATIC.get(index.wrapping_sub(1)) {
            return Ok(Some((name.to_string(), value.to_string())));
        }
        match self.table.get(index - HPACK_STATIC.len() - 1) {
            Some(entry) => Ok(Some(entry.clone())),
            None if self.lost => Ok(None),
            None => Err(NetError::Malformed(format!(
                "HPACK index {index} is past the table"
            ))),
        }
    }

    fn insert(&mut self, entry: (String, String)) {
        self.size += entry.0.len() + entry.1.len() + 32;
        self.table.push_front(entry);
        self.evict();
    }

    fn evict(&mut self) {
        while self.size > self.max {
            let Some((name, value)) = self.table.pop_back() else {
                break;
            };
            self.size -= name.len() + value.len() + 32;
        }
    }
}
