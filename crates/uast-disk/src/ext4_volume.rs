//! An ext4 volume, read from its superblock down through the inodes the root reaches.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{
    Archive, ArchiveEntry, AttributeValue, Directory, EntryMetadata, Ext4Node, FileEntry,
    FileSystemKind, NodeId, NodeType, Span, TreeBuilder, Uast,
};

use crate::disk_archive::{
    MAX_DEPTH as MAX_ARCHIVE_DEPTH, charge, content_of, count, other_entry, sort, unix_metadata,
};
use crate::disk_crc32::crc32c_update;
use crate::disk_source::{MAX_STRUCTURE_BYTES, Source};
use crate::ext4_block_walk::BlockWalk;
use crate::{
    DiskError, Ext4Entry, Ext4Extent, Ext4ExtentIndex, Ext4Features, Ext4Group, Ext4Inode,
    Ext4Layout, Ext4Mapping, Ext4Superblock, FileKind,
};

/// An inode's permission bits, owner and modification time, as archive metadata.
fn metadata_of(inode: &Ext4Inode) -> EntryMetadata {
    unix_metadata(
        FileSystemKind::Ext,
        inode.permissions,
        inode.uid,
        inode.gid,
        inode.modified,
    )
}

/// The root directory's inode number, which the format fixes.
pub const ROOT_INODE: u32 = 2;
/// The deepest extent tree the format allows.
const MAX_DEPTH: u16 = 5;
/// The most runs one block map may hold: a file in more fragments than this is refused.
const MAX_RUNS: usize = 1 << 20;
/// The largest group descriptor table this reader will hold: 128 TiB of 128 MiB groups.
const MAX_GROUP_TABLE_BYTES: u64 = 64 << 20;
/// The magic an extent tree node begins with.
const EXTENT_MAGIC: u16 = 0xF30A;
/// The most bytes one read of a file, or one directory, may be.
const MAX_READ_BYTES: u64 = 16 << 20;

const EXTENTS_FLAG: u32 = 0x8_0000;
const INLINE_FLAG: u32 = 0x1000_0000;

/// An ext4 volume — or an ext2 or ext3 one, which are the same structure with fewer features.
///
/// The volume is read the way the kernel reads it: the superblock, the group descriptors, and
/// then the inodes, starting from the root directory and following each directory's entries.
/// Only the inodes the walk reaches are read, so the tree is the namespace rather than the
/// inode table; an inode no name reaches is not part of it. Every structure that carries a
/// `metadata_csum` checksum keeps it beside the verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ext4Volume {
    pub superblock: Ext4Superblock,
    pub groups: Vec<Ext4Group>,
    /// The inodes the walk from the root reached, by number.
    pub inodes: BTreeMap<u32, Ext4Inode>,
    /// The order the walk reached them in, which is breadth first from the root.
    pub order: Vec<u32>,
}

impl Ext4Volume {
    /// Reads a volume's superblock, group descriptors, and every inode the root reaches.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;
        let superblock = Ext4Superblock::parse(&source.bytes_at(
            Ext4Superblock::OFFSET,
            Ext4Superblock::BYTES,
            "superblock",
        )?)?;
        check(&superblock)?;
        let groups = groups_of(&mut source, &superblock)?;

        let mut volume = Self {
            superblock,
            groups,
            inodes: BTreeMap::new(),
            order: Vec::new(),
        };
        volume.walk(&mut source)?;

