//! A VHD image, read into the parts it declares.

use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, NodeId, NodeType, Span, TreeBuilder, Uast, VhdNode};

use crate::disk_source::{MAX_STRUCTURE_BYTES, Source};
use crate::{DiskError, VhdBlock, VhdBlockState, VhdFooter, VhdHeader, VhdKind};

/// The allocation table's entry for a block that is not in the file.
const ABSENT: u32 = 0xFFFF_FFFF;

/// The smallest block this reader accepts, because its bitmap has to be whole bytes.
const MIN_BLOCK_BYTES: u64 = 4096;
/// The largest block the format defines: a block size above this is not a VHD block.
///
/// The specification requires a dynamic image's block size to be a power of two between
/// half a mebibyte and 256 MiB, and enforcing it is also what keeps a single block's read
/// from being an unbounded allocation.
const MAX_BLOCK_BYTES: u64 = 256 << 20;

/// A virtual disk in Microsoft's VHD container.
///
/// The format's own statement is its footer, which is the last 512 bytes of the file and
/// the only thing every kind shares. What the footer does not say is where the payload
/// is: a **fixed** image is one contiguous run of a disk's bytes, and a **dynamic** or
/// **differencing** image keeps only the blocks that have been written and states where
/// in an allocation table — so a block is the unit that has an address, and whether it is
/// there at all is the question the table answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VhdImage {
    /// What the image says about itself, from the file's last 512 bytes.
    pub footer: VhdFooter,
    /// The dynamic header, for the kinds that write one.
    pub header: Option<VhdHeader>,
    /// The blocks of the virtual disk, in order. Empty for a fixed image, which has none.
    pub blocks: Vec<VhdBlock>,
    /// How long the file is, which is what a fixed image's payload is measured against.
    pub file_bytes: u64,
}

impl VhdImage {
    /// Reads an image's footer, header and block table.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;
        let file_bytes = source.length();
        let footer = footer_of(&mut source)?;

        // A fixed image keeps nothing but the disk and the footer: it has no header and no
        // allocation table, so it has no blocks either. Modelling its whole payload as one
        // block would make "read block zero" an allocation of the entire disk, which for a
        // fixed VHD is the size of a real machine's drive.
        if footer.kind == VhdKind::Fixed {
            return Ok(Self {
                footer,
                header: None,
                blocks: Vec::new(),
                file_bytes,
            });
        }

        let header = header_of(&mut source, &footer)?;
        let blocks = blocks_of(&mut source, &footer, &header)?;

