//! A FAT12, FAT16, or FAT32 volume, read from its boot sector down through its directories.

use std::collections::HashSet;
use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{
    Archive, ArchiveEntry, AttributeValue, Directory, EntryMetadata, FatNode, FileEntry,
    FileSystemKind, NodeId, NodeType, Span, TreeBuilder, Uast,
};

use crate::disk_archive::{MAX_DEPTH, charge, content_of, count, sort};
use crate::disk_source::Source;
use crate::fat_table::FatTable;
use crate::fat_walk::{FatWalk, MAX_DIRECTORY_BYTES};
use crate::{DiskError, FatBootSector, FatEntry, FatKind};

/// The most bytes one read of a file may be.
const MAX_READ_BYTES: u64 = 16 << 20;

/// A FAT volume: its boot sector, its allocation table, and the directory tree the root reaches.
///
/// A file's data is a chain through the allocation table, so each entry keeps its chain as
/// runs of consecutive clusters, with a verdict on whether the chain ends where the entry's
/// length says it should. The kind is computed from the cluster count, as the format defines,
/// and the boot sector's type string is kept beside it as a claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FatVolume {
    pub boot: FatBootSector,
    pub kind: FatKind,
    /// How many data clusters the volume has.
    pub clusters: u64,
    /// How many of them the allocation table marks free.
    pub free_clusters: u64,
    /// Whether the type string names this kind; `None` when the boot sector writes none.
    pub fs_type_ok: Option<bool>,
    /// Whether every copy of the allocation table says the same thing; `None` with one copy, or
    /// when FAT32 has turned mirroring off and the copies are not meant to agree.
    pub fats_agree: Option<bool>,
    /// Whether the root directory's chain ends where it should; a fixed FAT12 or FAT16 root has
    /// no chain and is always whole.
    pub root_chain_ok: bool,
    /// The label the root directory's volume-label entry carries, when it has one.
    pub label: Option<String>,
    /// The root directory's entries, each holding its own children.
    pub root: Vec<FatEntry>,
}

impl FatVolume {
    /// Reads a volume's boot sector, allocation table, and every directory the root reaches.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;
        let boot = FatBootSector::parse(&source.bytes_at(0, 512, "boot sector")?)?;
        let clusters = boot.clusters();
        let kind = FatKind::of_clusters(clusters);
        if (kind == FatKind::Fat32) != boot.fat32_layout {
            return Err(DiskError::Disagreement {
                what: "cluster count and FAT32 layout",
                first: clusters,
                second: u64::from(boot.fat32_layout),
            });
        }

        let table = FatTable::read(&mut source, &boot, kind, clusters)?;
        let fats_agree = if boot.fat_count > 1 && boot.active_fat.is_none() {
            let mut agree = true;
            for copy in 1..u64::from(boot.fat_count) {
                // The table was read from the first copy, since mirroring is on.
                let mut other = vec![0u8; table.bytes.len()];
                source.read_at(boot.fat_offset() + copy * boot.fat_bytes(), &mut other)?;
                agree &= other == table.bytes;
            }
            Some(agree)
        } else {
            None
        };
        let free_clusters = (2..clusters + 2)
            .filter(|cluster| table.next(*cluster) == 0)
            .count() as u64;

        let fs_type_ok = (!boot.fs_type.is_empty())
            .then(|| boot.fs_type == kind.label() || boot.fs_type == "FAT");

        let mut walk = FatWalk {
            source: &mut source,
            boot: &boot,
            table: &table,
            visited: HashSet::new(),
            entries: 0,
        };
        let (root_bytes, root_cluster, root_chain_ok) = if kind == FatKind::Fat32 {
            let (runs, ok) = walk.chain(boot.root_cluster, None);
            if runs.is_empty() {
                return Err(DiskError::OutOfBounds {
                    what: "root directory cluster",
                    offset: u64::from(boot.root_cluster),
                    length: 1,
                });
            }
            (
                walk.read_runs(&runs, MAX_DIRECTORY_BYTES)?,
                boot.root_cluster,
                ok,
            )
        } else {
            let length = u64::from(boot.root_entries) * 32;
            (walk.read_span(boot.root_offset(), length)?, 0, true)
        };
        walk.visited.insert(root_cluster);
        let (root, label) = walk.directory(&root_bytes, 0)?;