        Ok(volume)
    }

    /// The inode a path names, walking from the root directory.
    pub fn lookup(&self, path: &str) -> Option<&Ext4Inode> {
        let mut inode = self.inodes.get(&ROOT_INODE)?;
        for name in path.split('/').filter(|name| !name.is_empty()) {
            let entry = inode.entries.iter().find(|entry| entry.name == name)?;
            inode = self.inodes.get(&entry.inode)?;
        }
        Some(inode)
    }

    /// `length` bytes of a file from `offset`, as the file reads.
    ///
    /// A hole and an uninitialized extent read as zeros, because that is what the format says
    /// they hold. Inline data lives in the inode's extended attributes, which this reader does
    /// not follow, so it is refused.
    pub fn read_file<R: Read + Seek>(
        &self,
        reader: R,
        inode: &Ext4Inode,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, DiskError> {
        let mut source = Source::open(reader)?;
        read_data(&mut source, &self.superblock, inode, offset, length)
    }

    /// Reads every inode reachable from the root, breadth first, each once.
    fn walk<R: Read + Seek>(&mut self, source: &mut Source<R>) -> Result<(), DiskError> {
        let mut queue = VecDeque::from([ROOT_INODE]);
        let mut seen = HashSet::from([ROOT_INODE]);

        while let Some(number) = queue.pop_front() {
            let inode = inode_of(source, &self.superblock, &self.groups, number)?;
            for entry in &inode.entries {
                // A directory names itself and its parent, and a hard link names an inode twice:
                // each is read once, so a walk over a volume that names a cycle ends.
                if seen.insert(entry.inode) {
                    if seen.len() as u64 > u64::from(self.superblock.inodes_count) {
                        return Err(DiskError::Oversized {
                            what: "walk",
                            declared: seen.len() as u64,
                            limit: u64::from(self.superblock.inodes_count),
                        });
                    }
                    queue.push_back(entry.inode);
                }
            }
            if number == ROOT_INODE && inode.kind != FileKind::Directory {
                return Err(DiskError::Missing {
                    what: "root directory",
                });
            }
            self.order.push(number);
            self.inodes.insert(number, inode);
        }

        Ok(())
    }

    /// The volume as the namespace it holds: an [`Archive`] named for the volume's label, whose
    /// directories nest as the walk from the root found them, sorted by name.
    ///
    /// Each entry carries its inode's permission bits, owner and modification time. A file whose
    /// bytes are UTF-8 text becomes a text [`Uast`]; any other file keeps its bytes. A symbolic
    /// link becomes a link to its target, and a device or IPC endpoint a special entry. A file
    /// named twice (a hard link) appears under both names. `.` and `..` are not entries, and a
    /// directory is entered once, so a volume whose directories name each other still ends.
    ///
    /// A file past 16 MiB, or a volume past 256 MiB of files, is refused rather than loaded, as
    /// is a file whose data is inline (see [`Ext4Volume::read_file`]).
    pub fn archive<R: Read + Seek>(&self, mut reader: R) -> Result<Archive, DiskError> {
        let root = self.inodes.get(&ROOT_INODE).ok_or(DiskError::Missing {
            what: "root directory",
        })?;
        let mut archive = Archive::new(self.superblock.volume_name.clone());
        archive.root.metadata = metadata_of(root);
        let mut budget = (0u64, 0usize);
        let mut entered = HashSet::from([ROOT_INODE]);
        self.fill(
            &mut reader,
            root,
            &mut archive.root,
            0,
            &mut entered,
            &mut budget,
        )?;
        sort(&mut archive.root);
        Ok(archive)
    }

    /// Adds the entries of `directory_inode` to `directory`, descending at most `MAX_ARCHIVE_DEPTH`
    /// levels and into each directory inode once.
    fn fill<R: Read + Seek>(
        &self,
        reader: &mut R,
        directory_inode: &Ext4Inode,
        directory: &mut Directory,
        depth: usize,
        entered: &mut HashSet<u32>,
        budget: &mut (u64, usize),
    ) -> Result<(), DiskError> {
        let mut seen = HashSet::new();
        for entry in &directory_inode.entries {
            if entry.name == "." || entry.name == ".." || !seen.insert(entry.name.as_str()) {
                continue;
            }
            count(&mut budget.1)?;
            let inode = self.inodes.get(&entry.inode).ok_or(DiskError::Missing {
                what: "inode a directory entry names",
            })?;
            let name = entry.name.clone();
            let metadata = metadata_of(inode);
            let child = match inode.kind {
                FileKind::Directory => {
                    let mut child = Directory::new(name);
                    child.metadata = metadata;
                    if depth < MAX_ARCHIVE_DEPTH && entered.insert(inode.number) {
                        self.fill(reader, inode, &mut child, depth + 1, entered, budget)?;
                    }
                    ArchiveEntry::from(child)
                }
                FileKind::File => {
                    charge(&mut budget.0, inode.size)?;
                    let bytes = self.read_file(&mut *reader, inode, 0, inode.size)?;
                    ArchiveEntry::from(FileEntry {
                        name,
                        metadata: EntryMetadata {
                            size: Some(inode.size),
                            ..metadata
                        },
                        content: content_of(bytes),
                    })
                }
                kind => other_entry(name, kind, inode.target.clone(), metadata)
                    .ok_or(DiskError::Missing { what: "entry kind" })?,
            };
            directory.children.push(child);
        }
        Ok(())
    }

    /// The volume as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut children = vec![push_superblock(&mut builder, &self.superblock)?];
        for group in &self.groups {
            children.push(push_group(&mut builder, group)?);
        }
        for number in &self.order {
            if let Some(inode) = self.inodes.get(number) {
                children.push(push_inode(&mut builder, inode)?);
            }
        }

        let superblock = &self.superblock;
        let mut attributes = vec![
            (
                "uuid".to_string(),
                AttributeValue::Text(superblock.uuid_text()),
            ),
            (
                "block_bytes".to_string(),
                AttributeValue::Integer(integer(superblock.block_bytes())),
            ),
            (
                "inodes".to_string(),
                AttributeValue::Integer(i64::from(superblock.inodes_count)),
            ),
            (
                "blocks".to_string(),
                AttributeValue::Integer(integer(superblock.blocks_count)),
            ),
            (
                "groups".to_string(),
                AttributeValue::Integer(integer(self.groups.len() as u64)),
            ),
            (
                "features".to_string(),
                AttributeValue::Text(superblock.features.names().join(",")),
            ),
        ];
        if !superblock.volume_name.is_empty() {
            attributes.push((
                "label".to_string(),
                AttributeValue::Text(superblock.volume_name.clone()),
            ));
        }

        let volume = builder.push(
            Ext4Node::Volume.node_type(),
            Span::EMPTY,
            attributes,
            &children,
        )?;
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[volume])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(DiskError::Tree)
    }
}

/// Refuses a volume whose layout this reader would misread.
fn check(superblock: &Ext4Superblock) -> Result<(), DiskError> {
    let unreadable = superblock.features.unreadable();
    if unreadable != 0 {
        return Err(DiskError::Unknown {
            what: "incompatible feature",
            value: u64::from(unreadable),
        });
    }
    if superblock.log_block_size > 6 {
        return Err(DiskError::Unknown {
            what: "block size",
            value: superblock.block_bytes(),
        });
    }
    let inode_bytes = u64::from(superblock.inode_bytes);
    if inode_bytes < 128 || !inode_bytes.is_power_of_two() || inode_bytes > superblock.block_bytes()
    {
        return Err(DiskError::Unknown {
            what: "inode size",
            value: inode_bytes,
        });
    }
    if superblock.inodes_per_group == 0 || superblock.blocks_per_group == 0 {
        return Err(DiskError::Missing {
            what: "group geometry",
        });
    }
    if superblock.descriptor_bytes < 32 {
        return Err(DiskError::Unknown {
            what: "group descriptor size",
            value: u64::from(superblock.descriptor_bytes),
        });
    }

    Ok(())
}