        Ok(Self {
            footer,
            header: Some(header),
            blocks,
            file_bytes,
        })
    }

    /// Fixed, dynamic or differencing.
    pub fn kind(&self) -> VhdKind {
        self.footer.kind
    }

    /// How large the virtual disk is, in bytes.
    pub fn virtual_bytes(&self) -> u64 {
        self.footer.virtual_bytes()
    }

    /// Where a fixed image's payload is, which is everything before the footer.
    pub fn payload_range(&self) -> Option<(u64, u64)> {
        if self.kind() != VhdKind::Fixed {
            return None;
        }

        Some((0, self.file_bytes.saturating_sub(VhdFooter::BYTES)))
    }

    /// Whether a fixed image's payload is as long as its footer says.
    ///
    /// The footer declares a size and the file has a length, and for a fixed image those are
    /// one fact written twice — so the claim is kept with its verdict rather than the shorter
    /// of the two being used silently.
    pub fn payload_ok(&self) -> Option<bool> {
        let (begin, end) = self.payload_range()?;
        Some(end - begin == self.virtual_bytes())
    }

    /// How many bytes one block covers.
    ///
    /// A fixed image has no block size, because it has no blocks: its payload is one run and
    /// [`VhdImage::payload_range`] says where it is.
    pub fn block_bytes(&self) -> Option<u64> {
        self.header
            .as_ref()
            .map(|header| u64::from(header.block_bytes))
    }

    /// How many blocks are held in this file, at least in part.
    pub fn present(&self) -> usize {
        self.blocks
            .iter()
            .filter(|block| block.state.is_present())
            .count()
    }

    /// The block at an index, when the image covers it.
    pub fn block_at(&self, index: u32) -> Option<&VhdBlock> {
        self.blocks.get(usize::try_from(index).ok()?)
    }

    /// The bytes of one range of the virtual disk, as the disk reads.
    ///
    /// This is the primitive: a range may start and end anywhere, span blocks and holes, and
    /// the answer is what the virtual disk holds there. A sector no block stores reads as
    /// zeros — that is the format's rule for a dynamic image — and in a differencing image the
    /// sectors that belong to the parent cannot be answered from this file at all, so they are
    /// refused rather than filled with zeros that would be wrong.
    pub fn read_bytes<R: Read + Seek>(
        &self,
        reader: R,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, DiskError> {
        let end = offset.checked_add(length).ok_or(DiskError::Truncated)?;
        if end > self.virtual_bytes() {
            return Err(DiskError::OutOfBounds {
                what: "range of the virtual disk",
                offset,
                length,
            });
        }

        let mut source = Source::open(reader)?;
        // A fixed image is one run of bytes before the footer, so a read is bounded by that run
        // and not by the size the footer claims: the footer is not disk bytes.
        if let Some((begin, payload_end)) = self.payload_range() {
            if end > payload_end - begin {
                return Err(DiskError::OutOfBounds {
                    what: "range of the virtual disk",
                    offset,
                    length,
                });
            }
            return source.bytes_at(begin + offset, length, "range of the virtual disk");
        }

        let block_bytes = self.block_bytes().unwrap_or(0);
        let mut bytes = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
        let mut at = offset;
        while at < end {
            let index = u32::try_from(at / block_bytes).unwrap_or(u32::MAX);
            let within = at % block_bytes;
            let take = (block_bytes - within).min(end - at);
            let block = self
                .block_at(index)
                .ok_or(DiskError::Missing { what: "block" })?;

            bytes.extend_from_slice(&self.block_slice(&mut source, block, within, take)?);
            at += take;
        }

        Ok(bytes)
    }

    /// The bytes of one block, when this file stores all of it.
    ///
    /// A fixed image has no blocks, so this answers `None` and [`VhdImage::read_bytes`] is what
    /// reads one. A block that stores nothing answers `None` too. A block that stores *part* of
    /// itself answers its bytes with the sectors it does not store zeroed — and in a
    /// differencing image those sectors are its parent's, so the read is refused rather than
    /// answered with zeros.
    pub fn read_block<R: Read + Seek>(
        &self,
        reader: R,
        index: u32,
    ) -> Result<Option<Vec<u8>>, DiskError> {
        let (Some(block), Some(block_bytes)) = (self.block_at(index), self.block_bytes()) else {
            return Ok(None);
        };
        if !matches!(block.state, VhdBlockState::Allocated) {
            return Ok(None);
        }

        let mut source = Source::open(reader)?;

        Ok(Some(self.block_slice(
            &mut source,
            block,
            0,
            block_bytes,
        )?))
    }

    /// `length` bytes of a block, starting `within` bytes into it.
    ///
    /// The block's own bitmap decides per 512-byte sector whether the bytes are here: a sector
    /// whose bit is clear is not stored, so it reads as zeros when nothing is behind the block
    /// and is the parent's when a parent is.
    fn block_slice<R: Read + Seek>(
        &self,
        source: &mut Source<R>,
        block: &VhdBlock,
        within: u64,
        length: u64,
    ) -> Result<Vec<u8>, DiskError> {
        let block_bytes = self.block_bytes().unwrap_or(length);
        let mut bytes = vec![0u8; usize::try_from(length).map_err(|_| DiskError::Truncated)?];

        // A block the file does not hold reads as zeros when nothing is behind it; in a
        // differencing image it is its parent's, which this file cannot answer.
        if !block.state.is_present() {
            if self.kind().absent_reads_as_zeros() {
                return Ok(bytes);
            }
            return Err(DiskError::Unsupported {
                what: "block of a differencing image that lives in its parent",
            });
        }

        let Some((begin, _)) = block.range() else {
            return Ok(bytes);
        };
        let marks = self.sector_marks(source, block, block_bytes)?;
        let first = within / 512;
        let last = (within + length).div_ceil(512).min(block_bytes / 512);
        for sector in first..last {
            let from = (sector * 512).max(within);
            let to = ((sector + 1) * 512).min(within + length);
            let into = usize::try_from(from - within).map_err(|_| DiskError::Truncated)?;
            let count = usize::try_from(to - from).map_err(|_| DiskError::Truncated)?;

            if marks.get(usize::try_from(sector).unwrap_or(usize::MAX)) == Some(&true) {
                source.read_at(begin + from, &mut bytes[into..into + count])?;
                continue;
            }
            if !self.kind().absent_reads_as_zeros() {
                return Err(DiskError::Unsupported {
                    what: "sector of a differencing block that lives in its parent",
                });
            }
        }

        Ok(bytes)
    }

    /// Which of a block's sectors this file stores, from the block's own bitmap.
    fn sector_marks<R: Read + Seek>(
        &self,
        source: &mut Source<R>,
        block: &VhdBlock,
        block_bytes: u64,
    ) -> Result<Vec<bool>, DiskError> {
        let Some(begin) = block.begin else {
            return Ok(Vec::new());
        };
        let width = bitmap_bytes(block_bytes);
        let Some(bitmap_at) = begin.checked_sub(width) else {
            return Err(DiskError::OutOfBounds {
                what: "block bitmap",
                offset: begin,
                length: width,
            });
        };

        let bitmap = source.bytes_at(bitmap_at, width, "block bitmap")?;
        let sectors = usize::try_from(block_bytes / 512).unwrap_or(0);

        Ok((0..sectors)
            .map(|sector| {
                bitmap
                    .get(sector / 8)
                    .is_some_and(|byte| byte & (0x80 >> (sector % 8)) != 0)
            })
            .collect())
    }

    /// The image as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut children = vec![push_footer(&mut builder, &self.footer)?];
        if let Some(header) = &self.header {
            children.push(push_header(&mut builder, header)?);
        }
        if let Some(block_bytes) = self.block_bytes() {
            for block in &self.blocks {
                children.push(push_block(&mut builder, block, block_bytes)?);
            }
        }

        let mut attributes = vec![
            (
                "kind".to_string(),
                AttributeValue::Text(self.kind().name().to_string()),
            ),
            (
                "virtual_bytes".to_string(),
                AttributeValue::Integer(integer(self.virtual_bytes())),
            ),
            (
                "checksum_ok".to_string(),
                AttributeValue::Flag(self.footer.checksum_ok),
            ),
        ];
        // A fixed image has no block table, so it says where its payload is instead; a block
        // image says how big a block is and how many of them are here.
        if let Some(bytes) = self.block_bytes() {
            attributes.push((
                "block_bytes".to_string(),
                AttributeValue::Integer(integer(bytes)),
            ));
            attributes.push((
                "blocks".to_string(),
                AttributeValue::Integer(self.blocks.len() as i64),
            ));
            attributes.push((
                "present".to_string(),
                AttributeValue::Integer(self.present() as i64),
            ));
        }
        if let Some((begin, end)) = self.payload_range() {
            attributes.push((
                "payload_bytes".to_string(),
                AttributeValue::Integer(integer(end - begin)),
            ));
            attributes.push((
                "payload_ok".to_string(),
                AttributeValue::Flag(self.payload_ok().unwrap_or(false)),
            ));
        }

        let image = builder.push(
            VhdNode::Image.node_type(),
            Span::EMPTY,
            attributes,
            &children,
        )?;
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[image])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(DiskError::Tree)
    }
}

