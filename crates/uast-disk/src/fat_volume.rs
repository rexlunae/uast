//! A FAT12, FAT16, or FAT32 volume, read from its boot sector down through its directories.

use std::collections::HashSet;
use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, FatNode, NodeId, NodeType, Span, TreeBuilder, Uast};

use crate::disk_source::Source;
use crate::{DiskError, FatAttributes, FatBootSector, FatEntry, FatKind, FatRun};

/// The largest allocation table this reader will hold: a 2 TB FAT32 volume at 32 KiB clusters.
const MAX_TABLE_BYTES: u64 = 64 << 20;
/// The largest directory the format allows: 65 536 entries of 32 bytes.
const MAX_DIRECTORY_BYTES: u64 = 65_536 * 32;
/// The most bytes one read of a file may be.
const MAX_READ_BYTES: u64 = 16 << 20;
/// The deepest directory nesting the walk follows.
const MAX_DEPTH: usize = 64;
/// The most entries one volume's walk may produce.
const MAX_ENTRIES: usize = 1 << 20;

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
    /// Whether every copy of the allocation table says the same thing; `None` with one copy.
    pub fats_agree: Option<bool>,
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

        let table = Table::read(&mut source, &boot, kind, clusters)?;
        let fats_agree = if boot.fat_count > 1 {
            let mut agree = true;
            for copy in 1..u64::from(boot.fat_count) {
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

        let mut walk = Walk {
            source: &mut source,
            boot: &boot,
            table: &table,
            visited: HashSet::new(),
            entries: 0,
        };
        let (root_bytes, root_cluster) = if kind == FatKind::Fat32 {
            let (runs, _) = walk.chain(boot.root_cluster, None);
            (
                walk.read_runs(&runs, MAX_DIRECTORY_BYTES)?,
                boot.root_cluster,
            )
        } else {
            let length = u64::from(boot.root_entries) * 32;
            (walk.read_span(boot.root_offset(), length)?, 0)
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
            label,
            root,
        })
    }

    /// The entry a path names, matching each step against the long or short name without
    /// regard to case, as the format does.
    pub fn lookup(&self, path: &str) -> Option<&FatEntry> {
        let mut entries = &self.root;
        let mut found = None;
        for name in path.split('/').filter(|name| !name.is_empty()) {
            let entry = entries.iter().find(|entry| {
                entry.short_name.eq_ignore_ascii_case(name)
                    || entry
                        .long_name
                        .as_deref()
                        .is_some_and(|long| long.to_lowercase() == name.to_lowercase())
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

/// The first allocation table, as far as the volume's clusters reach.
struct Table {
    kind: FatKind,
    bytes: Vec<u8>,
}

impl Table {
    fn read<R: Read + Seek>(
        source: &mut Source<R>,
        boot: &FatBootSector,
        kind: FatKind,
        clusters: u64,
    ) -> Result<Self, DiskError> {
        let entries = clusters + 2;
        let needed = match kind {
            FatKind::Fat12 => entries + entries.div_ceil(2),
            FatKind::Fat16 => entries * 2,
            FatKind::Fat32 => entries * 4,
        };
        if needed > boot.fat_bytes() {
            return Err(DiskError::Disagreement {
                what: "cluster count and allocation table size",
                first: needed,
                second: boot.fat_bytes(),
            });
        }
        if needed > MAX_TABLE_BYTES {
            return Err(DiskError::Oversized {
                what: "allocation table",
                declared: needed,
                limit: MAX_TABLE_BYTES,
            });
        }
        let mut bytes = vec![0u8; usize::try_from(needed).map_err(|_| DiskError::Truncated)?];
        source.read_at(boot.fat_offset(), &mut bytes)?;
        Ok(Self { kind, bytes })
    }

    /// The table's entry for `cluster`: the next cluster, zero for free, or a mark.
    fn next(&self, cluster: u64) -> u32 {
        let at = |offset: u64| usize::try_from(offset).unwrap_or(usize::MAX);
        let byte = |offset: u64| u32::from(*self.bytes.get(at(offset)).unwrap_or(&0));
        match self.kind {
            FatKind::Fat12 => {
                let offset = cluster + cluster / 2;
                let pair = byte(offset) | byte(offset + 1) << 8;
                if cluster % 2 == 1 {
                    pair >> 4
                } else {
                    pair & 0xFFF
                }
            }
            FatKind::Fat16 => byte(cluster * 2) | byte(cluster * 2 + 1) << 8,
            FatKind::Fat32 => {
                let offset = cluster * 4;
                (byte(offset)
                    | byte(offset + 1) << 8
                    | byte(offset + 2) << 16
                    | byte(offset + 3) << 24)
                    & 0x0FFF_FFFF
            }
        }
    }
}

/// The state of one walk over the directory tree.
struct Walk<'a, R> {
    source: &'a mut Source<R>,
    boot: &'a FatBootSector,
    table: &'a Table,
    /// The directories already read, by first cluster, so a directory that names an ancestor
    /// is read once.
    visited: HashSet<u32>,
    entries: usize,
}

impl<R: Read + Seek> Walk<'_, R> {
    /// The chain from `first` as runs, and whether it ended at an end mark after the number of
    /// clusters `expected` names, when it names one.
    fn chain(&self, first: u32, expected: Option<u64>) -> (Vec<FatRun>, bool) {
        let clusters = self.boot.clusters();
        let cluster_bytes = self.boot.cluster_bytes();
        let mut runs: Vec<FatRun> = Vec::new();
        let mut seen = HashSet::new();
        let mut cluster = first;
        let mut count = 0u64;

        let ended = loop {
            if cluster < 2 || u64::from(cluster) >= clusters + 2 || !seen.insert(cluster) {
                break false;
            }
            count += 1;
            let begin = self.boot.data_offset() + u64::from(cluster - 2) * cluster_bytes;
            match runs.last_mut() {
                Some(run) if run.cluster + run.clusters == cluster => {
                    run.clusters += 1;
                    run.end += cluster_bytes;
                }
                _ => runs.push(FatRun {
                    cluster,
                    clusters: 1,
                    begin,
                    end: begin + cluster_bytes,
                }),
            }
            let next = self.table.next(u64::from(cluster));
            if next >= self.table.kind.end_of_chain() {
                break true;
            }
            if next == self.table.kind.bad() {
                break false;
            }
            cluster = next;
        };

        let ok = ended && expected.is_none_or(|expected| expected == count);
        (runs, ok)
    }

    /// The bytes of a chain's runs, up to `limit`.
    fn read_runs(&mut self, runs: &[FatRun], limit: u64) -> Result<Vec<u8>, DiskError> {
        let total: u64 = runs.iter().map(|run| run.end - run.begin).sum();
        if total > limit {
            return Err(DiskError::Oversized {
                what: "directory",
                declared: total,
                limit,
            });
        }
        let mut bytes = Vec::new();
        for run in runs {
            bytes.extend(self.read_span(run.begin, run.end - run.begin)?);
        }
        Ok(bytes)
    }

    /// `length` bytes at `offset`, bounded as a directory is.
    fn read_span(&mut self, offset: u64, length: u64) -> Result<Vec<u8>, DiskError> {
        if length > MAX_DIRECTORY_BYTES {
            return Err(DiskError::Oversized {
                what: "directory",
                declared: length,
                limit: MAX_DIRECTORY_BYTES,
            });
        }
        let mut bytes = vec![0u8; usize::try_from(length).map_err(|_| DiskError::Truncated)?];
        self.source.read_at(offset, &mut bytes)?;
        Ok(bytes)
    }

    /// The entries of a directory's bytes, each with its chain and, for a directory, its
    /// children; and the volume label, when the directory holds one.
    fn directory(
        &mut self,
        bytes: &[u8],
        depth: usize,
    ) -> Result<(Vec<FatEntry>, Option<String>), DiskError> {
        let mut entries = Vec::new();
        let mut label = None;
        let mut long = LongName::default();

        for raw in bytes.chunks_exact(32) {
            match raw[0] {
                0x00 => break,
                0xE5 => {
                    long = LongName::default();
                    continue;
                }
                _ => {}
            }
            let attributes = FatAttributes(raw[11]);
            if attributes.is_long_name() {
                long.add(raw);
                continue;
            }
            let pending = std::mem::take(&mut long);
            if attributes.has(FatAttributes::VOLUME_LABEL) {
                if depth == 0 && label.is_none() {
                    label = Some(short_text(&raw[0..11], 0).trim_end().to_string());
                }
                continue;
            }
            if &raw[0..11] == b".          " || &raw[0..11] == b"..         " {
                continue;
            }

            self.entries += 1;
            if self.entries > MAX_ENTRIES {
                return Err(DiskError::Oversized {
                    what: "directory walk",
                    declared: self.entries as u64,
                    limit: MAX_ENTRIES as u64,
                });
            }

            let u16_at = |at: usize| u16::from_le_bytes([raw[at], raw[at + 1]]);
            let high = if self.table.kind == FatKind::Fat32 {
                u32::from(u16_at(20)) << 16
            } else {
                0
            };
            let first_cluster = high | u32::from(u16_at(26));
            let bytes = u32::from_le_bytes([raw[28], raw[29], raw[30], raw[31]]);
            let directory = attributes.has(FatAttributes::DIRECTORY);
            let (runs, chain_ok) = if first_cluster == 0 {
                (Vec::new(), directory || bytes == 0)
            } else {
                let expected =
                    (!directory).then(|| u64::from(bytes).div_ceil(self.boot.cluster_bytes()));
                self.chain(first_cluster, expected)
            };
            let (long_name, long_name_ok) = pending.finish(checksum(&raw[0..11]));

            let mut entry = FatEntry {
                short_name: short_name(raw),
                long_name,
                long_name_ok,
                attributes,
                first_cluster,
                bytes,
                modified_date: u16_at(24),
                modified_time: u16_at(22),
                runs,
                chain_ok,
                children: Vec::new(),
            };
            if directory && depth < MAX_DEPTH && self.visited.insert(first_cluster) {
                let contents = self.read_runs(&entry.runs, MAX_DIRECTORY_BYTES)?;
                entry.children = self.directory(&contents, depth + 1)?.0;
            }
            entries.push(entry);
        }

        Ok((entries, label))
    }
}

/// The pieces of a long name read so far, which precede the short entry they name.
#[derive(Default)]
struct LongName {
    /// The name's UTF-16 units, by piece, in the order the pieces are numbered.
    pieces: Vec<Vec<u16>>,
    /// The piece number expected next, counting down to one.
    expected: u8,
    checksum: u8,
    broken: bool,
    present: bool,
}

impl LongName {
    fn add(&mut self, raw: &[u8]) {
        let order = raw[0];
        let number = order & 0x1F;
        if order & 0x40 != 0 {
            *self = Self {
                pieces: vec![Vec::new(); usize::from(number)],
                expected: number,
                checksum: raw[13],
                broken: number == 0,
                present: true,
            };
        } else if !self.present {
            self.present = true;
            self.broken = true;
        }
        if self.broken || number != self.expected || raw[13] != self.checksum || number == 0 {
            self.broken = true;
            return;
        }
        let units = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
            .iter()
            .map(|at| u16::from_le_bytes([raw[*at], raw[*at + 1]]));
        self.pieces[usize::from(number - 1)] = units.collect();
        self.expected = number - 1;
    }

    /// The assembled name and whether it belongs to a short name with `checksum`.
    fn finish(self, checksum: u8) -> (Option<String>, Option<bool>) {
        if !self.present {
            return (None, None);
        }
        let complete = !self.broken && self.expected == 0;
        let units: Vec<u16> = self
            .pieces
            .concat()
            .into_iter()
            .take_while(|unit| *unit != 0)
            .collect();
        let name = (!units.is_empty()).then(|| String::from_utf16_lossy(&units));
        (name, Some(complete && self.checksum == checksum))
    }
}

/// The checksum of an 8.3 name that each piece of its long name carries.
fn checksum(name: &[u8]) -> u8 {
    name.iter()
        .fold(0u8, |sum, byte| sum.rotate_right(1).wrapping_add(*byte))
}

/// An entry's 8.3 name as it reads, with the case flags applied.
fn short_name(raw: &[u8]) -> String {
    let flags = raw[12];
    let base = short_text(&raw[0..8], flags & 0x08);
    let extension = short_text(&raw[8..11], flags & 0x10);
    let (base, extension) = (base.trim_end(), extension.trim_end());
    if extension.is_empty() {
        base.to_string()
    } else {
        format!("{base}.{extension}")
    }
}

/// A space-padded name field, lowercased when `lower` is set; a leading 0x05 stands for 0xE5.
fn short_text(bytes: &[u8], lower: u8) -> String {
    bytes
        .iter()
        .enumerate()
        .map(|(index, byte)| {
            let byte = if index == 0 && *byte == 0x05 {
                0xE5
            } else {
                *byte
            };
            let character = char::from(byte);
            if lower != 0 {
                character.to_ascii_lowercase()
            } else {
                character
            }
        })
        .collect()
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
    use super::{FatVolume, checksum, timestamp};
    use crate::{DiskError, FatKind};
    use std::io::Cursor;
    use std::path::{Path, PathBuf};
    use uast_core::{AttributeValue, DialectId, FatNode, Uast};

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