/// The group descriptors, from the block after the superblock's.
fn groups_of<R: Read + Seek>(
    source: &mut Source<R>,
    superblock: &Ext4Superblock,
) -> Result<Vec<Ext4Group>, DiskError> {
    let width = u64::from(superblock.descriptor_bytes);
    let at = (u64::from(superblock.first_data_block) + 1) * superblock.block_bytes();
    // One descriptor per group: a large volume's table is past the bound on a single structure,
    // so it has a bound of its own.
    let table_bytes = superblock.groups().saturating_mul(width);
    if table_bytes > MAX_GROUP_TABLE_BYTES {
        return Err(DiskError::Oversized {
            what: "group descriptor table",
            declared: table_bytes,
            limit: MAX_GROUP_TABLE_BYTES,
        });
    }
    let mut table = vec![0u8; usize::try_from(table_bytes).map_err(|_| DiskError::Truncated)?];
    source.read_at(at, &mut table)?;
    let wide = superblock.features.incompat(Ext4Features::BIT64) && width >= 64;

    let mut groups = Vec::new();
    for (index, bytes) in table.chunks_exact(width as usize).enumerate() {
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4]));
        let wide32 = |lo: usize, hi: usize| {
            u64::from(u32_at(lo)) | if wide { u64::from(u32_at(hi)) << 32 } else { 0 }
        };
        let wide16 = |lo: usize, hi: usize| {
            u32::from(u16_at(lo)) | if wide { u32::from(u16_at(hi)) << 16 } else { 0 }
        };
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        let checksum = u16_at(30);

        let checksum_ok = superblock.has_checksums().then(|| {
            let mut crc = crc32c_update(superblock.seed(), &index.to_le_bytes());
            crc = crc32c_update(crc, &bytes[..30]);
            crc = crc32c_update(crc, &[0, 0]);
            crc = crc32c_update(crc, &bytes[32..]);
            (crc & 0xFFFF) as u16 == checksum
        });

        let group = Ext4Group {
            index,
            block_bitmap: wide32(0, 32),
            inode_bitmap: wide32(4, 36),
            inode_table: wide32(8, 40),
            free_blocks: wide16(12, 44),
            free_inodes: wide16(14, 46),
            used_directories: wide16(16, 48),
            flags: u16_at(18),
            checksum,
            checksum_ok,
        };
        if group.inode_table >= superblock.blocks_count {
            return Err(DiskError::OutOfBounds {
                what: "inode table",
                offset: group.inode_table,
                length: superblock.blocks_count,
            });
        }
        groups.push(group);
    }

    Ok(groups)
}

/// One inode, read from its group's table, with its mapping and — for a directory — its entries.
fn inode_of<R: Read + Seek>(
    source: &mut Source<R>,
    superblock: &Ext4Superblock,
    groups: &[Ext4Group],
    number: u32,
) -> Result<Ext4Inode, DiskError> {
    if number == 0 || number > superblock.inodes_count {
        return Err(DiskError::OutOfBounds {
            what: "inode number",
            offset: u64::from(number),
            length: u64::from(superblock.inodes_count),
        });
    }
    let group = (number - 1) / superblock.inodes_per_group;
    let slot = u64::from((number - 1) % superblock.inodes_per_group);
    let table = groups
        .get(group as usize)
        .ok_or(DiskError::Missing { what: "group" })?
        .inode_table;
    let width = u64::from(superblock.inode_bytes);
    let bytes = source.bytes_at(
        table * superblock.block_bytes() + slot * width,
        width,
        "inode",
    )?;

    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4]));
    let mode = u16_at(0);
    let kind = FileKind::from_mode(mode).ok_or(DiskError::Unknown {
        what: "inode mode",
        value: u64::from(mode),
    })?;
    let flags = u32_at(32);
    let generation = u32_at(100);
    // The word at 108 is a regular file's high size; for anything else it was ext2's directory
    // ACL, and only `largedir` makes it a directory's high size.
    let high = kind == FileKind::File
        || (kind == FileKind::Directory && superblock.features.incompat(Ext4Features::LARGEDIR));
    let size = u64::from(u32_at(4))
        | if high {
            u64::from(u32_at(108)) << 32
        } else {
            0
        };
    let extra = if width > 128 { u16_at(128) } else { 0 };
    // The high half of the checksum is there only when the extra fields reach it.
    let has_high = width > 128 && extra >= 4;
    let checksum = u32::from(u16_at(124))
        | if has_high {
            u32::from(u16_at(130)) << 16
        } else {
            0
        };
    let inode_seed = crc32c_update(
        crc32c_update(superblock.seed(), &number.to_le_bytes()),
        &generation.to_le_bytes(),
    );
    let checksum_ok = superblock.has_checksums().then(|| {
        let mut copy = bytes.clone();
        copy[124..126].fill(0);
        if has_high {
            copy[130..132].fill(0);
        }
        let crc = crc32c_update(inode_seed, &copy);
        if has_high {
            crc == checksum
        } else {
            crc & 0xFFFF == checksum
        }
    });

    let map = &bytes[40..100];
    let (layout, mapping, target) = if flags & INLINE_FLAG != 0 {
        (Ext4Layout::Inline, Vec::new(), None)
    } else if flags & EXTENTS_FLAG != 0 {
        let mut visited = HashSet::new();
        let (depth, mapping) =
            extent_node(source, superblock, inode_seed, map, None, &mut visited)?;
        (Ext4Layout::Extents { depth }, mapping, None)
    } else if kind == FileKind::Symlink && size < 60 && u32_at(28) == 0 {
        let target = String::from_utf8_lossy(&map[..size as usize]).into_owned();
        (Ext4Layout::FastSymlink, Vec::new(), Some(target))
    } else if matches!(
        kind,
        FileKind::File | FileKind::Directory | FileKind::Symlink
    ) {
        (
            Ext4Layout::Blocks,
            block_map(source, superblock, map, size)?,
            None,
        )
    } else {
        (Ext4Layout::None, Vec::new(), None)
    };

    let mut inode = Ext4Inode {
        number,
        kind,
        permissions: mode & 0x0FFF,
        uid: u32::from(u16_at(2)) | (u32::from(u16_at(120)) << 16),
        gid: u32::from(u16_at(24)) | (u32::from(u16_at(122)) << 16),
        size,
        links: u16_at(26),
        flags,
        modified: u32_at(16),
        generation,
        layout,
        mapping,
        entries: Vec::new(),
        target,
        checksum,
        checksum_ok,
    };

    if kind == FileKind::Directory && layout == Ext4Layout::Inline {
        // An inline directory keeps its parent's number and then its entries in the 60 bytes of
        // the block map; past that the rest is in an extended attribute this reader does not
        // follow, and a listing without it would be a partial one passed off as whole.
        if size > 60 {
            return Err(DiskError::Unsupported {
                what: "inline directory that continues in its extended attributes",
            });
        }
        inode.entries = entries_of(superblock, &map[4..])?;
    } else if kind == FileKind::Directory {
        let data = read_data(source, superblock, &inode, 0, size)?;
        inode.entries = entries_of(superblock, &data)?;
    }
    if kind == FileKind::Symlink && inode.target.is_none() && layout != Ext4Layout::Inline {
        let data = read_data(source, superblock, &inode, 0, size)?;
        inode.target = Some(String::from_utf8_lossy(&data).into_owned());
    }

    Ok(inode)
}

