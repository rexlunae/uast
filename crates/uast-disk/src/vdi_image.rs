//! A VDI image, read into the parts it declares.

use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, NodeId, NodeType, Span, TreeBuilder, Uast, VdiNode};

use crate::disk_source::{MAX_STRUCTURE_BYTES, Source};
use crate::{DiskError, VdiBlock, VdiBlockState, VdiHeader, VdiKind};

/// The smallest block this reader accepts: one sector.
const MIN_BLOCK_BYTES: u64 = 512;
/// The largest block this reader accepts, which is also what bounds one block's read.
///
/// The images VirtualBox and `qemu-img` write use 1 MiB; the format allows other powers of
/// two, and 256 MiB is the same ceiling the VHD reader holds a block to.
const MAX_BLOCK_BYTES: u64 = 256 << 20;

/// A virtual disk in VirtualBox's VDI container.
///
/// The image opens with a line of text, states itself in a header whose signature is at
/// byte 64, and maps the virtual disk onto the file through a table of 32-bit entries, one
/// per block. An entry is either a sentinel — never written, or discarded — or the number of
/// a block in the data area, so the file stores blocks in the order they were first written
/// and the map is what puts them back in disk order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VdiImage {
    /// What the image says about itself.
    pub header: VdiHeader,
    /// The blocks of the virtual disk, in disk order.
    pub blocks: Vec<VdiBlock>,
    /// How long the file is.
    pub file_bytes: u64,
}

impl VdiImage {
    /// Reads an image's header and block map.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;
        let file_bytes = source.length();
        let bytes = source.bytes_at(0, VdiHeader::BYTES, "header")?;
        let header = VdiHeader::parse(&bytes)?;
        check(&header)?;
        let blocks = blocks_of(&mut source, &header)?;

