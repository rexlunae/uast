//! A VHDX image, read into the parts it declares.

use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, NodeId, NodeType, Span, TreeBuilder, Uast, VhdxNode};

use crate::disk_source::{MAX_STRUCTURE_BYTES, Source};
use crate::{
    DiskError, VhdxBlock, VhdxBlockState, VhdxHeader, VhdxMetadata, VhdxRegion, VhdxRegionKind,
};

/// The largest block allocation table this reader will allocate for.
///
/// A disk of 64 TiB — the format's maximum — in eight-mebibyte blocks needs 8388608 entries, so
/// sixty-four mebibytes of table is the bound the format itself implies.
const MAX_BAT_BYTES: u64 = 64 << 20;

/// The eight bytes a VHDX file opens with.
const SIGNATURE: [u8; 8] = *b"vhdxfile";

/// A virtual disk in Microsoft's VHDX container.
///
/// The file states itself twice over: a header and a region table, each written at two fixed
/// offsets, with a sequence number saying which header is the newer. The region table says where
/// the block allocation table and the metadata live; the metadata says how large the disk and its
/// blocks are; the table says which blocks are actually in the file. So a reader has to keep
/// *which copy it believed* rather than silently taking the first — that the two copies disagree
/// is a fact about the file, and one the format went to the trouble of making visible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VhdxImage {
    /// The two headers, in the order they are written. A copy that could not be parsed at all is
    /// `None`, which is a fact about the file rather than a reason to refuse it: the other copy
    /// describes the image.
    pub headers: Vec<Option<VhdxHeader>>,
    /// Which of them is current, by index.
    pub current: usize,
    /// The regions the file places.
    pub regions: Vec<VhdxRegion>,
    /// Whether the two region tables agree.
    pub regions_agree: bool,
    /// What the metadata says about the disk.
    pub metadata: VhdxMetadata,
    /// The blocks of the virtual disk, in order.
    pub blocks: Vec<VhdxBlock>,
}

impl VhdxImage {
    /// Reads an image's headers, region table, metadata and allocation table.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;

        let signature = source.bytes_at(0, 8, "file identifier")?;
        if signature[..8] != SIGNATURE {
            return Err(DiskError::BadMagic {
                expected: "vhdxfile",
                found: [signature[0], signature[1], signature[2], signature[3]],
            });
        }

        let (headers, current) = headers_of(&mut source)?;
        let (regions, regions_agree) = regions_of(&mut source)?;

        // A region the reader cannot interpret and the format marks required is a file it must
        // refuse: reading on would report a disk whose structure is partly unknown.
        for region in &regions {
            if region.required && matches!(region.kind, VhdxRegionKind::Other(_)) {
                return Err(DiskError::Unsupported {
                    what: "required region of an unknown kind",
                });
            }
        }

        // A log that still has entries means the structures below it are the state *before* the
        // interrupted write was finished with. Replaying is not implemented, so the file is
        // refused rather than described by tables that do not say what the disk holds.
        if headers
            .get(current)
            .and_then(|header| header.as_ref())
            .is_some_and(VhdxHeader::has_log)
        {
            return Err(DiskError::Unsupported {
                what: "log that has to be replayed before the image is consistent",
            });
        }

        let metadata_region = region_of(&regions, VhdxRegionKind::Metadata, "metadata region")?;
        let metadata = VhdxMetadata::parse(&source.bytes_at(
            metadata_region.offset,
            metadata_region.bytes.min(MAX_STRUCTURE_BYTES),
            "metadata region",
        )?)?;

        // A parented image keeps a sector bitmap entry beside each chunk of payload entries and
        // reads the blocks it has not written from its parent. Neither is implemented here, and
        // guessing at either would report the wrong blocks: the table would be walked straight
        // through the bitmap entries, and the parent's blocks would come back as zeros.
        if metadata.has_parent {
            return Err(DiskError::Unsupported {
                what: "differencing image, whose sector bitmaps and absent blocks belong to a parent",
            });
        }

        let bat_region = region_of(&regions, VhdxRegionKind::Bat, "block allocation table")?;
        let blocks = blocks_of(&mut source, bat_region, &metadata)?;