/// One node of an extent tree: its header, then its entries, and each index's subtree.
fn extent_node<R: Read + Seek>(
    source: &mut Source<R>,
    superblock: &Ext4Superblock,
    inode_seed: u32,
    bytes: &[u8],
    expected_depth: Option<u16>,
    visited: &mut HashSet<u64>,
) -> Result<(u16, Vec<Ext4Mapping>), DiskError> {
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4]));
    if u16_at(0) != EXTENT_MAGIC {
        return Err(DiskError::BadMagic {
            expected: "0a f3 at the head of an extent node",
            found: [bytes[0], bytes[1], 0, 0],
        });
    }
    let entries = usize::from(u16_at(2));
    let depth = u16_at(6);
    if depth > MAX_DEPTH || expected_depth.is_some_and(|expected| expected != depth) {
        return Err(DiskError::Unknown {
            what: "extent tree depth",
            value: u64::from(depth),
        });
    }
    if 12 + 12 * entries > bytes.len() {
        return Err(DiskError::OutOfBounds {
            what: "extent node",
            offset: 0,
            length: (12 + 12 * entries) as u64,
        });
    }

    let mut mapping = Vec::with_capacity(entries);
    for entry in 0..entries {
        let at = 12 + 12 * entry;
        let logical = u32_at(at);
        if depth == 0 {
            let length = u16_at(at + 4);
            let physical = (u64::from(u16_at(at + 6)) << 32) | u64::from(u32_at(at + 8));
            // A length past 32 768 is an uninitialized extent of that length less 32 768.
            let (length, initialized) = if length > 32_768 {
                (length - 32_768, false)
            } else {
                (length, true)
            };
            mapping.push(Ext4Mapping::Extent(Ext4Extent {
                logical,
                physical,
                length: u32::from(length),
                initialized,
            }));
            continue;
        }

        let block = u64::from(u32_at(at + 4)) | (u64::from(u16_at(at + 8)) << 32);
        if block >= superblock.blocks_count || !visited.insert(block) {
            return Err(DiskError::OutOfBounds {
                what: "extent tree block",
                offset: block,
                length: superblock.blocks_count,
            });
        }
        let child = source.bytes_at(
            block * superblock.block_bytes(),
            superblock.block_bytes(),
            "extent tree block",
        )?;
        // The tail after the node's last possible entry is its checksum.
        let max = usize::from(u16::from_le_bytes([child[4], child[5]]));
        let tail = 12 + 12 * max;
        let checksum_ok = (superblock.has_checksums() && tail + 4 <= child.len()).then(|| {
            let stored = u32::from_le_bytes(child[tail..tail + 4].try_into().unwrap_or([0; 4]));
            crc32c_update(inode_seed, &child[..tail]) == stored
        });
        let (child_depth, children) = extent_node(
            source,
            superblock,
            inode_seed,
            &child,
            Some(depth - 1),
            visited,
        )?;
        mapping.push(Ext4Mapping::Index(Ext4ExtentIndex {
            logical,
            block,
            depth: child_depth,
            checksum_ok,
            children,
        }));
    }

    Ok((depth, mapping))
}

/// The runs of an ext2/ext3 block map: twelve direct blocks, then one, two and three levels of
/// indirect blocks, merged where they are contiguous.
///
/// The map is walked into runs as it is read, and a hole only moves the logical position on, so
/// the cost is the blocks the file has rather than the length it claims: a large sparse file and
/// a large contiguous one are a handful of runs either way.
fn block_map<R: Read + Seek>(
    source: &mut Source<R>,
    superblock: &Ext4Superblock,
    map: &[u8],
    size: u64,
) -> Result<Vec<Ext4Mapping>, DiskError> {
    let pointer =
        |at: usize| u32::from_le_bytes(map[at * 4..at * 4 + 4].try_into().unwrap_or([0; 4]));
    let mut walk = BlockWalk {
        wanted: size
            .div_ceil(superblock.block_bytes())
            .min(u64::from(u32::MAX)),
        logical: 0,
        runs: Vec::new(),
    };

    for slot in 0..12 {
        walk.data(pointer(slot));
    }
    for (slot, level) in [(12, 1u32), (13, 2), (14, 3)] {
        indirect(source, superblock, pointer(slot), level, &mut walk)?;
    }

    Ok(walk.runs.into_iter().map(Ext4Mapping::Extent).collect())
}