        Ok(Self {
            header,
            blocks,
            file_bytes,
        })
    }

    /// Dynamic, fixed, undo or differencing.
    pub fn kind(&self) -> VdiKind {
        self.header.kind
    }

    /// How large the virtual disk is, in bytes.
    pub fn virtual_bytes(&self) -> u64 {
        self.header.disk_bytes
    }

    /// How many bytes one block covers.
    pub fn block_bytes(&self) -> u64 {
        u64::from(self.header.block_bytes)
    }

    /// How many blocks the map says are in the file.
    pub fn present(&self) -> usize {
        self.blocks
            .iter()
            .filter(|block| block.state.is_present())
            .count()
    }

    /// Whether the header's count of allocated blocks is the count the map holds.
    ///
    /// The header states the count and the map answers it by being read: one fact written
    /// twice, so the claim is kept with its verdict rather than either one being trusted.
    pub fn allocated_ok(&self) -> bool {
        u64::try_from(self.present()).ok() == Some(u64::from(self.header.blocks_allocated))
    }

    /// The block at an index, when the image covers it.
    pub fn block_at(&self, index: u32) -> Option<&VdiBlock> {
        self.blocks.get(usize::try_from(index).ok()?)
    }

    /// The bytes of one range of the virtual disk, as the disk reads.
    ///
    /// A range may start and end anywhere and span blocks and holes. A block that is not in
    /// the file reads as zeros when nothing is beneath the image, or when it was discarded;
    /// a block that belongs to a parent cannot be answered from this file, so the read is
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
        if length > MAX_STRUCTURE_BYTES.max(self.block_bytes()) {
            return Err(DiskError::Oversized {
                what: "range of the virtual disk",
                declared: length,
                limit: MAX_STRUCTURE_BYTES.max(self.block_bytes()),
            });
        }

        let mut source = Source::open(reader)?;
        let block_bytes = self.block_bytes();
        let mut bytes = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
        let mut at = offset;
        while at < end {
            let index = u32::try_from(at / block_bytes).unwrap_or(u32::MAX);
            let within = at % block_bytes;
            let take = (block_bytes - within).min(end - at);
            let block = self
                .block_at(index)
                .ok_or(DiskError::Missing { what: "block" })?;

            match (block.state, block.begin) {
                (VdiBlockState::Allocated, Some(begin)) => {
                    let start = bytes.len();
                    bytes.resize(start + usize::try_from(take).unwrap_or(0), 0);
                    source.read_at(begin + within, &mut bytes[start..])?;
                }
                (state, _) if state.reads_as_zeros() => {
                    bytes.resize(bytes.len() + usize::try_from(take).unwrap_or(0), 0);
                }
                _ => {
                    return Err(DiskError::Unsupported {
                        what: "block of a differencing image that lives in its parent",
                    });
                }
            }
            at += take;
        }

        Ok(bytes)
    }

    /// The bytes of one block, when this file stores it.
    pub fn read_block<R: Read + Seek>(
        &self,
        reader: R,
        index: u32,
    ) -> Result<Option<Vec<u8>>, DiskError> {
        let Some((begin, end)) = self.block_at(index).and_then(VdiBlock::range) else {
            return Ok(None);
        };

        let mut source = Source::open(reader)?;
        let mut bytes = vec![0u8; usize::try_from(end - begin).map_err(|_| DiskError::Truncated)?];
        source.read_at(begin, &mut bytes)?;

        Ok(Some(bytes))
    }

    /// The image as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut children = vec![push_header(&mut builder, &self.header)?];
        for block in &self.blocks {
            children.push(push_block(&mut builder, block, self.block_bytes())?);
        }

        let attributes = vec![
            (
                "kind".to_string(),
                AttributeValue::Text(self.kind().name().to_string()),
            ),
            (
                "virtual_bytes".to_string(),
                AttributeValue::Integer(integer(self.virtual_bytes())),
            ),
            (
                "block_bytes".to_string(),
                AttributeValue::Integer(integer(self.block_bytes())),
            ),
            (
                "blocks".to_string(),
                AttributeValue::Integer(integer(self.blocks.len() as u64)),
            ),
            (
                "present".to_string(),
                AttributeValue::Integer(integer(self.present() as u64)),
            ),
            (
                "allocated_ok".to_string(),
                AttributeValue::Flag(self.allocated_ok()),
            ),
            // The comment line is not part of the format's structure, but it says which tool
            // wrote the image, which is worth keeping.
            (
                "creator".to_string(),
                AttributeValue::Text(self.header.comment.clone()),
            ),
        ];

        let image = builder.push(
            VdiNode::Image.node_type(),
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

/// Refuses a header whose layout this reader would misread.
fn check(header: &VdiHeader) -> Result<(), DiskError> {
    if header.sector_bytes != 512 {
        return Err(DiskError::Unknown {
            what: "sector size",
            value: u64::from(header.sector_bytes),
        });
    }
    let block_bytes = u64::from(header.block_bytes);
    if !(MIN_BLOCK_BYTES..=MAX_BLOCK_BYTES).contains(&block_bytes) || !block_bytes.is_power_of_two()
    {
        return Err(DiskError::Unknown {
            what: "block size",
            value: block_bytes,
        });
    }
    // Per-block metadata in front of each block's data moves every address; the images in
    // use write none, and guessing at its layout would report offsets that are wrong.
    if header.block_extra != 0 {
        return Err(DiskError::Unsupported {
            what: "VDI block with per-block metadata",
        });
    }
    if header.map_bytes() > MAX_STRUCTURE_BYTES {
        return Err(DiskError::Oversized {
            what: "block map",
            declared: header.map_bytes(),
            limit: MAX_STRUCTURE_BYTES,
        });
    }
    // The map is the disk's: if it cannot address the size the header declares, the two
    // statements disagree and the map is not the one for this disk.
    if header.addressable_bytes() < header.disk_bytes {
        return Err(DiskError::Disagreement {
            what: "blocks and the size the header declares",
            first: header.addressable_bytes(),
            second: header.disk_bytes,
        });
    }

    Ok(())
}

/// The blocks, read off the map.
fn blocks_of<R: Read + Seek>(
    source: &mut Source<R>,
    header: &VdiHeader,
) -> Result<Vec<VdiBlock>, DiskError> {
    let block_bytes = u64::from(header.block_bytes);
    let map = source.bytes_at(
        u64::from(header.map_offset),
        header.map_bytes(),
        "block map",
    )?;
    let absent = if header.kind.absent_reads_as_zeros() {
        VdiBlockState::Unallocated
    } else {
        VdiBlockState::Parent { level: 1 }
    };

    let mut blocks = Vec::with_capacity(usize::try_from(header.blocks).unwrap_or(0));
    let mut slots = std::collections::HashSet::new();
    for (index, entry) in map.as_chunks::<4>().0.iter().enumerate() {
        let entry = u32::from_le_bytes(*entry);
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        let state = match entry {
            VdiBlockState::UNALLOCATED => Some(absent),
            VdiBlockState::DISCARDED => Some(VdiBlockState::Discarded),
            _ => None,
        };
        if let Some(state) = state {
            blocks.push(VdiBlock {
                index,
                state,
                slot: None,
                begin: None,
                end: None,
            });
            continue;
        }

        // Two virtual blocks mapped to one slot would make a write to one a write to both,
        // which the format does not allow.
        if !slots.insert(entry) {
            return Err(DiskError::Disagreement {
                what: "blocks mapped to one slot",
                first: u64::from(index),
                second: u64::from(entry),
            });
        }
        let begin = u64::from(entry)
            .checked_mul(block_bytes)
            .and_then(|offset| offset.checked_add(u64::from(header.data_offset)))
            .ok_or(DiskError::Truncated)?;
        let end = begin.checked_add(block_bytes).ok_or(DiskError::Truncated)?;
        if end > source.length() {
            return Err(DiskError::OutOfBounds {
                what: "block",
                offset: begin,
                length: block_bytes,
            });
        }

        blocks.push(VdiBlock {
            index,
            state: VdiBlockState::Allocated,
            slot: Some(entry),
            begin: Some(begin),
            end: Some(end),
        });
    }

    Ok(blocks)
}

/// The header node.
fn push_header(builder: &mut TreeBuilder, header: &VdiHeader) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "version".to_string(),
            AttributeValue::Text(format!("{}.{}", header.version_major, header.version_minor)),
        ),
        (
            "header_bytes".to_string(),
            AttributeValue::Integer(i64::from(header.header_bytes)),
        ),
        (
            "flags".to_string(),
            AttributeValue::Integer(i64::from(header.flags)),
        ),
        (
            "map_offset".to_string(),
            AttributeValue::Integer(i64::from(header.map_offset)),
        ),
        (
            "data_offset".to_string(),
            AttributeValue::Integer(i64::from(header.data_offset)),
        ),
        (
            // The geometry is three numbers that only mean something together, so it is one
            // fact and one attribute.
            "geometry".to_string(),
            AttributeValue::Text(format!(
                "{}/{}/{}",
                header.cylinders, header.heads, header.sectors_per_track
            )),
        ),
        (
            "sector_bytes".to_string(),
            AttributeValue::Integer(i64::from(header.sector_bytes)),
        ),
        (
            "blocks_allocated".to_string(),
            AttributeValue::Integer(i64::from(header.blocks_allocated)),
        ),
        (
            "image_id".to_string(),
            AttributeValue::Text(header.image_id.to_string_canonical()),
        ),
    ];
    if !header.description.is_empty() {
        attributes.push((
            "description".to_string(),
            AttributeValue::Text(header.description.clone()),
        ));
    }
    // The parent is what makes a differencing image readable, so a header that names one
    // says so and one that does not says nothing.
    if header.has_parent() {
        attributes.push((
            "parent_id".to_string(),
            AttributeValue::Text(header.parent_id.to_string_canonical()),
        ));
        attributes.push((
            "parent_modification_id".to_string(),
            AttributeValue::Text(header.parent_modification_id.to_string_canonical()),
        ));
    }

    Ok(builder.push_leaf(VdiNode::Header.node_type(), Span::EMPTY, attributes)?)
}