        Ok(Self {
            headers,
            current,
            regions,
            regions_agree,
            metadata,
            blocks,
        })
    }

    /// The header the image is described by: the newer of the two copies that parsed.
    pub fn header(&self) -> Option<&VhdxHeader> {
        self.headers
            .get(self.current)
            .and_then(|header| header.as_ref())
    }

    /// Whether both copies parsed and say the same thing about the file and its log.
    ///
    /// A copy that could not be parsed at all cannot agree with anything, so one damaged copy
    /// makes this false — which is the point of saying it.
    pub fn headers_agree(&self) -> bool {
        match self.headers.as_slice() {
            [Some(first), Some(second)] => first.agrees_with(second),
            _ => false,
        }
    }

    /// How large the virtual disk is.
    pub fn virtual_bytes(&self) -> u64 {
        self.metadata.virtual_bytes
    }

    /// How many bytes one block covers.
    pub fn block_bytes(&self) -> u64 {
        self.metadata.block_bytes
    }

    /// How large a logical sector is.
    pub fn sector_bytes(&self) -> u64 {
        self.metadata.sector_bytes
    }

    /// How many blocks are held in this file.
    pub fn present(&self) -> usize {
        self.blocks
            .iter()
            .filter(|block| block.state.is_present())
            .count()
    }

    /// The block at an index, when the image covers it.
    pub fn block_at(&self, index: u64) -> Option<&VhdxBlock> {
        self.blocks.get(usize::try_from(index).ok()?)
    }

    /// The bytes of one block, when this file stores all of it.
    ///
    /// The three absent states read as zeros, so they have no bytes here and answer `None`; a
    /// block that is only *partially* present is read together with a sector bitmap this reader
    /// does not implement, so it is refused rather than answered without it.
    pub fn read_block<R: Read + Seek>(
        &self,
        reader: R,
        index: u64,
    ) -> Result<Option<Vec<u8>>, DiskError> {
        let Some(block) = self.block_at(index) else {
            return Ok(None);
        };
        let Some((begin, end)) = block.range() else {
            return Ok(None);
        };

        match block.state {
            VhdxBlockState::FullyPresent => {}
            VhdxBlockState::PartiallyPresent => {
                return Err(DiskError::Unsupported {
                    what: "partially present block, which needs its sector bitmap",
                });
            }
            _ => return Ok(None),
        }

        let length = usize::try_from(end - begin).map_err(|_| DiskError::Truncated)?;
        let mut bytes = vec![0u8; length];
        let mut source = Source::open(reader)?;
        source.read_at(begin, &mut bytes)?;

        Ok(Some(bytes))
    }

    /// The bytes of one range of the virtual disk, as the disk reads.
    ///
    /// The absent states — undefined, zero, unmapped and not present — all read as zeros, so a
    /// range that spans them is answered from the blocks around them.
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

        let block_bytes = self.block_bytes().max(1);
        let mut source = Source::open(reader)?;
        let mut bytes = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
        let mut at = offset;
        while at < end {
            let index = at / block_bytes;
            let within = at % block_bytes;
            let take = (block_bytes - within).min(end - at);
            let block = self
                .block_at(index)
                .ok_or(DiskError::Missing { what: "block" })?;

            match block.state {
                VhdxBlockState::FullyPresent => {
                    let Some((begin, _)) = block.range() else {
                        return Err(DiskError::Missing {
                            what: "block offset",
                        });
                    };
                    let mut slice = vec![0u8; usize::try_from(take).unwrap_or(0)];
                    source.read_at(begin + within, &mut slice)?;
                    bytes.extend_from_slice(&slice);
                }
                VhdxBlockState::PartiallyPresent => {
                    return Err(DiskError::Unsupported {
                        what: "partially present block, which needs its sector bitmap",
                    });
                }
                _ => bytes.extend(std::iter::repeat_n(0u8, usize::try_from(take).unwrap_or(0))),
            }

            at += take;
        }

        Ok(bytes)
    }

    /// The image as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut children = Vec::with_capacity(2 + self.regions.len() + self.blocks.len());
        for (index, header) in self.headers.iter().enumerate() {
            if let Some(header) = header {
                children.push(push_header(&mut builder, header, index == self.current)?);
            }
        }
        for region in &self.regions {
            children.push(push_region(&mut builder, region)?);
        }
        for block in &self.blocks {
            children.push(push_block(&mut builder, block)?);
        }

        let image = builder.push(
            VhdxNode::Image.node_type(),
            Span::EMPTY,
            vec![
                (
                    "virtual_bytes".to_string(),
                    AttributeValue::Integer(integer(self.virtual_bytes())),
                ),
                (
                    "block_bytes".to_string(),
                    AttributeValue::Integer(integer(self.block_bytes())),
                ),
                (
                    "sector_bytes".to_string(),
                    AttributeValue::Integer(integer(self.sector_bytes())),
                ),
                (
                    "blocks".to_string(),
                    AttributeValue::Integer(self.blocks.len() as i64),
                ),
                (
                    "present".to_string(),
                    AttributeValue::Integer(self.present() as i64),
                ),
                (
                    "headers_agree".to_string(),
                    AttributeValue::Flag(self.headers_agree()),
                ),
                (
                    "regions_agree".to_string(),
                    AttributeValue::Flag(self.regions_agree),
                ),
                (
                    "has_parent".to_string(),
                    AttributeValue::Flag(self.metadata.has_parent),
                ),
            ],
            &children,
        )?;
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[image])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(DiskError::Tree)
    }
}

