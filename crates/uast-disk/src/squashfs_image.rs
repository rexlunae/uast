//! A squashfs image, read into its superblock, inodes and fragments.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{
    Archive, ArchiveEntry, AttributeValue, Directory, EntryMetadata, FileEntry, FileSystemKind,
    NodeId, NodeType, Span, SquashfsNode, TreeBuilder, Uast,
};

use crate::disk_archive::{MAX_DEPTH, charge, content_of, count, other_entry, sort, unix_metadata};
use crate::disk_source::Source;
use crate::squashfs_archive_walk::SquashfsArchiveWalk;
use crate::squashfs_metadata::{METADATA_BYTES, Metadata, UNDECODED, decompress};
use crate::squashfs_position::Position;
use crate::{
    DiskError, FileKind, SquashfsBlock, SquashfsEntry, SquashfsFragment, SquashfsInode,
    SquashfsSuperblock,
};

/// A fragment index that means "this file has no fragment".
const NO_FRAGMENT: u32 = u32::MAX;
/// The most bytes one read of a file may be.
const MAX_READ_BYTES: u64 = 16 << 20;
/// How many inodes the reader reserves room for before it has read any.
const RESERVE: usize = 1 << 16;

/// An inode's permission bits, owner and modification time, as archive metadata.
fn metadata_of(inode: &SquashfsInode) -> EntryMetadata {
    unix_metadata(
        FileSystemKind::Squashfs,
        inode.permissions,
        inode.uid,
        inode.gid,
        inode.modified,
    )
}

/// A squashfs image: a compressed, read-only filesystem.
///
/// The superblock is plain and says where every table is; the tables are compressed metadata
/// blocks. So the image is read in two steps — the superblock always, and the inode, directory,
/// fragment and id tables when this reader can decompress them. An image written with a
/// compressor it cannot decode still reads to its superblock, and says so with
/// [`SquashfsImage::decoded`] rather than failing or pretending it holds no files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquashfsImage {
    pub superblock: SquashfsSuperblock,
    /// Every inode, in inode-table order.
    pub inodes: Vec<SquashfsInode>,
    /// Every fragment block, in fragment-table order.
    pub fragments: Vec<SquashfsFragment>,
    /// The uids and gids the inodes index into.
    pub ids: Vec<u32>,
    /// The root directory's inode number.
    pub root: Option<u32>,
    /// Whether the tables were decompressed, so the inodes and fragments are the image's.
    pub decoded: bool,
    /// How long the file is.
    pub file_bytes: u64,
}

impl SquashfsImage {
    /// Reads an image's superblock and, when they can be decompressed, its tables.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;
        let file_bytes = source.length();
        let superblock = SquashfsSuperblock::parse(&source.bytes_at(
            0,
            SquashfsSuperblock::BYTES,
            "superblock",
        )?)?;
        if superblock.bytes_used > file_bytes {
            return Err(DiskError::OutOfBounds {
                what: "image",
                offset: 0,
                length: superblock.bytes_used,
            });
        }

        let mut image = Self {
            superblock,
            inodes: Vec::new(),
            fragments: Vec::new(),
            ids: Vec::new(),
            root: None,
            decoded: false,
            file_bytes,
        };
        match image.read_tables(&mut source) {
            Ok(()) => image.decoded = true,
            // The layout is still the image's; only what is inside the compressed tables is not.
            Err(error) if error == UNDECODED => {
                image.inodes.clear();
                image.fragments.clear();
                image.ids.clear();
                image.root = None;
            }
            Err(error) => return Err(error),
        }