/// One block node.
fn push_block(
    builder: &mut TreeBuilder,
    block: &VdiBlock,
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
    // A block in the file names its bytes; one that is not says so by having no range rather
    // than an empty one.
    if let Some((begin, end)) = block.range() {
        attributes.push(("begin".to_string(), AttributeValue::Integer(integer(begin))));
        attributes.push(("end".to_string(), AttributeValue::Integer(integer(end))));
    }
    if let VdiBlockState::Parent { level } = block.state {
        attributes.push((
            "level".to_string(),
            AttributeValue::Integer(i64::from(level)),
        ));
    }

    Ok(builder.push_leaf(VdiNode::Block.node_type(), Span::EMPTY, attributes)?)
}

/// A file offset as a tree attribute.
fn integer(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::VdiImage;
    use crate::{DiskError, VdiBlockState, VdiKind};
    use std::io::Cursor;
    use uast_core::{AttributeValue, DialectId, Uast, VdiNode};

    /// A small block, so the synthetic images stay small.
    const BLOCK: usize = 4096;
    const MAP: usize = 0x200;
    const DATA: usize = 0x400;

    /// An image: a comment, a header, a map, then a slot of data per stored block.
    ///
    /// Each entry is a map entry: a slot number, or one of the two sentinels. The data in
    /// slot `n` is the byte `n + 1` repeated, so a read can tell which slot it came from.
    fn image(kind: u32, entries: &[u32], allocated: u32) -> Vec<u8> {
        let mut bytes = vec![0u8; DATA];
        bytes[..35].copy_from_slice(b"<<< QEMU VM Virtual Disk Image >>>\n");
        bytes[0x40..0x44].copy_from_slice(&crate::VdiHeader::SIGNATURE);
        bytes[0x44..0x48].copy_from_slice(&0x0001_0001u32.to_le_bytes());
        bytes[0x48..0x4C].copy_from_slice(&0x180u32.to_le_bytes());
        bytes[0x4C..0x50].copy_from_slice(&kind.to_le_bytes());
        bytes[0x154..0x158].copy_from_slice(&(MAP as u32).to_le_bytes());
        bytes[0x158..0x15C].copy_from_slice(&(DATA as u32).to_le_bytes());
        bytes[0x168..0x16C].copy_from_slice(&512u32.to_le_bytes());
        bytes[0x170..0x178].copy_from_slice(&((entries.len() * BLOCK) as u64).to_le_bytes());
        bytes[0x178..0x17C].copy_from_slice(&(BLOCK as u32).to_le_bytes());
        bytes[0x180..0x184].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        bytes[0x184..0x188].copy_from_slice(&allocated.to_le_bytes());
        bytes[0x188..0x198].copy_from_slice(&[0x11; 16]);
        if kind == 4 {
            bytes[0x1A8..0x1B8].copy_from_slice(&[0x22; 16]);
            bytes[0x1B8..0x1C8].copy_from_slice(&[0x33; 16]);
        }

        let mut slots = 0;
        for (index, entry) in entries.iter().enumerate() {
            bytes[MAP + 4 * index..MAP + 4 * index + 4].copy_from_slice(&entry.to_le_bytes());
            if *entry < 0xFFFF_FFFE {
                slots = slots.max(*entry as usize + 1);
            }
        }
        for slot in 0..slots {
            bytes.extend(std::iter::repeat_n(slot as u8 + 1, BLOCK));
        }
        bytes
    }

    const NEVER: u32 = 0xFFFF_FFFF;
    const DISCARDED: u32 = 0xFFFF_FFFE;

    #[test]
    fn the_map_puts_the_blocks_back_in_disk_order() {
        // Block 2 was written first and sits in slot 0; block 0 in slot 1.
        let bytes = image(1, &[1, NEVER, 0, DISCARDED], 2);
        let image = VdiImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.kind(), VdiKind::Dynamic);
        assert_eq!(image.virtual_bytes(), 4 * BLOCK as u64);
        assert_eq!(image.present(), 2);
        assert!(image.allocated_ok());

        let states: Vec<_> = image.blocks.iter().map(|block| block.state).collect();
        assert_eq!(
            states,
            vec![
                VdiBlockState::Allocated,
                VdiBlockState::Unallocated,
                VdiBlockState::Allocated,
                VdiBlockState::Discarded,
            ]
        );
        assert_eq!(
            image.blocks[0].range(),
            Some(((DATA + BLOCK) as u64, (DATA + 2 * BLOCK) as u64))
        );
        assert_eq!(image.blocks[2].slot, Some(0));
        assert_eq!(image.blocks[1].range(), None);

        let block = image
            .read_block(Cursor::new(&bytes), 0)
            .expect("a read")
            .expect("a stored block");
        assert_eq!(block, vec![2u8; BLOCK]);
        assert_eq!(image.read_block(Cursor::new(&bytes), 1), Ok(None));
    }

    #[test]
    fn a_range_reads_across_blocks_and_holes() {
        let bytes = image(1, &[1, NEVER, 0, DISCARDED], 2);
        let image = VdiImage::read(Cursor::new(&bytes)).expect("an image");

        // The last four bytes of block 0, all of the hole, the first four of block 2.
        let read = image
            .read_bytes(Cursor::new(&bytes), BLOCK as u64 - 4, BLOCK as u64 + 8)
            .expect("a read");
        let mut expected = vec![2u8; 4];
        expected.extend(vec![0u8; BLOCK]);
        expected.extend(vec![1u8; 4]);
        assert_eq!(read, expected);

        // A discarded block reads as zeros, and a read past the disk is refused.
        assert_eq!(
            image.read_bytes(Cursor::new(&bytes), 3 * BLOCK as u64, 8),
            Ok(vec![0u8; 8])
        );
        assert!(matches!(
            image.read_bytes(Cursor::new(&bytes), 4 * BLOCK as u64 - 4, 8),
            Err(DiskError::OutOfBounds { .. })
        ));
    }

    #[test]
    fn a_differencing_images_unwritten_blocks_are_its_parents() {
        let bytes = image(4, &[0, NEVER, DISCARDED], 1);
        let image = VdiImage::read(Cursor::new(&bytes)).expect("an image");

        assert!(image.header.has_parent());
        // The parent is named by uuidLinkage; uuidParentModify is its generation.
        assert_eq!(
            image.header.parent_id.to_string_canonical().get(..8),
            Some("22222222")
        );
        assert_eq!(
            image
                .header
                .parent_modification_id
                .to_string_canonical()
                .get(..8),
            Some("33333333")
        );
        assert_eq!(image.blocks[1].state, VdiBlockState::Parent { level: 1 });
        // A discarded block is zeros even with a parent beneath it.
        assert_eq!(image.blocks[2].state, VdiBlockState::Discarded);
        assert_eq!(
            image.read_bytes(Cursor::new(&bytes), 2 * BLOCK as u64, 4),
            Ok(vec![0u8; 4])
        );
        assert!(matches!(
            image.read_bytes(Cursor::new(&bytes), BLOCK as u64, 4),
            Err(DiskError::Unsupported { .. })
        ));
    }

    #[test]
    fn a_count_the_map_does_not_bear_out_is_kept_with_its_verdict() {
        let bytes = image(1, &[0, NEVER], 2);
        let image = VdiImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.header.blocks_allocated, 2);
        assert_eq!(image.present(), 1);
        assert!(!image.allocated_ok());
    }

    #[test]
    fn a_map_that_does_not_fit_the_disk_or_the_file_is_refused() {
        // Two blocks share a slot.
        let bytes = image(1, &[0, 0], 2);
        assert!(matches!(
            VdiImage::read(Cursor::new(&bytes)),
            Err(DiskError::Disagreement { .. })
        ));

        // A slot past the end of the file.
        let mut bytes = image(1, &[0, NEVER], 1);
        bytes[MAP + 4..MAP + 8].copy_from_slice(&7u32.to_le_bytes());
        assert!(matches!(
            VdiImage::read(Cursor::new(&bytes)),
            Err(DiskError::OutOfBounds { what: "block", .. })
        ));

        // A disk larger than the map can address.
        let mut bytes = image(1, &[0], 1);
        bytes[0x170..0x178].copy_from_slice(&(2 * BLOCK as u64).to_le_bytes());
        assert!(matches!(
            VdiImage::read(Cursor::new(&bytes)),
            Err(DiskError::Disagreement { .. })
        ));

        // Per-block metadata would move every address, so it is refused rather than ignored.
        let mut bytes = image(1, &[0], 1);
        bytes[0x17C..0x180].copy_from_slice(&512u32.to_le_bytes());
        assert!(matches!(
            VdiImage::read(Cursor::new(&bytes)),
            Err(DiskError::Unsupported { .. })
        ));
    }

    #[test]
    fn the_image_becomes_a_tree_that_keeps_the_mapping() {
        let bytes = image(1, &[1, NEVER, 0], 2);
        let image = VdiImage::read(Cursor::new(&bytes)).expect("an image");
        let Uast::Tree(tree) = image.to_uast().expect("a tree") else {
            panic!("expected a spine tree");
        };

        let body = tree.body().expect("a body");
        assert_eq!(tree.node(body).node_type, VdiNode::Image.node_type());
        assert_eq!(tree.node(body).node_type.dialect, DialectId::VDI);
        assert_eq!(
            tree.node(body).attribute("creator"),
            Some(&AttributeValue::Text(
                "<<< QEMU VM Virtual Disk Image >>>".to_string()
            ))
        );
        assert_eq!(
            tree.node(body).attribute("allocated_ok"),
            Some(&AttributeValue::Flag(true))
        );

        let children = &tree.node(body).children;
        assert_eq!(children.len(), 1 + 3);
        assert_eq!(
            tree.node(children[0]).node_type,
            VdiNode::Header.node_type()
        );
        let first = children[1];
        assert_eq!(
            tree.node(first).attribute("begin"),
            Some(&AttributeValue::Integer((DATA + BLOCK) as i64))
        );
        let absent = children[2];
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

    /// VDI images made by `qemu-img`, which has to be on the machine.
    #[test]
    #[ignore = "runs qemu-img"]
    fn a_generated_image_is_read() {
        if std::process::Command::new("qemu-img")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let directory = std::env::temp_dir();
        let raw = directory.join("uast-vdi.raw");
        let dynamic = directory.join("uast-vdi-dynamic.vdi");
        let fixed = directory.join("uast-vdi-fixed.vdi");
        let empty = directory.join("uast-vdi-empty.vdi");

        // Three mebibytes of a pattern, then a mebibyte of zeros, so a converted image stores
        // three blocks and leaves the fourth unwritten.
        let pattern: Vec<u8> = (0..=250u8).collect();
        let mut content = Vec::with_capacity(4 << 20);
        while content.len() < 3 << 20 {
            content.extend_from_slice(&pattern);
        }
        content.truncate(3 << 20);
        content.resize(4 << 20, 0);
        std::fs::write(&raw, &content).expect("the raw disk");

        let run = |arguments: &[&str]| {
            let status = std::process::Command::new("qemu-img")
                .args(arguments)
                .status()
                .expect("qemu-img to run");
            assert!(status.success(), "qemu-img {arguments:?}");
        };
        let path = |path: &std::path::Path| path.to_str().unwrap_or_default().to_string();
        run(&[
            "convert",
            "-f",
            "raw",
            "-O",
            "vdi",
            &path(&raw),
            &path(&dynamic),
        ]);
        run(&[
            "convert",
            "-f",
            "raw",
            "-O",
            "vdi",
            "-o",
            "static=on",
            &path(&raw),
            &path(&fixed),
        ]);
        run(&["create", "-q", "-f", "vdi", &path(&empty), "64M"]);

        // An image nothing has been written to: every block is absent, and the file is the
        // header and the map.
        let image = VdiImage::read(std::fs::File::open(&empty).expect("an image")).expect("read");
        assert_eq!(image.kind(), VdiKind::Dynamic);
        assert_eq!(image.header.comment, "<<< QEMU VM Virtual Disk Image >>>");
        assert_eq!(image.virtual_bytes(), 64 << 20);
        assert_eq!(image.block_bytes(), 1 << 20);
        assert_eq!(image.blocks.len(), 64);
        assert_eq!(image.present(), 0);
        assert!(image.allocated_ok());
        assert_eq!(image.file_bytes, 1024);

        // A converted image stores the blocks that hold data, and they read back as the disk.
        let image = VdiImage::read(std::fs::File::open(&dynamic).expect("an image")).expect("read");
        assert_eq!(image.blocks.len(), 4);
        assert_eq!(image.present(), 3);
        assert!(image.allocated_ok());
        assert_eq!(image.blocks[3].state, VdiBlockState::Unallocated);
        let read = image
            .read_bytes(
                std::fs::File::open(&dynamic).expect("an image"),
                (1 << 20) - 8,
                16,
            )
            .expect("a read");
        assert_eq!(read, content[(1 << 20) - 8..(1 << 20) + 8]);
        assert!(image.to_uast().is_ok());

        // A fixed image maps every block when it is created, the zero block included.
        let image = VdiImage::read(std::fs::File::open(&fixed).expect("an image")).expect("read");
        assert_eq!(image.kind(), VdiKind::Fixed);
        assert_eq!(image.present(), 4);
        assert!(image.allocated_ok());
        let tail = image
            .read_bytes(
                std::fs::File::open(&fixed).expect("an image"),
                (4 << 20) - 8,
                8,
            )
            .expect("a read");
        assert_eq!(tail, vec![0u8; 8]);

        for file in [raw, dynamic, fixed, empty] {
            std::fs::remove_file(file).ok();
        }
    }
}