/// Both headers, and which of them is current.
///
/// The current one is the one with the **larger sequence number** among the copies whose checksum
/// holds. A copy that fails its checksum is still reported — it is a fact about the file that one
/// of the two is damaged — but it cannot be the one the image is described by.
fn headers_of<R: Read + Seek>(
    source: &mut Source<R>,
) -> Result<(Vec<Option<VhdxHeader>>, usize), DiskError> {
    let mut headers = Vec::with_capacity(2);
    for offset in VhdxHeader::OFFSETS {
        let bytes = source.bytes_at(offset, VhdxHeader::BYTES, "header")?;
        // A copy whose signature is wrong is not a header at all, so it is reported as absent
        // rather than parsed anyway. The format keeps two copies precisely so that one may be
        // damaged, so a missing copy does not stop the image being read.
        headers.push(VhdxHeader::parse(&bytes).ok());
    }

    // The current copy is the one with the larger sequence number among those that parsed and
    // whose checksum holds. A copy that fails its checksum is kept, because the damage is a fact,
    // but it is never the one believed.
    let current = headers
        .iter()
        .enumerate()
        .filter_map(|(index, header)| header.as_ref().map(|header| (index, header)))
        .filter(|(_, header)| header.checksum_ok)
        .max_by_key(|(_, header)| header.sequence)
        .map(|(index, _)| index)
        .ok_or(DiskError::Missing {
            what: "header whose checksum holds",
        })?;

    Ok((headers, current))
}

/// The regions, from whichever region table reads, and whether the two copies agree.
fn regions_of<R: Read + Seek>(
    source: &mut Source<R>,
) -> Result<(Vec<VhdxRegion>, bool), DiskError> {
    let mut tables = Vec::with_capacity(2);
    for offset in VhdxRegion::OFFSETS {
        let bytes = source.bytes_at(offset, VhdxRegion::BYTES, "region table")?;
        let regions = VhdxRegion::parse(&bytes).ok();
        let checks_out = regions.is_some() && VhdxRegion::checksum_ok(&bytes);
        tables.push((regions, checks_out));
    }

    // The format says the two copies are identical, so one damaged copy is still an image that can
    // be read — and two copies that differ is a fact the tree carries.
    let agree = match (tables[0].0.as_ref(), tables[1].0.as_ref()) {
        (Some(first), Some(second)) => first == second,
        _ => false,
    };

    // Both checksums failing is not a map this reader will follow: the offsets would be whatever
    // the damage left behind, and every block would be reported in the wrong place.
    let regions = tables
        .iter()
        .find(|(_, checks_out)| *checks_out)
        .and_then(|(regions, _)| regions.clone())
        .ok_or(DiskError::Missing {
            what: "region table whose checksum holds",
        })?;

    Ok((regions, agree))
}

/// The region of a kind, when the table names one.
fn region_of(
    regions: &[VhdxRegion],
    kind: VhdxRegionKind,
    what: &'static str,
) -> Result<VhdxRegion, DiskError> {
    regions
        .iter()
        .copied()
        .find(|region| region.kind == kind)
        .ok_or(DiskError::Missing { what })
}

/// The blocks, read off the allocation table.
fn blocks_of<R: Read + Seek>(
    source: &mut Source<R>,
    region: VhdxRegion,
    metadata: &VhdxMetadata,
) -> Result<Vec<VhdxBlock>, DiskError> {
    let count = metadata.blocks();
    let bytes = count.checked_mul(8).ok_or(DiskError::Truncated)?;
    // The table scales with the disk rather than with the metadata: eight bytes per block, and the
    // format allows a disk of 64 TiB, which is sixty-four mebibytes of table. The structure bound
    // that holds partition tables to a mebibyte would refuse every image past a terabyte.
    if bytes > MAX_BAT_BYTES {
        return Err(DiskError::Oversized {
            what: "block allocation table",
            declared: bytes,
            limit: MAX_BAT_BYTES,
        });
    }

    let table = source.bytes_at(region.offset, bytes, "block allocation table")?;
    let block_bytes = metadata.block_bytes;

    let mut blocks = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    for (index, entry) in table.as_chunks::<8>().0.iter().enumerate() {
        let entry = u64::from_le_bytes(*entry);
        let state = VhdxBlockState::of_bits(entry).ok_or(DiskError::Unknown {
            what: "payload block state",
            value: entry & 0x7,
        })?;

        // The entry packs two facts: the low three bits are the state, and the rest is the
        // block's offset in mebibytes — so the address is the entry's high bits shifted back,
        // not a second field.
        let begin = (entry >> 20) * (1 << 20);
        let range = state
            .is_present()
            .then(|| (begin, begin.saturating_add(block_bytes)));

        blocks.push(VhdxBlock {
            index: u64::try_from(index).unwrap_or(u64::MAX),
            state,
            begin: range.map(|(begin, _)| begin),
            end: range.map(|(_, end)| end),
        });
    }

    Ok(blocks)
}