        Ok(Self {
            boot,
            kind,
            clusters,
            free_clusters,
            fs_type_ok,
            fats_agree,
            root_chain_ok,
            label,
            root,
        })
    }

    /// The entry a path names, matching each step against the short name, or the long name
    /// whose checksum still matches, without regard to case, as the format does.
    pub fn lookup(&self, path: &str) -> Option<&FatEntry> {
        let mut entries = &self.root;
        let mut found = None;
        for name in path.split('/').filter(|name| !name.is_empty()) {
            let entry = entries.iter().find(|entry| {
                entry.short_name.eq_ignore_ascii_case(name)
                    || entry.name().to_lowercase() == name.to_lowercase()
            })?;
            entries = &entry.children;
            found = Some(entry);
        }
        found
    }

    /// `length` bytes of a file from `offset`, as the file reads, stopping at its end.
    pub fn read_file<R: Read + Seek>(
        &self,
        reader: R,
        entry: &FatEntry,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, DiskError> {
        if length > MAX_READ_BYTES {
            return Err(DiskError::Oversized {
                what: "file read",
                declared: length,
                limit: MAX_READ_BYTES,
            });
        }
        let mut source = Source::open(reader)?;
        let end = (offset.saturating_add(length)).min(u64::from(entry.bytes));
        let mut data = Vec::new();
        let mut logical = 0u64;
        for run in &entry.runs {
            let run_bytes = run.end - run.begin;
            let (from, to) = (offset.max(logical), end.min(logical + run_bytes));
            if from < to {
                let mut piece = vec![0u8; usize::try_from(to - from).unwrap_or(0)];
                source.read_at(run.begin + (from - logical), &mut piece)?;
                data.extend_from_slice(&piece);
            }
            logical += run_bytes;
        }
        if (data.len() as u64) < end.saturating_sub(offset) {
            return Err(DiskError::Missing {
                what: "cluster the file's length reaches",
            });
        }
        Ok(data)
    }

    /// The volume as the namespace it holds: an [`Archive`] named for the volume's label, whose
    /// directories nest as the root reaches them, sorted by name.
    ///
    /// An entry is named as a reader sees it ([`FatEntry::name`]). A file whose bytes are UTF-8
    /// text becomes a text [`Uast`]; any other file keeps its bytes. A file past 16 MiB, or a
    /// volume past 256 MiB of files, is refused rather than loaded; a caller with a large volume
    /// reads what it needs with [`FatVolume::read_file`]. FAT records no owner or Unix
    /// permissions, and its times carry no zone, so an entry's metadata is its size and the
    /// filesystem it came from.
    pub fn archive<R: Read + Seek>(&self, mut reader: R) -> Result<Archive, DiskError> {
        let mut archive = Archive::new(self.label.clone().unwrap_or_default());
        archive.root.metadata.file_system = Some(FileSystemKind::Fat);
        let mut budget = (0u64, 0usize);
        self.fill(&mut reader, &self.root, &mut archive.root, 0, &mut budget)?;
        sort(&mut archive.root);
        Ok(archive)
    }

    /// Adds `entries` to `directory`, descending at most [`MAX_DEPTH`] levels. `budget` is the
    /// file bytes and entries loaded so far.
    fn fill<R: Read + Seek>(
        &self,
        reader: &mut R,
        entries: &[FatEntry],
        directory: &mut Directory,
        depth: usize,
        budget: &mut (u64, usize),
    ) -> Result<(), DiskError> {
        let mut seen = HashSet::new();
        for entry in entries {
            let name = entry.name().to_string();
            if !seen.insert(name.clone()) {
                continue;
            }
            count(&mut budget.1)?;
            let mut metadata = EntryMetadata {
                file_system: Some(FileSystemKind::Fat),
                ..EntryMetadata::default()
            };
            let child = if entry.is_directory() {
                let mut child = Directory::new(name);
                child.metadata = metadata;
                if depth < MAX_DEPTH {
                    self.fill(reader, &entry.children, &mut child, depth + 1, budget)?;
                }
                ArchiveEntry::from(child)
            } else {
                let length = u64::from(entry.bytes);
                charge(&mut budget.0, length)?;
                let bytes = self.read_file(&mut *reader, entry, 0, length)?;
                metadata.size = Some(length);
                ArchiveEntry::from(FileEntry {
                    name,
                    metadata,
                    content: content_of(bytes),
                })
            };
            directory.children.push(child);
        }
        Ok(())
    }

    /// The volume as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut children = vec![push_boot(&mut builder, &self.boot)?];
        for entry in &self.root {
            children.push(push_entry(&mut builder, entry)?);
        }

        let mut attributes = vec![
            text("kind", self.kind.name()),
            int("cluster_bytes", self.boot.cluster_bytes()),
            int("clusters", self.clusters),
            int("free_clusters", self.free_clusters),
            text("serial", &format!("{:08x}", self.boot.serial)),
        ];
        if let Some(label) = &self.label {
            attributes.push(text("label", label));
        }
        if let Some(ok) = self.fs_type_ok {
            attributes.push(("fs_type_ok".to_string(), AttributeValue::Flag(ok)));
        }
        attributes.push((
            "root_chain_ok".to_string(),
            AttributeValue::Flag(self.root_chain_ok),
        ));
        if let Some(agree) = self.fats_agree {
            attributes.push(("fats_agree".to_string(), AttributeValue::Flag(agree)));
        }

        let volume = builder.push(
            FatNode::Volume.node_type(),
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

fn text(name: &str, value: &str) -> (String, AttributeValue) {
    (name.to_string(), AttributeValue::Text(value.to_string()))
}

fn int(name: &str, value: u64) -> (String, AttributeValue) {
    (
        name.to_string(),
        AttributeValue::Integer(i64::try_from(value).unwrap_or(i64::MAX)),
    )
}

fn push_boot(builder: &mut TreeBuilder, boot: &FatBootSector) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        text("oem", &boot.oem),
        int("bytes_per_sector", u64::from(boot.bytes_per_sector)),
        int("sectors_per_cluster", u64::from(boot.sectors_per_cluster)),
        int("reserved_sectors", u64::from(boot.reserved_sectors)),
        int("fat_count", u64::from(boot.fat_count)),
        int("fat_sectors", u64::from(boot.fat_sectors)),
        int("root_entries", u64::from(boot.root_entries)),
        int("total_sectors", u64::from(boot.total_sectors)),
        int("media", u64::from(boot.media)),
    ];
    if boot.fat32_layout {
        attributes.push(int("root_cluster", u64::from(boot.root_cluster)));
        attributes.push(int("fs_info_sector", u64::from(boot.fs_info_sector)));
        if let Some(active) = boot.active_fat {
            attributes.push(int("active_fat", u64::from(active)));
        }
    }
    if !boot.volume_label.is_empty() {
        attributes.push(text("volume_label", &boot.volume_label));
    }
    if !boot.fs_type.is_empty() {
        attributes.push(text("fs_type", &boot.fs_type));
    }
    Ok(builder.push_leaf(FatNode::BootSector.node_type(), Span::EMPTY, attributes)?)
}

