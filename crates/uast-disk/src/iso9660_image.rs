//! An ISO 9660 image, read into the parts it declares.

use std::collections::HashSet;
use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{
    Archive, ArchiveEntry, AttributeValue, Directory, EntryMetadata, FileContent, FileEntry,
    FileSystemKind, Iso9660Node, NodeId, NodeType, Span, TreeBuilder, Uast,
};

use crate::disk_source::Source;
use crate::{DiskError, Iso9660Path, Iso9660Record, Iso9660Volume};

/// The most volume descriptors an image may hold, which the format caps at 32.
const MAX_VOLUMES: u64 = 32;

/// The most entries one directory may hold, as a bound on allocation.
const MAX_DIRECTORY_ENTRIES: usize = 1 << 20;

/// The deepest directory nesting a walk follows. The format allows eight levels; Rock Ridge
/// and Joliet images go deeper, so the cap is a bound on work rather than the format's rule.
const MAX_DEPTH: usize = 64;

/// The most entries one walk may reach.
const MAX_WALK_ENTRIES: usize = 1 << 20;

/// The most bytes one file's content may be when an image is projected into an archive.
const MAX_FILE_BYTES: u64 = 16 << 20;

/// The most file bytes one archive may hold in all.
const MAX_ARCHIVE_BYTES: u64 = 256 << 20;

/// An ISO 9660 image.
///
/// The image is a set of 2048-byte sectors: the volume descriptors from sector 16
/// say what the disc is, and the root directory record in the primary descriptor
/// says where the names begin. [`Iso9660Image::read`] reads the descriptors and
/// that one directory; [`Iso9660Image::read_directory`] reads any other,
/// [`Iso9660Image::walk`] reads them all, and [`Iso9660Image::archive`] turns the
/// walk into the namespace it describes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Iso9660Image {
    /// The descriptors the image declares, primary and supplementary.
    pub volumes: Vec<Iso9660Volume>,
    /// The entries of the root directory of the primary volume.
    pub root: Vec<Iso9660Record>,
}

impl Iso9660Image {
    /// Reads the descriptors and the root directory of an image.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;
        let volumes = read_volumes(&mut source)?;
        let primary = primary_of(&volumes)?;
        let root = read_directory(&mut source, &primary, &primary.root)?;