/// The footer, which is the file's last 512 bytes.
fn footer_of<R: Read + Seek>(source: &mut Source<R>) -> Result<VhdFooter, DiskError> {
    let Some(footer_at) = source.length().checked_sub(VhdFooter::BYTES) else {
        return Err(DiskError::Truncated);
    };

    let bytes = source.bytes_at(footer_at, VhdFooter::BYTES, "footer")?;
    VhdFooter::parse(&bytes)
}

/// The dynamic header, which follows the footer copy a dynamic image begins with.
fn header_of<R: Read + Seek>(
    source: &mut Source<R>,
    footer: &VhdFooter,
) -> Result<VhdHeader, DiskError> {
    // The footer says where the header is; all ones is the value it holds for a *fixed*
    // image, so a dynamic one that carries it does not say where its header is.
    if footer.data_offset == u64::MAX || footer.data_offset == 0 {
        return Err(DiskError::Missing {
            what: "dynamic header offset",
        });
    }

    let bytes = source.bytes_at(footer.data_offset, VhdHeader::BYTES, "dynamic header")?;
    let header = VhdHeader::parse(&bytes)?;
    // A block's bitmap is one bit per 512-byte sector, so a block has to hold whole bytes
    // of bitmap for the count of stored sectors to mean anything — and the format fixes the
    // range a block size may take, which is also what bounds one block's read.
    let block_bytes = u64::from(header.block_bytes);
    if !(MIN_BLOCK_BYTES..=MAX_BLOCK_BYTES).contains(&block_bytes)
        || !block_bytes.is_power_of_two()
        || block_bytes % MIN_BLOCK_BYTES != 0
    {
        return Err(DiskError::Unknown {
            what: "block size",
            value: block_bytes,
        });
    }

    Ok(header)
}

/// The blocks, read off the allocation table.
fn blocks_of<R: Read + Seek>(
    source: &mut Source<R>,
    footer: &VhdFooter,
    header: &VhdHeader,
) -> Result<Vec<VhdBlock>, DiskError> {
    if header.table_bytes() > MAX_STRUCTURE_BYTES {
        return Err(DiskError::Oversized {
            what: "block allocation table",
            declared: header.table_bytes(),
            limit: MAX_STRUCTURE_BYTES,
        });
    }
    // The table is the disk's map: if it cannot address the size the footer declares, the
    // two statements disagree and the map is not the one for this disk.
    if header.addressable_bytes() < footer.virtual_bytes() {
        return Err(DiskError::Disagreement {
            what: "blocks and the size the footer declares",
            first: header.addressable_bytes(),
            second: footer.virtual_bytes(),
        });
    }

    let block_bytes = u64::from(header.block_bytes);
    let table = source.bytes_at(
        header.table_offset,
        header.table_bytes(),
        "block allocation table",
    )?;

    let mut blocks = Vec::with_capacity(usize::try_from(header.max_entries).unwrap_or(0));
    for (index, entry) in table.as_chunks::<4>().0.iter().enumerate() {
        let entry = u32::from_be_bytes(*entry);
        let index = u32::try_from(index).unwrap_or(u32::MAX);

        // An entry of all ones is a block the file does not hold. Whose bytes it reads as
        // depends on the kind: a dynamic image has nothing behind it, and a differencing
        // one has a parent.
        if entry == ABSENT {
            blocks.push(VhdBlock {
                index,
                state: absent_state(footer.kind),
                begin: None,
                end: None,
                stored_sectors: None,
            });
            continue;
        }

        let begin = u64::from(entry) * 512;
        // The block's bitmap comes first, one bit per 512-byte sector padded to a whole
        // sector, and the data follows it — so the table entry addresses the bitmap and the
        // data is as far past it as a bitmap reaches.
        let bitmap_bytes = bitmap_bytes(block_bytes);
        let data_begin = begin
            .checked_add(bitmap_bytes)
            .ok_or(DiskError::Truncated)?;
        let end = data_begin
            .checked_add(block_bytes)
            .ok_or(DiskError::Truncated)?;
        // The block's own bitmap says which of its sectors were written, so the count of
        // them is the difference between a block that is in the file and one that is in it
        // and empty.
        let bitmap = source.bytes_at(begin, bitmap_bytes, "block bitmap")?;
        let stored = bitmap
            .iter()
            .map(|byte| u64::from(byte.count_ones()))
            .sum::<u64>();

        blocks.push(VhdBlock {
            index,
            state: stored_state(footer.kind, stored),
            begin: Some(data_begin),
            end: Some(end),
            stored_sectors: Some(stored),
        });
    }

    Ok(blocks)
}

/// How many bytes a block's bitmap occupies.
///
/// One bit per 512-byte sector of the block, padded to a whole sector so the data that
/// follows it starts on one.
fn bitmap_bytes(block_bytes: u64) -> u64 {
    let bits = block_bytes / 512;
    let bitmap = bits.div_ceil(8);
    bitmap.div_ceil(512) * 512
}