        Ok(image)
    }

    /// The inode with a number, when the image has it.
    pub fn inode(&self, number: u32) -> Option<&SquashfsInode> {
        self.inodes.iter().find(|inode| inode.number == number)
    }

    /// The root directory's inode.
    pub fn root_inode(&self) -> Option<&SquashfsInode> {
        self.inode(self.root?)
    }

    /// The inode a path names, walking from the root directory.
    pub fn lookup(&self, path: &str) -> Option<&SquashfsInode> {
        let mut inode = self.root_inode()?;
        for name in path.split('/').filter(|name| !name.is_empty()) {
            let entry = inode.entries.iter().find(|entry| entry.name == name)?;
            inode = self.inode(entry.inode)?;
        }
        Some(inode)
    }

    /// Reads the id, fragment and inode tables.
    fn read_tables<R: Read + Seek>(&mut self, source: &mut Source<R>) -> Result<(), DiskError> {
        let superblock = self.superblock.clone();
        let file_bytes = source.length();
        let mut metadata = Metadata::new(source, superblock.compression);

        self.ids = indexed_table(
            &mut metadata,
            superblock.id_table,
            u64::from(superblock.id_count),
            4,
            "id table",
        )?
        .as_chunks::<4>()
        .0
        .iter()
        .map(|id| u32::from_le_bytes(*id))
        .collect();

        if superblock.fragment_table != SquashfsSuperblock::ABSENT {
            let entries = indexed_table(
                &mut metadata,
                superblock.fragment_table,
                u64::from(superblock.fragment_count),
                16,
                "fragment table",
            )?;
            for (index, entry) in entries.as_chunks::<16>().0.iter().enumerate() {
                let start = u64::from_le_bytes(entry[..8].try_into().unwrap_or([0; 8]));
                let size = u32::from_le_bytes(entry[8..12].try_into().unwrap_or([0; 4]));
                let block = SquashfsBlock::from_word(start, size);
                in_image(&block, file_bytes)?;
                self.fragments.push(SquashfsFragment {
                    index: u32::try_from(index).unwrap_or(u32::MAX),
                    block,
                });
            }
        }

        let mut position = Position {
            block: superblock.inode_table,
            offset: 0,
        };
        let count = usize::try_from(superblock.inode_count).unwrap_or(usize::MAX);
        let mut inodes = Vec::with_capacity(count.min(RESERVE));
        for _ in 0..count {
            inodes.push(inode(&mut metadata, &superblock, &self.ids, &mut position)?);
        }
        for inode in &inodes {
            for block in &inode.blocks {
                in_image(block, file_bytes)?;
            }
            if let Some((fragment, _)) = inode.fragment
                && fragment as usize >= self.fragments.len()
            {
                return Err(DiskError::OutOfBounds {
                    what: "fragment index",
                    offset: u64::from(fragment),
                    length: self.fragments.len() as u64,
                });
            }
        }

        // The root is named by reference, not by number, so it is read once more where the
        // superblock points.
        let mut root = Position::of_reference(superblock.inode_table, superblock.root_inode);
        let root = inode(&mut metadata, &superblock, &self.ids, &mut root)?;
        if root.kind != FileKind::Directory {
            return Err(DiskError::Missing {
                what: "root directory",
            });
        }
        self.root = Some(root.number);
        self.inodes = inodes;

        Ok(())
    }

    /// A file's bytes, from its data blocks and its fragment slice.
    ///
    /// A sparse block reads as zeros. The tables must have been decoded (see
    /// [`SquashfsImage::decoded`]), since a file's data uses the same compressor; and a file past
    /// 16 MiB is refused rather than loaded.
    pub fn read_file<R: Read + Seek>(
        &self,
        reader: R,
        inode: &SquashfsInode,
    ) -> Result<Vec<u8>, DiskError> {
        let mut source = Source::open(reader)?;
        self.read_data(&mut source, inode, &mut HashMap::new())
    }

    /// Reads a file's data, keeping each fragment block it decompresses in `fragments` for the
    /// next file that shares it.
    fn read_data<R: Read + Seek>(
        &self,
        source: &mut Source<R>,
        inode: &SquashfsInode,
        fragments: &mut HashMap<u32, Vec<u8>>,
    ) -> Result<Vec<u8>, DiskError> {
        if !self.decoded {
            return Err(UNDECODED);
        }
        if inode.kind != FileKind::File {
            return Err(DiskError::Missing { what: "file data" });
        }
        if inode.bytes > MAX_READ_BYTES {
            return Err(DiskError::Oversized {
                what: "file read",
                declared: inode.bytes,
                limit: MAX_READ_BYTES,
            });
        }
        let length = usize::try_from(inode.bytes).map_err(|_| DiskError::Truncated)?;
        let block_bytes = self.superblock.block_bytes as usize;
        let mut data = Vec::with_capacity(length);
        for block in &inode.blocks {
            let want = block_bytes.min(length - data.len());
            let bytes = self.block(source, block, block_bytes)?;
            if block.is_sparse() {
                data.resize(data.len() + want, 0);
            } else if bytes.len() < want {
                return Err(DiskError::Truncated);
            } else {
                data.extend_from_slice(&bytes[..want]);
            }
        }
        if let Some((index, offset)) = inode.fragment {
            let fragment = match fragments.entry(index) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let block = self
                        .fragments
                        .get(index as usize)
                        .ok_or(DiskError::Missing {
                            what: "fragment the file names",
                        })?;
                    entry.insert(self.block(source, &block.block, block_bytes)?)
                }
            };
            let start = offset as usize;
            let end = start + (length - data.len());
            let tail = fragment.get(start..end).ok_or(DiskError::OutOfBounds {
                what: "fragment slice",
                offset: u64::from(offset),
                length: (end - start) as u64,
            })?;
            data.extend_from_slice(tail);
        }
        if data.len() != length {
            return Err(DiskError::Missing {
                what: "data the file's length reaches",
            });
        }
        Ok(data)
    }

    /// One data or fragment block as it reads, decompressed; empty for a sparse block.
    fn block<R: Read + Seek>(
        &self,
        source: &mut Source<R>,
        block: &SquashfsBlock,
        block_bytes: usize,
    ) -> Result<Vec<u8>, DiskError> {
        if block.is_sparse() {
            return Ok(Vec::new());
        }
        if block.stored_bytes as usize > block_bytes {
            return Err(DiskError::Oversized {
                what: "data block",
                declared: u64::from(block.stored_bytes),
                limit: block_bytes as u64,
            });
        }
        let mut stored = vec![0u8; block.stored_bytes as usize];
        source.read_at(block.begin, &mut stored)?;
        if block.compressed {
            decompress(self.superblock.compression, &stored, block_bytes)
        } else {
            Ok(stored)
        }
    }

    /// The image as the namespace it holds: an [`Archive`] whose directories nest as the root
    /// reaches them, sorted by name.
    ///
    /// Each entry carries its inode's permission bits, owner and modification time. A file whose
    /// bytes are UTF-8 text becomes a text [`Uast`]; any other file keeps its bytes. A symbolic
    /// link becomes a link to its target, and a device or IPC endpoint a special entry. A file
    /// named twice (a hard link) appears under both names, and a directory is entered once.
    ///
    /// The tables must have been decoded. A file past 16 MiB, or an image past 256 MiB of
    /// files, is refused rather than loaded.
    pub fn archive<R: Read + Seek>(&self, reader: R) -> Result<Archive, DiskError> {
        if !self.decoded {
            return Err(UNDECODED);
        }
        let root = self.root_inode().ok_or(DiskError::Missing {
            what: "root directory",
        })?;
        let mut source = Source::open(reader)?;
        let mut archive = Archive::new(String::new());
        archive.root.metadata = metadata_of(root);
        let mut walk = SquashfsArchiveWalk {
            source: &mut source,
            fragments: HashMap::new(),
            entered: HashSet::from([root.number]),
            index: HashMap::new(),
            bytes: 0,
            entries: 0,
        };
        for (position, inode) in self.inodes.iter().enumerate() {
            // The first inode with a number wins, as it does for `inode()`.
            walk.index.entry(inode.number).or_insert(position);
        }
        self.fill(&mut walk, root, &mut archive.root, 0)?;
        sort(&mut archive.root);
        Ok(archive)
    }

    /// Adds the entries of `directory_inode` to `directory`.
    fn fill<R: Read + Seek>(
        &self,
        walk: &mut SquashfsArchiveWalk<'_, R>,
        directory_inode: &SquashfsInode,
        directory: &mut Directory,
        depth: usize,
    ) -> Result<(), DiskError> {
        let mut seen = HashSet::new();
        for entry in &directory_inode.entries {
            if !seen.insert(entry.name.as_str()) {
                continue;
            }
            count(&mut walk.entries)?;
            let inode = walk
                .index
                .get(&entry.inode)
                .map(|&position| &self.inodes[position])
                .ok_or(DiskError::Missing {
                    what: "inode a directory entry names",
                })?;
            let name = entry.name.clone();
            let metadata = metadata_of(inode);
            let child = match inode.kind {
                FileKind::Directory => {
                    let mut child = Directory::new(name);
                    child.metadata = metadata;
                    if depth < MAX_DEPTH && walk.entered.insert(inode.number) {
                        self.fill(walk, inode, &mut child, depth + 1)?;
                    }
                    ArchiveEntry::from(child)
                }
                FileKind::File => {
                    charge(&mut walk.bytes, inode.bytes)?;
                    let bytes = self.read_data(walk.source, inode, &mut walk.fragments)?;
                    ArchiveEntry::from(FileEntry {
                        name,
                        metadata: EntryMetadata {
                            size: Some(inode.bytes),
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

    /// The image as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut children = vec![push_superblock(&mut builder, &self.superblock)?];
        for fragment in &self.fragments {
            children.push(push_fragment(&mut builder, fragment)?);
        }
        for inode in &self.inodes {
            children.push(push_inode(&mut builder, inode, self.root)?);
        }

        let superblock = &self.superblock;
        let mut attributes = vec![
            (
                "version".to_string(),
                AttributeValue::Text(format!(
                    "{}.{}",
                    superblock.version_major, superblock.version_minor
                )),
            ),
            (
                "compression".to_string(),
                AttributeValue::Text(superblock.compression.to_string()),
            ),
            (
                "block_bytes".to_string(),
                AttributeValue::Integer(i64::from(superblock.block_bytes)),
            ),
            (
                "inodes".to_string(),
                AttributeValue::Integer(i64::from(superblock.inode_count)),
            ),
            (
                "fragments".to_string(),
                AttributeValue::Integer(i64::from(superblock.fragment_count)),
            ),
            (
                "bytes_used".to_string(),
                AttributeValue::Integer(integer(superblock.bytes_used)),
            ),
            ("decoded".to_string(), AttributeValue::Flag(self.decoded)),
        ];
        if let Some(root) = self.root {
            attributes.push(("root".to_string(), AttributeValue::Integer(i64::from(root))));
        }

        let image = builder.push(
            SquashfsNode::Image.node_type(),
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

/// A table stored as a list of 64-bit pointers to metadata blocks, holding `count` entries of
/// `width` bytes: how the id, fragment and export tables are written.
fn indexed_table<R: Read + Seek>(
    metadata: &mut Metadata<'_, R>,
    at: u64,
    count: u64,
    width: u64,
    what: &'static str,
) -> Result<Vec<u8>, DiskError> {
    let bytes = count.checked_mul(width).ok_or(DiskError::Truncated)?;
    let blocks = bytes.div_ceil(METADATA_BYTES as u64);
    let pointers = metadata.source().bytes_at(at, blocks * 8, what)?;

    let mut table = Vec::with_capacity(usize::try_from(bytes).unwrap_or(0));
    for pointer in pointers.as_chunks::<8>().0 {
        let mut position = Position {
            block: u64::from_le_bytes(*pointer),
            offset: 0,
        };
        let take = (bytes - table.len() as u64).min(METADATA_BYTES as u64);
        table.extend(metadata.read(&mut position, take as usize)?);
    }

    Ok(table)
}

/// One inode, read at `position`, which moves past it.
fn inode<R: Read + Seek>(
    metadata: &mut Metadata<'_, R>,
    superblock: &SquashfsSuperblock,
    ids: &[u32],
    position: &mut Position,
) -> Result<SquashfsInode, DiskError> {
    let type_id = metadata.u16(position)?;
    let (kind, extended) = FileKind::from_squashfs_type(type_id).ok_or(DiskError::Unknown {
        what: "inode type",
        value: u64::from(type_id),
    })?;
    let permissions = metadata.u16(position)?;
    let uid = id(ids, metadata.u16(position)?)?;
    let gid = id(ids, metadata.u16(position)?)?;
    let modified = metadata.u32(position)?;
    let number = metadata.u32(position)?;

    let mut inode = SquashfsInode {
        number,
        kind,
        extended,
        permissions,
        uid,
        gid,
        modified,
        link_count: 1,
        bytes: 0,
        blocks: Vec::new(),
        fragment: None,
        entries: Vec::new(),
        parent: None,
        target: None,
        device: None,
        xattr: None,
    };

    match (kind, extended) {
        (FileKind::Directory, false) => {
            let block = metadata.u32(position)?;
            inode.link_count = metadata.u32(position)?;
            let size = metadata.u16(position)?;
            let offset = metadata.u16(position)?;
            inode.parent = Some(metadata.u32(position)?);
            inode.bytes = u64::from(size);
            inode.entries = listing(metadata, superblock, block, offset, u32::from(size))?;
        }
        (FileKind::Directory, true) => {
            inode.link_count = metadata.u32(position)?;
            let size = metadata.u32(position)?;
            let block = metadata.u32(position)?;
            inode.parent = Some(metadata.u32(position)?);
            let index_count = metadata.u16(position)?;
            let offset = metadata.u16(position)?;
            inode.xattr = xattr(metadata.u32(position)?);
            // The directory index is a lookup aid over the listing, not more of the listing.
            for _ in 0..index_count {
                metadata.read(position, 8)?;
                let name = metadata.u32(position)?;
                metadata.read(position, name as usize + 1)?;
            }
            inode.bytes = u64::from(size);
            inode.entries = listing(metadata, superblock, block, offset, size)?;
        }
        (FileKind::File, extended) => {
            let (start, size, fragment, offset) = if extended {
                let start = metadata.u64(position)?;
                let size = metadata.u64(position)?;
                let _sparse = metadata.u64(position)?;
                inode.link_count = metadata.u32(position)?;
                let fragment = metadata.u32(position)?;
                let offset = metadata.u32(position)?;
                inode.xattr = xattr(metadata.u32(position)?);
                (start, size, fragment, offset)
            } else {
                let start = u64::from(metadata.u32(position)?);
                let fragment = metadata.u32(position)?;
                let offset = metadata.u32(position)?;
                let size = u64::from(metadata.u32(position)?);
                (start, size, fragment, offset)
            };
            inode.bytes = size;
            let block_bytes = u64::from(superblock.block_bytes);
            // A file whose tail is in a fragment has whole blocks only; one without a fragment
            // has its last, partial block as a block of its own.
            let blocks = if fragment == NO_FRAGMENT {
                size.div_ceil(block_bytes)
            } else {
                inode.fragment = Some((fragment, offset));
                size / block_bytes
            };
            let mut at = start;
            for _ in 0..blocks {
                let block = SquashfsBlock::from_word(at, metadata.u32(position)?);
                at = block.end();
                inode.blocks.push(block);
            }
        }
        (FileKind::Symlink, extended) => {
            inode.link_count = metadata.u32(position)?;
            let size = metadata.u32(position)?;
            let target = metadata.read(position, size as usize)?;
            inode.bytes = u64::from(size);
            inode.target = Some(String::from_utf8_lossy(&target).into_owned());
            if extended {
                inode.xattr = xattr(metadata.u32(position)?);
            }
        }
        (FileKind::BlockDevice | FileKind::CharacterDevice, extended) => {
            inode.link_count = metadata.u32(position)?;
            inode.device = Some(metadata.u32(position)?);
            if extended {
                inode.xattr = xattr(metadata.u32(position)?);
            }
        }
        (FileKind::Fifo | FileKind::Socket, extended) => {
            inode.link_count = metadata.u32(position)?;
            if extended {
                inode.xattr = xattr(metadata.u32(position)?);
            }
        }
    }

    Ok(inode)
}

/// A directory's entries, from its listing in the directory table.
///
/// The listing's length counts three bytes the format never stores — a directory with no
/// entries has length 3 — so the bytes to read are three fewer.
fn listing<R: Read + Seek>(
    metadata: &mut Metadata<'_, R>,
    superblock: &SquashfsSuperblock,
    block: u32,
    offset: u16,
    size: u32,
) -> Result<Vec<SquashfsEntry>, DiskError> {
    let mut position = Position {
        block: superblock.directory_table + u64::from(block),
        offset: usize::from(offset),
    };
    let length = u64::from(size.saturating_sub(3));
    let mut read = 0u64;
    let mut entries = Vec::new();

    while read < length {
        let count = metadata.u32(&mut position)?;
        let start = metadata.u32(&mut position)?;
        let base = metadata.u32(&mut position)?;
        read += 12;
        // A header covers at most 256 entries, and says one fewer than it covers.
        if count >= 256 {
            return Err(DiskError::Unknown {
                what: "directory header entry count",
                value: u64::from(count),
            });
        }
        for _ in 0..=count {
            let offset = metadata.u16(&mut position)?;
            let delta = metadata.u16(&mut position)? as i16;
            let type_id = metadata.u16(&mut position)?;
            let name_size = metadata.u16(&mut position)?;
            let name = metadata.read(&mut position, usize::from(name_size) + 1)?;
            read += 8 + u64::from(name_size) + 1;

            let (kind, _) = FileKind::from_squashfs_type(type_id).ok_or(DiskError::Unknown {
                what: "directory entry type",
                value: u64::from(type_id),
            })?;
            entries.push(SquashfsEntry {
                name: String::from_utf8_lossy(&name).into_owned(),
                inode: base.wrapping_add_signed(i32::from(delta)),
                kind,
                inode_ref: (u64::from(start) << 16) | u64::from(offset),
            });
        }
    }

    Ok(entries)
}

/// The uid or gid an inode's index names.
fn id(ids: &[u32], index: u16) -> Result<u32, DiskError> {
    ids.get(usize::from(index))
        .copied()
        .ok_or(DiskError::OutOfBounds {
            what: "id index",
            offset: u64::from(index),
            length: ids.len() as u64,
        })
}

/// An xattr index, which all ones means the inode has none.
fn xattr(index: u32) -> Option<u32> {
    (index != u32::MAX).then_some(index)
}

/// Refuses a block whose stored bytes run past the image.
fn in_image(block: &SquashfsBlock, file_bytes: u64) -> Result<(), DiskError> {
    if block.end() > file_bytes {
        return Err(DiskError::OutOfBounds {
            what: "data block",
            offset: block.begin,
            length: u64::from(block.stored_bytes),
        });
    }
    Ok(())
}

/// The superblock node.
fn push_superblock(
    builder: &mut TreeBuilder,
    superblock: &SquashfsSuperblock,
) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "modified".to_string(),
            AttributeValue::Integer(i64::from(superblock.modified)),
        ),
        (
            "block_log".to_string(),
            AttributeValue::Integer(i64::from(superblock.block_log)),
        ),
        (
            "flags".to_string(),
            AttributeValue::Text(superblock.flags.names().join(",")),
        ),
        (
            "ids".to_string(),
            AttributeValue::Integer(i64::from(superblock.id_count)),
        ),
    ];
    for (name, offset) in [
        ("inode_table", superblock.inode_table),
        ("directory_table", superblock.directory_table),
        ("fragment_table", superblock.fragment_table),
        ("id_table", superblock.id_table),
        ("export_table", superblock.export_table),
        ("xattr_table", superblock.xattr_table),
    ] {
        // A table that is absent says so by having no offset rather than all ones.
        if offset != SquashfsSuperblock::ABSENT {
            attributes.push((name.to_string(), AttributeValue::Integer(integer(offset))));
        }
    }

    Ok(builder.push_leaf(
        SquashfsNode::Superblock.node_type(),
        Span::EMPTY,
        attributes,
    )?)
}

/// One fragment node.
fn push_fragment(
    builder: &mut TreeBuilder,
    fragment: &SquashfsFragment,
) -> Result<NodeId, DiskError> {
    let mut attributes = vec![(
        "index".to_string(),
        AttributeValue::Integer(i64::from(fragment.index)),
    )];
    attributes.extend(block_attributes(&fragment.block));

    Ok(builder.push_leaf(SquashfsNode::Fragment.node_type(), Span::EMPTY, attributes)?)
}

/// Where a block is and how it is stored, as attributes.
fn block_attributes(block: &SquashfsBlock) -> Vec<(String, AttributeValue)> {
    if block.is_sparse() {
        return vec![("sparse".to_string(), AttributeValue::Flag(true))];
    }
    vec![
        (
            "begin".to_string(),
            AttributeValue::Integer(integer(block.begin)),
        ),
        (
            "end".to_string(),
            AttributeValue::Integer(integer(block.end())),
        ),
        (
            "compressed".to_string(),
            AttributeValue::Flag(block.compressed),
        ),
    ]
}

/// One inode node, with its blocks or entries as children.
fn push_inode(
    builder: &mut TreeBuilder,
    inode: &SquashfsInode,
    root: Option<u32>,
) -> Result<NodeId, DiskError> {
    let mut children = Vec::new();
    for block in &inode.blocks {
        children.push(builder.push_leaf(
            SquashfsNode::Block.node_type(),
            Span::EMPTY,
            block_attributes(block),
        )?);
    }
    for entry in &inode.entries {
        children.push(builder.push_leaf(
            SquashfsNode::Entry.node_type(),
            Span::EMPTY,
            vec![
                ("name".to_string(), AttributeValue::Text(entry.name.clone())),
                (
                    "inode".to_string(),
                    AttributeValue::Integer(i64::from(entry.inode)),
                ),
                (
                    "kind".to_string(),
                    AttributeValue::Text(entry.kind.name().to_string()),
                ),
            ],
        )?);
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
            "modified".to_string(),
            AttributeValue::Integer(i64::from(inode.modified)),
        ),
        (
            "links".to_string(),
            AttributeValue::Integer(i64::from(inode.link_count)),
        ),
        (
            "bytes".to_string(),
            AttributeValue::Integer(integer(inode.bytes)),
        ),
    ];
    if inode.extended {
        attributes.push(("extended".to_string(), AttributeValue::Flag(true)));
    }
    if root == Some(inode.number) {
        attributes.push(("root".to_string(), AttributeValue::Flag(true)));
    }
    if let Some((fragment, offset)) = inode.fragment {
        attributes.push((
            "fragment".to_string(),
            AttributeValue::Integer(i64::from(fragment)),
        ));
        attributes.push((
            "fragment_offset".to_string(),
            AttributeValue::Integer(i64::from(offset)),
        ));
    }
    if let Some(parent) = inode.parent {
        attributes.push((
            "parent".to_string(),
            AttributeValue::Integer(i64::from(parent)),
        ));
    }
    if let Some(target) = &inode.target {
        attributes.push(("target".to_string(), AttributeValue::Text(target.clone())));
    }
    if let Some(device) = inode.device {
        attributes.push((
            "device".to_string(),
            AttributeValue::Integer(i64::from(device)),
        ));
    }
    if let Some(xattr) = inode.xattr {
        attributes.push((
            "xattr".to_string(),
            AttributeValue::Integer(i64::from(xattr)),
        ));
    }

    Ok(builder.push(
        SquashfsNode::Inode.node_type(),
        Span::EMPTY,
        attributes,
        &children,
    )?)
}

/// A file offset as a tree attribute.
fn integer(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::SquashfsImage;
    use crate::{DiskError, FileKind, SquashfsCompression};
    use std::io::Cursor;
    use uast_core::{
        ArchiveEntry, AttributeValue, DialectId, FileContent, FileSystemKind, SquashfsNode, Uast,
    };

    /// One uncompressed metadata block.
    fn block(bytes: &[u8]) -> Vec<u8> {
        let mut block = (0x8000u16 | bytes.len() as u16).to_le_bytes().to_vec();
        block.extend_from_slice(bytes);
        block
    }

    fn header(type_id: u16, number: u32) -> Vec<u8> {
        let mut bytes = type_id.to_le_bytes().to_vec();
        bytes.extend_from_slice(&0o755u16.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&1_700_000_000u32.to_le_bytes());
        bytes.extend_from_slice(&number.to_le_bytes());
        bytes
    }

    /// A tiny image, laid out by hand with every table uncompressed:
    ///
    /// ```text
    /// /            inode 1, directory
    /// /hello       inode 2, a 5-byte file whose tail is in fragment 0
    /// /data        inode 3, a 5000-byte file in two 4 KiB blocks, the second stored as is
    /// /link        inode 4, a symlink to "hello"
    /// ```
    fn image() -> Vec<u8> {
        const BLOCK: u32 = 4096;
        let mut bytes = vec![0u8; 96];
        // Data: the fragment block, then data's two blocks.
        let fragment_at = bytes.len() as u64;
        bytes.extend_from_slice(b"world");
        let data_at = bytes.len() as u64;
        bytes.extend(vec![0xAA; 300]);
        bytes.extend(vec![0xBB; 904]);

        // The inode table: the files first, the root last.
        let mut inodes = Vec::new();
        let hello = inodes.len();
        inodes.extend(header(2, 2));
        inodes.extend_from_slice(&0u32.to_le_bytes()); // blocks start
        inodes.extend_from_slice(&0u32.to_le_bytes()); // fragment 0
        inodes.extend_from_slice(&0u32.to_le_bytes()); // offset in it
        inodes.extend_from_slice(&5u32.to_le_bytes()); // size
        let data = inodes.len();
        inodes.extend(header(2, 3));
        inodes.extend_from_slice(&(data_at as u32).to_le_bytes());
        inodes.extend_from_slice(&u32::MAX.to_le_bytes());
        inodes.extend_from_slice(&0u32.to_le_bytes());
        inodes.extend_from_slice(&5000u32.to_le_bytes());
        inodes.extend_from_slice(&300u32.to_le_bytes());
        inodes.extend_from_slice(&((1u32 << 24) | 904).to_le_bytes());
        let link = inodes.len();
        inodes.extend(header(3, 4));
        inodes.extend_from_slice(&1u32.to_le_bytes());
        inodes.extend_from_slice(&5u32.to_le_bytes());
        inodes.extend_from_slice(b"hello");

        // The listing: one header, three entries, sorted by name.
        let mut listing = Vec::new();
        listing.extend_from_slice(&2u32.to_le_bytes()); // three entries
        listing.extend_from_slice(&0u32.to_le_bytes()); // their inodes' block
        listing.extend_from_slice(&2u32.to_le_bytes()); // base inode number
        for (name, offset, delta, kind) in [
            ("data", data, 1i16, 2u16),
            ("hello", hello, 0, 2),
            ("link", link, 2, 3),
        ] {
            listing.extend_from_slice(&(offset as u16).to_le_bytes());
            listing.extend_from_slice(&delta.to_le_bytes());
            listing.extend_from_slice(&kind.to_le_bytes());
            listing.extend_from_slice(&(name.len() as u16 - 1).to_le_bytes());
            listing.extend_from_slice(name.as_bytes());
        }

        let root = inodes.len();
        inodes.extend(header(1, 1));
        inodes.extend_from_slice(&0u32.to_le_bytes()); // listing block
        inodes.extend_from_slice(&2u32.to_le_bytes()); // links
        inodes.extend_from_slice(&(listing.len() as u16 + 3).to_le_bytes());
        inodes.extend_from_slice(&0u16.to_le_bytes()); // listing offset
        inodes.extend_from_slice(&5u32.to_le_bytes()); // parent

        let inode_table = bytes.len() as u64;
        bytes.extend(block(&inodes));
        let directory_table = bytes.len() as u64;
        bytes.extend(block(&listing));

        // The fragment table: one entry in a metadata block, then the pointer to it.
        let mut fragment = fragment_at.to_le_bytes().to_vec();
        fragment.extend_from_slice(&((1u32 << 24) | 5).to_le_bytes());
        fragment.extend_from_slice(&0u32.to_le_bytes());
        let fragment_block = bytes.len() as u64;
        bytes.extend(block(&fragment));
        let fragment_table = bytes.len() as u64;
        bytes.extend_from_slice(&fragment_block.to_le_bytes());

        // The id table: uid 0.
        let id_block = bytes.len() as u64;
        bytes.extend(block(&0u32.to_le_bytes()));
        let id_table = bytes.len() as u64;
        bytes.extend_from_slice(&id_block.to_le_bytes());

        let used = bytes.len() as u64;
        let superblock = &mut bytes[..96];
        superblock[..4].copy_from_slice(b"hsqs");
        superblock[4..8].copy_from_slice(&4u32.to_le_bytes());
        superblock[12..16].copy_from_slice(&BLOCK.to_le_bytes());
        superblock[16..20].copy_from_slice(&1u32.to_le_bytes());
        superblock[20..22].copy_from_slice(&1u16.to_le_bytes());
        superblock[22..24].copy_from_slice(&12u16.to_le_bytes());
        superblock[24..26].copy_from_slice(&0x0B_u16.to_le_bytes());
        superblock[26..28].copy_from_slice(&1u16.to_le_bytes());
        superblock[28..30].copy_from_slice(&4u16.to_le_bytes());
        superblock[32..40].copy_from_slice(&(root as u64).to_le_bytes());
        superblock[40..48].copy_from_slice(&used.to_le_bytes());
        superblock[48..56].copy_from_slice(&id_table.to_le_bytes());
        superblock[56..64].copy_from_slice(&u64::MAX.to_le_bytes());
        superblock[64..72].copy_from_slice(&inode_table.to_le_bytes());
        superblock[72..80].copy_from_slice(&directory_table.to_le_bytes());
        superblock[80..88].copy_from_slice(&fragment_table.to_le_bytes());
        superblock[88..96].copy_from_slice(&u64::MAX.to_le_bytes());
        bytes
    }

    #[test]
    fn the_inodes_and_the_names_are_read() {
        let bytes = image();
        let image = SquashfsImage::read(Cursor::new(&bytes)).expect("an image");

        assert!(image.decoded);
        assert_eq!(image.inodes.len(), 4);
        assert_eq!(image.root, Some(1));
        let root = image.root_inode().expect("a root");
        let names: Vec<_> = root
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, vec!["data", "hello", "link"]);
        assert_eq!(root.entries[0].inode, 3);

        let hello = image.lookup("/hello").expect("hello");
        assert_eq!(hello.bytes, 5);
        assert!(hello.blocks.is_empty(), "a 5-byte file is all tail");
        assert_eq!(hello.fragment, Some((0, 0)));
        assert_eq!(image.fragments[0].block.begin, 96);

        let data = image.lookup("data").expect("data");
        assert_eq!(data.blocks.len(), 2);
        assert!(data.blocks[0].compressed);
        assert!(!data.blocks[1].compressed);
        assert_eq!(data.blocks[1].begin, data.blocks[0].end());
        assert_eq!(data.fragment, None);

        let link = image.lookup("/link").expect("link");
        assert_eq!(link.kind, FileKind::Symlink);
        assert_eq!(link.target.as_deref(), Some("hello"));
        assert_eq!(image.lookup("/missing"), None);
    }

    #[test]
    fn a_block_past_the_image_is_refused() {
        let mut bytes = image();
        bytes.truncate(bytes.len());
        let used = bytes.len() as u64;
        // Claim data's first block is far larger than the image.
        let image_ok = SquashfsImage::read(Cursor::new(&bytes)).expect("an image");
        let data = image_ok.lookup("/data").expect("data").clone();
        let word_at = bytes
            .windows(4)
            .position(|window| window == 300u32.to_le_bytes())
            .expect("the size word");
        bytes[word_at..word_at + 4].copy_from_slice(&(used as u32 * 2).to_le_bytes());
        assert!(data.blocks[0].end() <= used);
        assert!(matches!(
            SquashfsImage::read(Cursor::new(&bytes)),
            Err(DiskError::OutOfBounds { .. })
        ));
    }

    #[test]
    fn an_image_whose_compressor_is_not_decoded_still_reads_its_superblock() {
        let mut bytes = image();
        bytes[20..22].copy_from_slice(&6u16.to_le_bytes());
        // Every table here is stored as it is, so the compressor does not matter yet...
        assert!(
            SquashfsImage::read(Cursor::new(&bytes))
                .expect("an image")
                .decoded
        );

        // ...until a table is compressed: then the layout is all that can be said.
        let inode_table = u64::from_le_bytes(bytes[64..72].try_into().unwrap()) as usize;
        bytes[inode_table + 1] &= 0x7F;
        let image = SquashfsImage::read(Cursor::new(&bytes)).expect("an image");
        assert!(!image.decoded);
        assert_eq!(image.superblock.compression, SquashfsCompression::Zstd);
        assert!(image.inodes.is_empty());
        assert!(image.to_uast().is_ok());
    }

    #[test]
    fn the_image_becomes_a_tree_of_its_inodes() {
        let bytes = image();
        let image = SquashfsImage::read(Cursor::new(&bytes)).expect("an image");
        let Uast::Tree(tree) = image.to_uast().expect("a tree") else {
            panic!("expected a spine tree");
        };

        let body = tree.body().expect("a body");
        assert_eq!(tree.node(body).node_type, SquashfsNode::Image.node_type());
        assert_eq!(tree.node(body).node_type.dialect, DialectId::SQUASHFS);
        assert_eq!(
            tree.node(body).attribute("compression"),
            Some(&AttributeValue::Text("gzip".to_string()))
        );
        // The superblock, one fragment, four inodes.
        let children = &tree.node(body).children;
        assert_eq!(children.len(), 1 + 1 + 4);
        let root = children[5];
        assert_eq!(
            tree.node(root).attribute("root"),
            Some(&AttributeValue::Flag(true))
        );
        assert_eq!(tree.node(root).children.len(), 3);
        assert_eq!(
            tree.node(tree.node(root).children[1]).attribute("name"),
            Some(&AttributeValue::Text("hello".to_string()))
        );
        assert_eq!(
            tree.node(children[2]).attribute("permissions"),
            Some(&AttributeValue::Text("0755".to_string()))
        );
    }

    /// Images made by `mksquashfs`, which has to be on the machine.
    #[test]
    #[ignore = "runs mksquashfs"]
    fn generated_images_are_read() {
        if std::process::Command::new("mksquashfs")
            .arg("-version")
            .output()
            .is_err()
        {
            return;
        }
        let directory = std::env::temp_dir().join("uast-squashfs");
        let tree = directory.join("tree");
        std::fs::create_dir_all(tree.join("nested")).expect("a directory");
        let big: Vec<u8> = (0..300_000u32).map(|n| (n * 7 % 251) as u8).collect();
        std::fs::write(tree.join("big.bin"), &big).expect("a file");
        std::fs::write(tree.join("small.txt"), b"hello squash\n").expect("a file");
        std::fs::write(tree.join("nested/deep.txt"), b"deep\n").expect("a file");
        #[cfg(unix)]
        std::os::unix::fs::symlink("small.txt", tree.join("link")).ok();

        let build = |name: &str, options: &[&str]| {
            let image = directory.join(name);
            let status = std::process::Command::new("mksquashfs")
                .arg(&tree)
                .arg(&image)
                .args(["-noappend", "-quiet", "-all-root"])
                .args(options)
                .status()
                .expect("mksquashfs to run");
            assert!(status.success(), "mksquashfs {options:?}");
            image
        };

        for (image, decoded) in [
            (build("gzip.img", &["-comp", "gzip"]), true),
            (build("plain.img", &["-noI", "-noD", "-noF", "-noX"]), true),
            (build("zstd.img", &["-comp", "zstd"]), false),
        ] {
            let read =
                SquashfsImage::read(std::fs::File::open(&image).expect("an image")).expect("read");
            assert_eq!(read.decoded, decoded, "{image:?}");
            assert!(read.to_uast().is_ok());
            if !decoded {
                continue;
            }

            // Six inodes: the root, nested, three files and the link — `unsquashfs -s` agrees.
            assert_eq!(read.inodes.len(), 6, "{image:?}");
            assert_eq!(read.superblock.inode_count, 6);
            let big_file = read.lookup("/big.bin").expect("big.bin");
            assert_eq!(big_file.bytes, 300_000);
            // Without `-tailends`, a file larger than a block keeps its tail in a block of its
            // own; a file smaller than a block is all tail, and lands in a fragment.
            assert_eq!(big_file.blocks.len(), 3);
            assert_eq!(big_file.fragment, None);
            let small = read.lookup("/small.txt").expect("small.txt");
            assert!(small.blocks.is_empty());
            assert!(small.fragment.is_some());
            for block in &big_file.blocks {
                assert!(block.end() <= read.file_bytes);
            }
            assert_eq!(
                read.lookup("/nested/deep.txt").map(|inode| inode.bytes),
                Some(5)
            );
            assert_eq!(
                read.lookup("/link").and_then(|inode| inode.target.clone()),
                Some("small.txt".to_string())
            );

            assert_eq!(
                read.read_file(std::fs::File::open(&image).expect("an image"), big_file)
                    .expect("big.bin"),
                big
            );
            let archive = read
                .archive(std::fs::File::open(&image).expect("an image"))
                .expect("an archive");
            assert_eq!(
                archive.root.metadata.file_system,
                Some(FileSystemKind::Squashfs)
            );
            let names: Vec<&str> = archive.root.children.iter().map(|e| e.name()).collect();
            assert_eq!(names, ["big.bin", "link", "nested", "small.txt"]);
            let Some(ArchiveEntry::File(small)) = archive.entry("small.txt") else {
                panic!("small.txt");
            };
            assert_eq!(
                small.content,
                FileContent::Text(Uast::from_text("hello squash\n".to_string())),
                "{image:?}: a file all in a fragment"
            );
            assert_eq!(
                small.metadata.ownership.as_ref().and_then(|o| o.uid),
                Some(0)
            );
            let Some(ArchiveEntry::File(big_entry)) = archive.entry("big.bin") else {
                panic!("big.bin");
            };
            assert_eq!(big_entry.content, FileContent::Binary(big.clone()));
            let Some(ArchiveEntry::File(deep)) = archive.entry("nested/deep.txt") else {
                panic!("nested/deep.txt");
            };
            assert_eq!(deep.metadata.size, Some(5));
            assert!(matches!(archive.entry("link"), Some(ArchiveEntry::Link(_))));
        }

        // An image whose tables cannot be decoded has no files to project.
        let zstd =
            SquashfsImage::read(std::fs::File::open(directory.join("zstd.img")).expect("an image"))
                .expect("read");
        assert!(
            zstd.archive(std::fs::File::open(directory.join("zstd.img")).expect("an image"))
                .is_err()
        );

        std::fs::remove_dir_all(&directory).ok();
    }
}