        Ok(Self { volumes, root })
    }

    /// The primary descriptor, which names the volume and its root directory.
    pub fn primary(&self) -> Option<&Iso9660Volume> {
        self.volumes.iter().find(|volume| volume.is_primary())
    }

    /// The entries of one directory, given the record that names it.
    pub fn read_directory<R: Read + Seek>(
        reader: R,
        record: &Iso9660Record,
    ) -> Result<Vec<Iso9660Record>, DiskError> {
        let mut source = Source::open(reader)?;
        let volumes = read_volumes(&mut source)?;
        let primary = primary_of(&volumes)?;

        read_directory(&mut source, &primary, record)
    }

    /// Every entry below the root, depth first in the order the directories list them, with
    /// the directories the walk passed through.
    ///
    /// A directory record may name an extent the walk has already read — its own, its parent's,
    /// or another directory's — so each directory extent is read once: a second record naming
    /// it is listed but not entered, and a walk over an image that names a cycle ends.
    pub fn walk<R: Read + Seek>(&self, reader: R) -> Result<Vec<Iso9660Path>, DiskError> {
        let mut source = Source::open(reader)?;
        let primary = primary_of(&self.volumes)?;
        let mut visited = HashSet::from([primary.root.extent_lba]);
        let mut paths = Vec::new();
        let mut stack: Vec<(Vec<String>, Vec<Iso9660Record>)> = vec![(Vec::new(), {
            let mut root = self.root.clone();
            root.reverse();
            root
        })];

        while let Some((directory, pending)) = stack.last_mut() {
            let Some(record) = pending.pop() else {
                stack.pop();
                continue;
            };
            let directory = directory.clone();
            if paths.len() >= MAX_WALK_ENTRIES {
                return Err(DiskError::Oversized {
                    what: "walk",
                    declared: paths.len() as u64 + 1,
                    limit: MAX_WALK_ENTRIES as u64,
                });
            }
            let descend = record.is_directory
                && directory.len() < MAX_DEPTH
                && visited.insert(record.extent_lba);
            if descend {
                let mut children = read_directory(&mut source, &primary, &record)?;
                children.reverse();
                let mut below = directory.clone();
                below.push(record.name.clone());
                stack.push((below, children));
            }
            paths.push(Iso9660Path { directory, record });
        }

        Ok(paths)
    }

    /// The image as the namespace it holds: an [`Archive`] named for the volume, whose
    /// directories nest as the walk found them, sorted by name.
    ///
    /// A file whose bytes are UTF-8 text becomes a text [`Uast`]; any other file keeps its
    /// bytes. A file past 16 MiB, or a disc past 256 MiB of files, is refused rather than
    /// loaded, so a caller with a large disc walks it with [`Iso9660Image::walk`] and reads what
    /// it needs.
    ///
    /// A directory may list one name at several versions (`DATA.TXT;1`, `DATA.TXT;2`), highest
    /// first as the format orders them; the archive holds the highest, which is the one a
    /// reader of the disc sees, so every path names one entry.
    pub fn archive<R: Read + Seek>(&self, mut reader: R) -> Result<Archive, DiskError> {
        let walk = self.walk(&mut reader)?;
        let mut source = Source::open(reader)?;
        let primary = primary_of(&self.volumes)?;

        let mut archive = Archive::new(primary.volume_id.clone());
        let mut total = 0u64;
        archive.root.metadata.file_system = Some(FileSystemKind::Iso9660);
        for path in &walk {
            let mut directory = &mut archive.root;
            for name in &path.directory {
                let Some(ArchiveEntry::Directory(child)) = directory
                    .children
                    .iter_mut()
                    .find(|entry| entry.is_directory() && entry.name() == name)
                else {
                    return Err(DiskError::Missing {
                        what: "directory the walk passed through",
                    });
                };
                directory = child;
            }

            let metadata = EntryMetadata {
                file_system: Some(FileSystemKind::Iso9660),
                ..EntryMetadata::default()
            };
            let record = &path.record;
            if directory.child(&record.name).is_some() {
                continue;
            }
            let entry = if record.is_directory {
                let mut child = Directory::new(record.name.clone());
                child.metadata = metadata;
                ArchiveEntry::from(child)
            } else {
                let length = u64::from(record.data_bytes);
                if length > MAX_FILE_BYTES {
                    return Err(DiskError::Oversized {
                        what: "file",
                        declared: length,
                        limit: MAX_FILE_BYTES,
                    });
                }
                total += length;
                if total > MAX_ARCHIVE_BYTES {
                    return Err(DiskError::Oversized {
                        what: "archive",
                        declared: total,
                        limit: MAX_ARCHIVE_BYTES,
                    });
                }
                let mut bytes =
                    vec![0u8; usize::try_from(length).map_err(|_| DiskError::Truncated)?];
                let offset = u64::from(record.extent_lba) * u64::from(primary.logical_block_size);
                source.read_at(offset, &mut bytes)?;
                ArchiveEntry::from(FileEntry {
                    name: record.name.clone(),
                    metadata: EntryMetadata {
                        size: Some(length),
                        ..metadata
                    },
                    content: content_of(bytes),
                })
            };
            directory.children.push(entry);
        }
        sort(&mut archive.root);

        Ok(archive)
    }

    /// The image as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut children = Vec::with_capacity(self.volumes.len() + self.root.len());
        for volume in &self.volumes {
            children.push(push_volume(&mut builder, volume)?);
        }
        for record in &self.root {
            children.push(push_record(&mut builder, record)?);
        }

        let image = builder.push(
            Iso9660Node::Image.node_type(),
            Span::EMPTY,
            vec![
                (
                    "volumes".to_string(),
                    AttributeValue::Integer(self.volumes.len() as i64),
                ),
                (
                    "root_entries".to_string(),
                    AttributeValue::Integer(self.root.len() as i64),
                ),
            ],
            &children,
        )?;
        let root: NodeId = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[image])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(DiskError::Tree)
    }
}