/// The data blocks an indirect block names, `level` levels down, added to the walk.
fn indirect<R: Read + Seek>(
    source: &mut Source<R>,
    superblock: &Ext4Superblock,
    block: u32,
    level: u32,
    walk: &mut BlockWalk,
) -> Result<(), DiskError> {
    if walk.done() {
        return Ok(());
    }
    let per_block = superblock.block_bytes() / 4;
    if block == 0 {
        // A hole the size of everything this pointer would have named.
        walk.skip(per_block.saturating_pow(level));
        return Ok(());
    }
    if u64::from(block) >= superblock.blocks_count {
        return Err(DiskError::OutOfBounds {
            what: "indirect block",
            offset: u64::from(block),
            length: superblock.blocks_count,
        });
    }

    let bytes = source.bytes_at(
        u64::from(block) * superblock.block_bytes(),
        superblock.block_bytes(),
        "indirect block",
    )?;
    for pointer in bytes.as_chunks::<4>().0 {
        if walk.done() {
            break;
        }
        let pointer = u32::from_le_bytes(*pointer);
        if level == 1 {
            walk.data(pointer);
        } else {
            indirect(source, superblock, pointer, level - 1, walk)?;
        }
    }
    if walk.runs.len() > MAX_RUNS {
        return Err(DiskError::Oversized {
            what: "block map",
            declared: walk.runs.len() as u64,
            limit: MAX_RUNS as u64,
        });
    }

    Ok(())
}

/// `length` bytes of an inode's data from `offset`.
fn read_data<R: Read + Seek>(
    source: &mut Source<R>,
    superblock: &Ext4Superblock,
    inode: &Ext4Inode,
    offset: u64,
    length: u64,
) -> Result<Vec<u8>, DiskError> {
    if inode.layout == Ext4Layout::Inline {
        return Err(DiskError::Unsupported {
            what: "inline data, which lives in extended attributes",
        });
    }
    let end = offset.checked_add(length).ok_or(DiskError::Truncated)?;
    if end > inode.size {
        return Err(DiskError::OutOfBounds {
            what: "range of the file",
            offset,
            length,
        });
    }
    if length > MAX_READ_BYTES.max(MAX_STRUCTURE_BYTES) {
        return Err(DiskError::Oversized {
            what: "range of the file",
            declared: length,
            limit: MAX_READ_BYTES,
        });
    }

    let block_bytes = superblock.block_bytes();
    let extents = inode.extents();
    let mut bytes = Vec::with_capacity(length as usize);
    let mut at = offset;
    while at < end {
        let block = at / block_bytes;
        let within = at % block_bytes;
        let take = (block_bytes - within).min(end - at) as usize;
        let start = bytes.len();
        bytes.resize(start + take, 0);

        let found = extents
            .iter()
            .find_map(|extent| Some((extent, extent.physical_of(block)?)));
        if let Some((extent, physical)) = found
            && extent.initialized
        {
            if physical >= superblock.blocks_count {
                return Err(DiskError::OutOfBounds {
                    what: "data block",
                    offset: physical,
                    length: superblock.blocks_count,
                });
            }
            source.read_at(physical * block_bytes + within, &mut bytes[start..])?;
        }
        at += take as u64;
    }

    Ok(bytes)
}

/// A directory's entries, from its blocks of linear records.
///
/// A hashed (`dir_index`) directory keeps its index in blocks that read as one empty record, and
/// a checksummed one ends every block with a record naming inode zero, so reading every record
/// and skipping inode zero reads both kinds the same way.
fn entries_of(superblock: &Ext4Superblock, data: &[u8]) -> Result<Vec<Ext4Entry>, DiskError> {
    let typed = superblock.features.incompat(Ext4Features::FILETYPE);
    let mut entries = Vec::new();

    for block in data.chunks(superblock.block_bytes() as usize) {
        let mut at = 0;
        while at + 8 <= block.len() {
            let inode = u32::from_le_bytes(block[at..at + 4].try_into().unwrap_or([0; 4]));
            let record = usize::from(u16::from_le_bytes([block[at + 4], block[at + 5]]));
            let (name_length, kind) = if typed {
                (
                    usize::from(block[at + 6]),
                    FileKind::from_ext_entry_type(block[at + 7]),
                )
            } else {
                (
                    usize::from(u16::from_le_bytes([block[at + 6], block[at + 7]])),
                    None,
                )
            };
            if record < 8 || at + record > block.len() || 8 + name_length > record {
                return Err(DiskError::Unknown {
                    what: "directory record length",
                    value: record as u64,
                });
            }

            let name = &block[at + 8..at + 8 + name_length];
            if inode != 0 && name != b"." && name != b".." {
                entries.push(Ext4Entry {
                    name: String::from_utf8_lossy(name).into_owned(),
                    inode,
                    kind,
                });
            }
            at += record;
        }
    }

    Ok(entries)
}

/// The superblock node.
fn push_superblock(
    builder: &mut TreeBuilder,
    superblock: &Ext4Superblock,
) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "revision".to_string(),
            AttributeValue::Integer(i64::from(superblock.revision)),
        ),
        (
            "state".to_string(),
            AttributeValue::Integer(i64::from(superblock.state)),
        ),
        (
            "mount_count".to_string(),
            AttributeValue::Integer(i64::from(superblock.mount_count)),
        ),
        (
            "log_block".to_string(),
            AttributeValue::Integer(i64::from(superblock.log_block_size) + 10),
        ),
        (
            "inode_bytes".to_string(),
            AttributeValue::Integer(i64::from(superblock.inode_bytes)),
        ),
        (
            "first_data_block".to_string(),
            AttributeValue::Integer(i64::from(superblock.first_data_block)),
        ),
        (
            "free_blocks".to_string(),
            AttributeValue::Integer(integer(superblock.free_blocks)),
        ),
        (
            "free_inodes".to_string(),
            AttributeValue::Integer(i64::from(superblock.free_inodes)),
        ),
    ];
    if let Some(ok) = superblock.checksum_ok {
        attributes.push((
            "checksum".to_string(),
            AttributeValue::Text(format!("{:08x}", superblock.checksum)),
        ));
        attributes.push(("checksum_ok".to_string(), AttributeValue::Flag(ok)));
    }

    Ok(builder.push_leaf(Ext4Node::Superblock.node_type(), Span::EMPTY, attributes)?)
}