fn push_entry(builder: &mut TreeBuilder, entry: &FatEntry) -> Result<NodeId, DiskError> {
    let mut children = Vec::new();
    for run in &entry.runs {
        children.push(builder.push_leaf(
            FatNode::Run.node_type(),
            Span::EMPTY,
            vec![
                int("cluster", u64::from(run.cluster)),
                int("clusters", u64::from(run.clusters)),
                int("begin", run.begin),
                int("end", run.end),
            ],
        )?);
    }
    for child in &entry.children {
        children.push(push_entry(builder, child)?);
    }

    let mut attributes = vec![text("short_name", &entry.short_name)];
    if let Some(long) = &entry.long_name {
        attributes.push(text("long_name", long));
    }
    if let Some(ok) = entry.long_name_ok {
        attributes.push(("long_name_ok".to_string(), AttributeValue::Flag(ok)));
    }
    attributes.extend([
        text("attributes", &entry.attributes.names().join(",")),
        int("first_cluster", u64::from(entry.first_cluster)),
        int("bytes", u64::from(entry.bytes)),
        text(
            "modified",
            &timestamp(entry.modified_date, entry.modified_time),
        ),
        ("chain_ok".to_string(), AttributeValue::Flag(entry.chain_ok)),
    ]);

    Ok(builder.push(
        FatNode::Entry.node_type(),
        Span::EMPTY,
        attributes,
        &children,
    )?)
}