/// A file's bytes as text when they are text, and as bytes otherwise.
fn content_of(bytes: Vec<u8>) -> FileContent {
    if bytes.contains(&0) {
        return FileContent::Binary(bytes);
    }
    match String::from_utf8(bytes) {
        Ok(text) => FileContent::Text(Uast::from_text(text)),
        Err(error) => FileContent::Binary(error.into_bytes()),
    }
}

/// Puts every directory's children in name order, all the way down.
fn sort(directory: &mut Directory) {
    directory
        .children
        .sort_by(|left, right| left.name().cmp(right.name()));
    for child in &mut directory.children {
        if let ArchiveEntry::Directory(child) = child {
            sort(child);
        }
    }
}

/// The primary descriptor, which every image has exactly one of.
fn primary_of(volumes: &[Iso9660Volume]) -> Result<Iso9660Volume, DiskError> {
    volumes
        .iter()
        .find(|volume| volume.is_primary())
        .cloned()
        .ok_or(DiskError::Missing {
            what: "primary volume descriptor",
        })
}

/// Every descriptor the image declares, up to the terminator.
fn read_volumes<R: Read + Seek>(source: &mut Source<R>) -> Result<Vec<Iso9660Volume>, DiskError> {
    let mut volumes = Vec::new();
    for index in 0..MAX_VOLUMES {
        let offset =
            (Iso9660Volume::FIRST_DESCRIPTOR_LBA + index) * Iso9660Volume::DESCRIPTOR_BYTES as u64;
        let descriptor = source.bytes_at(
            offset,
            Iso9660Volume::DESCRIPTOR_BYTES as u64,
            "volume descriptor",
        )?;

        if &descriptor[1..6] != Iso9660Volume::IDENTIFIER {
            return Err(DiskError::BadMagic {
                expected: "CD001",
                found: [descriptor[1], descriptor[2], descriptor[3], descriptor[4]],
            });
        }
        // A terminator ends the set; a boot record or a partition descriptor says
        // nothing about the volume and is not one.
        match descriptor[0] {
            0 => break,
            1 | 2 => volumes.push(volume_of(&descriptor)?),
            _ => continue,
        }
    }

    Ok(volumes)
}

/// One descriptor's fields, with every redundant pair checked.
fn volume_of(descriptor: &[u8]) -> Result<Iso9660Volume, DiskError> {
    // Identifiers are padded to a fixed width, with spaces in the images tools
    // write and with zeroes in some others; neither padding is part of the name.
    let text = |range: std::ops::Range<usize>| {
        String::from_utf8_lossy(&descriptor[range])
            .trim_end_matches([' ', '\0'])
            .to_string()
    };

    Ok(Iso9660Volume {
        descriptor_type: descriptor[0],
        system_id: text(8..40),
        volume_id: text(40..72),
        volume_space_size: both_ends_u32(&descriptor[80..88], "volume space size")?,
        logical_block_size: both_ends_u16(&descriptor[128..132], "logical block size")?,
        path_table_size: both_ends_u32(&descriptor[132..140], "path table size")?,
        root: record_of(&descriptor[156..190])?,
    })
}