/// One group descriptor node.
fn push_group(builder: &mut TreeBuilder, group: &Ext4Group) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "index".to_string(),
            AttributeValue::Integer(i64::from(group.index)),
        ),
        (
            "block_bitmap".to_string(),
            AttributeValue::Integer(integer(group.block_bitmap)),
        ),
        (
            "inode_bitmap".to_string(),
            AttributeValue::Integer(integer(group.inode_bitmap)),
        ),
        (
            "inode_table".to_string(),
            AttributeValue::Integer(integer(group.inode_table)),
        ),
        (
            "free_blocks".to_string(),
            AttributeValue::Integer(i64::from(group.free_blocks)),
        ),
        (
            "free_inodes".to_string(),
            AttributeValue::Integer(i64::from(group.free_inodes)),
        ),
    ];
    if let Some(ok) = group.checksum_ok {
        attributes.push(("checksum_ok".to_string(), AttributeValue::Flag(ok)));
    }

    Ok(builder.push_leaf(Ext4Node::Group.node_type(), Span::EMPTY, attributes)?)
}

/// One mapping node and its subtree.
fn push_mapping(builder: &mut TreeBuilder, mapping: &Ext4Mapping) -> Result<NodeId, DiskError> {
    match mapping {
        Ext4Mapping::Extent(extent) => Ok(builder.push_leaf(
            Ext4Node::Extent.node_type(),
            Span::EMPTY,
            vec![
                (
                    "logical".to_string(),
                    AttributeValue::Integer(i64::from(extent.logical)),
                ),
                (
                    "physical".to_string(),
                    AttributeValue::Integer(integer(extent.physical)),
                ),
                (
                    "length".to_string(),
                    AttributeValue::Integer(i64::from(extent.length)),
                ),
                (
                    "initialized".to_string(),
                    AttributeValue::Flag(extent.initialized),
                ),
            ],
        )?),
        Ext4Mapping::Index(index) => {
            let mut children = Vec::with_capacity(index.children.len());
            for child in &index.children {
                children.push(push_mapping(builder, child)?);
            }
            let mut attributes = vec![
                (
                    "logical".to_string(),
                    AttributeValue::Integer(i64::from(index.logical)),
                ),
                (
                    "block".to_string(),
                    AttributeValue::Integer(integer(index.block)),
                ),
                (
                    "depth".to_string(),
                    AttributeValue::Integer(i64::from(index.depth)),
                ),
            ];
            if let Some(ok) = index.checksum_ok {
                attributes.push(("checksum_ok".to_string(), AttributeValue::Flag(ok)));
            }
            Ok(builder.push(
                Ext4Node::ExtentIndex.node_type(),
                Span::EMPTY,
                attributes,
                &children,
            )?)
        }
    }
}

/// One inode node, with its extent tree or its entries as children.
fn push_inode(builder: &mut TreeBuilder, inode: &Ext4Inode) -> Result<NodeId, DiskError> {
    let mut children = Vec::new();
    for mapping in &inode.mapping {
        children.push(push_mapping(builder, mapping)?);
    }
    for entry in &inode.entries {
        let mut attributes = vec![
            ("name".to_string(), AttributeValue::Text(entry.name.clone())),
            (
                "inode".to_string(),
                AttributeValue::Integer(i64::from(entry.inode)),
            ),
        ];
        if let Some(kind) = entry.kind {
            attributes.push((
                "kind".to_string(),
                AttributeValue::Text(kind.name().to_string()),
            ));
        }
        children.push(builder.push_leaf(Ext4Node::Entry.node_type(), Span::EMPTY, attributes)?);
    }

    let mut attributes = vec![
        (
            "number".to_string(),
            AttributeValue::Integer(i64::from(inode.number)),
        ),
        (
            "kind".to_string(),
            AttributeValue::Text(inode.kind.name().to_string()),
        ),
        (
            "permissions".to_string(),
            AttributeValue::Text(format!("{:04o}", inode.permissions)),
        ),
        (
            "uid".to_string(),
            AttributeValue::Integer(i64::from(inode.uid)),
        ),
        (
            "gid".to_string(),
            AttributeValue::Integer(i64::from(inode.gid)),
        ),
        (
            "size".to_string(),
            AttributeValue::Integer(integer(inode.size)),
        ),
        (
            "links".to_string(),
            AttributeValue::Integer(i64::from(inode.links)),
        ),
        (
            "modified".to_string(),
            AttributeValue::Integer(i64::from(inode.modified)),
        ),
        (
            "layout".to_string(),
            AttributeValue::Text(inode.layout.name().to_string()),
        ),
    ];
    if let Ext4Layout::Extents { depth } = inode.layout {
        attributes.push((
            "depth".to_string(),
            AttributeValue::Integer(i64::from(depth)),
        ));
    }
    if let Some(target) = &inode.target {
        attributes.push(("target".to_string(), AttributeValue::Text(target.clone())));
    }
    if let Some(ok) = inode.checksum_ok {
        attributes.push(("checksum_ok".to_string(), AttributeValue::Flag(ok)));
    }

    Ok(builder.push(
        Ext4Node::Inode.node_type(),
        Span::EMPTY,
        attributes,
        &children,
    )?)
}