/// A FAT date and time word pair as `YYYY-MM-DD HH:MM:SS`, in the volume's local time.
fn timestamp(date: u16, time: u16) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        1980 + (date >> 9),
        (date >> 5) & 0x0F,
        date & 0x1F,
        time >> 11,
        (time >> 5) & 0x3F,
        (time & 0x1F) * 2
    )
}

#[cfg(test)]
mod tests {
    use super::{FatVolume, timestamp};
    use crate::fat_long_name::checksum;
    use crate::{DiskError, FatKind};
    use std::io::Cursor;
    use std::path::{Path, PathBuf};
    use uast_core::{
        ArchiveEntry, AttributeValue, DialectId, FatNode, FileContent, FileSystemKind, Uast,
    };

    const SECTOR: usize = 512;

    /// A FAT12 volume of 64 sectors built by hand: one reserved sector, two one-sector tables,
    /// a one-sector root directory, and one sector per cluster from sector 4.
    ///
    /// The root holds a label, `Hello World.txt` (two clusters, fragmented: 2 then 5), and the
    /// directory `SUB` (cluster 3) holding `a.txt` (cluster 4).
    fn volume() -> Vec<u8> {
        let mut bytes = vec![0u8; 64 * SECTOR];
        let boot = &mut bytes[0..SECTOR];
        boot[0..3].copy_from_slice(&[0xEB, 0x3C, 0x90]);
        boot[3..11].copy_from_slice(b"UASTTEST");
        boot[11..13].copy_from_slice(&512u16.to_le_bytes());
        boot[13] = 1;
        boot[14..16].copy_from_slice(&1u16.to_le_bytes());
        boot[16] = 2;
        boot[17..19].copy_from_slice(&16u16.to_le_bytes());
        boot[19..21].copy_from_slice(&64u16.to_le_bytes());
        boot[21] = 0xF8;
        boot[22..24].copy_from_slice(&1u16.to_le_bytes());
        boot[38] = 0x29;
        boot[39..43].copy_from_slice(&0x1234_ABCDu32.to_le_bytes());
        boot[43..54].copy_from_slice(b"UAST BOOT  ");
        boot[54..62].copy_from_slice(b"FAT12   ");
        boot[510..512].copy_from_slice(&[0x55, 0xAA]);

        // Twelve-bit entries: 0 and 1 reserved, 2 -> 5, 3 end, 4 end, 5 end.
        let mut fat = [0u8; SECTOR];
        let entries: [u16; 6] = [0xFF8, 0xFFF, 5, 0xFFF, 0xFFF, 0xFFF];
        for (cluster, value) in entries.iter().enumerate() {
            set12(&mut fat, cluster, *value);
        }
        bytes[SECTOR..2 * SECTOR].copy_from_slice(&fat);
        bytes[2 * SECTOR..3 * SECTOR].copy_from_slice(&fat);

        let short = *b"HELLOW~1TXT";
        let mut root = Vec::new();
        root.extend(short_entry(b"UAST VOL   ", 0x08, 0, 0));
        root.extend(long_entry(0x42, "xt", checksum(&short)));
        root.extend(long_entry(0x01, "Hello World.t", checksum(&short)));
        root.extend(short_entry(&short, 0x20, 2, 700));
        root.extend(short_entry(b"SUB        ", 0x10, 3, 0));
        bytes[3 * SECTOR..3 * SECTOR + root.len()].copy_from_slice(&root);

        let cluster = |n: usize| (4 + n - 2) * SECTOR;
        let mut sub = Vec::new();
        sub.extend(short_entry(b".          ", 0x10, 3, 0));
        sub.extend(short_entry(b"..         ", 0x10, 0, 0));
        let mut lower = short_entry(b"A       TXT", 0x20, 4, 3);
        lower[12] = 0x18;
        sub.extend(lower);
        bytes[cluster(3)..cluster(3) + sub.len()].copy_from_slice(&sub);
        bytes[cluster(4)..cluster(4) + 3].copy_from_slice(b"abc");
        bytes[cluster(2)..cluster(3)].fill(b'x');
        bytes[cluster(5)..cluster(5) + 188].fill(b'y');
        bytes
    }