/// What an absent block reads as, which depends on whether a parent is behind it.
fn absent_state(kind: VhdKind) -> VhdBlockState {
    if kind.absent_reads_as_zeros() {
        VhdBlockState::Unallocated
    } else {
        VhdBlockState::Parent { level: 1 }
    }
}

/// What a block in the file is, given how many of its sectors were written.
fn stored_state(kind: VhdKind, stored_sectors: u64) -> VhdBlockState {
    if stored_sectors > 0 {
        return VhdBlockState::Allocated;
    }

    // Allocated and empty: the block is in the file and none of its sectors were written,
    // which is *not* the same fact as the block being absent. With no parent behind it the
    // block reads as zeros; with one, the sectors were never written here and are the
    // parent's.
    if kind.absent_reads_as_zeros() {
        VhdBlockState::Zero
    } else {
        VhdBlockState::Parent { level: 1 }
    }
}

/// The footer node.
fn push_footer(builder: &mut TreeBuilder, footer: &VhdFooter) -> Result<NodeId, DiskError> {
    let mut attributes = attributes_of(footer);
    if footer.saved_state {
        attributes.push((
            "saved_state".to_string(),
            AttributeValue::Flag(footer.saved_state),
        ));
    }

    Ok(builder.push_leaf(VhdNode::Footer.node_type(), Span::EMPTY, attributes)?)
}

/// The footer's fields as attributes.
fn attributes_of(footer: &VhdFooter) -> Vec<(String, AttributeValue)> {
    vec![
        (
            "features".to_string(),
            AttributeValue::Integer(i64::from(footer.features)),
        ),
        (
            "version".to_string(),
            AttributeValue::Integer(i64::from(footer.version)),
        ),
        (
            "creator".to_string(),
            AttributeValue::Text(footer.creator_application.clone()),
        ),
        (
            "creator_version".to_string(),
            AttributeValue::Integer(i64::from(footer.creator_version)),
        ),
        (
            "host_os".to_string(),
            AttributeValue::Text(footer.creator_host_os.clone()),
        ),
        (
            "original_bytes".to_string(),
            AttributeValue::Integer(integer(footer.original_bytes)),
        ),
        (
            "current_bytes".to_string(),
            AttributeValue::Integer(integer(footer.current_bytes)),
        ),
        (
            // The geometry is three numbers that only mean something together, so it is
            // one fact and one attribute.
            "geometry".to_string(),
            AttributeValue::Text(format!(
                "{}/{}/{}",
                footer.cylinders, footer.heads, footer.sectors_per_track
            )),
        ),
        (
            "checksum".to_string(),
            AttributeValue::Text(format!("{:08X}", footer.checksum)),
        ),
        (
            "checksum_ok".to_string(),
            AttributeValue::Flag(footer.checksum_ok),
        ),
        (
            "unique_id".to_string(),
            AttributeValue::Text(footer.unique_id_text()),
        ),
    ]
}

/// The dynamic header node.
fn push_header(builder: &mut TreeBuilder, header: &VhdHeader) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "table_offset".to_string(),
            AttributeValue::Integer(integer(header.table_offset)),
        ),
        (
            "max_entries".to_string(),
            AttributeValue::Integer(i64::from(header.max_entries)),
        ),
        (
            "block_bytes".to_string(),
            AttributeValue::Integer(i64::from(header.block_bytes)),
        ),
        (
            "version".to_string(),
            AttributeValue::Integer(i64::from(header.version)),
        ),
        (
            "checksum".to_string(),
            AttributeValue::Text(format!("{:08X}", header.checksum)),
        ),
        (
            "checksum_ok".to_string(),
            AttributeValue::Flag(header.checksum_ok),
        ),
    ];
    // The parent is the only thing that makes a differencing image readable, so a header
    // that names one says so and one that does not says nothing.
    if header.has_parent() {
        if let Some(name) = &header.parent_name {
            attributes.push(("parent".to_string(), AttributeValue::Text(name.clone())));
        }
        attributes.push((
            "parent_id".to_string(),
            AttributeValue::Text(hex_id(&header.parent_unique_id)),
        ));
    }

    Ok(builder.push_leaf(VhdNode::Header.node_type(), Span::EMPTY, attributes)?)
}

/// One block node.
fn push_block(
    builder: &mut TreeBuilder,
    block: &VhdBlock,
    block_bytes: u64,
) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "index".to_string(),
            AttributeValue::Integer(i64::from(block.index)),
        ),
        (
            "virtual_byte".to_string(),
            AttributeValue::Integer(integer(u64::from(block.index) * block_bytes)),
        ),
        (
            "state".to_string(),
            AttributeValue::Text(block.state.name().to_string()),
        ),
    ];
    // The range is the fact: a block in the file names its bytes, and one that is not says
    // so by having no range rather than an empty one.
    if let Some((begin, end)) = block.range() {
        attributes.push(("begin".to_string(), AttributeValue::Integer(integer(begin))));
        attributes.push(("end".to_string(), AttributeValue::Integer(integer(end))));
    }
    if let Some(stored) = block.stored_sectors {
        attributes.push((
            "stored_sectors".to_string(),
            AttributeValue::Integer(integer(stored)),
        ));
    }
    if let VhdBlockState::Parent { level } = block.state {
        attributes.push((
            "level".to_string(),
            AttributeValue::Integer(i64::from(level)),
        ));
    }

    Ok(builder.push_leaf(VhdNode::Block.node_type(), Span::EMPTY, attributes)?)
}