/// The entries of the directory a record names.
fn read_directory<R: Read + Seek>(
    source: &mut Source<R>,
    volume: &Iso9660Volume,
    directory: &Iso9660Record,
) -> Result<Vec<Iso9660Record>, DiskError> {
    let offset = u64::from(directory.extent_lba) * u64::from(volume.logical_block_size);
    let bytes = source.bytes_at(offset, u64::from(directory.data_bytes), "directory")?;

    let mut records = Vec::new();
    let mut position = 0usize;
    while position < bytes.len() && records.len() < MAX_DIRECTORY_ENTRIES {
        let length = bytes[position] as usize;
        // A zero length is padding to the end of the sector, not an entry.
        if length == 0 {
            let sector = volume.logical_block_size as usize;
            position = (position / sector + 1) * sector;
            continue;
        }
        if position + length > bytes.len() || length < 34 {
            return Err(DiskError::Truncated);
        }

        let record = record_of(&bytes[position..position + length])?;
        // The first two records of every directory name the directory itself and
        // its parent, which are the walk rather than its contents.
        if record.name != "\u{0}" && record.name != "\u{1}" {
            records.push(record);
        }
        position += length;
    }

    Ok(records)
}

/// One record, with its redundant pair checked.
fn record_of(record: &[u8]) -> Result<Iso9660Record, DiskError> {
    if record.len() < 34 {
        return Err(DiskError::Truncated);
    }

    let name_length = record[32] as usize;
    if 33 + name_length > record.len() {
        return Err(DiskError::Truncated);
    }
    let is_directory = record[25] & 0x02 != 0;
    // The self and parent entries are named by one control character, which is the
    // walk and not a name; everything else is a name with a version suffix.
    let name = if name_length == 1 && record[33] < 2 {
        char::from(record[33]).to_string()
    } else {
        Iso9660Record::name_of(&String::from_utf8_lossy(&record[33..33 + name_length]))
    };

    Ok(Iso9660Record {
        name,
        extent_lba: both_ends_u32(&record[2..10], "extent location")?,
        data_bytes: both_ends_u32(&record[10..18], "data length")?,
        is_directory,
    })
}

/// A number the format writes twice: little-endian, then big-endian.
fn both_ends_u32(bytes: &[u8], what: &'static str) -> Result<u32, DiskError> {
    let little = u32::from_le_bytes(bytes[..4].try_into().unwrap());
    let big = u32::from_be_bytes(bytes[4..8].try_into().unwrap());
    if little != big {
        return Err(DiskError::Disagreement {
            what,
            first: u64::from(little),
            second: u64::from(big),
        });
    }
    Ok(little)
}

/// The 16-bit form of the same redundancy.
fn both_ends_u16(bytes: &[u8], what: &'static str) -> Result<u16, DiskError> {
    let little = u16::from_le_bytes(bytes[..2].try_into().unwrap());
    let big = u16::from_be_bytes(bytes[2..4].try_into().unwrap());
    if little != big {
        return Err(DiskError::Disagreement {
            what,
            first: u64::from(little),
            second: u64::from(big),
        });
    }
    Ok(little)
}

fn push_volume(builder: &mut TreeBuilder, volume: &Iso9660Volume) -> Result<NodeId, DiskError> {
    Ok(builder.push_leaf(
        Iso9660Node::Volume.node_type(),
        Span::EMPTY,
        vec![
            (
                "descriptor".to_string(),
                AttributeValue::Text(if volume.is_primary() {
                    "primary".to_string()
                } else {
                    "supplementary".to_string()
                }),
            ),
            (
                "volume_id".to_string(),
                AttributeValue::Text(volume.volume_id.clone()),
            ),
            (
                "system_id".to_string(),
                AttributeValue::Text(volume.system_id.clone()),
            ),
            (
                "sectors".to_string(),
                AttributeValue::Integer(i64::from(volume.volume_space_size)),
            ),
            (
                "block_bytes".to_string(),
                AttributeValue::Integer(i64::from(volume.logical_block_size)),
            ),
            (
                "path_table_bytes".to_string(),
                AttributeValue::Integer(i64::from(volume.path_table_size)),
            ),
        ],
    )?)
}