    fn set12(fat: &mut [u8], cluster: usize, value: u16) {
        let offset = cluster + cluster / 2;
        if cluster.is_multiple_of(2) {
            fat[offset] = value as u8;
            fat[offset + 1] = (fat[offset + 1] & 0xF0) | (value >> 8) as u8;
        } else {
            fat[offset] = (fat[offset] & 0x0F) | ((value << 4) as u8);
            fat[offset + 1] = (value >> 4) as u8;
        }
    }

    fn short_entry(name: &[u8; 11], attributes: u8, cluster: u16, bytes: u32) -> [u8; 32] {
        let mut entry = [0u8; 32];
        entry[0..11].copy_from_slice(name);
        entry[11] = attributes;
        entry[22..24].copy_from_slice(&0x6000u16.to_le_bytes());
        entry[24..26].copy_from_slice(&0x5A66u16.to_le_bytes());
        entry[26..28].copy_from_slice(&cluster.to_le_bytes());
        entry[28..32].copy_from_slice(&bytes.to_le_bytes());
        entry
    }

    fn long_entry(order: u8, piece: &str, checksum: u8) -> [u8; 32] {
        let mut units: Vec<u16> = piece.encode_utf16().collect();
        if units.len() < 13 {
            units.push(0);
        }
        units.resize(13, 0xFFFF);
        let mut entry = [0u8; 32];
        entry[0] = order;
        entry[11] = 0x0F;
        entry[13] = checksum;
        for (unit, at) in units
            .iter()
            .zip([1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30])
        {
            entry[at..at + 2].copy_from_slice(&unit.to_le_bytes());
        }
        entry
    }

    #[test]
    fn a_hand_built_volume_projects_into_an_archive() {
        let bytes = volume();
        let volume = FatVolume::read(Cursor::new(&bytes)).expect("the volume");
        let archive = volume.archive(Cursor::new(&bytes)).expect("the archive");

        assert_eq!(archive.name, "UAST VOL");
        assert_eq!(archive.root.metadata.file_system, Some(FileSystemKind::Fat));
        let names: Vec<&str> = archive.root.children.iter().map(|e| e.name()).collect();
        assert_eq!(
            names,
            ["Hello World.txt", "SUB"],
            "sorted, under long names"
        );
        let Some(ArchiveEntry::File(hello)) = archive.entry("Hello World.txt") else {
            panic!("a file");
        };
        assert_eq!(hello.metadata.size, Some(700));
        let expected = "x".repeat(512) + &"y".repeat(188);
        assert_eq!(
            hello.content,
            FileContent::Text(Uast::from_text(expected)),
            "both runs, in chain order"
        );
        let Some(ArchiveEntry::File(a)) = archive.entry("SUB/a.txt") else {
            panic!("the nested file");
        };
        assert_eq!(a.metadata.file_system, Some(FileSystemKind::Fat));
        assert!(matches!(
            archive.entry("SUB"),
            Some(ArchiveEntry::Directory(_))
        ));
    }

    #[test]
    fn a_hand_built_volume_reads_to_its_names_and_chains() {
        let bytes = volume();
        let volume = FatVolume::read(Cursor::new(&bytes)).expect("the volume");

        assert_eq!(volume.kind, FatKind::Fat12);
        assert_eq!(volume.clusters, 60);
        assert_eq!(volume.free_clusters, 56);
        assert_eq!(volume.fs_type_ok, Some(true));
        assert_eq!(volume.fats_agree, Some(true));
        assert_eq!(volume.label.as_deref(), Some("UAST VOL"));
        assert_eq!(volume.boot.volume_label, "UAST BOOT");

        let hello = volume.lookup("hello world.TXT").expect("the long name");
        assert_eq!(hello.short_name, "HELLOW~1.TXT");
        assert_eq!(hello.long_name.as_deref(), Some("Hello World.txt"));
        assert_eq!(hello.long_name_ok, Some(true));
        assert_eq!(hello.runs.len(), 2, "two fragments");
        assert!(hello.chain_ok);
        let data = volume
            .read_file(Cursor::new(&bytes), hello, 500, 200)
            .expect("the data");
        assert_eq!(data.len(), 200);
        assert!(data[..12].iter().all(|byte| *byte == b'x'));
        assert!(data[12..].iter().all(|byte| *byte == b'y'));

        let small = volume.lookup("sub/A.TXT").expect("the nested file");
        assert_eq!(small.short_name, "a.txt", "the case flags apply");
        assert_eq!(small.long_name, None);
        assert_eq!(
            volume.read_file(Cursor::new(&bytes), small, 0, 100),
            Ok(b"abc".to_vec())
        );
        assert_eq!(
            timestamp(small.modified_date, small.modified_time),
            "2025-03-06 12:00:00"
        );

        let Uast::Tree(tree) = volume.to_uast().expect("a tree") else {
            panic!("a spine tree");
        };
        let body = tree.body().expect("a body");
        assert_eq!(tree.node(body).node_type.dialect, DialectId::FAT);
        let entries: Vec<_> = tree
            .node(body)
            .children
            .iter()
            .filter(|child| tree.node(**child).node_type == FatNode::Entry.node_type())
            .collect();
        assert_eq!(entries.len(), 2);
        assert!(matches!(
            tree.node(*entries[0]).attribute("long_name"),
            Some(AttributeValue::Text(name)) if name == "Hello World.txt"
        ));
    }