/// Sixteen identifier bytes as text, in the order first.
fn hex_id(id: &[u8; 16]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A file offset as a tree attribute.
fn integer(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::VhdImage;
    use crate::{DiskError, VhdBlockState, VhdKind};
    use std::io::Cursor;
    use uast_core::{AttributeValue, DialectId, LanguageBearing, Uast, VhdNode};

    const BLOCK: usize = 4096;
    /// Where the block table sits in the synthetic dynamic images.
    const TABLE: usize = 0x600;

    /// A footer, with its checksum made true.
    fn footer(kind: u32, virtual_bytes: u64) -> Vec<u8> {
        let mut footer = vec![0u8; 512];
        footer[..8].copy_from_slice(b"conectix");
        footer[8..12].copy_from_slice(&2u32.to_be_bytes());
        footer[12..16].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        // A dynamic image points at the header that follows; a fixed one says all ones.
        let data_offset = if kind == 2 { u64::MAX } else { 512 };
        footer[16..24].copy_from_slice(&data_offset.to_be_bytes());
        footer[28..32].copy_from_slice(b"uast");
        footer[36..40].copy_from_slice(b"Lin ");
        footer[40..48].copy_from_slice(&virtual_bytes.to_be_bytes());
        footer[48..56].copy_from_slice(&virtual_bytes.to_be_bytes());
        footer[56..58].copy_from_slice(&8u16.to_be_bytes());
        footer[58] = 1;
        footer[59] = 1;
        footer[60..64].copy_from_slice(&kind.to_be_bytes());
        footer[68..84].copy_from_slice(&[0xAB; 16]);

        let sum = crate::VhdFooter::checksum_of(&footer);
        footer[64..68].copy_from_slice(&sum.to_be_bytes());
        footer
    }

    /// A dynamic header naming the block table.
    fn header(entries: u32, block_bytes: u32) -> Vec<u8> {
        let mut header = vec![0u8; 1024];
        header[..8].copy_from_slice(b"cxsparse");
        header[8..16].copy_from_slice(&u64::MAX.to_be_bytes());
        header[16..24].copy_from_slice(&(TABLE as u64).to_be_bytes());
        header[24..28].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        header[28..32].copy_from_slice(&entries.to_be_bytes());
        header[32..36].copy_from_slice(&block_bytes.to_be_bytes());

        let sum = crate::VhdHeader::checksum_of(&header);
        header[36..40].copy_from_slice(&sum.to_be_bytes());
        header
    }

    /// A fixed image: the disk's bytes, then the footer.
    fn fixed(payload: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0u8; BLOCK];
        bytes[..payload.len()].copy_from_slice(payload);
        bytes.extend_from_slice(&footer(2, BLOCK as u64));
        bytes
    }

    /// A dynamic image: a footer copy, a header, a table, then the blocks.
    ///
    /// Each entry is `None` for a block the file does not hold, or the number of the
    /// block's eight sectors whose bits to set in its bitmap.
    fn dynamic(entries: &[Option<u64>], kind: u32) -> Vec<u8> {
        let virtual_bytes = (entries.len() * BLOCK) as u64;
        let table_end = TABLE + 4 * entries.len();
        let mut bytes = vec![0u8; table_end];
        bytes[..512].copy_from_slice(&footer(kind, virtual_bytes));
        bytes[512..1536].copy_from_slice(&header(entries.len() as u32, BLOCK as u32));

        let mut cursor = table_end.div_ceil(512) * 512;
        for (index, entry) in entries.iter().enumerate() {
            let Some(stored) = entry else {
                bytes[TABLE + 4 * index..TABLE + 4 * index + 4]
                    .copy_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
                continue;
            };

            bytes[TABLE + 4 * index..TABLE + 4 * index + 4]
                .copy_from_slice(&((cursor / 512) as u32).to_be_bytes());
            bytes.resize(cursor + 512 + BLOCK, 0);
            // One bit per 512-byte sector, most significant bit first.
            for sector in 0..*stored as usize {
                bytes[cursor + sector / 8] |= 0x80 >> (sector % 8);
            }
            for offset in 0..BLOCK {
                bytes[cursor + 512 + offset] = (offset % 251) as u8;
            }
            cursor += 512 + BLOCK;
        }

        bytes.extend_from_slice(&footer(kind, virtual_bytes));
        bytes
    }

    #[test]
    fn a_fixed_image_is_the_disk_and_its_footer() {
        let bytes = fixed(&[7u8; BLOCK]);
        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.kind(), VhdKind::Fixed);
        assert!(image.footer.checksum_ok);
        assert_eq!(image.footer.creator_application, "uast");
        assert_eq!(image.virtual_bytes(), BLOCK as u64);
        assert_eq!(image.virtual_bytes(), image.footer.geometry_bytes());

        // A fixed image has no header and no block table, so it has no blocks: the payload is
        // one run and the footer's size is a second statement of the file's length.
        assert!(image.header.is_none(), "a fixed image writes no header");
        assert!(image.blocks.is_empty(), "a fixed image has no blocks");
        assert_eq!(image.block_bytes(), None);
        assert_eq!(image.payload_range(), Some((0, BLOCK as u64)));
        assert_eq!(image.payload_ok(), Some(true));

        // Reading the disk is reading a range of the payload, not "block zero".
        assert_eq!(image.read_block(Cursor::new(&bytes), 0), Ok(None));
        assert_eq!(
            image.read_bytes(Cursor::new(&bytes), 0, 8).expect("a read"),
            vec![7u8; 8]
        );
        assert_eq!(
            image
                .read_bytes(Cursor::new(&bytes), 0, 16)
                .expect("a read")
                .len(),
            16
        );
        // And a range past the payload is refused rather than reaching into the footer.
        assert_eq!(
            image.read_bytes(Cursor::new(&bytes), 0, BLOCK as u64 + 1),
            Err(DiskError::OutOfBounds {
                what: "range of the virtual disk",
                offset: 0,
                length: BLOCK as u64 + 1
            })
        );
    }

    #[test]
    fn a_fixed_image_whose_size_does_not_match_the_file_says_so() {
        // The footer's size and the file's length are one fact written twice; when they
        // disagree the claim is kept with a verdict, and the smaller of the two is what a read
        // is bounded by — never the footer, which is not disk bytes.
        let mut bytes = fixed(&[1u8; BLOCK]);
        let offset = bytes.len() - 512;
        bytes[offset + 48..offset + 56].copy_from_slice(&((BLOCK as u64) + 512).to_be_bytes());
        let mut copy = bytes[offset..offset + 512].to_vec();
        let sum = crate::VhdFooter::checksum_of(&copy);
        copy[64..68].copy_from_slice(&sum.to_be_bytes());
        bytes[offset..offset + 512].copy_from_slice(&copy);

        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");
        assert_eq!(image.virtual_bytes(), BLOCK as u64 + 512);
        assert_eq!(image.payload_range(), Some((0, BLOCK as u64)));
        assert_eq!(image.payload_ok(), Some(false));
        // Reading past the payload is refused: 512 bytes of footer are not 512 of disk.
        assert!(
            image
                .read_bytes(Cursor::new(&bytes), 0, BLOCK as u64 + 512)
                .is_err()
        );
        let Uast::Tree(tree) = image.to_uast().expect("a tree") else {
            panic!("a spine tree");
        };
        let root = tree.body().expect("a body");
        assert_eq!(
            tree.node(root).attribute("payload_ok"),
            Some(&AttributeValue::Flag(false))
        );
    }

    #[test]
    fn a_block_says_whether_it_is_in_the_file_and_how_much_of_it_is() {
        // One block fully stored, one with half its sectors, one the file does not hold.
        let bytes = dynamic(&[Some(8), Some(4), None], 3);
        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.kind(), VhdKind::Dynamic);
        assert!(image.header.as_ref().expect("a header").checksum_ok);
        assert_eq!(image.block_bytes(), Some(BLOCK as u64));
        assert_eq!(image.blocks.len(), 3);

        assert_eq!(image.blocks[0].state, VhdBlockState::Allocated);
        assert_eq!(image.blocks[0].stored_sectors, Some(8));
        assert!(image.blocks[0].is_full(BLOCK as u64));
        assert_eq!(image.blocks[1].state, VhdBlockState::Allocated);
        assert_eq!(image.blocks[1].stored_sectors, Some(4));
        assert!(!image.blocks[1].is_full(BLOCK as u64));

        // The block the table does not name is not in the file at all, and a dynamic image
        // has nothing behind it, so it reads as zeros.
        assert_eq!(image.blocks[2].state, VhdBlockState::Unallocated);
        assert_eq!(image.blocks[2].range(), None);
        assert_eq!(image.present(), 2);
        assert_eq!(image.read_block(Cursor::new(&bytes), 2), Ok(None));

        // The stored block's bytes are the data region, after its bitmap.
        let block = image.read_block(Cursor::new(&bytes), 0).expect("a read");
        let block = block.expect("a block in this file");
        assert_eq!(block.len(), BLOCK);
        assert_eq!(block[0], 0);
        assert_eq!(block[250], 250);
        assert_eq!(block[251], 0, "the pattern wraps at 251");
    }

    #[test]
    fn an_allocated_block_with_an_empty_bitmap_holds_nothing() {
        let bytes = dynamic(&[Some(0)], 3);
        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");

        // The block is in the file — it has a range — and none of its sectors are stored.
        assert_eq!(image.blocks[0].state, VhdBlockState::Zero);
        assert_eq!(image.blocks[0].stored_sectors, Some(0));
        assert!(image.blocks[0].range().is_some());
        assert_eq!(image.read_block(Cursor::new(&bytes), 0), Ok(None));
        assert_eq!(image.present(), 1);
    }

    #[test]
    fn a_differencing_images_absent_blocks_are_its_parents() {
        // The same table read as a differencing image: a block that is not here is the
        // parent's, which is a different fact from reading as zeros.
        let bytes = dynamic(&[None], 4);
        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.kind(), VhdKind::Differencing);
        assert_eq!(image.blocks[0].state, VhdBlockState::Parent { level: 1 });
        assert_eq!(image.present(), 0);
    }

    #[test]
    fn a_partly_written_block_reads_as_zeros_where_nothing_was_written() {
        // Four of the block's eight sectors are stored; the other four were never written, so
        // they read as zeros whatever the payload happens to hold — my first draft returned
        // the payload as-is, which reported unrelated bytes as disk data.
        let bytes = dynamic(&[Some(4)], 3);
        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");

        let block = image
            .read_block(Cursor::new(&bytes), 0)
            .expect("a read")
            .expect("a stored block");
        assert_eq!(block.len(), BLOCK);
        assert_eq!(block[0], 0, "the first sector is stored");
        assert_ne!(block[4 * 512 - 1], 0, "the fourth sector is stored");
        assert_eq!(
            &block[4 * 512..],
            &vec![0u8; BLOCK - 4 * 512],
            "the sectors the bitmap does not mark are not this file's bytes"
        );

        // The same for a range read, which starts and ends inside sectors.
        let range = image
            .read_bytes(Cursor::new(&bytes), 3 * 512, 2 * 512)
            .expect("a read");
        assert_eq!(range.len(), 2 * 512);
        assert_ne!(range[0], 0, "the third sector is stored");
        assert_eq!(&range[512..], &vec![0u8; 512], "the fourth is not");
    }

    #[test]
    fn a_differencing_block_partly_in_the_parent_is_refused() {
        // The same block in a differencing image: the sectors the bitmap does not mark are the
        // parent's, so answering them — with zeros or with the payload — would be a lie.
        let bytes = dynamic(&[Some(4)], 4);
        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(
            image.read_block(Cursor::new(&bytes), 0),
            Err(DiskError::Unsupported {
                what: "sector of a differencing block that lives in its parent"
            })
        );
        // Reading only the sectors it does store is fine.
        assert_eq!(
            image
                .read_bytes(Cursor::new(&bytes), 0, 4 * 512)
                .expect("a read")
                .len(),
            4 * 512
        );
        // And reading into the parent's half is not.
        assert_eq!(
            image.read_bytes(Cursor::new(&bytes), 3 * 512, 2 * 512),
            Err(DiskError::Unsupported {
                what: "sector of a differencing block that lives in its parent"
            })
        );
    }

    #[test]
    fn a_range_reads_across_blocks_and_holes() {
        // Three blocks: stored, absent, stored. A range that spans all three answers from the
        // first block, zeros for the hole, and the third block's bytes.
        let bytes = dynamic(&[Some(8), None, Some(8)], 3);
        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");

        let range = image
            .read_bytes(Cursor::new(&bytes), BLOCK as u64 / 2, 2 * BLOCK as u64)
            .expect("a read");
        assert_eq!(range.len(), 2 * BLOCK);
        assert_ne!(range[0], 0, "the tail of the first block");
        assert_eq!(
            &range[BLOCK / 2..BLOCK + BLOCK / 2],
            &vec![0u8; BLOCK],
            "the hole"
        );
        // The third block's pattern starts at zero, so its second byte is what says the read
        // landed there rather than in another hole.
        assert_eq!(range[BLOCK + BLOCK / 2], 0);
        assert_eq!(
            range[BLOCK + BLOCK / 2 + 1],
            1,
            "the third block's second byte"
        );
    }

    #[test]
    fn a_footer_that_does_not_add_up_is_kept_with_its_verdict() {
        // The claim is the footer's own; a wrong checksum is a fact about the file, not a
        // reason to refuse to read what it says.
        let mut bytes = fixed(&[0u8; BLOCK]);
        let length = bytes.len();
        bytes[length - 512 + 64] ^= 0xFF;

        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");
        assert!(!image.footer.checksum_ok);
        assert_ne!(image.footer.checksum, 0);
    }

    #[test]
    fn a_file_without_a_footer_is_refused() {
        assert_eq!(
            VhdImage::read(Cursor::new(vec![0u8; 100])),
            Err(DiskError::Truncated)
        );
        assert_eq!(
            VhdImage::read(Cursor::new(vec![0u8; 1024])),
            Err(DiskError::BadMagic {
                expected: "conectix",
                found: [0, 0, 0, 0]
            })
        );
    }

    #[test]
    fn a_table_that_cannot_address_the_disk_is_refused() {
        // A footer claiming four blocks with a table that holds room for one: the two
        // statements disagree, so the table is not this disk's map.
        let mut bytes = dynamic(&[None], 3);
        for offset in [0, bytes.len() - 512] {
            bytes[offset + 48..offset + 56].copy_from_slice(&(4 * BLOCK as u64).to_be_bytes());
            let mut copy = bytes[offset..offset + 512].to_vec();
            let sum = crate::VhdFooter::checksum_of(&copy);
            copy[64..68].copy_from_slice(&sum.to_be_bytes());
            bytes[offset..offset + 512].copy_from_slice(&copy);
        }

        assert_eq!(
            VhdImage::read(Cursor::new(&bytes)),
            Err(DiskError::Disagreement {
                what: "blocks and the size the footer declares",
                first: BLOCK as u64,
                second: 4 * BLOCK as u64
            })
        );
    }

    #[test]
    fn the_image_becomes_a_tree_that_keeps_the_mapping() {
        let bytes = dynamic(&[Some(8), None], 3);
        let image = VhdImage::read(Cursor::new(&bytes)).expect("an image");
        let Uast::Tree(tree) = image.to_uast().expect("a tree") else {
            panic!("expected a spine tree");
        };

        assert_eq!(tree.grammar().expect("a grammar"), Some(DialectId::VHD));
        let root = tree.body().expect("a body");
        assert_eq!(tree.node(root).node_type, VhdNode::Image.node_type());
        assert_eq!(
            tree.node(root).attribute("kind"),
            Some(&AttributeValue::Text("dynamic".to_string()))
        );
        assert_eq!(
            tree.node(root).attribute("present"),
            Some(&AttributeValue::Integer(1))
        );
        assert_eq!(
            tree.node(root).attribute("checksum_ok"),
            Some(&AttributeValue::Flag(true))
        );

        // The footer, the header, and a node per block — including the absent one, which is
        // named rather than left out: a hole in the disk is a fact about the disk.
        assert_eq!(tree.node(root).children.len(), 4);
        let footer = tree.node(root).children[0];
        assert_eq!(tree.node(footer).node_type, VhdNode::Footer.node_type());
        assert_eq!(
            tree.node(footer).attribute("unique_id"),
            Some(&AttributeValue::Text(
                "abababab-abab-abab-abab-abababababab".to_string()
            ))
        );
        assert_eq!(
            tree.node(footer).attribute("geometry"),
            Some(&AttributeValue::Text("8/1/1".to_string()))
        );
        let header = tree.node(root).children[1];
        assert_eq!(tree.node(header).node_type, VhdNode::Header.node_type());
        assert_eq!(
            tree.node(header).attribute("max_entries"),
            Some(&AttributeValue::Integer(2))
        );

        let stored = tree.node(root).children[2];
        assert_eq!(
            tree.node(stored).attribute("state"),
            Some(&AttributeValue::Text("allocated".to_string()))
        );
        assert_eq!(
            tree.node(stored).attribute("stored_sectors"),
            Some(&AttributeValue::Integer(8))
        );
        let absent = tree.node(root).children[3];
        assert_eq!(
            tree.node(absent).attribute("state"),
            Some(&AttributeValue::Text("unallocated".to_string()))
        );
        assert_eq!(tree.node(absent).attribute("begin"), None);
        assert_eq!(
            tree.node(absent).attribute("virtual_byte"),
            Some(&AttributeValue::Integer(BLOCK as i64))
        );
    }

    /// The VHD images on this machine, made by `qemu-img` from a raw disk.
    #[test]
    #[ignore = "runs qemu-img, which this machine has"]
    fn a_generated_image_is_read() {
        let raw = std::env::temp_dir().join("uast-vhd.raw");
        let fixed = std::env::temp_dir().join("uast-vhd-fixed.vhd");
        let dynamic = std::env::temp_dir().join("uast-vhd-dynamic.vhd");

        // Nine megabytes of a repeated pattern, so a block read can be recognised.
        let mut content = Vec::with_capacity(9 * 1024 * 1024);
        let pattern: Vec<u8> = (0..=250u8).collect();
        while content.len() < 9 * 1024 * 1024 {
            content.extend_from_slice(&pattern);
        }
        if std::fs::write(&raw, &content).is_err() {
            return;
        }
        // A machine without `qemu-img` skips; one with it that fails to convert is a failure, so
        // the test cannot pass on work it never checked.
        if std::process::Command::new("qemu-img")
            .arg("--version")
            .output()
            .is_err()
        {
            std::fs::remove_file(&raw).ok();
            return;
        }
        let convert = |subformat: &str, path: &std::path::Path| {
            let status = std::process::Command::new("qemu-img")
                .args([
                    "convert",
                    "-f",
                    "raw",
                    "-O",
                    "vpc",
                    "-o",
                    &format!("subformat={subformat}"),
                    raw.to_str().unwrap_or_default(),
                    path.to_str().unwrap_or_default(),
                ])
                .status()
                .expect("qemu-img to run");
            assert!(
                status.success(),
                "qemu-img could not convert to {subformat}"
            );
        };
        convert("fixed", &fixed);
        convert("dynamic", &dynamic);

        // A fixed image: the disk's bytes, then the footer.
        let handle = std::fs::File::open(&fixed).expect("the fixed image");
        let image = VhdImage::read(handle).expect("an image");
        assert_eq!(image.kind(), VhdKind::Fixed);
        assert!(image.footer.checksum_ok);
        assert_eq!(image.footer.creator_application, "qemu");
        assert!(image.footer.original_bytes > 0);
        assert_eq!(
            image.virtual_bytes(),
            image.footer.geometry_bytes(),
            "the size the footer declares is the geometry's size"
        );
        // No header, no blocks: the payload is the run in front of the footer, and the
        // footer's size and that run are the same fact.
        assert!(image.header.is_none());
        assert!(image.blocks.is_empty());
        assert_eq!(image.payload_ok(), Some(true));
        let handle = std::fs::File::open(&fixed).expect("the fixed image");
        let middle = image
            .read_bytes(handle, 1024 * 1024, 8)
            .expect("a read of the disk");
        assert_eq!(&middle[..], &content[1024 * 1024..1024 * 1024 + 8]);

        // A dynamic image: a footer copy, a header, a table, and the blocks written.
        let handle = std::fs::File::open(&dynamic).expect("the dynamic image");
        let image = VhdImage::read(handle).expect("an image");
        assert_eq!(image.kind(), VhdKind::Dynamic);
        assert!(image.footer.checksum_ok);
        assert!(image.header.as_ref().expect("a header").checksum_ok);
        assert_eq!(image.block_bytes(), Some(2 * 1024 * 1024));
        assert_eq!(image.virtual_bytes(), 9_469_952);
        assert_eq!(
            image.blocks.len(),
            5,
            "nine megabytes in two-megabyte blocks"
        );

        // Every block of a converted disk is stored in full, and one reads back as the raw
        // image's bytes.
        assert_eq!(image.present(), 5);
        for block in &image.blocks {
            assert_eq!(block.state, VhdBlockState::Allocated);
            assert_eq!(block.stored_sectors, Some(4096));
        }
        let handle = std::fs::File::open(&dynamic).expect("the dynamic image");
        let block = image
            .read_block(handle, 1)
            .expect("a read")
            .expect("a stored block");
        assert_eq!(block.len(), 2 * 1024 * 1024);
        assert_eq!(&block[..8], &content[2 * 1024 * 1024..2 * 1024 * 1024 + 8]);
        assert!(image.to_uast().is_ok());

        std::fs::remove_file(&raw).ok();
        std::fs::remove_file(&fixed).ok();
        std::fs::remove_file(&dynamic).ok();
    }
}