/// One header node.
///
/// `current` is the fact this format needs and no other in the family does: two copies of the
/// same statement exist, and which one the image is described by is not a matter of position but
/// of sequence number.
fn push_header(
    builder: &mut TreeBuilder,
    header: &VhdxHeader,
    current: bool,
) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "sequence".to_string(),
            AttributeValue::Integer(integer(header.sequence)),
        ),
        ("current".to_string(), AttributeValue::Flag(current)),
        (
            "file_write_guid".to_string(),
            AttributeValue::Text(header.file_write_guid.to_string_canonical()),
        ),
        (
            "data_write_guid".to_string(),
            AttributeValue::Text(header.data_write_guid.to_string_canonical()),
        ),
        (
            "log_guid".to_string(),
            AttributeValue::Text(header.log_guid.to_string_canonical()),
        ),
        (
            "version".to_string(),
            AttributeValue::Integer(i64::from(header.version)),
        ),
        (
            "log_version".to_string(),
            AttributeValue::Integer(i64::from(header.log_version)),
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
    // A clean file names no log; one that was being written when it stopped names one, and the
    // region it names has to be replayed before the payload can be trusted.
    if header.has_log() {
        attributes.push((
            "log_offset".to_string(),
            AttributeValue::Integer(integer(header.log_offset)),
        ));
        attributes.push((
            "log_length".to_string(),
            AttributeValue::Integer(i64::from(header.log_length)),
        ));
    }

    Ok(builder.push_leaf(VhdxNode::Header.node_type(), Span::EMPTY, attributes)?)
}

/// One region node.
fn push_region(builder: &mut TreeBuilder, region: &VhdxRegion) -> Result<NodeId, DiskError> {
    Ok(builder.push_leaf(
        VhdxNode::Region.node_type(),
        Span::EMPTY,
        vec![
            (
                "name".to_string(),
                AttributeValue::Text(region.kind.name().to_string()),
            ),
            (
                "offset".to_string(),
                AttributeValue::Integer(integer(region.offset)),
            ),
            (
                "bytes".to_string(),
                AttributeValue::Integer(integer(region.bytes)),
            ),
            (
                "required".to_string(),
                AttributeValue::Flag(region.required),
            ),
        ],
    )?)
}

/// One block node.
fn push_block(builder: &mut TreeBuilder, block: &VhdxBlock) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "index".to_string(),
            AttributeValue::Integer(integer(block.index)),
        ),
        (
            "state".to_string(),
            AttributeValue::Text(block.state.name().to_string()),
        ),
    ];
    if let Some((begin, end)) = block.range() {
        attributes.push(("begin".to_string(), AttributeValue::Integer(integer(begin))));
        attributes.push(("end".to_string(), AttributeValue::Integer(integer(end))));
    }

    Ok(builder.push_leaf(VhdxNode::Block.node_type(), Span::EMPTY, attributes)?)
}

