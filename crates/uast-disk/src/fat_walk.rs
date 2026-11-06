//! One walk over a FAT volume's directory tree.

use std::collections::HashSet;
use std::io::{Read, Seek};

use crate::disk_source::Source;
use crate::fat_long_name::{FatLongName, checksum};
use crate::fat_table::FatTable;
use crate::{DiskError, FatAttributes, FatBootSector, FatEntry, FatKind, FatRun};

/// The largest directory the format allows: 65 536 entries of 32 bytes.
pub(crate) const MAX_DIRECTORY_BYTES: u64 = 65_536 * 32;
/// The deepest directory nesting the walk follows.
const MAX_DEPTH: usize = 64;
/// The most entries one volume's walk may produce.
const MAX_ENTRIES: usize = 1 << 20;

/// The state of one walk over the directory tree.
pub(crate) struct FatWalk<'a, R> {
    pub(crate) source: &'a mut Source<R>,
    pub(crate) boot: &'a FatBootSector,
    pub(crate) table: &'a FatTable,
    /// The directories already read, by first cluster, so a directory that names an ancestor
    /// is read once.
    pub(crate) visited: HashSet<u32>,
    pub(crate) entries: usize,
}

impl<R: Read + Seek> FatWalk<'_, R> {
    /// The chain from `first` as runs, and whether it ended at an end mark after the number of
    /// clusters `expected` names, when it names one.
    pub(crate) fn chain(&self, first: u32, expected: Option<u64>) -> (Vec<FatRun>, bool) {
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
    pub(crate) fn read_runs(&mut self, runs: &[FatRun], limit: u64) -> Result<Vec<u8>, DiskError> {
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
    pub(crate) fn read_span(&mut self, offset: u64, length: u64) -> Result<Vec<u8>, DiskError> {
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
    pub(crate) fn directory(
        &mut self,
        bytes: &[u8],
        depth: usize,
    ) -> Result<(Vec<FatEntry>, Option<String>), DiskError> {
        let mut entries = Vec::new();
        let mut label = None;
        let mut long = FatLongName::default();

        for raw in bytes.as_chunks::<32>().0 {
            match raw[0] {
                0x00 => break,
                0xE5 => {
                    long = FatLongName::default();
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