    #[test]
    fn a_long_name_whose_checksum_does_not_match_is_kept_with_its_verdict() {
        let mut bytes = volume();
        // Rename the short entry the long name precedes, so the checksum no longer matches.
        let short = 3 * SECTOR + 3 * 32;
        bytes[short..short + 8].copy_from_slice(b"RENAMED ");
        let volume = FatVolume::read(Cursor::new(&bytes)).expect("the volume");

        let entry = volume.lookup("RENAMED.TXT").expect("the short name");
        assert_eq!(entry.long_name.as_deref(), Some("Hello World.txt"));
        assert_eq!(entry.long_name_ok, Some(false));
    }

    #[test]
    fn a_chain_that_loops_or_differs_from_the_length_is_reported() {
        let mut bytes = volume();
        // Cluster 5 points back to 2, in both tables: the chain never ends.
        for table in [SECTOR, 2 * SECTOR] {
            let mut fat = bytes[table..table + SECTOR].to_vec();
            super::tests::set12(&mut fat, 5, 2);
            bytes[table..table + SECTOR].copy_from_slice(&fat);
        }
        let volume = FatVolume::read(Cursor::new(&bytes)).expect("the volume");
        let hello = volume.lookup("Hello World.txt").expect("the file");
        assert!(!hello.chain_ok);
        assert_eq!(hello.clusters(), 2, "each cluster is listed once");
        assert_eq!(volume.fats_agree, Some(true));

        let mut bytes = self::volume_with_length(5000);
        let only_one = 2 * SECTOR + 3;
        bytes[only_one] ^= 0xFF;
        let volume = FatVolume::read(Cursor::new(&bytes)).expect("the volume");
        assert!(!volume.lookup("Hello World.txt").expect("the file").chain_ok);
        assert_eq!(volume.fats_agree, Some(false));
    }

    fn volume_with_length(length: u32) -> Vec<u8> {
        let mut bytes = volume();
        let size = 3 * SECTOR + 3 * 32 + 28;
        bytes[size..size + 4].copy_from_slice(&length.to_le_bytes());
        bytes
    }

    #[test]
    fn a_sector_without_the_boot_signature_is_refused() {
        let mut bytes = volume();
        bytes[510] = 0;
        assert!(matches!(
            FatVolume::read(Cursor::new(&bytes)),
            Err(DiskError::BadMagic { .. })
        ));
    }