/// A file offset as a tree attribute.
fn integer(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::VhdxImage;
    use crate::{DiskError, VhdxBlockState, VhdxRegionKind};
    use std::io::Cursor;
    use uast_core::{AttributeValue, DialectId, LanguageBearing, Uast, VhdxNode};

    const BLOCK: usize = 8192;
    const BAT: usize = 0x20_0000;
    const METADATA: usize = 0x30_0000;
    /// Where a synthetic image's one present block sits.
    const DATA: usize = 0x40_0000;

    /// A header, with its checksum made true.
    fn header(sequence: u64, file_write: u8, data_write: u8) -> Vec<u8> {
        let mut header = vec![0u8; 4096];
        header[..4].copy_from_slice(b"head");
        header[8..16].copy_from_slice(&sequence.to_le_bytes());
        header[16..32].copy_from_slice(&[file_write; 16]);
        header[32..48].copy_from_slice(&[data_write; 16]);
        header[66..68].copy_from_slice(&1u16.to_le_bytes());
        header[68..72].copy_from_slice(&0u32.to_le_bytes());
        header[72..80].copy_from_slice(&0x100000u64.to_le_bytes());

        let sum = crate::VhdxHeader::checksum_of(&header);
        header[4..8].copy_from_slice(&sum.to_le_bytes());
        header
    }

    /// A region table naming the block table and the metadata region.
    fn region_table() -> Vec<u8> {
        let mut table = vec![0u8; 64 * 1024];
        table[..4].copy_from_slice(b"regi");
        table[8..12].copy_from_slice(&2u32.to_le_bytes());
        for (index, (kind, offset)) in [
            (VhdxRegionKind::Bat, BAT as u64),
            (VhdxRegionKind::Metadata, METADATA as u64),
        ]
        .into_iter()
        .enumerate()
        {
            let at = 16 + index * 32;
            table[at..at + 16].copy_from_slice(&kind.guid().to_le_bytes());
            table[at + 16..at + 24].copy_from_slice(&offset.to_le_bytes());
            table[at + 24..at + 28].copy_from_slice(&0x10_0000u32.to_le_bytes());
        }

        let sum = crate::VhdxRegion::checksum_of(&table);
        table[4..8].copy_from_slice(&sum.to_le_bytes());
        table
    }

    /// A metadata region: the block size, the virtual size and the sector size.
    fn metadata(blocks: u64, block_bytes: u32, flags: u32) -> Vec<u8> {
        let mut region = vec![0u8; 0x10_0000];
        region[..8].copy_from_slice(b"metadata");
        region[10..12].copy_from_slice(&3u16.to_le_bytes());

        let items: [(crate::Guid, usize, usize, Vec<u8>); 3] = [
            (
                // The identifiers are the ones the file uses, in the order a GUID is stored.
                crate::Guid::from_le_bytes([
                    0x37, 0x67, 0xA1, 0xCA, 0x36, 0xFA, 0x43, 0x4D, 0xB3, 0xB6, 0x33, 0xF0, 0xAA,
                    0x44, 0xE7, 0x6B,
                ]),
                0x10000,
                8,
                [
                    block_bytes.to_le_bytes().as_slice(),
                    flags.to_le_bytes().as_slice(),
                ]
                .concat(),
            ),
            (
                crate::Guid::from_le_bytes([
                    0x24, 0x42, 0xA5, 0x2F, 0x1B, 0xCD, 0x76, 0x48, 0xB2, 0x11, 0x5D, 0xBE, 0xD8,
                    0x3B, 0xF4, 0xB8,
                ]),
                0x10008,
                8,
                (blocks * BLOCK as u64).to_le_bytes().to_vec(),
            ),
            (
                crate::Guid::from_le_bytes([
                    0x1D, 0xBF, 0x41, 0x81, 0x6F, 0xA9, 0x09, 0x47, 0xBA, 0x47, 0xF2, 0x33, 0xA8,
                    0xFA, 0xAB, 0x5F,
                ]),
                0x10020,
                4,
                512u32.to_le_bytes().to_vec(),
            ),
        ];

        for (index, (identifier, offset, length, value)) in items.iter().enumerate() {
            let at = 32 + index * 32;
            region[at..at + 16].copy_from_slice(&identifier.to_le_bytes());
            region[at + 16..at + 20].copy_from_slice(&(*offset as u32).to_le_bytes());
            region[at + 20..at + 24].copy_from_slice(&(*length as u32).to_le_bytes());
            region[*offset..*offset + *length].copy_from_slice(value);
        }

        region
    }

    /// A VHDX image: identifier, two headers, two region tables, metadata, a table and the one
    /// present block.
    ///
    /// `states` gives each block's table entry offset in mebibytes, or `None` for a block the file
    /// does not hold.
    fn vhdx(states: &[Option<usize>], sequence: (u64, u64), file_write: (u8, u8)) -> Vec<u8> {
        let mut bytes = vec![0u8; DATA + BLOCK];
        bytes[..8].copy_from_slice(b"vhdxfile");

        bytes[0x10000..0x11000].copy_from_slice(&header(sequence.0, file_write.0, 0x11));
        bytes[0x20000..0x21000].copy_from_slice(&header(sequence.1, file_write.1, 0x22));
        bytes[0x30000..0x40000].copy_from_slice(&region_table());
        bytes[0x40000..0x50000].copy_from_slice(&region_table());
        bytes[METADATA..METADATA + 0x10_0000].copy_from_slice(&metadata(
            states.len() as u64,
            BLOCK as u32,
            0,
        ));

        for (index, entry) in states.iter().enumerate() {
            let value = match entry {
                // A fully present block: state 6, and the offset in mebibytes.
                Some(offset) => 6u64 | ((*offset as u64) << 20),
                None => 2u64, // zero
            };
            bytes[BAT + index * 8..BAT + index * 8 + 8].copy_from_slice(&value.to_le_bytes());
        }

        // A pattern in the present block, so a read can recognise it.
        for offset in 0..BLOCK {
            bytes[DATA + offset] = (offset % 251) as u8;
        }

        bytes
    }

    #[test]
    fn a_fresh_image_maps_its_blocks() {
        // Two blocks, both stated to be zero, and the two headers one sequence apart.
        let bytes = vhdx(&[None, None], (7, 8), (0x11, 0x11));
        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.virtual_bytes(), 2 * BLOCK as u64);
        assert_eq!(image.block_bytes(), BLOCK as u64);
        assert_eq!(image.sector_bytes(), 512);
        assert_eq!(image.blocks.len(), 2);
        assert_eq!(image.present(), 0);
        assert!(
            image
                .blocks
                .iter()
                .all(|block| block.state == VhdxBlockState::Zero)
        );
        assert_eq!(image.regions.len(), 2);
        assert!(
            image
                .headers
                .iter()
                .flatten()
                .all(|header| header.checksum_ok)
        );
        assert!(image.regions_agree);
    }

    #[test]
    fn the_newer_header_is_the_current_one() {
        // The sequence number, not the position, says which copy the image is described by: here
        // the second copy is newer.
        let bytes = vhdx(&[None], (7, 8), (0x11, 0x11));
        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.current, 1);
        assert_eq!(image.header().map(|header| header.sequence), Some(8));
        assert!(image.headers_agree(), "the two copies say the same thing");

        // And the other way round, which a reader that took the first copy would get wrong.
        let bytes = vhdx(&[None], (9, 8), (0x11, 0x11));
        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");
        assert_eq!(image.current, 0);
        assert_eq!(image.header().map(|header| header.sequence), Some(9));
    }

    #[test]
    fn a_header_that_fails_its_checksum_cannot_be_the_current_one() {
        // The newer copy is damaged, so the older one describes the image and the damage is still
        // reported.
        let mut bytes = vhdx(&[None], (7, 8), (0x11, 0x11));
        bytes[0x20000 + 100] ^= 0xFF;

        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");
        assert_eq!(image.current, 0);
        assert!(
            image.headers[0]
                .as_ref()
                .is_some_and(|header| header.checksum_ok)
        );
        assert!(
            image.headers[1]
                .as_ref()
                .is_some_and(|header| !header.checksum_ok),
            "the damage is a fact too"
        );

        // With both copies damaged there is nothing left to describe the image with.
        let mut bytes = vhdx(&[None], (7, 8), (0x11, 0x11));
        bytes[0x10000 + 100] ^= 0xFF;
        bytes[0x20000 + 100] ^= 0xFF;
        assert_eq!(
            VhdxImage::read(Cursor::new(&bytes)),
            Err(DiskError::Missing {
                what: "header whose checksum holds"
            })
        );
    }

    #[test]
    fn two_headers_that_disagree_are_reported() {
        // Copies that name two different files are not two generations of one header, and the
        // reader says so rather than choosing one silently.
        let bytes = vhdx(&[None], (7, 8), (0x11, 0x33));
        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");

        assert!(!image.headers_agree());
        assert!(
            image
                .headers
                .iter()
                .flatten()
                .all(|header| header.checksum_ok)
        );
    }

    #[test]
    fn a_present_block_says_where_it_is_and_reads_back() {
        // Block 0 is in the file at mebibyte four; block 1 is stated to be zero.
        let bytes = vhdx(&[Some(4), None], (7, 8), (0x11, 0x11));
        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.blocks[0].state, VhdxBlockState::FullyPresent);
        assert_eq!(
            image.blocks[0].range(),
            Some((DATA as u64, (DATA + BLOCK) as u64))
        );
        assert_eq!(image.present(), 1);

        let block = image
            .read_block(Cursor::new(&bytes), 0)
            .expect("a read")
            .expect("a block in this file");
        assert_eq!(block.len(), BLOCK);
        assert_eq!(block[250], 250);
        assert_eq!(block[251], 0, "the pattern wraps at 251");

        // The block stated to be zero is not in the file, so it has no bytes here.
        assert_eq!(image.read_block(Cursor::new(&bytes), 1), Ok(None));
    }

    #[test]
    fn a_range_reads_across_a_present_block_and_a_zero_one() {
        let bytes = vhdx(&[Some(4), None], (7, 8), (0x11, 0x11));
        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");

        let range = image
            .read_bytes(Cursor::new(&bytes), BLOCK as u64 - 4, 8)
            .expect("a read");
        assert_eq!(range.len(), 8);
        assert_eq!(&range[4..], &[0u8; 4], "the zero block reads as zeros");

        // A range past the virtual disk is refused rather than read from the file beyond it.
        assert_eq!(
            image.read_bytes(Cursor::new(&bytes), 0, 2 * BLOCK as u64 + 1),
            Err(DiskError::OutOfBounds {
                what: "range of the virtual disk",
                offset: 0,
                length: 2 * BLOCK as u64 + 1
            })
        );
    }

    #[test]
    fn a_state_the_format_does_not_define_is_refused() {
        // Four and five are not payload block states: a reader that guessed would decide how the
        // payload is laid out.
        let mut bytes = vhdx(&[None], (7, 8), (0x11, 0x11));
        bytes[BAT..BAT + 8].copy_from_slice(&4u64.to_le_bytes());

        assert_eq!(
            VhdxImage::read(Cursor::new(&bytes)),
            Err(DiskError::Unknown {
                what: "payload block state",
                value: 4
            })
        );
    }

    #[test]
    fn a_partially_present_block_is_refused_rather_than_read_without_its_bitmap() {
        let mut bytes = vhdx(&[None], (7, 8), (0x11, 0x11));
        bytes[BAT..BAT + 8].copy_from_slice(&(7u64 | (4u64 << 20)).to_le_bytes());

        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");
        assert_eq!(image.blocks[0].state, VhdxBlockState::PartiallyPresent);
        assert_eq!(
            image.read_block(Cursor::new(&bytes), 0),
            Err(DiskError::Unsupported {
                what: "partially present block, which needs its sector bitmap"
            })
        );
    }

    #[test]
    fn the_image_becomes_a_tree_that_keeps_both_headers() {
        let bytes = vhdx(&[Some(4), None], (7, 8), (0x11, 0x11));
        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");
        let Uast::Tree(tree) = image.to_uast().expect("a tree") else {
            panic!("expected a spine tree");
        };

        assert_eq!(tree.grammar().expect("a grammar"), Some(DialectId::VHDX));
        let root = tree.body().expect("a body");
        assert_eq!(tree.node(root).node_type, VhdxNode::Image.node_type());
        assert_eq!(
            tree.node(root).attribute("virtual_bytes"),
            Some(&AttributeValue::Integer(2 * BLOCK as i64))
        );
        assert_eq!(
            tree.node(root).attribute("headers_agree"),
            Some(&AttributeValue::Flag(true))
        );

        // Two headers, two regions and two blocks: the copy that is *not* current is a node too,
        // because "which copy the image is described by" is a fact about the file.
        assert_eq!(tree.node(root).children.len(), 6);
        let first = tree.node(root).children[0];
        let second = tree.node(root).children[1];
        assert_eq!(tree.node(first).node_type, VhdxNode::Header.node_type());
        assert_eq!(
            tree.node(first).attribute("current"),
            Some(&AttributeValue::Flag(false))
        );
        assert_eq!(
            tree.node(second).attribute("current"),
            Some(&AttributeValue::Flag(true)),
            "the newer sequence number is the current header"
        );
        assert_eq!(
            tree.node(second).attribute("sequence"),
            Some(&AttributeValue::Integer(8))
        );

        let region = tree.node(root).children[2];
        assert_eq!(
            tree.node(region).attribute("name"),
            Some(&AttributeValue::Text("bat".to_string()))
        );
        assert_eq!(
            tree.node(region).attribute("bytes"),
            Some(&AttributeValue::Integer(0x10_0000))
        );

        let present = tree.node(root).children[4];
        assert_eq!(
            tree.node(present).attribute("state"),
            Some(&AttributeValue::Text("fully-present".to_string()))
        );
        assert_eq!(
            tree.node(present).attribute("begin"),
            Some(&AttributeValue::Integer(DATA as i64))
        );
        let zero = tree.node(root).children[5];
        assert_eq!(
            tree.node(zero).attribute("state"),
            Some(&AttributeValue::Text("zero".to_string()))
        );
        assert_eq!(tree.node(zero).attribute("begin"), None);
    }

    /// A VHDX image made by `qemu-img` from a raw disk, read back through the mapping.
    #[test]
    #[ignore = "runs qemu-img, which this machine has"]
    fn a_generated_image_is_read() {
        let raw = std::env::temp_dir().join("uast-vhdx.raw");
        let path = std::env::temp_dir().join("uast-vhdx.vhdx");

        // Sixteen megabytes with the first two written, so some blocks are present and the rest
        // are stated to be zero.
        let mut content = vec![0u8; 16 * 1024 * 1024];
        for (index, byte) in content.iter_mut().take(2 * 1024 * 1024).enumerate() {
            *byte = (index % 251) as u8;
        }
        if std::fs::write(&raw, &content).is_err() {
            return;
        }
        // `qemu-img` missing is a machine without it; `qemu-img` present and failing is a test that
        // must say so, rather than passing on a conversion it never checked.
        if std::process::Command::new("qemu-img")
            .arg("--version")
            .output()
            .is_err()
        {
            std::fs::remove_file(&raw).ok();
            return;
        }
        let converted = std::process::Command::new("qemu-img")
            .args([
                "convert",
                "-f",
                "raw",
                "-O",
                "vhdx",
                raw.to_str().unwrap_or_default(),
                path.to_str().unwrap_or_default(),
            ])
            .status()
            .expect("qemu-img to run");
        assert!(
            converted.success(),
            "qemu-img could not convert the raw disk"
        );

        let handle = std::fs::File::open(&path).expect("the image qemu-img wrote");
        let image = VhdxImage::read(handle).expect("an image");

        assert_eq!(image.virtual_bytes(), 16 * 1024 * 1024);
        assert_eq!(
            image.block_bytes(),
            8 * 1024 * 1024,
            "the format's default block"
        );
        assert_eq!(image.sector_bytes(), 512);
        assert_eq!(image.blocks.len(), 2);

        // Both copies are valid and name the same file and log; the payload identifier is a
        // generation counter, so the two generations legitimately differ there.
        assert!(
            image
                .headers
                .iter()
                .flatten()
                .all(|header| header.checksum_ok)
        );
        assert!(image.headers_agree());
        let (first, second) = (
            image.headers[0].as_ref().expect("the first copy"),
            image.headers[1].as_ref().expect("the second copy"),
        );
        assert_ne!(
            first.data_write_guid, second.data_write_guid,
            "the format reissues the payload identifier when the payload changes"
        );
        assert!(image.regions_agree);
        assert_eq!(image.regions.len(), 2);
        assert!(
            image
                .regions
                .iter()
                .any(|region| region.kind == VhdxRegionKind::Bat)
        );
        assert!(
            image
                .regions
                .iter()
                .any(|region| region.kind == VhdxRegionKind::Metadata)
        );

        // The written half is one present block; the other block reads as zeros.
        assert_eq!(image.present(), 1);
        assert_eq!(image.blocks[0].state, VhdxBlockState::FullyPresent);
        assert_eq!(image.blocks[1].state, VhdxBlockState::Zero);

        let handle = std::fs::File::open(&path).expect("the image");
        let block = image
            .read_block(handle, 0)
            .expect("a read")
            .expect("a present block");
        assert_eq!(block.len(), 8 * 1024 * 1024);
        assert_eq!(&block[..8], &content[..8]);
        assert_eq!(&block[6 * 1024 * 1024..6 * 1024 * 1024 + 8], &[0u8; 8]);

        // And reading the disk as a range crosses from the written half into the zero one.
        let handle = std::fs::File::open(&path).expect("the image");
        let range = image
            .read_bytes(handle, 8 * 1024 * 1024 - 4, 8)
            .expect("a read");
        assert_eq!(&range[4..], &[0u8; 4]);
        assert!(image.to_uast().is_ok());

        std::fs::remove_file(&raw).ok();
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_damaged_copy_is_recovered_from() {
        // The format keeps two copies of each of its two statements precisely so that one may be
        // damaged: with the first header's *signature* gone, the second still describes the image.
        let mut bytes = vhdx(&[Some(4)], (7, 8), (0x11, 0x11));
        bytes[0x10000..0x10004].copy_from_slice(b"damn");

        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");
        assert_eq!(image.current, 1);
        assert_eq!(
            image.headers[0], None,
            "a copy that is not a header is absent"
        );
        assert!(
            !image.headers_agree(),
            "a copy that is not there cannot agree"
        );
        // And the image still reads: the tree has one header node, not two.
        let Uast::Tree(tree) = image.to_uast().expect("a tree") else {
            panic!("a spine tree");
        };
        let root = tree.body().expect("a body");
        let headers = tree
            .node(root)
            .children
            .iter()
            .filter(|child| tree.node(**child).node_type == VhdxNode::Header.node_type())
            .count();
        assert_eq!(headers, 1);

        // The same for the region table: a damaged first copy is skipped for the second.
        let mut bytes = vhdx(&[Some(4)], (7, 8), (0x11, 0x11));
        bytes[0x30000..0x30004].copy_from_slice(b"damn");

        let image = VhdxImage::read(Cursor::new(&bytes)).expect("an image");
        assert_eq!(image.regions.len(), 2);
        assert!(!image.regions_agree, "one copy is not the other's equal");
    }

    #[test]
    fn a_region_map_whose_checksums_both_fail_is_refused() {
        // The region table is the map of the file: following a damaged one would report every
        // region at whatever offset the damage left behind.
        let mut bytes = vhdx(&[Some(4)], (7, 8), (0x11, 0x11));
        bytes[0x30000 + 100] ^= 0xFF;
        bytes[0x40000 + 100] ^= 0xFF;

        assert_eq!(
            VhdxImage::read(Cursor::new(&bytes)),
            Err(DiskError::Missing {
                what: "region table whose checksum holds"
            })
        );
    }

    #[test]
    fn an_image_with_a_log_to_replay_is_refused() {
        // A non-nil log identifier says the file was being written when it stopped: its tables
        // are the state *before* the interrupted write, so describing the disk with them would be
        // reporting something the disk does not hold.
        let mut bytes = vhdx(&[Some(4)], (7, 8), (0x11, 0x11));
        for offset in super::VhdxHeader::OFFSETS {
            let start = offset as usize;
            bytes[start + 48..start + 64].copy_from_slice(&[0x77; 16]);
            let mut copy = bytes[start..start + 4096].to_vec();
            let sum = crate::VhdxHeader::checksum_of(&copy);
            copy[4..8].copy_from_slice(&sum.to_le_bytes());
            bytes[start..start + 4096].copy_from_slice(&copy);
        }

        assert_eq!(
            VhdxImage::read(Cursor::new(&bytes)),
            Err(DiskError::Unsupported {
                what: "log that has to be replayed before the image is consistent"
            })
        );
    }

    #[test]
    fn a_differencing_image_is_refused() {
        // A parented image keeps a sector bitmap entry beside each chunk of payload entries and
        // reads the blocks it has not written from its parent. Walking its table as if it were a
        // plain one would report the wrong blocks, so it is refused rather than misread.
        let mut bytes = vhdx(&[Some(4)], (7, 8), (0x11, 0x11));
        // The file-parameters item is the first of the three the helper writes, so its value
        // starts at the metadata region's own value area.
        let start = METADATA + 0x10000;
        // The flags word beside the block size: bit 1 says a parent is behind this image.
        bytes[start + 4..start + 8].copy_from_slice(&2u32.to_le_bytes());

        assert_eq!(
            VhdxImage::read(Cursor::new(&bytes)),
            Err(DiskError::Unsupported {
                what: "differencing image, whose sector bitmaps and absent blocks belong to a parent"
            })
        );
    }

    #[test]
    fn a_file_that_is_not_vhdx_is_refused() {
        // A file with the identifier but nowhere to put a header says so by the read that ran out:
        // the header is at 64 KiB whatever the file's length is.
        assert_eq!(
            VhdxImage::read(Cursor::new(b"vhdxfile and nothing else".to_vec())),
            Err(DiskError::OutOfBounds {
                what: "read",
                offset: 0x1_0000,
                length: 4096
            })
        );
        assert_eq!(
            VhdxImage::read(Cursor::new(vec![0u8; 0x10_0000])),
            Err(DiskError::BadMagic {
                expected: "vhdxfile",
                found: [0, 0, 0, 0]
            })
        );
    }
}