/// A volume offset as a tree attribute.
fn integer(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::{Ext4Volume, ROOT_INODE};
    use crate::{DiskError, Ext4Layout, FileKind};
    use std::path::{Path, PathBuf};
    use uast_core::{
        ArchiveEntry, AttributeValue, DialectId, Ext4Node, FileContent, FileSystemKind, LinkKind,
        Uast,
    };

    /// A volume built by `mke2fs -d` from a known tree, or `None` where `mke2fs` is missing.
    fn volume(name: &str, options: &[&str]) -> Option<(PathBuf, Vec<u8>)> {
        let directory = std::env::temp_dir().join(format!("uast-ext4-{name}"));
        let tree = directory.join("tree");
        std::fs::create_dir_all(tree.join("nested/deeper")).ok()?;
        let big: Vec<u8> = (0..300_000u32).map(|n| (n * 7 % 251) as u8).collect();
        std::fs::write(tree.join("big.bin"), &big).ok()?;
        std::fs::write(tree.join("small.txt"), b"hello ext4\n").ok()?;
        std::fs::write(tree.join("nested/deeper/deep.txt"), b"deep\n").ok()?;
        // Ten 4 KiB runs 64 KiB apart: more extents than the inode holds, so the tree is one
        // level deep and its leaves are in a block of their own.
        let mut sparse = std::fs::File::create(tree.join("sparse.bin")).ok()?;
        for run in 0..10u8 {
            use std::io::{Seek, SeekFrom, Write};
            sparse.seek(SeekFrom::Start(u64::from(run) * 65_536)).ok()?;
            sparse.write_all(&[run + 1; 4096]).ok()?;
        }
        sparse.set_len(10 * 65_536).ok()?;
        drop(sparse);
        let long_target = "nested/".repeat(12) + "target";
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("small.txt", tree.join("link")).ok();
            std::os::unix::fs::symlink(&long_target, tree.join("long-link")).ok();
        }

        let image = directory.join("volume.img");
        std::fs::remove_file(&image).ok();
        let status = std::process::Command::new("mke2fs")
            .args(["-q", "-F"])
            .args(options)
            .arg("-d")
            .arg(&tree)
            .arg(&image)
            .arg("8M")
            .status()
            .ok()?;
        assert!(status.success(), "mke2fs {options:?}");
        Some((image, big))
    }

    fn open(path: &Path) -> std::fs::File {
        std::fs::File::open(path).expect("the volume")
    }

    #[test]
    #[ignore = "runs mke2fs"]
    fn an_ext4_volume_reads_to_its_files() {
        let Some((image, big)) = volume("ext4", &["-t", "ext4"]) else {
            return;
        };
        let volume = Ext4Volume::read(open(&image)).expect("a volume");

        assert_eq!(volume.superblock.block_bytes(), 4096);
        assert_eq!(volume.superblock.checksum_ok, Some(true));
        assert!(
            volume
                .groups
                .iter()
                .all(|group| group.checksum_ok == Some(true))
        );
        assert!(
            volume
                .inodes
                .values()
                .all(|inode| inode.checksum_ok == Some(true))
        );

        let root = &volume.inodes[&ROOT_INODE];
        assert_eq!(root.kind, FileKind::Directory);
        let mut names: Vec<_> = root
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        names.sort_unstable();
        assert_eq!(
            names,
            vec![
                "big.bin",
                "link",
                "long-link",
                "lost+found",
                "nested",
                "small.txt",
                "sparse.bin",
            ]
        );

        let file = volume.lookup("/big.bin").expect("big.bin");
        assert_eq!(file.size, 300_000);
        assert!(matches!(file.layout, Ext4Layout::Extents { depth: 0 }));
        let read = volume
            .read_file(open(&image), file, 0, file.size)
            .expect("a read");
        assert_eq!(read, big, "the extents resolve to the bytes written");

        // The sparse file's tree is an index whose block holds the ten leaves.
        let sparse = volume.lookup("/sparse.bin").expect("sparse.bin");
        assert_eq!(sparse.layout, Ext4Layout::Extents { depth: 1 });
        let crate::Ext4Mapping::Index(index) = &sparse.mapping[0] else {
            panic!("an index at depth one");
        };
        assert_eq!(index.checksum_ok, Some(true));
        assert_eq!(index.children.len(), 10);
        assert_eq!(sparse.extents().len(), 10);
        let read = volume
            .read_file(open(&image), sparse, 65_536 - 2, 4)
            .expect("a read across a hole");
        assert_eq!(read, vec![0, 0, 2, 2]);

        let deep = volume.lookup("nested/deeper/deep.txt").expect("deep.txt");
        assert_eq!(
            volume.read_file(open(&image), deep, 0, deep.size),
            Ok(b"deep\n".to_vec())
        );
        assert_eq!(
            volume
                .lookup("/link")
                .and_then(|inode| inode.target.clone()),
            Some("small.txt".to_string())
        );
        assert_eq!(
            volume.lookup("/link").map(|inode| inode.layout),
            Some(Ext4Layout::FastSymlink)
        );
        assert_eq!(
            volume
                .lookup("/long-link")
                .and_then(|inode| inode.target.clone()),
            Some("nested/".repeat(12) + "target")
        );

        let Uast::Tree(tree) = volume.to_uast().expect("a tree") else {
            panic!("expected a spine tree");
        };
        let body = tree.body().expect("a body");
        assert_eq!(tree.node(body).node_type, Ext4Node::Volume.node_type());
        assert_eq!(tree.node(body).node_type.dialect, DialectId::EXT4);
        assert!(matches!(
            tree.node(body).attribute("features"),
            Some(AttributeValue::Text(features)) if features.contains("metadata_csum")
        ));
    }

    #[test]
    #[ignore = "runs mke2fs"]
    fn a_flipped_inode_checksum_is_reported_rather_than_believed() {
        let Some((image, _)) = volume("flipped", &["-t", "ext4"]) else {
            return;
        };
        let volume = Ext4Volume::read(open(&image)).expect("a volume");
        let small = volume.lookup("/small.txt").expect("small.txt").number;

        // Flip a byte of the inode's modification time, which the checksum covers.
        let superblock = &volume.superblock;
        let group = &volume.groups[((small - 1) / superblock.inodes_per_group) as usize];
        let at = group.inode_table * superblock.block_bytes()
            + u64::from((small - 1) % superblock.inodes_per_group)
                * u64::from(superblock.inode_bytes)
            + 16;
        let mut bytes = std::fs::read(&image).expect("the image");
        bytes[at as usize] ^= 0xFF;
        std::fs::write(&image, &bytes).expect("the image");

        let volume = Ext4Volume::read(open(&image)).expect("a volume");
        assert_eq!(
            volume
                .lookup("/small.txt")
                .and_then(|inode| inode.checksum_ok),
            Some(false)
        );
        assert_eq!(
            volume
                .lookup("/big.bin")
                .and_then(|inode| inode.checksum_ok),
            Some(true)
        );
    }

    #[test]
    #[ignore = "runs mke2fs"]
    fn an_ext2_volume_reads_through_its_block_map() {
        let Some((image, big)) = volume("ext2", &["-t", "ext2", "-b", "1024"]) else {
            return;
        };
        let volume = Ext4Volume::read(open(&image)).expect("a volume");

        assert_eq!(volume.superblock.block_bytes(), 1024);
        assert_eq!(
            volume.superblock.checksum_ok, None,
            "ext2 keeps no checksums"
        );
        let file = volume.lookup("/big.bin").expect("big.bin");
        // 300 000 bytes in 1 KiB blocks needs the double-indirect block.
        assert_eq!(file.layout, Ext4Layout::Blocks);
        let read = volume
            .read_file(open(&image), file, 0, file.size)
            .expect("a read");
        assert_eq!(read, big);
        assert!(volume.to_uast().is_ok());
    }

    #[test]
    #[ignore = "runs mke2fs"]
    fn an_inline_directory_lists_its_entries() {
        let Some((image, _)) = volume("inline", &["-t", "ext4", "-O", "inline_data", "-I", "256"])
        else {
            return;
        };
        let volume = Ext4Volume::read(open(&image)).expect("a volume");

        // `deeper` holds one short name, which fits in the inode.
        let deeper = volume.lookup("nested/deeper").expect("the directory");
        assert_eq!(deeper.layout, Ext4Layout::Inline);
        assert_eq!(
            deeper
                .entries
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            ["deep.txt"]
        );
        assert!(volume.lookup("nested/deeper/deep.txt").is_some());
    }

    #[test]
    fn a_volume_without_the_magic_is_refused() {
        let bytes = vec![0u8; 4096];
        assert!(matches!(
            Ext4Volume::read(std::io::Cursor::new(&bytes)),
            Err(DiskError::BadMagic { .. })
        ));
    }

    #[test]
    fn a_feature_that_changes_the_layout_is_refused() {
        let mut bytes = vec![0u8; 4096];
        bytes[1024 + 56..1024 + 58].copy_from_slice(&0xEF53u16.to_le_bytes());
        // meta_bg moves the group descriptors.
        bytes[1024 + 96..1024 + 100].copy_from_slice(&0x10u32.to_le_bytes());
        assert_eq!(
            Ext4Volume::read(std::io::Cursor::new(&bytes)),
            Err(DiskError::Unknown {
                what: "incompatible feature",
                value: 0x10
            })
        );
    }

    #[test]
    #[ignore = "runs mke2fs"]
    fn an_ext4_volume_projects_into_an_archive() {
        let Some((image, big)) = volume("ext4-archive", &["-t", "ext4", "-L", "UASTEXT"]) else {
            return;
        };
        let volume = Ext4Volume::read(open(&image)).expect("the volume");
        let archive = volume.archive(open(&image)).expect("the archive");

        assert_eq!(archive.name, "UASTEXT");
        assert_eq!(archive.root.metadata.file_system, Some(FileSystemKind::Ext));
        let names: Vec<&str> = archive.root.children.iter().map(|e| e.name()).collect();
        assert_eq!(
            names,
            [
                "big.bin",
                "link",
                "long-link",
                "lost+found",
                "nested",
                "small.txt",
                "sparse.bin"
            ],
            "sorted, without . and .."
        );
        let Some(ArchiveEntry::File(small)) = archive.entry("small.txt") else {
            panic!("small.txt");
        };
        assert_eq!(
            small.content,
            FileContent::Text(Uast::from_text("hello ext4\n".to_string()))
        );
        assert!(small.metadata.permissions.unix.is_some());
        assert!(small.metadata.timestamps.modified.is_some());
        let Some(ArchiveEntry::File(big_file)) = archive.entry("big.bin") else {
            panic!("big.bin");
        };
        assert_eq!(big_file.content, FileContent::Binary(big));
        let Some(ArchiveEntry::File(sparse)) = archive.entry("sparse.bin") else {
            panic!("sparse.bin");
        };
        assert_eq!(sparse.metadata.size, Some(10 * 65_536));
        assert!(archive.entry("nested/deeper/deep.txt").is_some());
        let Some(ArchiveEntry::Link(link)) = archive.entry("link") else {
            panic!("a symbolic link");
        };
        assert_eq!(
            (link.kind, link.target.as_str()),
            (LinkKind::Symbolic, "small.txt")
        );
    }
}