    /// A volume made by `mkfs.vfat` and filled by `mtools`, or `None` where they are missing.
    fn made(name: &str, fat: &str, size_kib: &str) -> Option<PathBuf> {
        let directory = std::env::temp_dir().join(format!("uast-fat-{name}"));
        std::fs::create_dir_all(&directory).ok()?;
        let image = directory.join("volume.img");
        std::fs::remove_file(&image).ok();
        let run = |program: &str, arguments: &[&str]| {
            std::process::Command::new(program)
                .args(arguments)
                .env("MTOOLS_SKIP_CHECK", "1")
                .status()
                .ok()
                .filter(|status| status.success())
        };
        let path = image.to_str()?;
        run(
            "mkfs.vfat",
            &["-C", "-F", fat, "-n", "UASTVOL", path, size_kib],
        )?;

        let source = directory.join("files");
        std::fs::create_dir_all(&source).ok()?;
        let write = |file: &str, length: usize, seed: u8| {
            let bytes: Vec<u8> = (0..length).map(|n| (n as u8).wrapping_mul(seed)).collect();
            std::fs::write(source.join(file), bytes).ok()
        };
        write("first.bin", 20_000, 3)?;
        write("gap.bin", 20_000, 5)?;
        write("A Long File Name.data", 70_000, 7)?;
        let file = |name: &str| source.join(name).to_str().map(str::to_string);
        let at = |target: &str| format!("::{target}");
        run(
            "mcopy",
            &["-i", path, &file("first.bin")?, &at("first.bin")],
        )?;
        run("mcopy", &["-i", path, &file("gap.bin")?, &at("gap.bin")])?;
        run("mmd", &["-i", path, "::Nested Directory"])?;
        run("mmd", &["-i", path, "::Nested Directory/deeper"])?;
        run("mdel", &["-i", path, "::gap.bin"])?;
        // Written into the hole gap.bin left and past it: a fragmented chain.
        run(
            "mcopy",
            &[
                "-i",
                path,
                &file("A Long File Name.data")?,
                &at("Nested Directory/deeper/A Long File Name.data"),
            ],
        )?;
        Some(image)
    }

    fn check(image: &Path, kind: FatKind) {
        let bytes = std::fs::read(image).expect("the image");
        let volume = FatVolume::read(Cursor::new(&bytes)).expect("the volume");
        assert_eq!(volume.kind, kind);
        assert_eq!(volume.fs_type_ok, Some(true));
        assert_eq!(volume.fats_agree, Some(true));
        assert_eq!(volume.label.as_deref(), Some("UASTVOL"));

        let first = volume.lookup("first.bin").expect("first.bin");
        assert!(first.chain_ok);
        let data = volume
            .read_file(Cursor::new(&bytes), first, 0, 20_000)
            .expect("the data");
        assert!(
            data.iter()
                .enumerate()
                .all(|(n, byte)| *byte == (n as u8).wrapping_mul(3))
        );

        let long = volume
            .lookup("nested directory/DEEPER/a long file name.data")
            .expect("the nested long name");
        assert_eq!(long.long_name.as_deref(), Some("A Long File Name.data"));
        assert_eq!(long.long_name_ok, Some(true));
        assert!(long.chain_ok);
        // FAT32's FSInfo hint sends mtools past the hole, so only FAT12 and FAT16 fragment.
        if kind != FatKind::Fat32 {
            assert!(long.runs.len() > 1, "{:?}", long.runs);
        }
        let data = volume
            .read_file(Cursor::new(&bytes), long, 0, 70_000)
            .expect("the data");
        assert!(
            data.iter()
                .enumerate()
                .all(|(n, byte)| *byte == (n as u8).wrapping_mul(7))
        );
        assert!(volume.to_uast().is_ok());

        let archive = volume.archive(Cursor::new(&bytes)).expect("the archive");
        assert_eq!(archive.name, "UASTVOL");
        let Some(ArchiveEntry::File(long)) =
            archive.entry("Nested Directory/deeper/A Long File Name.data")
        else {
            panic!("the nested long name");
        };
        assert_eq!(long.metadata.size, Some(70_000));
        assert!(matches!(&long.content, FileContent::Binary(data) if data.len() == 70_000));
        assert!(archive.entry("gap.bin").is_none(), "deleted");
    }

    #[test]
    #[ignore = "runs mkfs.vfat and mtools"]
    fn fat12_volumes_made_by_mkfs_read_to_their_files() {
        if let Some(image) = made("12", "12", "4096") {
            check(&image, FatKind::Fat12);
        }
    }

    #[test]
    #[ignore = "runs mkfs.vfat and mtools"]
    fn fat16_volumes_made_by_mkfs_read_to_their_files() {
        if let Some(image) = made("16", "16", "32768") {
            check(&image, FatKind::Fat16);
        }
    }

    #[test]
    #[ignore = "runs mkfs.vfat and mtools"]
    fn fat32_volumes_made_by_mkfs_read_to_their_files() {
        if let Some(image) = made("32", "32", "65536") {
            check(&image, FatKind::Fat32);
        }
    }
}