fn push_record(builder: &mut TreeBuilder, record: &Iso9660Record) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "name".to_string(),
            AttributeValue::Text(record.name.clone()),
        ),
        (
            "extent_lba".to_string(),
            AttributeValue::Integer(i64::from(record.extent_lba)),
        ),
        (
            "bytes".to_string(),
            AttributeValue::Integer(i64::from(record.data_bytes)),
        ),
    ];
    if record.is_directory {
        attributes.push(("directory".to_string(), AttributeValue::Flag(true)));
    }

    Ok(builder.push_leaf(Iso9660Node::Entry.node_type(), Span::EMPTY, attributes)?)
}

#[cfg(test)]
mod tests {
    use super::Iso9660Image;
    use crate::DiskError;
    use std::io::Cursor;
    use uast_core::{
        ArchiveEntry, AttributeValue, DialectId, FileContent, FileSystemKind, Iso9660Node,
        LanguageBearing, Uast,
    };

    const SECTOR: usize = 2048;

    /// A number the format writes twice: little-endian, then big-endian.
    fn both_ends_u32(out: &mut [u8], value: u32) {
        out[..4].copy_from_slice(&value.to_le_bytes());
        out[4..8].copy_from_slice(&value.to_be_bytes());
    }

    fn both_ends_u16(out: &mut [u8], value: u16) {
        out[..2].copy_from_slice(&value.to_le_bytes());
        out[2..4].copy_from_slice(&value.to_be_bytes());
    }

    /// One directory record naming `name` at `lba`.
    fn record(name: &str, lba: u32, bytes: u32, is_directory: bool) -> Vec<u8> {
        // A record is padded to an even length, which is why the root record of a
        // volume descriptor is exactly 34 bytes.
        let mut length = 33 + name.len();
        if length % 2 == 1 {
            length += 1;
        }
        let mut record = vec![0u8; length];
        record[0] = record.len() as u8;
        both_ends_u32(&mut record[2..10], lba);
        both_ends_u32(&mut record[10..18], bytes);
        if is_directory {
            record[25] = 0x02;
        }
        record[32] = name.len() as u8;
        record[33..33 + name.len()].copy_from_slice(name.as_bytes());
        record
    }

    /// An image of 24 sectors: a primary descriptor at 16, a terminator at 17, and
    /// a root directory at 20 holding one file.
    fn image() -> Vec<u8> {
        let mut bytes = vec![0u8; SECTOR * 24];

        let descriptor = &mut bytes[SECTOR * 16..SECTOR * 17];
        descriptor[0] = 1;
        descriptor[1..6].copy_from_slice(b"CD001");
        descriptor[6] = 1;
        descriptor[8..13].copy_from_slice(b"LINUX");
        descriptor[40..52].copy_from_slice(b"PROBE_VOLUME");
        both_ends_u32(&mut descriptor[80..88], 24); // sectors
        both_ends_u16(&mut descriptor[128..132], SECTOR as u16); // block size
        both_ends_u32(&mut descriptor[132..140], 10); // path table size
        descriptor[156..190].copy_from_slice(&record("\u{0}", 20, SECTOR as u32, true));

        let terminator = &mut bytes[SECTOR * 17..SECTOR * 18];
        terminator[0] = 0;
        terminator[1..6].copy_from_slice(b"CD001");
        terminator[6] = 1;

        // The root directory: itself, its parent, then one file.
        let mut directory = Vec::new();
        directory.extend(record("\u{0}", 20, SECTOR as u32, true));
        directory.extend(record("\u{1}", 20, SECTOR as u32, true));
        directory.extend(record("README.TXT;1", 21, 11, false));
        bytes[SECTOR * 20..SECTOR * 20 + directory.len()].copy_from_slice(&directory);

        bytes
    }

    #[test]
    fn an_image_is_read_into_its_volume_and_its_names() {
        let bytes = image();
        let image = Iso9660Image::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.volumes.len(), 1);
        let primary = image.primary().expect("a primary descriptor");
        assert!(primary.is_primary());
        assert_eq!(primary.volume_id, "PROBE_VOLUME");
        assert_eq!(primary.system_id, "LINUX");
        assert_eq!(primary.volume_space_size, 24);
        assert_eq!(primary.logical_block_size, SECTOR as u16);
        assert_eq!(primary.bytes(), (SECTOR * 24) as u64);
        assert!(primary.root.is_directory);
        assert_eq!(primary.root.extent_lba, 20);

        // The directory's own two entries are the walk, not its contents.
        assert_eq!(image.root.len(), 1);
        assert_eq!(image.root[0].name, "README.TXT");
        assert_eq!(image.root[0].extent_lba, 21);
        assert!(!image.root[0].is_directory);
    }

    #[test]
    fn a_redundant_pair_that_disagrees_is_refused() {
        // The format writes every number twice, and the two copies must agree.
        let mut bytes = image();
        bytes[SECTOR * 16 + 84] ^= 0xFF; // the big-endian copy of the sector count

        assert!(matches!(
            Iso9660Image::read(Cursor::new(&bytes)),
            Err(DiskError::Disagreement { what, .. }) if what == "volume space size"
        ));
    }

    #[test]
    fn an_image_without_a_descriptor_is_refused() {
        let bytes = vec![0u8; SECTOR * 24];

        assert!(matches!(
            Iso9660Image::read(Cursor::new(&bytes)),
            Err(DiskError::BadMagic { .. })
        ));
    }

    #[test]
    fn the_image_becomes_a_tree_of_its_volume_and_its_entries() {
        let bytes = image();
        let image = Iso9660Image::read(Cursor::new(&bytes)).expect("an image");
        let Uast::Tree(tree) = image.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        assert_eq!(tree.grammar().expect("a grammar"), Some(DialectId::ISO9660));
        let root = tree.body().expect("a root has one body");
        assert_eq!(tree.node(root).node_type, Iso9660Node::Image.node_type());
        // The volume descriptor and the one entry.
        assert_eq!(tree.node(root).children.len(), 2);

        let volume = tree.node(root).children[0];
        assert_eq!(tree.node(volume).node_type, Iso9660Node::Volume.node_type());
        assert_eq!(
            tree.node(volume).attribute("volume_id"),
            Some(&AttributeValue::Text("PROBE_VOLUME".to_string()))
        );

        let entry = tree.node(root).children[1];
        assert_eq!(tree.node(entry).node_type, Iso9660Node::Entry.node_type());
        assert_eq!(
            tree.node(entry).attribute("name"),
            Some(&AttributeValue::Text("README.TXT".to_string()))
        );
    }

    /// The disc images on this machine.
    /// The image with a tree below its root: `DOCS` holds `DEEP` and two records that name
    /// extents already walked (its own and the root's), and `ALIAS` names `DOCS`'s extent again.
    fn nested() -> Vec<u8> {
        let mut bytes = image();
        bytes.resize(SECTOR * 30, 0);
        let sector = |n: usize| SECTOR * n;
        let mut write = |at: usize, records: &[Vec<u8>]| {
            let directory: Vec<u8> = records.concat();
            bytes[at..at + directory.len()].copy_from_slice(&directory);
        };
        let size = SECTOR as u32;
        write(
            sector(20),
            &[
                record("\u{0}", 20, size, true),
                record("\u{1}", 20, size, true),
                record("ALIAS", 22, size, true),
                record("BIN.DAT;1", 25, 4, false),
                record("DOCS", 22, size, true),
                record("README.TXT;2", 21, 11, false),
                record("README.TXT;1", 26, 3, false),
            ],
        );
        write(
            sector(22),
            &[
                record("\u{0}", 22, size, true),
                record("\u{1}", 20, size, true),
                record("DEEP", 23, size, true),
                record("LOOP", 22, size, true),
                record("UP", 20, size, true),
            ],
        );
        write(
            sector(23),
            &[
                record("\u{0}", 23, size, true),
                record("\u{1}", 22, size, true),
                record("LEAF.TXT;1", 24, 4, false),
            ],
        );
        bytes[sector(21)..sector(21) + 11].copy_from_slice(b"hello world");
        bytes[sector(24)..sector(24) + 4].copy_from_slice(b"leaf");
        bytes[sector(25)..sector(25) + 4].copy_from_slice(&[0, 1, 2, 3]);
        bytes
    }

    #[test]
    fn a_walk_reaches_the_leaf_and_reads_each_directory_once() {
        let bytes = nested();
        let image = Iso9660Image::read(Cursor::new(&bytes)).expect("an image");
        let walk = image.walk(Cursor::new(&bytes)).expect("a walk");

        let paths: Vec<String> = walk.iter().map(super::Iso9660Path::path).collect();
        assert_eq!(
            paths,
            [
                "ALIAS",
                "ALIAS/DEEP",
                "ALIAS/DEEP/LEAF.TXT",
                "ALIAS/LOOP",
                "ALIAS/UP",
                "BIN.DAT",
                "DOCS",
                "README.TXT",
                "README.TXT",
            ]
        );
    }

    #[test]
    fn an_image_projects_into_an_archive_of_its_files() {
        let bytes = nested();
        let image = Iso9660Image::read(Cursor::new(&bytes)).expect("an image");
        let archive = image.archive(Cursor::new(&bytes)).expect("an archive");

        assert_eq!(archive.name, "PROBE_VOLUME");
        let names: Vec<&str> = archive
            .root
            .children
            .iter()
            .map(ArchiveEntry::name)
            .collect();
        assert_eq!(names, ["ALIAS", "BIN.DAT", "DOCS", "README.TXT"]);
        // Two versions of one name: the archive holds the highest, which the disc lists first.
        assert!(matches!(
            archive.entry("README.TXT"),
            Some(ArchiveEntry::File(readme)) if readme.metadata.size == Some(11)
        ));

        let Some(ArchiveEntry::File(leaf)) = archive.entry("ALIAS/DEEP/LEAF.TXT") else {
            panic!("the leaf is a file");
        };
        assert_eq!(leaf.metadata.size, Some(4));
        assert_eq!(leaf.metadata.file_system, Some(FileSystemKind::Iso9660));
        assert!(matches!(
            &leaf.content,
            FileContent::Text(Uast::Document(_))
        ));

        let Some(ArchiveEntry::File(binary)) = archive.entry("BIN.DAT") else {
            panic!("a binary file");
        };
        assert_eq!(binary.content, FileContent::Binary(vec![0, 1, 2, 3]));
        assert!(matches!(
            archive.entry("DOCS"),
            Some(ArchiveEntry::Directory(docs)) if docs.children.is_empty()
        ));
    }

    #[test]
    #[ignore = "reads the disc images on this machine"]
    fn a_real_image_is_read() {
        let paths = [
            "/home/tserica/Downloads/cachyos-desktop-linux-260809.iso",
            "/usr/lib/memtest86+/memtest86+x64.iso",
        ];

        let mut checked = 0;
        for path in paths {
            let Ok(handle) = std::fs::File::open(path) else {
                continue;
            };
            let image = Iso9660Image::read(handle).expect("an image");

            let primary = image.primary().expect("a primary descriptor");
            assert_eq!(primary.logical_block_size, 2048, "{path}");
            assert!(primary.volume_space_size > 0);
            // A real disc names a volume and has something at its root.
            assert!(!primary.volume_id.is_empty(), "{path}");
            assert!(!image.root.is_empty(), "{path}");

            if path.contains("cachyos") {
                assert_eq!(primary.volume_id, "COS_202608");
            }
            if path.contains("memtest") {
                assert_eq!(primary.volume_id, "MT86PLUS_64");
            }
            checked += 1;
        }

        assert!(checked > 0, "no disc image was readable");
    }
}
